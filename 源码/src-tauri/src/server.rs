use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Multipart, Query, State};
use axum::extract::multipart::Field;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Local, Utc};
use futures_util::StreamExt;
use include_dir::{include_dir, Dir};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Emitter;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::logging::{self, AccessEntry};
use crate::auth;
use crate::settings::{AccessUser, Share};
use crate::state::{Running, Shared, TokenInfo, UserSession, ZipTicket};

static WEB: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web");

pub const APP_NAME: &str = "传输助手";
const TOKEN_HOURS: i64 = 12;
/// 登录会话有效期。手机浏览器关掉再打开也不用反复输密码。
const USER_TOKEN_HOURS: i64 = 72;
const UPLOAD_IDLE: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInfo {
    pub running: bool,
    pub port: u16,
    pub bind_lan: bool,
    pub urls: Vec<String>,
    pub qr: Option<String>,
}

fn qr_svg(url: &str) -> Option<String> {
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(220, 220)
            .quiet_zone(true)
            .build(),
    )
}

pub fn lan_urls(port: u16, bind_lan: bool) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    if bind_lan {
        let mut seen = std::collections::HashSet::new();
        // 默认路由所在网卡排在最前，二维码优先用它
        if let Ok(IpAddr::V4(v4)) = local_ip_address::local_ip() {
            if !v4.is_loopback() && !v4.is_link_local() && seen.insert(v4) {
                urls.push(format!("http://{v4}:{port}"));
            }
        }
        if let Ok(ifaces) = local_ip_address::list_afinet_netifas() {
            for (_name, ip) in ifaces {
                if let IpAddr::V4(v4) = ip {
                    if !v4.is_loopback() && !v4.is_link_local() && seen.insert(v4) {
                        urls.push(format!("http://{v4}:{port}"));
                    }
                }
            }
        }
    }
    urls.push(format!("http://127.0.0.1:{port}"));
    urls
}

fn make_info(port: u16, bind_lan: bool, running: bool) -> ServiceInfo {
    let urls = lan_urls(port, bind_lan);
    let qr = if running { urls.first().and_then(|u| qr_svg(u)) } else { None };
    ServiceInfo {
        running,
        port,
        bind_lan,
        urls,
        qr,
    }
}

pub async fn service_info(shared: &Arc<Shared>) -> ServiceInfo {
    let cfg = shared.settings.read().await;
    let running = shared.server.lock().await.is_some();
    make_info(cfg.port, cfg.bind_lan, running)
}

pub async fn start(shared: &Arc<Shared>) -> AppResult<ServiceInfo> {
    let mut guard = shared.server.lock().await;
    if guard.is_some() {
        let cfg = shared.settings.read().await.clone();
        return Ok(make_info(cfg.port, cfg.bind_lan, true));
    }

    let cfg = shared.settings.read().await.clone();
    let bind = if cfg.bind_lan {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let addr = SocketAddr::new(bind, cfg.port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| AppError::Port(format!("端口 {} 无法监听：{e}", cfg.port)))?;

    let (tx, rx) = oneshot::channel::<()>();
    let router = build_router(shared.clone());
    let log_root = shared.data_root.clone();
    let run_id = Uuid::new_v4().simple().to_string();
    let task_id = run_id.clone();
    let task_shared = shared.clone();
    let join = tokio::spawn(async move {
        let served = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = rx.await;
        })
        .await;

        // 只有主动 stop 之外的退出才清状态；主动停止时 stop() 已经把 Running 取走了。
        let unexpected = {
            let mut current = task_shared.server.lock().await;
            if current.as_ref().map(|r| r.id == task_id).unwrap_or(false) {
                *current = None;
                true
            } else {
                false
            }
        };
        if unexpected {
            if let Err(e) = &served {
                logging::app_log(&log_root, "ERROR", &format!("服务异常退出：{e}"));
            } else {
                logging::app_log(&log_root, "WARN", "服务已意外停止");
            }
            let info = service_info(&task_shared).await;
            if let Some(app) = task_shared.app.get() {
                let _ = app.emit("server-status", info);
                if let Err(e) = served {
                    let _ = app.emit("server-error", format!("共享服务意外停止：{e}"));
                }
            }
        }
    });

    *guard = Some(Running {
        id: run_id,
        stop: tx,
        join,
    });
    drop(guard);

    logging::app_log(
        &shared.data_root,
        "INFO",
        &format!(
            "服务已启动：{}:{}（{}）",
            if cfg.bind_lan { "0.0.0.0" } else { "127.0.0.1" },
            cfg.port,
            APP_NAME
        ),
    );
    Ok(make_info(cfg.port, cfg.bind_lan, true))
}

pub async fn stop(shared: &Arc<Shared>) {
    let running = { shared.server.lock().await.take() };
    if let Some(r) = running {
        let _ = r.stop.send(());
        let mut join = r.join;
        if tokio::time::timeout(Duration::from_secs(3), &mut join)
            .await
            .is_err()
        {
            // 还有大文件在传时不要让旧连接拖住端口。
            join.abort();
            let _ = tokio::time::timeout(Duration::from_secs(1), &mut join).await;
        }
        logging::app_log(&shared.data_root, "INFO", "服务已停止");
    }
}

pub fn build_router(shared: Arc<Shared>) -> Router {
    // 只有真正传文件的接口不限制请求体大小；其他 JSON 接口保留 axum 默认 2MB 限制。
    let file_routes = Router::new()
        .route("/api/file", put(api_put))
        .route("/api/upload", post(api_upload))
        .layer(DefaultBodyLimit::disable());
    Router::new()
        .route("/api/info", get(api_info))
        .route("/api/auth", post(api_auth))
        .route("/api/login", post(api_login))
        .route("/api/logout", post(api_logout))
        .route("/api/list", get(api_list))
        .route("/api/search", get(api_search))
        .route("/api/manifest", get(api_manifest))
        .route("/api/download", get(api_download))
        .route("/api/zip", get(api_zip).post(api_zip_prepare))
        .route("/api/mkdir", post(api_mkdir))
        .route("/api/rename", post(api_rename))
        .route("/api/delete", post(api_delete))
        .fallback(static_file)
        .merge(file_routes)
        .with_state(shared)
}

// ---------- 错误 ----------

pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    fn bad(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "BAD_REQUEST", message)
    }

    fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "AUTH_REQUIRED", message)
    }

    fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "FORBIDDEN", message)
    }

    fn too_many(message: impl Into<String>) -> Self {
        Self::new(StatusCode::TOO_MANY_REQUESTS, "TOO_MANY", message)
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL", message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({ "code": self.code, "message": self.message })),
        )
            .into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

// ---------- 公共类型 ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    is_dir: bool,
    size: Option<u64>,
    modified: Option<String>,
}

