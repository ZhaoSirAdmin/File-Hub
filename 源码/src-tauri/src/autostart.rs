const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "TransferAssistant";

/// 开机启动项写在当前用户下，不需要管理员权限。
pub fn apply(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey(RUN_KEY)
            .map_err(|e| format!("打开开机启动项失败：{e}"))?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("取程序路径失败：{e}"))?;
            let command = format!("\"{}\"", exe.display());
            key.set_value(VALUE_NAME, &command)
                .map_err(|e| format!("写入开机启动项失败：{e}"))?;
        } else {
            match key.delete_value(VALUE_NAME) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("删除开机启动项失败：{e}")),
            }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}
