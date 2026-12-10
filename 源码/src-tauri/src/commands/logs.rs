use std::sync::Arc;

use serde_json::{json, Value};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::logging::{self, AccessEntry};
use crate::state::Shared;

#[tauri::command]
pub async fn read_access_logs(
    shared: State<'_, Arc<Shared>>,
    days: Option<u32>,
) -> AppResult<Vec<AccessEntry>> {
    let root = shared.data_root.clone();
    let days = days.unwrap_or(7);
    tokio::task::spawn_blocking(move || logging::read_access(&root, days))
        .await
        .map_err(|e| AppError::Other(format!("读取日志失败：{e}")))
}

#[tauri::command]
pub async fn get_overview_stats(shared: State<'_, Arc<Shared>>) -> AppResult<Value> {
    let root = shared.data_root.clone();
    let entries = tokio::task::spawn_blocking(move || logging::read_access(&root, 1))
        .await
        .map_err(|e| AppError::Other(format!("读取统计失败：{e}")))?;
    let mut ips = std::collections::HashSet::new();
    let mut downloads = 0usize;
    let mut uploads = 0usize;
    for e in &entries {
        if e.ok {
            ips.insert(e.ip.clone());
        }
        match e.action.as_str() {
            "download" | "zip" => downloads += 1,
            "upload" => uploads += 1,
            _ => {}
        }
    }
    let shares = {
        let cfg = shared.settings.read().await;
        cfg.shares.iter().filter(|s| s.enabled).count()
    };
    Ok(json!({
        "shares": shares,
        "todayVisits": ips.len(),
        "todayDownloads": downloads,
        "todayUploads": uploads,
    }))
}