#[derive(Deserialize)]
struct ListQuery {
    share: String,
    #[serde(default)]
    path: String,
    token: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct SearchQuery {
    share: String,
    token: Option<String>,
    q: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchEntry {
    name: String,
    /// 相对共享根目录的路径，前端用它下载或跳转
    path: String,
    is_dir: bool,
    size: Option<u64>,
    modified: Option<String>,
}

#[derive(Deserialize)]
struct AuthReq {
    share: String,
    #[serde(default)]
    password: String,
}

#[derive(Deserialize)]
struct InfoQuery {
    token: Option<String>,
}

#[derive(Deserialize)]
struct LoginReq {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

#[derive(Deserialize)]
struct LogoutReq {
    token: Option<String>,
}

#[derive(Deserialize)]
struct UploadQuery {
    share: String,
    #[serde(default)]
    path: String,
    token: Option<String>,
    #[serde(default)]
    mode: String,
}

#[derive(Deserialize)]
struct ZipQuery {
    share: String,
    #[serde(default)]
    paths: Option<String>,
    ticket: Option<String>,
    token: Option<String>,
}

#[derive(Deserialize)]
struct ZipReq {
    share: String,
    token: Option<String>,
    paths: Vec<String>,
}

#[derive(Deserialize)]
struct ManifestQuery {
    share: String,
    token: Option<String>,
}

#[derive(Deserialize)]
struct PutQuery {
    share: String,
    #[serde(default)]
    path: String,
    token: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ManifestEntry {
    path: String,
    is_dir: bool,
    size: u64,
    mtime: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MkdirReq {
    share: String,
    token: Option<String>,
    #[serde(default)]
    path: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenameReq {
    share: String,
    token: Option<String>,
    #[serde(default)]
    path: String,
    from: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteReq {
    share: String,
    token: Option<String>,
    paths: Vec<String>,
}

// ---------- 鉴权与路径 ----------

async fn find_share(shared: &Arc<Shared>, share_id: &str) -> ApiResult<Share> {
    let cfg = shared.settings.read().await;
    cfg.shares
        .iter()
        .find(|s| s.enabled && s.id == share_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("共享不存在或已停用"))
}

fn share_path_is_safe(share: &Share, data_root: &Path) -> bool {
    let Ok(path) = std::fs::canonicalize(&share.path) else {
        return true;
    };
    let Ok(data) = std::fs::canonicalize(data_root) else {
        return true;
    };
    !path.starts_with(&data) && !data.starts_with(&path)
}

/// 一次通过的鉴权结果：共享本身 + 登录用户名（没开启账号访问时为 None）。
pub struct Grant {
    share: Share,
    pub user: Option<String>,
    pub access_mode: bool,
}

impl std::ops::Deref for Grant {
    type Target = Share;

    fn deref(&self) -> &Share {
        &self.share
    }
}

/// 令牌对应的可用账号；会话过期、账号被停用或删除都算没登录。
async fn user_by_token(shared: &Arc<Shared>, token: &str) -> Option<AccessUser> {
    if token.is_empty() {
        return None;
    }
    let user_id = {
        let mut sessions = shared.user_tokens.lock().await;
        sessions.retain(|_, s| s.expires > Utc::now());
        sessions.get(token).map(|s| s.user_id.clone())
    }?;
    let cfg = shared.settings.read().await;
    cfg.access
        .users
        .iter()
        .find(|u| u.id == user_id && u.enabled)
        .cloned()
}

async fn authorize(
    shared: &Arc<Shared>,
    share_id: &str,
    token: Option<&str>,
    need_write: bool,
) -> ApiResult<Grant> {
    let access_mode = shared.settings.read().await.access.enabled;
    let share = find_share(shared, share_id).await?;
    if !share_path_is_safe(&share, &shared.data_root) {
        return Err(ApiError::forbidden("这个共享目录包含程序数据，已拒绝访问"));
    }

    let mut user_name = None;
    if access_mode {
        let token = token.unwrap_or("");
        if token.is_empty() {
            return Err(ApiError::unauthorized(
                "请先登录；其它设备的同步需要给这个共享设置访问密码",
            ));
        }
        match user_by_token(shared, token).await {
            Some(user) => {
                if !user.share_ids.iter().any(|id| id == &share.id) {
                    return Err(ApiError::forbidden("这个账号没有访问该共享目录的权限"));
                }
                user_name = Some(user.name);
            }
            None => {
                // 兼容「同步文件夹」：共享密码换来的令牌只对这一个共享有效，
                // 不受账号分配限制，否则开了账号访问就没法同步了。
                let ok = {
                    let tokens = shared.tokens.lock().await;
                    tokens
                        .get(token)
                        .map(|info| info.share_id == share.id && info.expires > Utc::now())
                        .unwrap_or(false)
                };
                if !ok {
                    return Err(ApiError::unauthorized("登录已失效，请重新登录"));
                }
            }
        }
    } else if !share.password.is_empty() {
        let token = token.unwrap_or("");
        if token.is_empty() {
            return Err(ApiError::unauthorized("这个共享需要密码"));
        }
        let tokens = shared.tokens.lock().await;
        let ok = tokens
            .get(token)
            .map(|info| info.share_id == share.id && info.expires > Utc::now())
            .unwrap_or(false);
        if !ok {
            return Err(ApiError::unauthorized("验证已失效，请重新输入密码"));
        }
    }
    if need_write && !share.writable {
        return Err(ApiError::forbidden("这个共享是只读的"));
    }
    Ok(Grant {
        share,
        user: user_name,
        access_mode,
    })
}

fn share_root(share: &Share) -> ApiResult<PathBuf> {
    let p = PathBuf::from(&share.path);
    let c = std::fs::canonicalize(&p)
        .map_err(|_| ApiError::not_found("共享目录不存在，可能已被移动或删除"))?;
    if !c.is_dir() {
        return Err(ApiError::not_found("共享路径不是文件夹"));
    }
    Ok(c)
}

fn rel_to_path(root: &Path, rel: &str, must_exist: bool) -> ApiResult<PathBuf> {
    let mut out = root.to_path_buf();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return Err(ApiError::forbidden("路径不合法"));
        }
        out.push(part);
    }
    if must_exist {
        let c = std::fs::canonicalize(&out).map_err(|_| ApiError::not_found("文件或文件夹不存在"))?;
        if !c.starts_with(root) {
            return Err(ApiError::forbidden("路径不合法"));
        }
        Ok(c)
    } else {
        let parent = out.parent().ok_or_else(|| ApiError::forbidden("路径不合法"))?;
        let pc = std::fs::canonicalize(parent).map_err(|_| ApiError::not_found("目标文件夹不存在"))?;
        if !pc.starts_with(root) {
            return Err(ApiError::forbidden("路径不合法"));
        }
        let name = out.file_name().ok_or_else(|| ApiError::forbidden("路径不合法"))?;
        Ok(pc.join(name))
    }
}

fn safe_entry_name(name: &str) -> ApiResult<String> {
    let base = name.trim();
    if base.is_empty() || base == "." || base == ".." {
        return Err(ApiError::bad("名称不合法"));
    }
    if base
        .chars()
        .any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err(ApiError::bad("名称不能包含 \\ / : * ? \" < > |"));
    }
    if base.ends_with('.') || base.ends_with(' ') {
        return Err(ApiError::bad("名称不能以点或空格结尾"));
    }
    Ok(base.to_string())
}

fn safe_file_name(name: &str) -> ApiResult<String> {
    let base = name
        .split(['/', '\\'])
        .next_back()
        .unwrap_or("")
        .trim()
        .to_string();
    safe_entry_name(&base)
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let mut target = dir.join(name);
    if !target.exists() {
        return target;
    }
    let base = Path::new(name);
    let stem = base
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let ext = base.extension().map(|e| e.to_string_lossy().to_string());
    for i in 1..1000 {
        let candidate = match &ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        target = dir.join(candidate);
        if !target.exists() {
            return target;
        }
    }
    dir.join(format!("{stem}-{}", Uuid::new_v4().simple()))
}

fn rel_join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{}/{}", path.trim_end_matches('/'), name)
    }
}

fn parent_rel(path: &str) -> Value {
    if path.is_empty() {
        Value::Null
    } else {
        match path.rsplit_once('/') {
            Some((p, _)) => json!(p),
            None => json!(""),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn add_access(
    shared: &Arc<Shared>,
    ip: &str,
    share: &str,
    action: &str,
    target: &str,
    size: Option<u64>,
    ok: bool,
    note: Option<String>,
    user: Option<&str>,
) {
    let (enabled, retention_days) = {
        let cfg = shared.settings.read().await;
        (cfg.access_log, cfg.log_retention_days)
    };
    if !enabled {
        return;
    }
    let entry = AccessEntry {
        time: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        ip: ip.to_string(),
        user: user.map(|s| s.to_string()),
        share: share.to_string(),
        action: action.to_string(),
        target: target.to_string(),
        size,
        ok,
        note,
    };
    logging::access_log(&shared.data_root, &entry);
    logging::prune_if_needed(&shared.data_root, retention_days);
}

fn encoded(name: &str) -> String {
    percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC).to_string()
}

/// 定长比较，避免按前缀命中时间差判断密码。
fn password_matches(expected: &str, provided: &str) -> bool {
    let a = expected.as_bytes();
    let b = provided.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

// ---------- 接口 ----------

async fn api_info(State(shared): State<Arc<Shared>>, Query(q): Query<InfoQuery>) -> Json<Value> {
    let access_mode = shared.settings.read().await.access.enabled;
    let user = if access_mode {
        match q.token.as_deref() {
            Some(t) => user_by_token(&shared, t).await,
            None => None,
        }
    } else {
        None
    };
    let need_login = access_mode && user.is_none();

    // 没登录时仍然返回目录清单：同步文件夹要靠它找到对方的共享目录（那台机器只有共享密码，
    // 没有账号）。但一个文件都拿不到——列表、搜索、下载、上传全都要登录或共享密码。
    let cfg = shared.settings.read().await;
    let shares: Vec<Value> = cfg
        .shares
        .iter()
        .filter(|s| s.enabled && share_path_is_safe(s, &shared.data_root))
        .filter(|s| match &user {
            Some(u) => u.share_ids.iter().any(|id| id == &s.id),
            None => true,
        })
        .map(|s| {
            json!({
                "id": s.id,
                "name": s.name,
                "writable": s.writable,
                // 文件夹被移动或删除后，网页端点击时要给个明确提示，而不是进到空页面。
                "exists": Path::new(&s.path).is_dir(),
                // 登录用户靠账号授权，不再要共享密码；没登录的（同步）才知道要不要密码
                "hasPassword": user.is_none() && !s.password.is_empty(),
            })
        })
        .collect();
    Json(json!({
        "name": APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "requireLogin": need_login,
        "user": user.as_ref().map(|u| json!({ "name": u.name, "username": u.username })),
        "shares": shares,
    }))
}

/// 同一 IP 连续输错 5 次，锁 60 秒。挡的是脚本猜密码，正常手误等一会儿就好。
const LOGIN_MAX_FAILS: u32 = 5;
const LOGIN_BLOCK_SECS: i64 = 60;
const LOGIN_WINDOW_MINS: i64 = 30;

async fn login_block_left(shared: &Arc<Shared>, ip: &str) -> Option<i64> {
    let mut fails = shared.login_fails.lock().await;
    let now = Utc::now();
    fails.retain(|_, f| now.signed_duration_since(f.last) < chrono::Duration::minutes(LOGIN_WINDOW_MINS));
    let f = fails.get(ip)?;
    let until = f.blocked_until?;
    if until > now {
        Some((until - now).num_seconds().max(1))
    } else {
        None
    }
}

async fn note_login_fail(shared: &Arc<Shared>, ip: &str) {
    let mut fails = shared.login_fails.lock().await;
    let now = Utc::now();
    if fails.len() > 500 {
        fails.retain(|_, f| now.signed_duration_since(f.last) < chrono::Duration::minutes(LOGIN_WINDOW_MINS));
    }
    let entry = fails.entry(ip.to_string()).or_default();
    entry.count += 1;
    entry.last = now;
    if entry.count >= LOGIN_MAX_FAILS {
        entry.count = 0;
        entry.blocked_until = Some(now + chrono::Duration::seconds(LOGIN_BLOCK_SECS));
    }
}

async fn clear_login_fail(shared: &Arc<Shared>, ip: &str) {
    shared.login_fails.lock().await.remove(ip);
}

async fn api_login(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<LoginReq>,
) -> ApiResult<Json<Value>> {
    let ip = addr.ip().to_string();
    if let Some(left) = login_block_left(&shared, &ip).await {
        return Err(ApiError::too_many(format!(
            "密码输错次数太多，请 {left} 秒后再试"
        )));
    }

    let username = req.username.trim().to_string();
    if username.is_empty() || req.password.is_empty() {
        return Err(ApiError::bad("请输入用户名和密码"));
    }

    let (access_mode, user) = {
        let cfg = shared.settings.read().await;
        let user = cfg
            .access
            .users
            .iter()
            .find(|u| u.username.eq_ignore_ascii_case(&username))
            .cloned();
        (cfg.access.enabled, user)
    };
    if !access_mode {
        return Err(ApiError::bad("这台电脑没有开启账号访问，直接打开就能用"));
    }

    let Some(user) = user else {
        // 和密码错误用同一句提示，别让人靠提示试出哪些用户名存在。
        tokio::time::sleep(Duration::from_millis(700)).await;
        note_login_fail(&shared, &ip).await;
        add_access(
            &shared,
            &ip,
            "—",
            "login",
            &username,
            None,
            false,
            Some("用户名不存在".into()),
            Some(username.as_str()),
        )
        .await;
        return Err(ApiError::forbidden("用户名或密码不正确"));
    };
    // 先验密码再看账号状态，避免没密码的人靠提示探出哪些账号被停用。
    if !auth::verify(&user, &req.password) {
        tokio::time::sleep(Duration::from_millis(700)).await;
        note_login_fail(&shared, &ip).await;
        add_access(
            &shared,
            &ip,
            "—",
            "login",
            &user.username,
            None,
            false,
            Some("密码错误".into()),
            Some(user.name.as_str()),
        )
        .await;
        return Err(ApiError::forbidden("用户名或密码不正确"));
    }
    if !user.enabled {
        add_access(
            &shared,
            &ip,
            "—",
            "login",
            &user.username,
            None,
            false,
            Some("账号已停用".into()),
            Some(user.name.as_str()),
        )
        .await;
        return Err(ApiError::forbidden("这个账号已被停用，请联系管理员"));
    }
    clear_login_fail(&shared, &ip).await;

    let token = Uuid::new_v4().simple().to_string();
    {
        let mut sessions = shared.user_tokens.lock().await;
        sessions.retain(|_, s| s.expires > Utc::now());
        sessions.insert(
            token.clone(),
            UserSession {
                user_id: user.id.clone(),
                expires: Utc::now() + chrono::Duration::hours(USER_TOKEN_HOURS),
            },
        );
    }
    add_access(
        &shared,
        &ip,
        "—",
        "login",
        &user.username,
        None,
        true,
        None,
        Some(user.name.as_str()),
    )
    .await;
    Ok(Json(json!({
        "token": token,
        "user": { "name": user.name, "username": user.username },
        "expiresIn": USER_TOKEN_HOURS * 3600,
    })))
}

async fn api_logout(State(shared): State<Arc<Shared>>, Json(req): Json<LogoutReq>) -> Json<Value> {
    if let Some(token) = req.token.filter(|t| !t.is_empty()) {
        shared.user_tokens.lock().await.remove(&token);
    }
    Json(json!({ "ok": true }))
}

async fn api_auth(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<AuthReq>,
) -> ApiResult<Json<Value>> {
    let ip = addr.ip().to_string();
    let access_mode = shared.settings.read().await.access.enabled;
    let share = match find_share(&shared, &req.share).await {
        Ok(s) => s,
        Err(e) => return Err(e),
    };
    if share.password.is_empty() {
        if access_mode {
            // 账号模式下不再允许匿名进共享；同步这类程序访问要走共享密码。
            return Err(ApiError::bad(
                "这台电脑已开启账号访问，请在网页端登录；其它设备的同步需要给该共享设置访问密码",
            ));
        }
        return Ok(Json(json!({ "token": "" })));
    }
    if !password_matches(&share.password, &req.password) {
        // 失败时稍等再返回，增加连续猜密码的成本。
        tokio::time::sleep(Duration::from_millis(600)).await;
        add_access(
            &shared,
            &ip,
            &share.name,
            "auth",
            "-",
            None,
            false,
            Some("密码错误".into()),
            None,
        )
        .await;
        return Err(ApiError::forbidden("密码不正确"));
    }
    let token = Uuid::new_v4().simple().to_string();
    {
        let mut tokens = shared.tokens.lock().await;
        tokens.retain(|_, v| v.expires > Utc::now());
        tokens.insert(
            token.clone(),
            TokenInfo {
                share_id: share.id.clone(),
                expires: Utc::now() + chrono::Duration::hours(TOKEN_HOURS),
            },
        );
    }
    add_access(&shared, &ip, &share.name, "auth", "-", None, true, None, None).await;
    Ok(Json(json!({ "token": token })))
}

async fn api_list(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), false).await?;
    let root = share_root(&share)?;
    let dir = rel_to_path(&root, &q.path, true)?;
    if !dir.is_dir() {
        return Err(ApiError::bad("这不是文件夹"));
    }

    let (entries, total) = tokio::task::spawn_blocking(move || read_entries(&dir))
        .await
        .map_err(|e| ApiError::internal(format!("读取目录失败：{e}")))?
        .map_err(ApiError::internal)?;

    let offset = q.offset.unwrap_or(0).min(total);
    let limit = q.limit.unwrap_or(5000).clamp(1, 5000);
    let page: Vec<Entry> = entries.into_iter().skip(offset).take(limit).collect();

    let shown = if q.path.is_empty() { "/".to_string() } else { q.path.clone() };
    add_access(
        &shared,
        &addr.ip().to_string(),
        &share.name,
        "list",
        &shown,
        None,
        true,
        None,
        share.user.as_deref(),
    )
    .await;

    Ok(Json(json!({
        "share": {
            "id": share.id,
            "name": share.name,
            "writable": share.writable,
            "hasPassword": !share.access_mode && !share.password.is_empty(),
        },
        "path": q.path,
        "parent": parent_rel(&q.path),
        "entries": page,
        "total": total,
        "offset": offset,
    })))
}

/// 目录读取放到阻塞线程池，避免大目录卡住 HTTP 运行时。
fn read_entries(dir: &Path) -> Result<(Vec<Entry>, usize), String> {
    let mut entries: Vec<Entry> = Vec::new();
    let rd = std::fs::read_dir(dir).map_err(|e| format!("读取目录失败：{e}"))?;
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if is_temp_name(&name) {
            cleanup_stale_temp(&item, &name);
            continue;
        }
        let meta = match item.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        entries.push(Entry {
            name,
            is_dir,
            size: if is_dir { None } else { Some(meta.len()) },
            modified: meta.modified().ok().map(|t| {
                let d: DateTime<Local> = t.into();
                d.format("%Y-%m-%d %H:%M").to_string()
            }),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let total = entries.len();
    Ok((entries, total))
}

/// 只认本程序生成的临时文件名，别误伤用户自己的 .sync-xxx 文件。
fn is_temp_name(name: &str) -> bool {
    fn hex32(value: &str) -> bool {
        value.len() == 32 && value.chars().all(|c| c.is_ascii_hexdigit())
    }
    if let Some(rest) = name.strip_prefix(".upload-") {
        return rest.strip_suffix(".tmp").map(hex32).unwrap_or(false);
    }
    if let Some(rest) = name.strip_prefix(".sync-old-") {
        return hex32(rest);
    }
    if let Some(rest) = name.strip_prefix(".sync-") {
        return rest.strip_suffix(".tmp").map(hex32).unwrap_or(false);
    }
    false
}

fn cleanup_stale_temp(item: &std::fs::DirEntry, name: &str) {
    if name.starts_with(".sync-old-") {
        return;
    }
    let Ok(ft) = item.file_type() else {
        return;
    };
    if !ft.is_file() {
        return;
    }
    let Ok(meta) = item.metadata() else {
        return;
    };
    let stale = meta
        .modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map(|age| age > Duration::from_secs(3600))
        .unwrap_or(false);
    if stale {
        let _ = std::fs::remove_file(item.path());
    }
}

async fn api_search(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), false).await?;
    let raw = q.q.trim().to_string();
    if raw.is_empty() {
        return Err(ApiError::bad("请输入要搜索的关键词"));
    }
    if raw.chars().count() > 300 {
        return Err(ApiError::bad("搜索内容太长"));
    }
    let (matcher, mode) = build_matcher(&raw)?;
    let root = share_root(&share)?;
    let scan_root = root.clone();
    let (entries, truncated) = tokio::task::spawn_blocking(move || {
        let mut matched: Vec<(usize, SearchEntry)> = Vec::new();
        let mut scanned = 0usize;
        let mut truncated = false;
        search_dir(
            &scan_root,
            "",
            0,
            &matcher,
            &mut scanned,
            &mut matched,
            &mut truncated,
        );
        matched.sort_by(|(ap, a), (bp, b)| {
            let an = a.name.to_lowercase();
            let bn = b.name.to_lowercase();
            // 文件夹优先；其次按命中位置，靠前的（完全匹配、前缀匹配）排前；再按名称
            b.is_dir
                .cmp(&a.is_dir)
                .then(ap.cmp(bp))
                .then_with(|| an.chars().count().cmp(&bn.chars().count()))
                .then_with(|| an.cmp(&bn))
        });
        (
            matched.into_iter().map(|(_, entry)| entry).collect::<Vec<_>>(),
            truncated,
        )
    })
    .await
    .map_err(|e| ApiError::internal(format!("搜索失败：{e}")))?;

    add_access(
        &shared,
        &addr.ip().to_string(),
        &share.name,
        "search",
        &raw,
        None,
        true,
        Some(format!("{} 条结果（{mode}）", entries.len())),
        share.user.as_deref(),
    )
    .await;

    Ok(Json(json!({
        "share": { "id": share.id, "name": share.name },
        "query": raw,
        "mode": mode,
        "entries": entries,
        "total": entries.len(),
        "truncated": truncated,
    })))
}

const SEARCH_MAX_SCAN: usize = 50_000;
const SEARCH_MAX_RESULTS: usize = 500;
const SEARCH_MAX_DEPTH: u32 = 32;

enum Term {
    Text(String),
    Glob(regex::Regex),
}

/// Everything 风格：空格分词（词之间是“同时包含”），支持引号短语、
/// `*` `?` 通配符；以 `regex:` 开头时按正则表达式匹配文件名。
enum NameMatcher {
    Terms(Vec<Term>),
    Regex(regex::Regex),
}

impl NameMatcher {
    /// 命中时返回最早命中位置，用于排序。
    fn score(&self, name: &str) -> Option<usize> {
        match self {
            NameMatcher::Terms(terms) => {
                let lower = name.to_lowercase();
                let mut best: Option<usize> = None;
                for term in terms {
                    let pos = match term {
                        Term::Text(text) => lower.find(text.as_str())?,
                        Term::Glob(re) => re.find(&lower)?.start(),
                    };
                    best = Some(best.map_or(pos, |b| b.min(pos)));
                }
                best
            }
            NameMatcher::Regex(re) => re.find(name).map(|m| m.start()),
        }
    }
}

fn build_matcher(raw: &str) -> ApiResult<(NameMatcher, &'static str)> {
    if let Some(rest) = strip_prefix_ci(raw, "regex:") {
        let pattern = rest.trim();
        if pattern.is_empty() {
            return Err(ApiError::bad("regex: 后面需要写正则表达式"));
        }
        if pattern.chars().count() > 200 {
            return Err(ApiError::bad("正则表达式太长"));
        }
        let re = regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|e| ApiError::bad(format!("正则表达式不合法：{e}")))?;
        return Ok((NameMatcher::Regex(re), "regex"));
    }
    let terms = parse_terms(raw);
    if terms.is_empty() {
        return Err(ApiError::bad("请输入要搜索的关键词"));
    }
    if terms.len() > 20 {
        return Err(ApiError::bad("关键词太多了，最多 20 个"));
    }
    let mut out: Vec<Term> = Vec::with_capacity(terms.len());
    for term in terms {
        if term.chars().count() > 100 {
            return Err(ApiError::bad("搜索关键词太长"));
        }
        if term.contains(['*', '?']) {
            out.push(Term::Glob(glob_to_regex(&term)?));
        } else {
            out.push(Term::Text(term.to_lowercase()));
        }
    }
    Ok((NameMatcher::Terms(out), "terms"))
}

fn strip_prefix_ci<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let n = prefix.len();
    if value.len() >= n
        && value.is_char_boundary(n)
        && value.as_bytes()[..n].eq_ignore_ascii_case(prefix.as_bytes())
    {
        Some(&value[n..])
    } else {
        None
    }
}

/// 空格分词，双引号里的空格保留为同一个词。
fn parse_terms(raw: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in raw.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    terms.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        terms.push(cur);
    }
    terms
}

