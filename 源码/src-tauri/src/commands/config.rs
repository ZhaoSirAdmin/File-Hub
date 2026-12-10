use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::server::{self, ServiceInfo};
use crate::settings::Settings;
use crate::state::Shared;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    settings: Settings,
    service: ServiceInfo,
    version: String,
    data_dir: String,
    app_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathInfo {
    exists: bool,
    is_dir: bool,
}

#[tauri::command]
pub async fn get_bootstrap(shared: State<'_, Arc<Shared>>) -> AppResult<Bootstrap> {
    let settings = shared.settings.read().await.clone();
    let service = server::service_info(shared.inner()).await;
    Ok(Bootstrap {
        settings,
        service,
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: shared.data_root.to_string_lossy().to_string(),
        app_name: server::APP_NAME.to_string(),
    })
}

#[tauri::command]
pub async fn save_settings(
    shared: State<'_, Arc<Shared>>,
    app: AppHandle,
    mut settings: Settings,
) -> AppResult<ServiceInfo> {
    let _op_guard = shared.op_lock.lock().await;
    if !(1024..=65535).contains(&settings.port) {
        return Err(AppError::BadData("端口需在 1024~65535 之间".into()));
    }
    if !(1..=365).contains(&settings.log_retention_days) {
        return Err(AppError::BadData("日志保留天数需在 1~365 之间".into()));
    }

    let data_root = std::fs::canonicalize(&shared.data_root).ok();
    let mut share_ids = std::collections::HashSet::new();
    for share in settings.shares.iter_mut() {
        share.name = share.name.trim().to_string();
        share.path = share.path.trim().to_string();
        if share.name.is_empty() {
            share.name = PathBuf::from(&share.path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "共享".to_string());
        }
        if share.id.trim().is_empty()
            || !share
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !share_ids.insert(share.id.clone())
        {
            return Err(AppError::BadData("共享目录 ID 无效或重复，请重新添加".into()));
        }
        if share.path.is_empty() {
            return Err(AppError::BadData("共享目录路径不能为空".into()));
        }
        if !PathBuf::from(&share.path).is_absolute() {
            return Err(AppError::BadData(format!(
                "共享目录「{}」必须是绝对路径",
                if share.name.is_empty() {
                    &share.path
                } else {
                    &share.name
                }
            )));
        }
        if let Some(data_root) = &data_root {
            if let Ok(canonical) = std::fs::canonicalize(&share.path) {
                if canonical.starts_with(data_root) || data_root.starts_with(&canonical) {
                    return Err(AppError::BadData(format!(
                        "共享目录「{}」包含程序数据目录，不能共享",
                        if share.name.is_empty() {
                            &share.path
                        } else {
                            &share.name
                        }
                    )));
                }
            }
        }
    }

    // ---------- 账号访问 ----------
    let prev_users: std::collections::HashMap<String, crate::settings::AccessUser> = {
        let cfg = shared.settings.read().await;
        cfg.access
            .users
            .iter()
            .map(|u| (u.id.clone(), u.clone()))
            .collect()
    };
    let share_id_set: std::collections::HashSet<String> =
        settings.shares.iter().map(|s| s.id.clone()).collect();
    let mut user_ids = std::collections::HashSet::new();
    let mut usernames = std::collections::HashSet::new();
    for user in settings.access.users.iter_mut() {
        user.username = user.username.trim().to_string();
        user.name = user.name.trim().to_string();
        if user.name.is_empty() {
            user.name = user.username.clone();
        }
        if user.username.is_empty() {
            return Err(AppError::BadData("账号的用户名不能为空".into()));
        }
        if user.username.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(AppError::BadData(format!(
                "账号「{}」的用户名不能包含空格",
                user.username
            )));
        }
        if !usernames.insert(user.username.to_lowercase()) {
            return Err(AppError::BadData(format!(
                "用户名「{}」重复了，换一个",
                user.username
            )));
        }
        if user.id.trim().is_empty()
            || !user
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !user_ids.insert(user.id.clone())
        {
            user.id = uuid::Uuid::new_v4().simple().to_string();
            user_ids.insert(user.id.clone());
        }
        if user.created.trim().is_empty() {
            user.created = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        }
        // 只保留仍然存在的共享目录，避免删掉共享后留下悬空授权
        user.share_ids.retain(|id| share_id_set.contains(id));

        if !user.password.is_empty() {
            // 界面上填了新密码：生成新盐并换成哈希，明文就地清掉
            let plain = user.password.clone();
            crate::auth::set_password(user, &plain);
        } else if user.password_hash.is_empty() || user.salt.is_empty() {
            // 没填新密码，也不是编辑旧账号：沿用原来的哈希，否则就是新账号没设密码
            match prev_users.get(&user.id) {
                Some(prev) if !prev.password_hash.is_empty() && !prev.salt.is_empty() => {
                    user.password_hash = prev.password_hash.clone();
                    user.salt = prev.salt.clone();
                }
                _ => {
                    return Err(AppError::BadData(format!(
                        "请给账号「{}」设置密码",
                        user.name
                    )));
                }
            }
        }
        user.password.clear();
    }
    if settings.access.enabled && settings.access.users.is_empty() {
        return Err(AppError::BadData(
            "开启账号访问前，先添加至少一个账号".into(),
        ));
    }

    // 共享取消密码后，指向它的同步配置里不再保留旧密码
    let share_has_password: std::collections::HashMap<String, bool> = settings
        .shares
        .iter()
        .map(|share| (share.id.clone(), !share.password.is_empty()))
        .collect();
    for sync in settings.syncs.iter_mut() {
        if let Some(has_password) = share_has_password.get(&sync.share_id) {
            if !has_password {
                sync.password.clear();
            }
        }
    }

    let mut seen_paths = std::collections::HashSet::new();
    let mut sync_ids = std::collections::HashSet::new();
    for sync in settings.syncs.iter_mut() {
        sync.name = sync.name.trim().to_string();
        sync.remote_url = sync.remote_url.trim().to_string();
        sync.local_path = sync.local_path.trim().to_string();
        sync.interval_secs = sync.interval_secs.clamp(5, 3600);
        if sync.mode != "download_only" {
            sync.mode = "two_way".into();
        }
        if sync.id.trim().is_empty()
            || !sync
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            sync.id = uuid::Uuid::new_v4().simple().to_string();
        }
        if !sync_ids.insert(sync.id.clone()) {
            return Err(AppError::BadData("同步文件夹 ID 重复，请删掉后重新添加".into()));
        }
        if sync.remote_url.is_empty()
            || sync.share_id.trim().is_empty()
            || sync.local_path.is_empty()
        {
            return Err(AppError::BadData(
                "同步文件夹缺少对方地址、共享目录或本地文件夹".into(),
            ));
        }
        if !PathBuf::from(&sync.local_path).is_absolute() {
            return Err(AppError::BadData(format!(
                "同步文件夹「{}」的本地路径必须是绝对路径",
                if sync.name.is_empty() { &sync.local_path } else { &sync.name }
            )));
        }
        if !seen_paths.insert(sync.local_path.to_lowercase()) {
            return Err(AppError::BadData(format!(
                "本地文件夹重复：{}",
                sync.local_path
            )));
        }

        let local_lower = PathBuf::from(sync.local_path.to_lowercase());
        let data_lower = PathBuf::from(shared.data_root.to_string_lossy().to_lowercase());
        if local_lower.starts_with(&data_lower) || data_lower.starts_with(&local_lower) {
            return Err(AppError::BadData(format!(
                "同步文件夹「{}」不能和程序数据目录重叠",
                sync.local_path
            )));
        }
        for share in &settings.shares {
            let share_lower = PathBuf::from(share.path.to_lowercase());
            if local_lower.starts_with(&share_lower) || share_lower.starts_with(&local_lower) {
                return Err(AppError::BadData(format!(
                    "同步文件夹「{}」不能和共享目录「{}」重叠，否则会来回循环",
                    sync.local_path, share.path
                )));
            }
        }
    }

    for i in 0..settings.syncs.len() {
        for j in (i + 1)..settings.syncs.len() {
            let a = PathBuf::from(settings.syncs[i].local_path.to_lowercase());
            let b = PathBuf::from(settings.syncs[j].local_path.to_lowercase());
            if a == b || a.starts_with(&b) || b.starts_with(&a) {
                return Err(AppError::BadData(format!(
                    "同步文件夹不能互相包含：{} 和 {}",
                    settings.syncs[i].local_path, settings.syncs[j].local_path
                )));
            }
        }
    }

    let old = shared.settings.read().await.clone();
    let autostart_changed = old.launch_at_login != settings.launch_at_login;
    if autostart_changed {
        crate::autostart::apply(settings.launch_at_login)
            .map_err(|e| AppError::Other(format!("设置开机启动失败：{e}")))?;
    }
    if let Err(e) = crate::settings::save(&shared.data_root, &settings) {
        if autostart_changed {
            let _ = crate::autostart::apply(old.launch_at_login);
        }
        return Err(e);
    }
    *shared.settings.write().await = settings.clone();
    // 账号或授权改过，就让所有已登录的网页会话立刻失效，避免权限变更不生效。
    let access_changed =
        serde_json::to_string(&old.access).ok() != serde_json::to_string(&settings.access).ok();
    if access_changed {
        shared.user_tokens.lock().await.clear();
    }
    if old.close_to_tray != settings.close_to_tray {
        crate::tray::set_enabled(&app, settings.close_to_tray);
    }
    if old.log_retention_days != settings.log_retention_days {
        crate::logging::prune_old(&shared.data_root, settings.log_retention_days);
    }

    let running = shared.server.lock().await.is_some();
    let need_restart = running && (old.port != settings.port || old.bind_lan != settings.bind_lan);

    let info = if need_restart {
        server::stop(shared.inner()).await;
        match server::start(shared.inner()).await {
            Ok(info) => info,
            Err(e) => {
                // 新端口起不来时回到旧配置，别让用户既丢服务又丢设置。
                let _ = crate::settings::save(&shared.data_root, &old);
                *shared.settings.write().await = old.clone();
                let restored = server::start(shared.inner()).await;
                let info = server::service_info(shared.inner()).await;
                let _ = app.emit("server-status", info);
                return Err(match restored {
                    Ok(_) => AppError::Port(format!(
                        "{e}；已恢复原来的端口 {} 并重新启动服务",
                        old.port
                    )),
                    Err(restore_error) => AppError::Port(format!(
                        "{e}；恢复原端口 {} 也失败：{restore_error}",
                        old.port
                    )),
                });
            }
        }
    } else {
        server::service_info(shared.inner()).await
    };

    // 服务已经按新配置跑起来，再做令牌和同步基线的清理，避免回退时误删。
    let invalid_ids: std::collections::HashSet<String> = old
        .shares
        .iter()
        .filter(|prev| {
            settings
                .shares
                .iter()
                .find(|s| s.id == prev.id)
                .map(|s| s.password != prev.password)
                .unwrap_or(true)
        })
        .map(|s| s.id.clone())
        .collect();
    if !invalid_ids.is_empty() {
        let mut tokens = shared.tokens.lock().await;
        tokens.retain(|_, info| !invalid_ids.contains(&info.share_id));
    }

    for next in &settings.syncs {
        if let Some(prev) = old.syncs.iter().find(|s| s.id == next.id) {
            if prev.remote_url != next.remote_url
                || prev.share_id != next.share_id
                || prev.local_path != next.local_path
            {
                let state_file = shared
                    .data_root
                    .join("db")
                    .join(format!("sync-{}.json", next.id));
                let _ = std::fs::remove_file(state_file);
            }
        }
    }
    // 删除同步配置后，不再需要它的基线文件。
    for prev in &old.syncs {
        if !settings.syncs.iter().any(|s| s.id == prev.id) {
            let state_file = shared
                .data_root
                .join("db")
                .join(format!("sync-{}.json", prev.id));
            let _ = std::fs::remove_file(state_file);
        }
    }
    let _ = app.emit("sync-status", ());
    let _ = app.emit("server-status", info.clone());
    Ok(info)
}

#[tauri::command]
pub async fn check_path(path: String) -> AppResult<PathInfo> {
    // 网络盘/移动盘上 metadata 可能很慢，别卡住界面线程。
    tokio::task::spawn_blocking(move || {
        let p = PathBuf::from(&path);
        match std::fs::metadata(&p) {
            Ok(meta) => PathInfo {
                exists: true,
                is_dir: meta.is_dir(),
            },
            Err(_) => PathInfo {
                exists: false,
                is_dir: false,
            },
        }
    })
    .await
    .map_err(|e| AppError::Other(format!("检查路径失败：{e}")))
}

#[tauri::command]
pub fn open_path(path: String) -> AppResult<()> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(AppError::NotFound(path));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&p)
            .spawn()
            .map_err(|e| AppError::Other(format!("打开文件夹失败：{e}")))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(AppError::Other("仅支持 Windows".into()))
    }
}

#[tauri::command]
pub fn open_url(url: String) -> AppResult<()> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(AppError::BadData("只支持 http/https 地址".into()));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map_err(|e| AppError::Other(format!("打开浏览器失败：{e}")))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(AppError::Other("仅支持 Windows".into()))
    }
}
