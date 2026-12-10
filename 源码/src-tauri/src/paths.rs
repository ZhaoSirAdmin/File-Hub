use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::error::AppError;

pub const DATA_SUBDIRS: [&str; 8] = [
    "settings",
    "db",
    "backup",
    "export",
    "asset",
    "log",
    "resource",
    "bin",
];

/// 便携标记：<exe目录>/data/.portable
pub fn is_portable(exe_dir: &Path) -> bool {
    exe_dir.join("data").join(".portable").is_file()
}

/// 全项目唯一的数据根判定处。
pub fn data_root(app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    let exe_dir = std::env::current_exe()?
        .parent()
        .ok_or_else(|| AppError::Other("取不到 exe 目录".into()))?
        .to_path_buf();

    let root = if is_portable(&exe_dir) {
        exe_dir.join("data")
    } else {
        app.path()
            .app_data_dir()
            .map_err(|e| AppError::Other(e.to_string()))?
    };

    for sub in DATA_SUBDIRS {
        std::fs::create_dir_all(root.join(sub)).map_err(|_| {
            AppError::Denied(format!(
                "无法创建数据目录 {}（可能没有写权限），请把程序移到有写权限的文件夹",
                root.display()
            ))
        })?;
    }
    Ok(root)
}