fn glob_to_regex(term: &str) -> ApiResult<regex::Regex> {
    let mut pattern = String::from("^");
    for ch in term.chars() {
        match ch {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            c => pattern.push_str(&regex::escape(&c.to_string())),
        }
    }
    pattern.push('$');
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .map_err(|e| ApiError::bad(format!("搜索表达式不合法：{e}")))
}

/// 递归按文件名搜索；跳过程序临时文件、符号链接，并限制扫描量和层级，
/// 避免超大目录把一次请求拖得太久。结果最多 500 条。
fn search_dir(
    dir: &Path,
    rel: &str,
    depth: u32,
    matcher: &NameMatcher,
    scanned: &mut usize,
    out: &mut Vec<(usize, SearchEntry)>,
    truncated: &mut bool,
) {
    if *truncated || depth > SEARCH_MAX_DEPTH {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for item in rd.flatten() {
        if *truncated {
            return;
        }
        let name = item.file_name().to_string_lossy().to_string();
        if is_temp_name(&name) {
            continue;
        }
        let Ok(ft) = item.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        *scanned += 1;
        if *scanned > SEARCH_MAX_SCAN {
            *truncated = true;
            return;
        }
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let is_dir = ft.is_dir();
        if let Some(rank) = matcher.score(&name) {
            let meta = item.metadata().ok();
            out.push((
                rank,
                SearchEntry {
                    name: name.clone(),
                    path: child_rel.clone(),
                    is_dir,
                    size: match &meta {
                        Some(m) if !is_dir => Some(m.len()),
                        _ => None,
                    },
                    modified: meta.as_ref().and_then(|m| m.modified().ok()).map(|t| {
                        let d: DateTime<Local> = t.into();
                        d.format("%Y-%m-%d %H:%M").to_string()
                    }),
                },
            ));
            if out.len() >= SEARCH_MAX_RESULTS {
                *truncated = true;
                return;
            }
        }
        if is_dir {
            search_dir(
                &item.path(),
                &child_rel,
                depth + 1,
                matcher,
                scanned,
                out,
                truncated,
            );
        }
    }
}

async fn api_manifest(
    State(shared): State<Arc<Shared>>,
    Query(q): Query<ManifestQuery>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), false).await?;
    let root = share_root(&share)?;
    let root = root.clone();
    let entries = tokio::task::spawn_blocking(move || {
        let mut entries: Vec<ManifestEntry> = Vec::new();
        collect_manifest(&root, "", 0, &mut entries)?;
        Ok::<Vec<ManifestEntry>, ApiError>(entries)
    })
    .await
    .map_err(|e| ApiError::internal(format!("扫描目录失败：{e}")))??;
    Ok(Json(json!({
        "share": { "id": share.id, "name": share.name, "writable": share.writable },
        "entries": entries,
    })))
}

