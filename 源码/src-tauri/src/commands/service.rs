use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::error::AppResult;
use crate::server::{self, ServiceInfo};
use crate::state::Shared;

#[tauri::command]
pub async fn start_service(
    shared: State<'_, Arc<Shared>>,
    app: AppHandle,
) -> AppResult<ServiceInfo> {
    let info = server::start(shared.inner()).await?;
    let _ = app.emit("server-status", info.clone());
    Ok(info)
}

#[tauri::command]
pub async fn stop_service(
    shared: State<'_, Arc<Shared>>,
    app: AppHandle,
) -> AppResult<ServiceInfo> {
    server::stop(shared.inner()).await;
    let info = server::service_info(shared.inner()).await;
    let _ = app.emit("server-status", info.clone());
    Ok(info)
}

#[tauri::command]
pub async fn get_service_info(shared: State<'_, Arc<Shared>>) -> AppResult<ServiceInfo> {
    Ok(server::service_info(shared.inner()).await)
}
