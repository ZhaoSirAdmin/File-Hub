use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, AppResult};
use crate::state::{Shared, SyncStatus};
use crate::sync::{self, RemoteShare};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOverview {
    pub id: String,
    pub name: String,
    pub remote_url: String,
    pub share_id: String,
    pub share_name: String,
    pub password: String,
    pub local_path: String,
    pub mode: String,
    pub interval_secs: u64,
    pub enabled: bool,
    pub status: String,
    pub message: String,
    pub last_sync: Option<String>,
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted: usize,
    pub conflicts: usize,
}

#[tauri::command]
pub async fn fetch_remote_shares(url: String) -> AppResult<Vec<RemoteShare>> {
    sync::fetch_shares(&url).await.map_err(AppError::Other)
}

#[tauri::command]
pub async fn get_sync_overview(
    shared: State<'_, Arc<Shared>>,
) -> AppResult<Vec<SyncOverview>> {
    let configs = { shared.settings.read().await.syncs.clone() };
    let runtime = shared.syncs.lock().await;
    let mut list = Vec::with_capacity(configs.len());
    for cfg in configs {
        let status = runtime
            .get(&cfg.id)
            .map(|state| state.status.clone())
            .unwrap_or_default();
        let (state_name, message) = if cfg.enabled {
            (status.state.clone(), status.message.clone())
        } else {
            ("off".to_string(), "已停用".to_string())
        };
        list.push(SyncOverview {
            id: cfg.id,
            name: cfg.name,
            remote_url: cfg.remote_url,
            share_id: cfg.share_id,
            share_name: cfg.share_name,
            password: cfg.password,
            local_path: cfg.local_path,
            mode: cfg.mode,
            interval_secs: cfg.interval_secs,
            enabled: cfg.enabled,
            status: state_name,
            message,
            last_sync: status.last_sync,
            uploaded: status.uploaded,
            downloaded: status.downloaded,
            deleted: status.deleted,
            conflicts: status.conflicts,
        });
    }
    Ok(list)
}

#[tauri::command]
pub async fn sync_now(
    shared: State<'_, Arc<Shared>>,
    app: AppHandle,
    id: String,
) -> AppResult<SyncStatus> {
    let status = sync::execute(shared.inner(), &id).await;
    let _ = app.emit("sync-status", ());
    Ok(status)
}

#[tauri::command]
pub fn desktop_dir(app: AppHandle) -> AppResult<String> {
    app.path()
        .desktop_dir()
        .map(|path| path.to_string_lossy().to_string())
        .map_err(|e| AppError::Other(e.to_string()))
}

#[tauri::command]
pub async fn ensure_dir(path: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || {
        let raw = path.trim();
        if raw.is_empty() {
            return Err(AppError::BadData("路径为空".into()));
        }
        let path = PathBuf::from(raw);
        if !path.is_absolute() {
            return Err(AppError::BadData("请使用绝对路径".into()));
        }
        std::fs::create_dir_all(&path)?;
        let canonical = std::fs::canonicalize(&path)?;
        Ok(canonical.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| AppError::Other(format!("创建文件夹失败：{e}")))?
}

#[tauri::command]
pub fn log_frontend(shared: State<'_, Arc<Shared>>, message: String) -> AppResult<()> {
    let message: String = message.chars().take(500).collect();
    crate::logging::app_log(&shared.data_root, "WARN", &format!("前端：{message}"));
    Ok(())
}
