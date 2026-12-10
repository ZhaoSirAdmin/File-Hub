use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Local;
use futures_util::StreamExt;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::Emitter;
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::settings::SyncFolder;
use crate::state::{Shared, SyncStatus};
use crate::{fsutil, logging};

const MAX_SCAN_ENTRIES: usize = 200_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteShare {
    pub id: String,
    pub name: String,
    pub writable: bool,
    pub has_password: bool,
}

#[derive(Deserialize)]
struct RemoteInfo {
    #[serde(default)]
    shares: Vec<RemoteShare>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteEntry {
    path: String,
    is_dir: bool,
    size: u64,
    mtime: u64,
}

#[derive(Deserialize)]
struct RemoteManifest {
    #[serde(default)]
    entries: Vec<RemoteEntry>,
}

#[derive(Deserialize)]
struct AuthResp {
    #[serde(default)]
    token: String,
}

#[derive(Deserialize, Default)]
struct PutResp {
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize, Default)]
struct DeleteResp {
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    pub conflicts: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
struct Meta {
    is_dir: bool,
    size: u64,
    mtime: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Baseline {
    #[serde(default)]
    is_dir: bool,
    local_size: u64,
    local_mtime: u64,
    remote_size: u64,
    remote_mtime: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StateFile {
    remote_url: String,
    share_id: String,
    local_path: String,
    last_sync: String,
    entries: HashMap<String, Baseline>,
}

// ---------- 远端客户端 ----------

struct RemoteClient {
    http: reqwest::Client,
    base: Url,
    share_id: String,
    token: String,
    writable: bool,
}

impl RemoteClient {
    async fn connect(cfg: &SyncFolder) -> Result<Self, String> {
        let base = normalize_base(&cfg.remote_url)?;
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(6))
            .read_timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("初始化网络失败：{e}"))?;

        let info_url = base.join("/api/info").map_err(|e| e.to_string())?;
        let resp = http
            .get(info_url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| format!("连不上对方电脑：{e}"))?;
        if !resp.status().is_success() {
            return Err(resp_error(resp).await);
        }
        let info: RemoteInfo = resp
            .json()
            .await
            .map_err(|e| format!("对方返回的数据不对：{e}"))?;
        let share = info
            .shares
            .into_iter()
            .find(|s| s.id == cfg.share_id)
            .ok_or_else(|| "对方没有这个共享目录（可能已删除或停用）".to_string())?;

        if share.has_password && cfg.password.is_empty() {
            return Err("对方这个共享需要密码，请在同步设置里填写".into());
        }

        let mut token = String::new();
        if !cfg.password.is_empty() {
            let url = base.join("/api/auth").map_err(|e| e.to_string())?;
            let resp = http
                .post(url)
                .timeout(Duration::from_secs(10))
                .json(&json!({ "share": cfg.share_id, "password": cfg.password }))
                .send()
                .await
                .map_err(|e| format!("密码验证失败：{e}"))?;
            if !resp.status().is_success() {
                return Err(format!("密码验证失败：{}", resp_error(resp).await));
            }
            let data: AuthResp = resp
                .json()
                .await
                .map_err(|e| format!("对方返回的数据不对：{e}"))?;
            token = data.token;
        }

        Ok(Self {
            http,
            base,
            share_id: cfg.share_id.clone(),
            token,
            writable: share.writable,
        })
    }

    fn url(&self, endpoint: &str, extra: &[(&str, &str)]) -> Result<Url, String> {
        let mut url = self
            .base
            .join(endpoint)
            .map_err(|e| format!("地址无效：{e}"))?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("share", &self.share_id);
            if !self.token.is_empty() {
                pairs.append_pair("token", &self.token);
            }
            for (key, value) in extra {
                pairs.append_pair(key, value);
            }
        }
        Ok(url)
    }

    async fn manifest(&self) -> Result<HashMap<String, Meta>, String> {
        let url = self.url("/api/manifest", &[])?;
        let resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| format!("获取对方文件清单失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(resp_error(resp).await);
        }
        let data: RemoteManifest = resp
            .json()
            .await
            .map_err(|e| format!("对方清单格式不对：{e}"))?;
        let mut map = HashMap::new();
        for entry in data.entries {
            map.insert(
                entry.path,
                Meta {
                    is_dir: entry.is_dir,
                    size: entry.size,
                    mtime: entry.mtime,
                },
            );
        }
        Ok(map)
    }