fn collect_manifest(
    dir: &Path,
    prefix: &str,
    depth: u32,
    out: &mut Vec<ManifestEntry>,
) -> ApiResult<()> {
    if depth > 64 {
        return Err(ApiError::bad("目录层级太深，无法同步"));
    }
    if out.len() > 200_000 {
        return Err(ApiError::bad("文件太多，超过 20 万条，无法同步"));
    }
    let rd = std::fs::read_dir(dir).map_err(|e| ApiError::internal(format!("读取目录失败：{e}")))?;
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if skip_sync_name(&name) {
            continue;
        }
        let Ok(ft) = item.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if meta.is_dir() {
            out.push(ManifestEntry {
                path: rel.clone(),
                is_dir: true,
                size: 0,
                mtime,
            });
            collect_manifest(&item.path(), &rel, depth + 1, out)?;
        } else {
            out.push(ManifestEntry {
                path: rel,
                is_dir: false,
                size: meta.len(),
                mtime,
            });
        }
        if out.len() > 200_000 {
            return Err(ApiError::bad("文件太多，超过 20 万条，无法同步"));
        }
    }
    Ok(())
}

fn skip_sync_name(name: &str) -> bool {
    name.starts_with(".upload-")
        || name.starts_with(".sync-old-")
        || name.starts_with("~$")
        || name.eq_ignore_ascii_case("desktop.ini")
        || name.eq_ignore_ascii_case("thumbs.db")
        || name == ".DS_Store"
}

