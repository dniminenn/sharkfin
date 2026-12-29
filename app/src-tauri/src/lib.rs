// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! The window. Everything it does to a keyboard goes through one command,
//! `call`, into the core's method table (`sharkfin_core::api`): the same
//! table the command line and `sharkfin serve` expose. What is left here is
//! what only a window has.

mod permissions;

use sharkfin_core::AppState;
use tauri::Manager;

// async so Tauri runs it off the main thread. Cable is ~10 ms; the receiver
// is ~150 ms per exchange and would freeze the window.
#[tauri::command(async)]
fn call(
    state: tauri::State<AppState>,
    method: String,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    sharkfin_core::api::call(&state, &method, params.unwrap_or_default())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Two copies on one keyboard stall the endpoint. A second launch
        // raises the first window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.webview_windows().values().next() {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .manage(AppState::resident())
        .invoke_handler(tauri::generate_handler![
            call,
            permissions::request_input_monitoring,
            permissions::open_input_monitoring_settings,
            permissions::reveal_current_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_crate_carries_one_version() {
        assert_eq!(sharkfin_core::VERSION, env!("CARGO_PKG_VERSION"));
    }
}