    async fn download_to(
        &self,
        rel: &str,
        dest: &Path,
        mtime: u64,
        expected_size: u64,
    ) -> Result<(), String> {
        let url = self.url("/api/download", &[("path", rel)])?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| format!("下载失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(resp_error(resp).await);
        }
        let parent = dest.parent().ok_or_else(|| "目标路径不合法".to_string())?;
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("创建本地文件夹失败：{e}"))?;
        let tmp = parent.join(format!(".sync-{}.tmp", Uuid::new_v4().simple()));
        let mut cleanup = TempCleanup::new(tmp.clone());
        let mut file = tokio::fs::File::create(&tmp)
            .await
            .map_err(|e| format!("创建临时文件失败：{e}"))?;
        let mut written: u64 = 0;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("下载中断：{e}"))?;
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("写入本地文件失败：{e}"))?;
            written += chunk.len() as u64;
        }
        file.flush()
            .await
            .map_err(|e| format!("写入本地文件失败：{e}"))?;
        drop(file);
        if written != expected_size {
            return Err(format!(
                "下载内容不完整（预期 {expected_size} 字节，实际 {written} 字节），请重试"
            ));
        }
        let _ = filetime::set_file_mtime(&tmp, filetime::FileTime::from_unix_time(mtime as i64, 0));
        replace_file(&tmp, dest)?;
        cleanup.disarm();
        Ok(())
    }

    async fn put_file(&self, rel: &str, local: &Path, mtime: u64) -> Result<u64, String> {
        let meta = tokio::fs::metadata(local)
            .await
            .map_err(|e| format!("读取本地文件失败：{e}"))?;
        if !meta.is_file() {
            return Err("要上传的不是文件".into());
        }
        let url = self.url("/api/file", &[("path", rel)])?;
        let file = tokio::fs::File::open(local)
            .await
            .map_err(|e| format!("打开本地文件失败：{e}"))?;
        let body = reqwest::Body::wrap_stream(ReaderStream::new(file));
        let resp = self
            .http
            .put(url)
            .header("content-type", "application/octet-stream")
            .header("x-file-mtime", mtime.to_string())
            .body(body)
            .send()
            .await
            .map_err(|e| format!("上传失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(resp_error(resp).await);
        }
        let data: PutResp = resp.json().await.unwrap_or_default();
        Ok(data.size)
    }

    async fn mkdir(&self, rel: &str) -> Result<(), String> {
        let Some((parent, name)) = split_rel(rel) else {
            return Err("路径不合法".into());
        };
        let url = self.url("/api/mkdir", &[])?;
        let resp = self
            .http
            .post(url)
            .timeout(Duration::from_secs(15))
            .json(&json!({
                "share": self.share_id,
                "token": self.token,
                "path": parent,
                "name": name,
            }))
            .send()
            .await
            .map_err(|e| format!("创建远端文件夹失败：{e}"))?;
        if resp.status().is_success() {
            return Ok(());
        }
        let msg = resp_error(resp).await;
        if msg.contains("已存在") {
            Ok(())
        } else {
            Err(msg)
        }
    }

    async fn delete(&self, rel: &str) -> Result<(), String> {
        let url = self.url("/api/delete", &[])?;
        let resp = self
            .http
            .post(url)
            .timeout(Duration::from_secs(30))
            .json(&json!({
                "share": self.share_id,
                "token": self.token,
                "paths": [rel],
            }))
            .send()
            .await
            .map_err(|e| format!("删除远端文件失败：{e}"))?;
        if !resp.status().is_success() {
            return Err(resp_error(resp).await);
        }
        let data: DeleteResp = resp.json().await.unwrap_or_default();
        if let Some(err) = data.errors.first() {
            return Err(err.clone());
        }
        Ok(())
    }
}

fn normalize_base(input: &str) -> Result<Url, String> {
    let mut raw = input.trim().to_string();
    if raw.is_empty() {
        return Err("请填写对方电脑的访问地址".into());
    }
    if !raw.starts_with("http://") && !raw.starts_with("https://") {
        raw = format!("http://{raw}");
    }
    let mut url = Url::parse(&raw).map_err(|_| "地址格式不对，例如 http://192.168.1.10:8080".to_string())?;
    if !url.path().is_empty() && url.path() != "/" {
        url.set_path("/");
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

async fn resp_error(resp: reqwest::Response) -> String {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
        if let Some(message) = value.get("message").and_then(|m| m.as_str()) {
            return message.to_string();
        }
    }
    if text.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}：{}", text.chars().take(120).collect::<String>())
    }
}

pub async fn fetch_shares(url: &str) -> Result<Vec<RemoteShare>, String> {
    let base = normalize_base(url)?;
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("初始化网络失败：{e}"))?;
    let info_url = base.join("/api/info").map_err(|e| e.to_string())?;
    let resp = http
        .get(info_url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("连不上对方电脑：{e}"))?;
    if !resp.status().is_success() {
        return Err(resp_error(resp).await);
    }
    let info: RemoteInfo = resp
        .json()
        .await
        .map_err(|e| format!("对方返回的数据不对：{e}"))?;
    Ok(info.shares)
}