async fn api_put(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<PutQuery>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), true).await?;
    let root = share_root(&share)?;
    let rel = q.path.trim_matches('/').to_string();
    if rel.is_empty() {
        return Err(ApiError::bad("路径为空"));
    }
    let target = prepare_dest(&root, &rel)?;
    let parent = target
        .parent()
        .ok_or_else(|| ApiError::bad("路径不合法"))?
        .to_path_buf();
    let tmp = parent.join(format!(".upload-{}.tmp", Uuid::new_v4().simple()));
    let mut cleanup = TempFileGuard::new(tmp.clone());

    let mut out = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| ApiError::internal(format!("创建临时文件失败：{e}")))?;
    let mut total: u64 = 0;
    let mut stream = body.into_data_stream();
    loop {
        let next = tokio::time::timeout(UPLOAD_IDLE, stream.next())
            .await
            .map_err(|_| ApiError::bad("上传超时，客户端长时间没有发送数据"))?;
        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk.map_err(|e| ApiError::bad(format!("读取上传内容失败：{e}")))?;
        out.write_all(&chunk)
            .await
            .map_err(|e| ApiError::internal(format!("写入文件失败：{e}")))?;
        total += chunk.len() as u64;
    }
    out.flush()
        .await
        .map_err(|e| ApiError::internal(format!("写入文件失败：{e}")))?;
    drop(out);

    if let Some(mtime) = headers
        .get("x-file-mtime")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok())
    {
        let _ = filetime::set_file_mtime(&tmp, filetime::FileTime::from_unix_time(mtime, 0));
    }

    if target.is_dir() {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ApiError::bad("同名文件夹已存在"));
    }
    // rename 在 Windows/Unix 上都会原子覆盖已存在的文件；失败时原文件保持不变。
    if let Err(e) = tokio::fs::rename(&tmp, &target).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ApiError::internal(format!("保存文件失败：{e}")));
    }
    cleanup.disarm();

    add_access(
        &shared,
        &addr.ip().to_string(),
        &share.name,
        "upload",
        &rel,
        Some(total),
        true,
        None,
        share.user.as_deref(),
    )
    .await;
    Ok(Json(json!({ "size": total })))
}

