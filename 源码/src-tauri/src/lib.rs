use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{Emitter, Manager, WindowEvent};

mod commands;
mod auth;
mod error;
mod fsutil;
mod logging;
mod paths;
mod server;
mod settings;
mod state;
mod sync;
mod autostart;
mod tray;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::config::get_bootstrap,
            commands::config::save_settings,
            commands::config::check_path,
            commands::config::open_path,
            commands::config::open_url,
            commands::service::start_service,
            commands::service::stop_service,
            commands::service::get_service_info,
            commands::logs::read_access_logs,
            commands::logs::get_overview_stats,
            commands::window::load_window_state,
            commands::sync::fetch_remote_shares,
            commands::sync::get_sync_overview,
            commands::sync::sync_now,
            commands::sync::desktop_dir,
            commands::sync::ensure_dir,
            commands::sync::log_frontend,
        ])
        .setup(|app| {
            let root = paths::data_root(app.handle())?;
            let cfg = settings::load(&root)?;
            // 把迁移结果和补出来的 ID 落盘，避免每次启动重新生成导致同步基线失效。
            if let Err(e) = settings::save(&root, &cfg) {
                logging::app_log(&root, "WARN", &format!("启动时保存配置失败：{e}"));
            }
            logging::prune_old(&root, cfg.log_retention_days);
            logging::app_log(
                &root,
                "INFO",
                &format!("应用启动 v{}", env!("CARGO_PKG_VERSION")),
            );
            #[cfg(dev_build)]
            logging::app_log(
                &root,
                "WARN",
                "这是开发构建（缺少 tauri/custom-protocol）：窗口会去连 http://localhost:1420 而显示空白。\
                 正式包请用 `pnpm tauri build`，或 `cargo build --release --features tauri/custom-protocol`",
            );
            if let Err(e) = autostart::apply(cfg.launch_at_login) {
                logging::app_log(&root, "WARN", &format!("应用开机启动设置失败：{e}"));
            }

            let shared = Arc::new(state::Shared::new(root.clone(), cfg.clone()));
            let _ = shared.app.set(app.handle().clone());
            app.manage(shared.clone());

            // 托盘先建好（默认隐藏），设置里打开后才显示。
            if let Err(e) = tray::setup(app.handle()) {
                logging::app_log(&root, "WARN", &format!("创建托盘图标失败：{e}"));
            }
            tray::set_enabled(app.handle(), cfg.close_to_tray);

            // 窗口是 visible:false 建出来的，由前端在页面就绪后显示。
            // 万一前端没跑到那一步（WebView 异常），这里兜底显示，避免「双击了但什么都没出现」。
            // 窗口是 visible:false 建出来的，由前端在页面就绪后显示。
            // 万一前端没跑到那一步（WebView 加载失败），这里兜底显示，避免「双击了但什么都没出现」。
            let guard_handle = app.handle().clone();
            let guard_root = root.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
                if let Some(window) = guard_handle.get_webview_window("main") {
                    if !window.is_visible().unwrap_or(true) {
                        let _ = window.center();
                        let _ = window.show();
                        let _ = window.set_focus();
                        logging::app_log(
                            &guard_root,
                            "WARN",
                            "前端 2 秒内没有显示窗口，已由后端兜底显示（可能是页面没加载成功）",
                        );
                    }
                }
            });

            let handle = app.handle().clone();
            let auto_start = cfg.auto_start;
            let startup_shared = shared.clone();
            tauri::async_runtime::spawn(async move {
                if auto_start {
                    match server::start(&startup_shared).await {
                        Ok(info) => {
                            let _ = handle.emit("server-status", info);
                        }
                        Err(e) => {
                            logging::app_log(
                                &startup_shared.data_root,
                                "ERROR",
                                &format!("自动启动服务失败：{e}"),
                            );
                            let _ = handle.emit("server-error", e.to_string());
                        }
                    }
                }
                let info = server::service_info(&startup_shared).await;
                let _ = handle.emit("server-status", info);
            });
            sync::spawn_scheduler(shared.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let Some(shared) = app.try_state::<Arc<state::Shared>>() else {
                    return;
                };
                save_window_state(window, &shared.data_root);
                save_window_state(window, &shared.data_root);
                let to_tray = shared.close_to_tray.load(Ordering::SeqCst)
                    && shared.tray_ready.load(Ordering::SeqCst)
                    && !shared.quitting.load(Ordering::SeqCst);
                if to_tray {
                    // 设置里打开了「关闭窗口后留在托盘」：收起窗口，服务照跑。
                    api.prevent_close();
                    let _ = window.hide();
                    logging::app_log(&shared.data_root, "INFO", "窗口已收进托盘，服务继续运行");
                    return;
                }
                logging::app_log(&shared.data_root, "INFO", "窗口关闭，程序退出");
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn save_window_state(window: &tauri::Window, root: &std::path::Path) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let maximized = window.is_maximized().unwrap_or(false);
    let (Ok(size), Ok(pos)) = (window.outer_size(), window.outer_position()) else {
        return;
    };
    let ls = size.to_logical::<f64>(scale);
    let lp = pos.to_logical::<f64>(scale);
    let st = settings::WindowState {
        x: lp.x,
        y: lp.y,
        w: ls.width,
        h: ls.height,
        maximized,
    };
    if let Err(e) = settings::save_window(root, &st) {
        logging::app_log(root, "WARN", &format!("保存窗口状态失败：{e}"));
    }
}