// ---------- 状态调度 ----------

pub fn spawn_scheduler(shared: Arc<Shared>) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(3));
        loop {
            ticker.tick().await;
            let configs = { shared.settings.read().await.syncs.clone() };
            let ids: HashSet<String> = configs.iter().map(|c| c.id.clone()).collect();
            {
                let mut runtime = shared.syncs.lock().await;
                runtime.retain(|id, _| ids.contains(id));
            }
            for cfg in configs {
                if !cfg.enabled {
                    continue;
                }
                let due = {
                    let runtime = shared.syncs.lock().await;
                    match runtime.get(&cfg.id) {
                        Some(state) if state.busy => false,
                        Some(state) => state
                            .last_started
                            .map(|t| t.elapsed().as_secs() >= cfg.interval_secs.clamp(5, 3600))
                            .unwrap_or(true),
                        None => true,
                    }
                };
                if due {
                    let shared2 = shared.clone();
                    tokio::spawn(async move {
                        execute(&shared2, &cfg.id).await;
                    });
                }
            }
        }
    });
}

pub async fn execute(shared: &Arc<Shared>, id: &str) -> SyncStatus {
    {
        let mut runtime = shared.syncs.lock().await;
        let state = runtime.entry(id.to_string()).or_default();
        if state.busy {
            return state.status.clone();
        }
        state.busy = true;
        state.last_started = Some(Instant::now());
        state.status = SyncStatus {
            state: "syncing".into(),
            message: "正在同步…".into(),
            ..Default::default()
        };
    }
    emit(shared);

    let cfg = {
        shared
            .settings
            .read()
            .await
            .syncs
            .iter()
            .find(|s| s.id == id)
            .cloned()
    };

    let result = match cfg {
        Some(cfg) if cfg.enabled => {
            // 放到独立任务里跑，万一同步逻辑 panic，busy 状态仍然能恢复。
            let task_shared = shared.clone();
            let task_cfg = cfg.clone();
            match tokio::spawn(async move { run_once(&task_shared, &task_cfg).await }).await {
                Ok(result) => result,
                Err(e) => Err(format!("同步任务异常终止：{e}")),
            }
        }
        Some(_) => Err("这个同步已停用".to_string()),
        None => Err("同步配置不存在".to_string()),
    };

    let mut runtime = shared.syncs.lock().await;
    let state = runtime.entry(id.to_string()).or_default();
    let previous_error = if state.status.state == "error" {
        Some(state.status.message.clone())
    } else {
        None
    };
    state.busy = false;
    state.status = match result {
        Ok(report) => SyncStatus {
            state: "idle".into(),
            message: summarize(&report),
            last_sync: Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string()),
            uploaded: report.uploaded,
            downloaded: report.downloaded,
            deleted: report.deleted_local + report.deleted_remote,
            conflicts: report.conflicts,
        },
        Err(error) => SyncStatus {
            state: "error".into(),
            message: error.clone(),
            last_sync: Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string()),
            ..Default::default()
        },
    };
    let status = state.status.clone();
    drop(runtime);
    // 同样的错误反复重试时只记一次，避免几分钟就把日志刷满。
    if status.state == "error" && previous_error.as_deref() != Some(status.message.as_str()) {
        logging::app_log(
            &shared.data_root,
            "WARN",
            &format!("同步失败（{id}）：{}", status.message),
        );
    }
    emit(shared);
    status
}

fn emit(shared: &Arc<Shared>) {
    if let Some(app) = shared.app.get() {
        let _ = app.emit("sync-status", ());
    }
}

fn summarize(report: &SyncReport) -> String {
    let mut parts: Vec<String> = Vec::new();
    if report.downloaded > 0 {
        parts.push(format!("下载 {} 个", report.downloaded));
    }
    if report.uploaded > 0 {
        parts.push(format!("上传 {} 个", report.uploaded));
    }
    let deleted = report.deleted_local + report.deleted_remote;
    if deleted > 0 {
        parts.push(format!("删除 {} 个", deleted));
    }
    if report.conflicts > 0 {
        parts.push(format!("冲突 {} 个", report.conflicts));
    }
    if !report.errors.is_empty() {
        parts.push(format!("{} 个错误", report.errors.len()));
    }
    if parts.is_empty() {
        "已是最新".into()
    } else {
        parts.join(" · ")
    }
}

// ---------- 同步主流程 ----------

