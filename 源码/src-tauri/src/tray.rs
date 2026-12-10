//! 系统托盘：关闭窗口后可以留在托盘继续做共享。
//!
//! 托盘图标在启动时就建好，但默认隐藏；「设置 → 启动 → 关闭窗口后留在托盘」
//! 打开后才显示。关闭按钮是否拦截由 `Shared::close_to_tray` + `tray_ready` 决定，
//! 托盘没建成功时一律正常退出，避免窗口收起来却叫不回来。

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::logging;
use crate::server::APP_NAME;
use crate::state::Shared;

const TRAY_ID: &str = "main-tray";

fn log(app: &AppHandle, level: &str, msg: &str) {
    if let Some(shared) = app.try_state::<Arc<Shared>>() {
        logging::app_log(&shared.data_root, level, msg);
    }
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn quit(app: &AppHandle) {
    if let Some(shared) = app.try_state::<Arc<Shared>>() {
        shared.quitting.store(true, Ordering::SeqCst);
    }
    log(app, "INFO", "从托盘退出程序");
    app.exit(0);
}

/// 建托盘图标（隐藏状态），只需要在启动时调用一次。
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示主界面", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出传输助手", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(APP_NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_window(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 左键单击直接打开主界面，右键才是菜单
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });

    let Some(icon) = app.default_window_icon().cloned() else {
        log(app, "WARN", "没有窗口图标，托盘不可用，关闭窗口会直接退出");
        return Ok(());
    };
    builder = builder.icon(icon);

    let tray = builder.build(app)?;
    tray.set_visible(false)?;
    Ok(())
}

/// 按设置显示 / 隐藏托盘图标。
pub fn set_enabled(app: &AppHandle, enabled: bool) {
    let id = tauri::tray::TrayIconId::new(TRAY_ID);
    // 托盘可能在启动时没建出来（比如系统不允许），打开设置时再补建一次。
    if enabled && app.tray_by_id(&id).is_none() {
        let _ = setup(app);
    }
    let visible = match app.tray_by_id(&id) {
        Some(tray) => tray.set_visible(enabled).is_ok(),
        None => false,
    };
    let state = app.try_state::<Arc<Shared>>();
    if let Some(shared) = &state {
        shared.close_to_tray.store(enabled, Ordering::SeqCst);
        // 只有「开启 + 图标真的可见」才允许拦截关闭，否则窗口会叫不回来。
        shared.tray_ready.store(enabled && visible, Ordering::SeqCst);
    }
    if enabled && !visible {
        log(app, "WARN", "托盘图标没能显示，关闭窗口仍会直接退出");
    }
}