fn prepare_dest(root: &Path, rel: &str) -> ApiResult<PathBuf> {
    let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Err(ApiError::bad("路径为空"));
    }
    let mut cur = root.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        if *part == "."
            || *part == ".."
            || part.contains(['\\', ':'])
            || part.chars().any(|c| matches!(c, '*' | '?' | '"' | '<' | '>' | '|'))
        {
            return Err(ApiError::forbidden("路径不合法"));
        }
        if index + 1 == parts.len() {
            break;
        }
        cur.push(part);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(ApiError::forbidden("路径中不能包含符号链接"))
            }
            Ok(m) if !m.is_dir() => {
                return Err(ApiError::bad(format!("路径中已有同名文件：{part}")))
            }
            Ok(_) => {}
            Err(_) => std::fs::create_dir(&cur)
                .map_err(|e| ApiError::internal(format!("创建文件夹失败：{e}")))?,
        }
        let canonical = std::fs::canonicalize(&cur)
            .map_err(|e| ApiError::internal(format!("路径无效：{e}")))?;
        if !canonical.starts_with(root) {
            return Err(ApiError::forbidden("路径不合法"));
        }
    }
    Ok(cur.join(parts.last().unwrap()))
}

async fn api_download(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), false).await?;
    let root = share_root(&share)?;
    let file_path = rel_to_path(&root, &q.path, true)?;
    let meta = tokio::fs::metadata(&file_path)
        .await
        .map_err(|e| ApiError::not_found(format!("读取文件信息失败：{e}")))?;
    if meta.is_dir() {
        return Err(ApiError::bad("文件夹请用打包下载"));
    }
    let name = file_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".into());
    let total = meta.len();

    let mut status = StatusCode::OK;
    let mut start = 0u64;
    let mut len = total;
    let mut content_range: Option<String> = None;
    if let Some(value) = headers.get(header::RANGE).and_then(|value| value.to_str().ok()) {
        match parse_range(value, total) {
            Some((range_start, range_end)) => {
                status = StatusCode::PARTIAL_CONTENT;
                start = range_start;
                len = range_end - range_start + 1;
                content_range = Some(format!("bytes {range_start}-{range_end}/{total}"));
            }
            None => {
                let mut resp = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
                if let Ok(value) = HeaderValue::from_str(&format!("bytes */{total}")) {
                    resp.headers_mut().insert(header::CONTENT_RANGE, value);
                }
                return Ok(resp);
            }
        }
    }

    let mut file = tokio::fs::File::open(&file_path)
        .await
        .map_err(|e| ApiError::internal(format!("打开文件失败：{e}")))?;
    if start > 0 {
        file.seek(io::SeekFrom::Start(start))
            .await
            .map_err(|e| ApiError::internal(format!("定位文件失败：{e}")))?;
    }
    let body = Body::from_stream(ReaderStream::new(file.take(len)));
    let mime = mime_guess::from_path(&file_path)
        .first_or_octet_stream()
        .to_string();
    let cd = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback(&name),
        encoded(&name)
    );

    let mut resp = Response::new(body);
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&len.to_string()).unwrap_or(HeaderValue::from_static("0")),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&cd).unwrap_or(HeaderValue::from_static("attachment")),
    );
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Some(value) = content_range {
        if let Ok(value) = HeaderValue::from_str(&value) {
            h.insert(header::CONTENT_RANGE, value);
        }
    }
    h.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );

    // 网页端下载前会用 Range: bytes=0-0 探测一次鉴权和存在性，这种探测不写访问日志。
    let probe = headers.get("x-download-probe").is_some();
    if !probe {
        add_access(
            &shared,
            &addr.ip().to_string(),
            &share.name,
            "download",
            &name,
            Some(total),
            true,
            None,
            share.user.as_deref(),
        )
        .await;
    }
    Ok(resp)
}

fn parse_range(value: &str, total: u64) -> Option<(u64, u64)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    let (start, end) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    if start.is_empty() {
        let suffix: u64 = end.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        Some((start, total - 1))
    } else {
        let start: u64 = start.parse().ok()?;
        if start >= total {
            return None;
        }
        let end: u64 = if end.is_empty() { total - 1 } else { end.parse().ok()? };
        let end = end.min(total - 1);
        if start > end {
            return None;
        }
        Some((start, end))
    }
}

fn ascii_fallback(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.trim().is_empty() {
        out = "download".into();
    }
    out
}

/// 先登记打包清单，再用短链接下载，避免几百项路径把 URL 撑爆。
async fn api_zip_prepare(
    State(shared): State<Arc<Shared>>,
    Json(req): Json<ZipReq>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &req.share, req.token.as_deref(), false).await?;
    if req.paths.is_empty() {
        return Err(ApiError::bad("请先选择要下载的内容"));
    }
    if req.paths.len() > 500 {
        return Err(ApiError::bad("一次最多打包 500 项"));
    }
    let ticket = Uuid::new_v4().simple().to_string();
    {
        let mut tickets = shared.zip_tickets.lock().await;
        let now = Utc::now();
        tickets.retain(|_, t| t.expires > now);
        if tickets.len() >= 300 {
            return Err(ApiError::internal("打包请求太多，请稍后再试"));
        }
        tickets.insert(
            ticket.clone(),
            ZipTicket {
                share_id: share.id.clone(),
                paths: req.paths,
                expires: now + chrono::Duration::minutes(5),
            },
        );
    }
    Ok(Json(json!({ "ticket": ticket })))
}