async fn run_once(shared: &Arc<Shared>, cfg: &SyncFolder) -> Result<SyncReport, String> {
    let snapshot = shared.settings.read().await.clone();

    // 先按路径字符串拦一遍，避免在错误位置创建空文件夹
    let local_lower = PathBuf::from(cfg.local_path.to_lowercase());
    let data_lower = PathBuf::from(shared.data_root.to_string_lossy().to_lowercase());
    if local_lower.starts_with(&data_lower) || data_lower.starts_with(&local_lower) {
        return Err("本地文件夹不能和程序数据目录重叠".into());
    }
    for share in snapshot.shares.iter().filter(|share| share.enabled) {
        let share_lower = PathBuf::from(share.path.to_lowercase());
        if local_lower.starts_with(&share_lower) || share_lower.starts_with(&local_lower) {
            return Err(format!(
                "本地文件夹和共享目录「{}」重叠，已停止同步",
                share.name
            ));
        }
    }
    for other in snapshot
        .syncs
        .iter()
        .filter(|sync| sync.enabled && sync.id != cfg.id)
    {
        let other_lower = PathBuf::from(other.local_path.to_lowercase());
        if local_lower.starts_with(&other_lower) || other_lower.starts_with(&local_lower) {
            return Err(format!(
                "本地文件夹和同步「{}」重叠，已停止同步",
                other.name
            ));
        }
    }

    let root = ensure_local_root(&cfg.local_path, &shared.data_root)?;

    // 再按真实路径检查一次，处理符号链接、大小写和相对路径
    for share in snapshot.shares.iter().filter(|share| share.enabled) {
        if let Ok(share_root) = std::fs::canonicalize(&share.path) {
            if root.starts_with(&share_root) || share_root.starts_with(&root) {
                return Err(format!(
                    "本地文件夹和共享目录「{}」重叠，已停止同步",
                    share.name
                ));
            }
        }
    }
    for other in snapshot
        .syncs
        .iter()
        .filter(|sync| sync.enabled && sync.id != cfg.id)
    {
        if let Ok(other_root) = std::fs::canonicalize(&other.local_path) {
            if root.starts_with(&other_root) || other_root.starts_with(&root) {
                return Err(format!(
                    "本地文件夹和同步「{}」重叠，已停止同步",
                    other.name
                ));
            }
        }
    }

    let client = RemoteClient::connect(cfg).await?;
    let mut state = load_state(shared, cfg).await?;
    let report = sync_tree(cfg, &client, &root, &mut state).await?;
    let sample = report
        .errors
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join("；");
    {
        // 同一批错误只记一次，避免每轮同步都把日志刷满；错误消失后重置。
        let mut runtime = shared.syncs.lock().await;
        let entry = runtime.entry(cfg.id.clone()).or_default();
        if report.errors.is_empty() {
            entry.last_warn = None;
        } else if entry.last_warn.as_deref() != Some(sample.as_str()) {
            logging::app_log(
                &shared.data_root,
                "WARN",
                &format!(
                    "同步「{}」有 {} 个错误：{}",
                    cfg.name,
                    report.errors.len(),
                    sample
                ),
            );
            entry.last_warn = Some(sample);
        }
    }
    save_state(shared, cfg, &state).await?;
    Ok(report)
}

