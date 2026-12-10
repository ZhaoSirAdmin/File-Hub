use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::OnceLock;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::AppHandle;
use tokio::sync::{Mutex, RwLock};

use crate::settings::Settings;

pub struct TokenInfo {
    pub share_id: String,
    pub expires: DateTime<Utc>,
}

/// 登录成功后的会话令牌。和共享密码令牌分开放，互不影响。
pub struct UserSession {
    pub user_id: String,
    pub expires: DateTime<Utc>,
}

pub struct Running {
    pub id: String,
    pub stop: tokio::sync::oneshot::Sender<()>,
    pub join: tokio::task::JoinHandle<()>,
}

pub struct ZipTicket {
    pub share_id: String,
    pub paths: Vec<String>,
    pub expires: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    /// idle | syncing | error | off
    pub state: String,
    pub message: String,
    pub last_sync: Option<String>,
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted: usize,
    pub conflicts: usize,
}

impl Default for SyncStatus {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            message: "等待首次同步".into(),
            last_sync: None,
            uploaded: 0,
            downloaded: 0,
            deleted: 0,
            conflicts: 0,
        }
    }
}

/// 登录失败计数，按 IP 计，用来挡住连续猜密码。
#[derive(Default)]
pub struct LoginFail {
    pub count: u32,
    pub last: DateTime<Utc>,
    pub blocked_until: Option<DateTime<Utc>>,
}

#[derive(Default)]
pub struct SyncRuntime {
    pub busy: bool,
    pub last_started: Option<Instant>,
    pub status: SyncStatus,
    /// 上一次记录到日志的错误摘要，避免同一错误每次同步都刷日志。
    pub last_warn: Option<String>,
}

pub struct Shared {
    pub data_root: PathBuf,
    pub settings: RwLock<Settings>,
    pub tokens: Mutex<HashMap<String, TokenInfo>>,
    pub user_tokens: Mutex<HashMap<String, UserSession>>,
    pub login_fails: Mutex<HashMap<String, LoginFail>>,
    pub zip_tickets: Mutex<HashMap<String, ZipTicket>>,
    pub server: Mutex<Option<Running>>,
    /// 串行化配置保存，避免并发保存把服务和设置写乱。
    pub op_lock: Mutex<()>,
    /// 串行化上传收尾（重名判断 + 改名），避免并发上传互相覆盖。
    pub upload_lock: Mutex<()>,
    pub syncs: Mutex<HashMap<String, SyncRuntime>>,
    pub app: OnceLock<AppHandle>,
    /// 关闭按钮是否收进托盘（设置项的内存副本，供同步的窗口事件直接读）
    pub close_to_tray: AtomicBool,
    /// 托盘图标真的建出来了且可见；没建成功时关闭窗口必须正常退出
    pub tray_ready: AtomicBool,
    /// 用户从托盘选了「退出」，别再拦关闭事件
    pub quitting: AtomicBool,
}

impl Shared {
    pub fn new(data_root: PathBuf, settings: Settings) -> Self {
        let close_to_tray = settings.close_to_tray;
        Self {
            data_root,
            settings: RwLock::new(settings),
            tokens: Mutex::new(HashMap::new()),
            user_tokens: Mutex::new(HashMap::new()),
            login_fails: Mutex::new(HashMap::new()),
            zip_tickets: Mutex::new(HashMap::new()),
            server: Mutex::new(None),
            op_lock: Mutex::new(()),
            upload_lock: Mutex::new(()),
            syncs: Mutex::new(HashMap::new()),
            app: OnceLock::new(),
            close_to_tray: AtomicBool::new(close_to_tray),
            tray_ready: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
        }
    }
}