async fn api_zip(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<ZipQuery>,
) -> ApiResult<Response> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), false).await?;
    let root = share_root(&share)?;
    let rels: Vec<String> = match (&q.ticket, &q.paths) {
        (Some(ticket), _) => {
            let tickets = shared.zip_tickets.lock().await;
            let ticket = tickets
                .get(ticket)
                .ok_or_else(|| ApiError::not_found("打包链接已失效，请重新选择下载"))?;
            if ticket.expires <= Utc::now() {
                return Err(ApiError::not_found("打包链接已过期，请重新选择下载"));
            }
            if ticket.share_id != share.id {
                return Err(ApiError::forbidden("打包链接和共享目录不匹配"));
            }
            ticket.paths.clone()
        }
        (None, Some(paths)) => {
            serde_json::from_str(paths).map_err(|_| ApiError::bad("打包清单格式不对"))?
        }
        (None, None) => return Err(ApiError::bad("请先选择要下载的内容")),
    };
    if rels.is_empty() {
        return Err(ApiError::bad("请先选择要下载的内容"));
    }
    if rels.len() > 500 {
        return Err(ApiError::bad("一次最多打包 500 项"));
    }
    let mut items: Vec<(PathBuf, String)> = Vec::new();
    for rel in &rels {
        if rel.trim().is_empty() {
            return Err(ApiError::forbidden("路径不合法"));
        }
        let abs = rel_to_path(&root, rel, true)?;
        items.push((abs, rel.trim_matches('/').to_string()));
    }

    let zip_dir = shared.data_root.join("asset").join("zip");
    std::fs::create_dir_all(&zip_dir)
        .map_err(|e| ApiError::internal(format!("创建临时目录失败：{e}")))?;
    let tmp = zip_dir.join(format!("{}.zip", Uuid::new_v4().simple()));
    let mut cleanup = TempFileGuard::new(tmp.clone());
    let tmp_for_task = tmp.clone();
    tokio::task::spawn_blocking(move || {
        cleanup_zip_dir(&zip_dir);
        build_zip(&items, &tmp_for_task)
    })
    .await
    .map_err(|e| ApiError::internal(format!("打包任务失败：{e}")))?
    .map_err(|e| ApiError::internal(format!("打包失败：{e}")))?;

    let file = tokio::fs::File::open(&tmp)
        .await
        .map_err(|e| ApiError::internal(format!("打开压缩包失败：{e}")))?;
    cleanup.disarm();
    let reader = DeletingReader {
        file: Some(file),
        path: tmp.clone(),
    };
    let size = tokio::fs::metadata(&tmp).await.map(|m| m.len()).ok();
    let zip_name = format!(
        "{} {}.zip",
        share.name,
        Local::now().format("%Y%m%d-%H%M%S")
    );
    let cd = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback(&zip_name),
        encoded(&zip_name)
    );

    let body = Body::from_stream(ReaderStream::new(reader));
    let mut resp = Response::new(body);
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    if let Some(size) = size {
        h.insert(
            header::CONTENT_LENGTH,
            HeaderValue::from_str(&size.to_string()).unwrap_or(HeaderValue::from_static("0")),
        );
    }
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&cd).unwrap_or(HeaderValue::from_static("attachment")),
    );

    add_access(
        &shared,
        &addr.ip().to_string(),
        &share.name,
        "zip",
        &format!("{} 项", rels.len()),
        size,
        true,
        None,
        share.user.as_deref(),
    )
    .await;
    Ok(resp)
}

fn build_zip(items: &[(PathBuf, String)], tmp: &Path) -> Result<(), String> {
    let file = std::fs::File::create(tmp).map_err(|e| e.to_string())?;
    let mut writer = zip::ZipWriter::new(file);
    for (abs, rel) in items {
        add_zip_entry(&mut writer, abs, rel)?;
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// 清理进程异常退出后留下的过期压缩包。
fn cleanup_zip_dir(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for item in rd.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let stale = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|age| age > Duration::from_secs(3600))
            .unwrap_or(false);
        if stale {
            let _ = std::fs::remove_file(item.path());
        }
    }
}

fn add_zip_entry(
    writer: &mut zip::ZipWriter<std::fs::File>,
    abs: &Path,
    rel: &str,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(abs).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        let name = format!("{}/", rel.trim_matches('/').replace('\\', "/"));
        writer
            .add_directory(name, zip::write::SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        let rd = std::fs::read_dir(abs).map_err(|e| e.to_string())?;
        for item in rd.flatten() {
            let name = item.file_name().to_string_lossy().to_string();
            let child_rel = format!("{}/{}", rel.trim_matches('/'), name);
            add_zip_entry(writer, &item.path(), &child_rel)?;
        }
        Ok(())
    } else {
        let name = rel.trim_matches('/').replace('\\', "/");
        let method = method_for(&name);
        let mut opts = zip::write::SimpleFileOptions::default().compression_method(method);
        if meta.len() > 4 * 1024 * 1024 * 1024 {
            opts = opts.large_file(true);
        }
        writer
            .start_file(name, opts)
            .map_err(|e| e.to_string())?;
        let mut f = std::fs::File::open(abs).map_err(|e| e.to_string())?;
        io::copy(&mut f, writer).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn method_for(name: &str) -> zip::CompressionMethod {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "mp4" | "mov" | "mkv" | "avi" | "mp3"
        | "flac" | "aac" | "zip" | "rar" | "7z" | "gz" | "bz2" | "xz" | "docx" | "xlsx"
        | "pptx" => zip::CompressionMethod::Stored,
        _ => zip::CompressionMethod::Deflated,
    }
}

/// 小字段按块读取并限制大小，避免异常请求把内存吃满。
async fn read_small_field(field: &mut Field<'_>, limit: usize) -> ApiResult<String> {
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let next = tokio::time::timeout(UPLOAD_IDLE, field.chunk())
            .await
            .map_err(|_| ApiError::bad("上传超时，客户端长时间没有发送数据"))?;
        let Some(chunk) = next.map_err(|e| ApiError::bad(format!("读取上传字段失败：{e}")))? else {
            break;
        };
        if buf.len() + chunk.len() > limit {
            return Err(ApiError::bad("上传字段太长"));
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| ApiError::bad("上传字段编码不正确"))
}

async fn api_upload(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(q): Query<UploadQuery>,
    mut multipart: Multipart,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &q.share, q.token.as_deref(), true).await?;
    let root = share_root(&share)?;
    let dir = rel_to_path(&root, &q.path, true)?;
    if !dir.is_dir() {
        return Err(ApiError::bad("目标不是文件夹"));
    }

    let mut saved: Vec<Value> = Vec::new();
    let tree_mode = q.mode == "tree";
    let mut pending_rel: Option<String> = None;
    let mut pending_name: Option<String> = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::bad(format!("上传内容解析失败：{e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "rel" {
            let rel = read_small_field(&mut field, 8192).await?;
            if rel.chars().count() > 1024 {
                return Err(ApiError::bad("上传路径太长"));
            }
            pending_rel = Some(rel);
            continue;
        }
        if field_name == "name" {
            let name = read_small_field(&mut field, 4096).await?;
            if name.chars().count() > 512 {
                return Err(ApiError::bad("文件名太长"));
            }
            pending_name = Some(name);
            continue;
        }

        let Some(raw_name) = field.file_name().map(|s| s.to_string()) else {
            continue;
        };
        if raw_name.is_empty() {
            continue;
        }
        let provided_name = pending_name
            .take()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| raw_name.clone());
        let rel_path = if tree_mode {
            pending_rel.take().unwrap_or_else(|| provided_name.clone())
        } else {
            provided_name.clone()
        };
        let (target_dir, name) = if tree_mode {
            prepare_tree_target(&dir, &root, &rel_path)?
        } else {
            (dir.clone(), safe_file_name(provided_name.trim())?)
        };
        let tmp = target_dir.join(format!(".upload-{}.tmp", Uuid::new_v4().simple()));
        let mut cleanup = TempFileGuard::new(tmp.clone());
        let mut out = tokio::fs::File::create(&tmp)
            .await
            .map_err(|e| ApiError::internal(format!("创建临时文件失败：{e}")))?;
        let mut written: u64 = 0;
        loop {
            let next = tokio::time::timeout(UPLOAD_IDLE, field.chunk())
                .await
                .map_err(|_| ApiError::bad("上传超时，客户端长时间没有发送数据"))?;
            let Some(chunk) =
                next.map_err(|e| ApiError::bad(format!("读取上传内容失败：{e}")))?
            else {
                break;
            };
            out.write_all(&chunk)
                .await
                .map_err(|e| ApiError::internal(format!("写入文件失败：{e}")))?;
            written += chunk.len() as u64;
        }
        out.flush()
            .await
            .map_err(|e| ApiError::internal(format!("写入文件失败：{e}")))?;
        drop(out);

        // 重名判断和改名放在同一把锁里，避免两个并发上传选中同一个目标、互相覆盖。
        let target = {
            let _finalize = shared.upload_lock.lock().await;
            let target = unique_path(&target_dir, &name);
            if let Err(e) = tokio::fs::rename(&tmp, &target).await {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(ApiError::internal(format!("保存文件失败：{e}")));
            }
            target
        };
        cleanup.disarm();
        let saved_name = target
            .strip_prefix(&dir)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| name.clone());
        let display = rel_join(&q.path, &saved_name);
        add_access(
            &shared,
            &addr.ip().to_string(),
            &share.name,
            "upload",
            &display,
            Some(written),
            true,
            None,
            share.user.as_deref(),
        )
        .await;
        saved.push(json!({ "name": saved_name, "size": written }));
    }

    Ok(Json(json!({ "saved": saved })))
}