async fn sync_tree(
    cfg: &SyncFolder,
    client: &RemoteClient,
    root: &Path,
    state: &mut StateFile,
) -> Result<SyncReport, String> {
    let remote = client.manifest().await?;
    let (local, skipped) = scan_local_async(root).await?;
    let prev = state.entries.clone();
    // 防误删：本地或对方目录突然变空（移动文件夹、磁盘没连上、选错共享），
    // 不能把“整边为空”当成用户删除了全部文件去传播删除。
    if !prev.is_empty() {
        if local.is_empty() && !remote.is_empty() {
            return Err(
                "本地文件夹是空的（可能被移动或磁盘未连接），本次同步已暂停，避免误删对方文件"
                    .into(),
            );
        }
        if remote.is_empty() && !local.is_empty() {
            return Err(
                "对方共享目录是空的，本次同步已暂停，避免清空本地文件；如果确实要清空，请删除这条同步设置"
                    .into(),
            );
        }
    }
    let can_upload = cfg.mode != "download_only" && client.writable;
    let mut report = SyncReport::default();
    // 失败项不写新基线，下次同步会继续重试。
    let mut failed: HashSet<String> = HashSet::new();

    // 对方共享只读时（can_upload=false）按单向下载处理，不作为错误上报。

    let mut removed_remote: HashSet<String> = HashSet::new();
    let mut removed_local: HashSet<String> = HashSet::new();

    if can_upload {
        for (path, meta) in remote.iter() {
            if !meta.is_dir || local.contains_key(path) || !prev.contains_key(path) {
                continue;
            }
            if under_any(path, &skipped) {
                continue;
            }
            if dir_subtree_unchanged_remote(&remote, &prev, path) {
                match client.delete(path).await {
                    Ok(()) => {
                        removed_remote.insert(path.clone());
                        report.deleted_remote += 1;
                    }
                    Err(error) => {
                        failed.insert(path.clone());
                        report
                            .errors
                            .push(format!("删除远端文件夹 {path} 失败：{error}"));
                    }
                }
            }
        }
    }

    for (path, meta) in local.iter() {
        if !meta.is_dir || remote.contains_key(path) || !prev.contains_key(path) {
            continue;
        }
        if dir_subtree_unchanged_local(&local, &prev, path) {
            match trash::delete(join_local(root, path)?) {
                Ok(()) => {
                    removed_local.insert(path.clone());
                    report.deleted_local += 1;
                }
                Err(error) => {
                    failed.insert(path.clone());
                    report
                        .errors
                        .push(format!("删除本地文件夹 {path} 失败：{error}"));
                }
            }
        }
    }

    for (path, remote_meta) in remote.iter() {
        if under_any(path, &removed_remote) || under_any(path, &removed_local) {
            continue;
        }
        if remote_meta.is_dir {
            if under_any(path, &skipped) {
                continue;
            }
            if let Err(error) = ensure_local_dir(root, path) {
                failed.insert(path.clone());
                report.errors.push(format!("创建本地文件夹 {path} 失败：{error}"));
            }
            continue;
        }

        match local.get(path) {
            None => {
                if under_any(path, &skipped) {
                    continue;
                }
                let remote_unchanged = prev
                    .get(path)
                    .map(|b| b.remote_size == remote_meta.size && b.remote_mtime == remote_meta.mtime)
                    .unwrap_or(false);
                if remote_unchanged && can_upload {
                    match client.delete(path).await {
                        Ok(()) => report.deleted_remote += 1,
                        Err(error) => {
                            failed.insert(path.clone());
                            report.errors.push(format!("删除远端 {path} 失败：{error}"));
                        }
                    }
                } else if let Err(error) = download_file(client, root, path, remote_meta).await {
                    failed.insert(path.clone());
                    report.errors.push(format!("下载 {path} 失败：{error}"));
                } else {
                    report.downloaded += 1;
                }
            }
            Some(local_meta) if local_meta.is_dir => {
                apply_remote_over_local(client, root, path, remote_meta, &mut report, &mut failed).await;
            }
            Some(local_meta) => {
                let (local_changed, remote_changed) =
                    changed_flags(prev.get(path), local_meta, remote_meta);
                if !local_changed && !remote_changed {
                    continue;
                }
                if local_changed && !remote_changed {
                    if can_upload {
                        match client
                            .put_file(path, &join_local(root, path)?, local_meta.mtime)
                            .await
                        {
                            Ok(_) => report.uploaded += 1,
                            Err(error) => {
                                failed.insert(path.clone());
                                report.errors.push(format!("上传 {path} 失败：{error}"));
                            }
                        }
                    } else {
                        apply_remote_over_local(client, root, path, remote_meta, &mut report, &mut failed).await;
                    }
                } else if !local_changed && remote_changed {
                    match download_file(client, root, path, remote_meta).await {
                        Ok(()) => report.downloaded += 1,
                        Err(error) => {
                            failed.insert(path.clone());
                            report.errors.push(format!("下载 {path} 失败：{error}"));
                        }
                    }
                } else {
                    apply_remote_over_local(client, root, path, remote_meta, &mut report, &mut failed).await;
                }
            }
        }
    }

    for (path, local_meta) in local.iter() {
        if under_any(path, &removed_remote) || under_any(path, &removed_local) {
            continue;
        }
        if remote.contains_key(path) {
            continue;
        }
        if local_meta.is_dir {
            if can_upload {
                if let Err(error) = client.mkdir(path).await {
                    failed.insert(path.clone());
                    report
                        .errors
                        .push(format!("创建远端文件夹 {path} 失败：{error}"));
                }
            }
            continue;
        }
        match prev.get(path) {
            Some(base) => {
                let local_changed =
                    base.local_size != local_meta.size || base.local_mtime != local_meta.mtime;
                if !local_changed {
                    match trash::delete(join_local(root, path)?) {
                        Ok(()) => report.deleted_local += 1,
                        Err(error) => {
                            failed.insert(path.clone());
                            report.errors.push(format!("删除本地 {path} 失败：{error}"));
                        }
                    }
                } else if can_upload {
                    match client
                        .put_file(path, &join_local(root, path)?, local_meta.mtime)
                        .await
                    {
                        Ok(_) => report.uploaded += 1,
                        Err(error) => {
                            failed.insert(path.clone());
                            report.errors.push(format!("上传 {path} 失败：{error}"));
                        }
                    }
                } else {
                    report.skipped += 1;
                }
            }
            None => {
                if can_upload {
                    match client
                        .put_file(path, &join_local(root, path)?, local_meta.mtime)
                        .await
                    {
                        Ok(_) => report.uploaded += 1,
                        Err(error) => {
                            failed.insert(path.clone());
                            report.errors.push(format!("上传 {path} 失败：{error}"));
                        }
                    }
                } else {
                    report.skipped += 1;
                }
            }
        }
    }

    let remote_after = client.manifest().await?;
    let (local_after, _) = scan_local_async(root).await?;
    let mut baseline = build_baseline(&local_after, &remote_after);
    // 失败项沿用上一次的基线，下一轮才能识别出“还没同步成功”并重试。
    for path in &failed {
        match prev.get(path) {
            Some(base) if local_after.contains_key(path) || remote_after.contains_key(path) => {
                baseline.insert(path.clone(), base.clone());
            }
            _ => {
                baseline.remove(path);
            }
        }
    }
    state.entries = baseline;
    state.last_sync = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    state.remote_url = cfg.remote_url.clone();
    state.share_id = cfg.share_id.clone();
    state.local_path = cfg.local_path.clone();
    Ok(report)
}

