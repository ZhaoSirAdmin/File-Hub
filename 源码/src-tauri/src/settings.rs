use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::fsutil::write_atomic;

pub const CURRENT_SCHEMA: u32 = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Share {
    pub id: String,
    pub name: String,
    pub path: String,
    pub writable: bool,
    pub password: String,
    pub enabled: bool,
}

impl Default for Share {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            path: String::new(),
            writable: false,
            password: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncFolder {
    pub id: String,
    pub name: String,
    pub remote_url: String,
    pub share_id: String,
    pub share_name: String,
    pub password: String,
    pub local_path: String,
    /// two_way | download_only
    pub mode: String,
    pub interval_secs: u64,
    pub enabled: bool,
}

impl Default for SyncFolder {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            remote_url: String::new(),
            share_id: String::new(),
            share_name: String::new(),
            password: String::new(),
            local_path: String::new(),
            mode: "two_way".into(),
            interval_secs: 15,
            enabled: true,
        }
    }
}

/// 网页端可以登录的账号。桌面端本身不需要登录。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccessUser {
    pub id: String,
    pub name: String,
    pub username: String,
    /// 只在保存设置时从界面传上来，落盘前会被清空并换成哈希
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password_hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub salt: String,
    /// 允许访问的共享目录 ID，空表示什么也看不到
    pub share_ids: Vec<String>,
    pub enabled: bool,
    pub created: String,
}

impl Default for AccessUser {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            username: String::new(),
            password: String::new(),
            password_hash: String::new(),
            salt: String::new(),
            share_ids: Vec::new(),
            enabled: true,
            created: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Access {
    /// 开启后，网页端必须用下面的账号登录，每个账号只看得到自己被分配的目录
    pub enabled: bool,
    pub users: Vec<AccessUser>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub schema_version: u32,
    pub port: u16,
    pub bind_lan: bool,
    pub auto_start: bool,
    pub launch_at_login: bool,
    /// 点关闭按钮时收进系统托盘，服务继续跑
    pub close_to_tray: bool,
    pub access_log: bool,
    pub log_retention_days: u32,
    pub shares: Vec<Share>,
    pub syncs: Vec<SyncFolder>,
    pub access: Access,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA,
            port: 8080,
            bind_lan: true,
            // 打开程序就把服务跑起来：不然双击完还得再点一次「启动服务」，
            // 地址点开就是「拒绝连接」，太容易误以为程序坏了。
            auto_start: true,
            launch_at_login: false,
            close_to_tray: false,
            access_log: true,
            log_retention_days: 14,
            shares: Vec::new(),
            syncs: Vec::new(),
            access: Access::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowState {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub maximized: bool,
}

fn settings_path(root: &Path) -> PathBuf {
    root.join("settings").join("settings.json")
}

fn window_path(root: &Path) -> PathBuf {
    root.join("settings").join("window.json")
}

/// 杀毒软件、同步盘偶尔会短暂占用配置文件，读失败时重试几次。
fn read_with_retry(file: &Path) -> std::io::Result<String> {
    let mut last: Option<std::io::Error> = None;
    for _ in 0..3 {
        match std::fs::read_to_string(file) {
            Ok(text) => return Ok(text),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("读取配置失败")))
}

pub fn load(root: &Path) -> AppResult<Settings> {
    let file = settings_path(root);
    if !file.is_file() {
        return Ok(Settings::default());
    }
    let text = read_with_retry(&file)?;
    match serde_json::from_str::<Settings>(&text) {
        Ok(mut cfg) => {
            migrate(&mut cfg);
            let mut share_ids = std::collections::HashSet::new();
            for share in cfg.shares.iter_mut() {
                if share.id.trim().is_empty()
                    || !share
                        .id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    || !share_ids.insert(share.id.clone())
                {
                    share.id = uuid::Uuid::new_v4().simple().to_string();
                    share_ids.insert(share.id.clone());
                }
                if share.name.trim().is_empty() {
                    share.name = Path::new(&share.path)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "共享".to_string());
                }
            }
            let mut sync_ids = std::collections::HashSet::new();
            for sync in cfg.syncs.iter_mut() {
                if sync.id.trim().is_empty()
                    || !sync
                        .id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    || !sync_ids.insert(sync.id.clone())
                {
                    sync.id = uuid::Uuid::new_v4().simple().to_string();
                    sync_ids.insert(sync.id.clone());
                }
                if sync.mode != "download_only" {
                    sync.mode = "two_way".into();
                }
                sync.interval_secs = sync.interval_secs.clamp(5, 3600);
            }
            cfg.log_retention_days = cfg.log_retention_days.clamp(1, 365);
            normalize_users(&mut cfg.access);
            Ok(cfg)
        }
        Err(e) => {
            let backup = root
                .join("backup")
                .join(format!("settings-broken-{}.json", chrono::Local::now().format("%Y-%m-%d-%H%M%S")));
            let _ = std::fs::create_dir_all(root.join("backup"));
            let _ = std::fs::copy(&file, &backup);
            crate::logging::app_log(root, "WARN", &format!("配置文件无法解析，已备份并恢复默认：{e}"));
            Ok(Settings::default())
        }
    }
}

pub fn save(root: &Path, cfg: &Settings) -> AppResult<()> {
    let mut cfg = cfg.clone();
    cfg.schema_version = CURRENT_SCHEMA;
    cfg.port = cfg.port.clamp(1024, 65535);
    cfg.log_retention_days = cfg.log_retention_days.clamp(1, 365);
    // 明文密码永远不落盘（正常流程里 save_settings 已经清过了，这里兜底）。
    for user in cfg.access.users.iter_mut() {
        user.password.clear();
    }
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| crate::error::AppError::BadData(e.to_string()))?;
    write_atomic(&settings_path(root), text.as_bytes())?;
    Ok(())
}

