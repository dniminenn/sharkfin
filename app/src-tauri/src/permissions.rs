// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's side of macOS Input Monitoring: asking, and opening the
//! pane. The status itself is the core's (`sharkfin_core::permissions`).

#[cfg(target_os = "macos")]
use sharkfin_core::permissions::{
    input_monitoring, request_input_monitoring_access, InputMonitoringStatus,
};

/// Only invoked by the permission button, never by the scan loop.
#[tauri::command(async)]
pub fn request_input_monitoring(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        match input_monitoring() {
            Some(InputMonitoringStatus::Unknown) => {
                // A false result can mean the prompt is pending; do not
                // open Settings over it.
                let granted = request_input_monitoring_access();
                log::info!("Input Monitoring request: granted={granted}");
                Ok(())
            }
            Some(InputMonitoringStatus::Denied) => open_input_monitoring_settings(app),
            _ => Ok(()),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("Input Monitoring is only available on macOS.".into())
    }
}

#[tauri::command(async)]
pub fn open_input_monitoring_settings(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent",
                None::<&str>,
            )
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("Input Monitoring is only available on macOS.".into())
    }
}

#[tauri::command(async)]
pub fn reveal_current_app(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri_plugin_opener::OpenerExt;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let bundle = exe
            .parent()
            .filter(|p| p.file_name().is_some_and(|n| n == "MacOS"))
            .and_then(|p| p.parent())
            .filter(|p| p.file_name().is_some_and(|n| n == "Contents"))
            .and_then(|p| p.parent())
            .filter(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or("This copy is running outside an app bundle. Open a built copy of sharkfin to add it to Input Monitoring.")?;
        app.opener()
            .reveal_item_in_dir(bundle)
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("This action is only available on macOS.".into())
    }
}