fn changed_flags(base: Option<&Baseline>, local: &Meta, remote: &Meta) -> (bool, bool) {
    match base {
        Some(base) => (
            base.local_size != local.size || base.local_mtime != local.mtime,
            base.remote_size != remote.size || base.remote_mtime != remote.mtime,
        ),
        None => {
            let same = local.size == remote.size && local.mtime == remote.mtime;
            (!same, !same)
        }
    }
}

fn dir_subtree_unchanged_remote(
    remote: &HashMap<String, Meta>,
    prev: &HashMap<String, Baseline>,
    dir: &str,
) -> bool {
    let prefix = format!("{dir}/");
    for (path, meta) in remote.iter().filter(|(p, _)| p.starts_with(&prefix)) {
        let Some(base) = prev.get(path) else {
            return false;
        };
        if meta.is_dir {
            if !base.is_dir {
                return false;
            }
            continue;
        }
        if base.is_dir || base.remote_size != meta.size || base.remote_mtime != meta.mtime {
            return false;
        }
    }
    true
}

fn dir_subtree_unchanged_local(
    local: &HashMap<String, Meta>,
    prev: &HashMap<String, Baseline>,
    dir: &str,
) -> bool {
    let prefix = format!("{dir}/");
    for (path, meta) in local.iter().filter(|(p, _)| p.starts_with(&prefix)) {
        let Some(base) = prev.get(path) else {
            return false;
        };
        if meta.is_dir {
            if !base.is_dir {
                return false;
            }
            continue;
        }
        if base.is_dir || base.local_size != meta.size || base.local_mtime != meta.mtime {
            return false;
        }
    }
    true
}

fn under_any(path: &str, dirs: &HashSet<String>) -> bool {
    dirs.iter()
        .any(|dir| path == dir || path.starts_with(&format!("{dir}/")))
}

fn build_baseline(
    local: &HashMap<String, Meta>,
    remote: &HashMap<String, Meta>,
) -> HashMap<String, Baseline> {
    let mut entries = HashMap::new();
    for (path, local_meta) in local {
        let Some(remote_meta) = remote.get(path) else {
            continue;
        };
        if local_meta.is_dir || remote_meta.is_dir {
            if local_meta.is_dir && remote_meta.is_dir {
                entries.insert(
                    path.clone(),
                    Baseline {
                        is_dir: true,
                        local_size: 0,
                        local_mtime: local_meta.mtime,
                        remote_size: 0,
                        remote_mtime: remote_meta.mtime,
                    },
                );
            }
            continue;
        }
        entries.insert(
            path.clone(),
            Baseline {
                is_dir: false,
                local_size: local_meta.size,
                local_mtime: local_meta.mtime,
                remote_size: remote_meta.size,
                remote_mtime: remote_meta.mtime,
            },
        );
    }
    entries
}

async fn download_file(
    client: &RemoteClient,
    root: &Path,
    rel: &str,
    meta: &Meta,
) -> Result<(), String> {
    let dest = join_local(root, rel)?;
    ensure_parent_within(root, &dest)?;
    client.download_to(rel, &dest, meta.mtime, meta.size).await
}

/// 确认目标文件的父目录真实落在同步根目录里，防止通过符号链接/目录联接写到外面。
fn ensure_parent_within(root: &Path, dest: &Path) -> Result<(), String> {
    let parent = dest.parent().ok_or_else(|| "目标路径不合法".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("创建本地文件夹失败：{e}"))?;
    let canon = std::fs::canonicalize(parent).map_err(|e| format!("本地路径无效：{e}"))?;
    if !canon.starts_with(root) {
        return Err("同步路径指向了本地文件夹外面（可能是符号链接），已拒绝写入".into());
    }
    Ok(())
}