/// 补全缺失的账号 ID、显示名和创建时间，重复 ID 重新生成。
fn normalize_users(access: &mut Access) {
    let mut seen = std::collections::HashSet::new();
    for user in access.users.iter_mut() {
        user.username = user.username.trim().to_string();
        user.name = user.name.trim().to_string();
        if user.name.is_empty() {
            user.name = user.username.clone();
        }
        if user.id.trim().is_empty()
            || !user
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !seen.insert(user.id.clone())
        {
            user.id = uuid::Uuid::new_v4().simple().to_string();
            seen.insert(user.id.clone());
        }
        if user.created.trim().is_empty() {
            user.created = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        }
        user.password.clear();
    }
}

pub fn load_window(root: &Path) -> Option<WindowState> {
    let text = std::fs::read_to_string(window_path(root)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_window(root: &Path, state: &WindowState) -> AppResult<()> {
    let text = serde_json::to_string_pretty(state).map_err(|e| crate::error::AppError::BadData(e.to_string()))?;
    write_atomic(&window_path(root), text.as_bytes())?;
    Ok(())
}

fn migrate(cfg: &mut Settings) {
    if cfg.schema_version == 0 {
        cfg.schema_version = 1;
    }
    while cfg.schema_version < CURRENT_SCHEMA {
        match cfg.schema_version {
            // 1 → 2：新增 syncs 字段，由 serde(default) 补空数组
            1 => cfg.schema_version = 2,
            // 2 → 3：新增 launch_at_login 字段，由 serde(default) 补 false
            2 => cfg.schema_version = 3,
            // 3 → 4：新增 log_retention_days 字段，由 serde(default) 补 14
            3 => cfg.schema_version = 4,
            // 4 → 5：新增 access 字段，由 serde(default) 补「未开启、无账号」
            4 => cfg.schema_version = 5,
            // 5 → 6：新增 close_to_tray 字段，由 serde(default) 补 false
            5 => cfg.schema_version = 6,
            _ => break,
        }
    }
    if cfg.schema_version > CURRENT_SCHEMA {
        cfg.schema_version = CURRENT_SCHEMA;
    }
}