fn prepare_tree_target(current: &Path, root: &Path, rel: &str) -> ApiResult<(PathBuf, String)> {
    let parts: Vec<&str> = rel.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        return Err(ApiError::bad("上传路径为空"));
    }
    if parts.len() > 32 {
        return Err(ApiError::bad("目录层级太深"));
    }
    let mut parent = current.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        if part.chars().count() > 200
            || *part == "."
            || *part == ".."
            || part.contains(':')
            || part
                .chars()
                .any(|c| matches!(c, '*' | '?' | '"' | '<' | '>' | '|'))
        {
            return Err(ApiError::forbidden("上传路径不合法"));
        }
        parent.push(part);
        match std::fs::symlink_metadata(&parent) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(ApiError::forbidden("上传路径不能包含符号链接"))
            }
            Ok(m) if !m.is_dir() => {
                return Err(ApiError::bad(format!("路径中已有同名文件：{part}")))
            }
            Ok(_) => {}
            Err(_) => std::fs::create_dir(&parent)
                .map_err(|e| ApiError::internal(format!("创建文件夹失败：{e}")))?,
        }
        let canonical = std::fs::canonicalize(&parent)
            .map_err(|e| ApiError::internal(format!("路径无效：{e}")))?;
        if !canonical.starts_with(root) {
            return Err(ApiError::forbidden("上传路径不合法"));
        }
    }
    let name = safe_file_name(parts.last().unwrap())?;
    if name.chars().count() > 200 {
        return Err(ApiError::bad("文件名太长"));
    }
    Ok((parent, name))
}

async fn api_mkdir(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<MkdirReq>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &req.share, req.token.as_deref(), true).await?;
    let root = share_root(&share)?;
    let dir = rel_to_path(&root, &req.path, true)?;
    if !dir.is_dir() {
        return Err(ApiError::bad("目标不是文件夹"));
    }
    let name = safe_entry_name(&req.name)?;
    let target = dir.join(&name);
    if target.exists() {
        return Err(ApiError::bad("同名文件或文件夹已存在"));
    }
    std::fs::create_dir(&target)
        .map_err(|e| ApiError::internal(format!("新建文件夹失败：{e}")))?;
    add_access(
        &shared,
        &addr.ip().to_string(),
        &share.name,
        "mkdir",
        &rel_join(&req.path, &name),
        None,
        true,
        None,
        share.user.as_deref(),
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

async fn api_rename(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<RenameReq>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &req.share, req.token.as_deref(), true).await?;
    let root = share_root(&share)?;
    let parent = rel_to_path(&root, &req.path, true)?;
    let from_name = safe_entry_name(&req.from)?;
    let to_name = safe_entry_name(&req.to)?;
    let src = parent.join(&from_name);
    if !src.exists() {
        return Err(ApiError::not_found("要重命名的项目不存在"));
    }
    let dst = parent.join(&to_name);
    if dst.exists() {
        return Err(ApiError::bad("同名文件或文件夹已存在"));
    }
    std::fs::rename(&src, &dst).map_err(|e| ApiError::internal(format!("重命名失败：{e}")))?;
    add_access(
        &shared,
        &addr.ip().to_string(),
        &share.name,
        "rename",
        &format!("{} → {}", rel_join(&req.path, &from_name), to_name),
        None,
        true,
        None,
        share.user.as_deref(),
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

async fn api_delete(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<DeleteReq>,
) -> ApiResult<Json<Value>> {
    let share = authorize(&shared, &req.share, req.token.as_deref(), true).await?;
    let root = share_root(&share)?;
    if req.paths.is_empty() {
        return Err(ApiError::bad("没有选中任何内容"));
    }
    if req.paths.len() > 500 {
        return Err(ApiError::bad("一次最多删除 500 项"));
    }
    let mut deleted = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for rel in &req.paths {
        match rel_to_path(&root, rel, true) {
            Ok(p) => {
                if p == root {
                    errors.push("不能删除共享目录本身".into());
                    continue;
                }
                let trash_path = p.clone();
                let result = tokio::task::spawn_blocking(move || trash::delete(&trash_path))
                    .await
                    .map_err(|e| ApiError::internal(format!("删除任务失败：{e}")))?;
                match result {
                    Ok(()) => {
                        deleted += 1;
                        add_access(
                            &shared,
                            &addr.ip().to_string(),
                            &share.name,
                            "delete",
                            rel,
                            None,
                            true,
                            None,
                            share.user.as_deref(),
                        )
                        .await;
                    }
                    Err(e) => errors.push(format!("{}：{e}", rel)),
                }
            }
            Err(e) => errors.push(format!("{}：{}", rel, e.message)),
        }
    }
    Ok(Json(json!({ "deleted": deleted, "errors": errors })))
}

// ---------- 静态页面 ----------

async fn static_file(uri: Uri) -> Response {
    let raw = uri.path().trim_start_matches('/');
    let path = if raw.is_empty() { "index.html" } else { raw };
    if path.starts_with("api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "NOT_FOUND", "message": "接口不存在" })),
        )
            .into_response();
    }
    if path.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(file) = WEB.get_file(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut resp = Response::new(Body::from(file.contents()));
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime.as_ref())
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'self'",
        ),
    );
    h.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    resp
}

// ---------- 流式读取时自动删临时文件 ----------

struct DeletingReader {
    file: Option<tokio::fs::File>,
    path: PathBuf,
}

struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl AsyncRead for DeletingReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.file.as_mut() {
            Some(f) => Pin::new(f).poll_read(cx, buf),
            None => Poll::Ready(Ok(())),
        }
    }
}

impl Drop for DeletingReader {
    fn drop(&mut self) {
        let _ = self.file.take();
        let _ = std::fs::remove_file(&self.path);
    }
}