/// 远端版本覆盖本地：先把本地内容留成冲突副本，下载失败时把副本还原回去。
async fn apply_remote_over_local(
    client: &RemoteClient,
    root: &Path,
    rel: &str,
    remote_meta: &Meta,
    report: &mut SyncReport,
    failed: &mut HashSet<String>,
) {
    let dest = match join_local(root, rel) {
        Ok(path) => path,
        Err(error) => {
            failed.insert(rel.to_string());
            report.errors.push(error);
            return;
        }
    };
    if let Err(error) = ensure_parent_within(root, &dest) {
        failed.insert(rel.to_string());
        report.errors.push(format!("下载 {rel} 失败：{error}"));
        return;
    }
    let backup = if dest.exists() {
        match make_conflict_copy(&dest) {
            Ok(copy) => Some(copy),
            Err(error) => {
                failed.insert(rel.to_string());
                report.errors.push(error);
                return;
            }
        }
    } else {
        None
    };
    match client
        .download_to(rel, &dest, remote_meta.mtime, remote_meta.size)
        .await
    {
        Ok(()) => {
            if backup.is_some() {
                report.conflicts += 1;
            }
            report.downloaded += 1;
        }
        Err(error) => {
            if let Some(copy) = backup {
                if !dest.exists() {
                    let _ = std::fs::rename(&copy, &dest);
                }
            }
            failed.insert(rel.to_string());
            report.errors.push(format!("下载 {rel} 失败：{error}"));
        }
    }
}

// ---------- 本地文件 ----------

fn ensure_local_root(path: &str, data_root: &Path) -> Result<PathBuf, String> {
    let raw = path.trim();
    if raw.is_empty() {
        return Err("本地文件夹还没设置".into());
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err("本地文件夹要填绝对路径".into());
    }
    std::fs::create_dir_all(&path).map_err(|e| format!("创建本地文件夹失败：{e}"))?;
    let canonical = std::fs::canonicalize(&path).map_err(|e| format!("本地文件夹无效：{e}"))?;
    let data_root = std::fs::canonicalize(data_root).unwrap_or_else(|_| data_root.to_path_buf());
    if canonical.starts_with(&data_root) {
        return Err("本地文件夹不能放在程序数据目录里".into());
    }
    if data_root.starts_with(&canonical) {
        return Err("本地文件夹不能包含程序数据目录".into());
    }
    Ok(canonical)
}

async fn scan_local_async(root: &Path) -> Result<LocalScan, String> {
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || scan_local(&root))
        .await
        .map_err(|e| format!("扫描本地文件夹失败：{e}"))?
}

type LocalScan = (HashMap<String, Meta>, HashSet<String>);

fn scan_local(root: &Path) -> Result<LocalScan, String> {
    let mut map = HashMap::new();
    let mut skipped = HashSet::new();
    walk_local(root, root, "", 0, &mut map, &mut skipped)?;
    Ok((map, skipped))
}

/// 扫描本地同步目录。符号链接、指向目录外的联接会记进 skipped：
/// 既不参与同步，也不允许因为“本地看不到”就去删除对方文件。
fn walk_local(
    root: &Path,
    dir: &Path,
    prefix: &str,
    depth: u32,
    out: &mut HashMap<String, Meta>,
    skipped: &mut HashSet<String>,
) -> Result<(), String> {
    if depth > 128 {
        return Err("本地文件夹层级太深（超过 128 层）".into());
    }
    if out.len() > MAX_SCAN_ENTRIES {
        return Err("本地文件太多（超过 20 万条）".into());
    }
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("读取本地文件夹失败：{}（{e}）", dir.display()))?;
    for item in entries.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if skip_sync_name(&name) {
            cleanup_stale_local_temp(&item, &name);
            continue;
        }
        let file_type = item
            .file_type()
            .map_err(|e| format!("读取本地文件失败：{}（{e}）", item.path().display()))?;
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if file_type.is_symlink() {
            skipped.insert(rel);
            continue;
        }
        let meta = item
            .metadata()
            .map_err(|e| format!("读取本地文件失败：{}（{e}）", item.path().display()))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if meta.is_dir() {
            let canon = std::fs::canonicalize(item.path())
                .map_err(|e| format!("本地文件夹无效：{}（{e}）", item.path().display()))?;
            if !canon.starts_with(root) {
                skipped.insert(rel);
                continue;
            }
            out.insert(
                rel.clone(),
                Meta {
                    is_dir: true,
                    size: 0,
                    mtime,
                },
            );
            walk_local(root, &item.path(), &rel, depth + 1, out, skipped)?;
        } else {
            out.insert(
                rel,
                Meta {
                    is_dir: false,
                    size: meta.len(),
                    mtime,
                },
            );
        }
    }
    Ok(())
}

fn skip_sync_name(name: &str) -> bool {
    is_temp_name(name)
        || name.starts_with("~$")
        || name.eq_ignore_ascii_case("desktop.ini")
        || name.eq_ignore_ascii_case("thumbs.db")
        || name == ".DS_Store"
}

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

/// 进程崩溃会留下下载临时文件，扫描时顺手清掉一小时前的残留。
fn cleanup_stale_local_temp(item: &std::fs::DirEntry, name: &str) {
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

fn join_local(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\\') || part.contains(':') {
            return Err("对方给的路径不合法".into());
        }
        path.push(part);
    }
    Ok(path)
}

fn ensure_local_dir(root: &Path, rel: &str) -> Result<(), String> {
    let path = join_local(root, rel)?;
    if path.is_dir() {
        let canon = std::fs::canonicalize(&path).map_err(|e| format!("本地路径无效：{e}"))?;
        if !canon.starts_with(root) {
            return Err("同步文件夹指向了本地文件夹外面（可能是符号链接），已拒绝".into());
        }
        return Ok(());
    }
    if path.exists() {
        make_conflict_copy(&path)?;
    }
    std::fs::create_dir_all(&path).map_err(|e| format!("创建本地文件夹失败：{e}"))?;
    let canon = std::fs::canonicalize(&path).map_err(|e| format!("本地路径无效：{e}"))?;
    if !canon.starts_with(root) {
        return Err("同步文件夹指向了本地文件夹外面（可能是符号链接），已拒绝".into());
    }
    Ok(())
}

fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    if dest.is_dir() {
        return Err("目标位置是文件夹".into());
    }
    // rename 直接原子覆盖；失败时原文件不会被破坏，临时文件清掉即可。
    std::fs::rename(tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(tmp);
        format!("替换本地文件失败：{e}")
    })
}

fn make_conflict_copy(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Ok(path.to_path_buf());
    }
    let parent = path.parent().ok_or_else(|| "路径不合法".to_string())?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("文件");
    let (stem, ext) = split_name(name);
    let stamp = Local::now().format("%Y-%m-%d %H%M%S");
    for index in 0..100 {
        let candidate = parent.join(if index == 0 {
            format!("{stem} (冲突副本 {stamp}){ext}")
        } else {
            format!("{stem} (冲突副本 {stamp}-{index}){ext}")
        });
        if !candidate.exists() {
            std::fs::rename(path, &candidate)
                .map_err(|e| format!("保留冲突副本失败：{e}"))?;
            return Ok(candidate);
        }
    }
    Err("生成冲突副本失败".into())
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    }
}

fn split_rel(rel: &str) -> Option<(String, String)> {
    let trimmed = rel.trim_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.rsplit_once('/') {
        Some((parent, name)) if !name.is_empty() => Some((parent.to_string(), name.to_string())),
        Some(_) => None,
        None => Some((String::new(), trimmed.to_string())),
    }
}

struct TempCleanup {
    path: PathBuf,
    armed: bool,
}

impl TempCleanup {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempCleanup {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

// ---------- 状态文件 ----------

fn state_path(shared: &Arc<Shared>, id: &str) -> PathBuf {
    shared.data_root.join("db").join(format!("sync-{id}.json"))
}

async fn load_state(shared: &Arc<Shared>, cfg: &SyncFolder) -> Result<StateFile, String> {
    let path = state_path(shared, &cfg.id);
    let root = shared.data_root.clone();
    let remote_url = cfg.remote_url.clone();
    let share_id = cfg.share_id.clone();
    let local_path = cfg.local_path.clone();
    tokio::task::spawn_blocking(move || {
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(StateFile::default());
        };
        let state: StateFile = match serde_json::from_str(&text) {
            Ok(state) => state,
            Err(e) => {
                logging::app_log(
                    &root,
                    "WARN",
                    &format!("同步状态文件损坏，将重新建立基线（{}）：{e}", path.display()),
                );
                StateFile::default()
            }
        };
        if state.remote_url != remote_url
            || state.share_id != share_id
            || state.local_path != local_path
        {
            return Ok(StateFile::default());
        }
        Ok(state)
    })
    .await
    .map_err(|e| format!("读取同步状态失败：{e}"))?
}

async fn save_state(shared: &Arc<Shared>, cfg: &SyncFolder, state: &StateFile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(state).map_err(|e| format!("保存同步状态失败：{e}"))?;
    let path = state_path(shared, &cfg.id);
    tokio::task::spawn_blocking(move || fsutil::write_atomic(&path, text.as_bytes()))
        .await
        .map_err(|e| format!("保存同步状态失败：{e}"))?
        .map_err(|e| format!("保存同步状态失败：{e}"))
}
