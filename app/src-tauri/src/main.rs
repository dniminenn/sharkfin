// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
// Windows GUI subsystem: no extra console in release. Do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// GUI-subsystem binaries have no console. Attach the parent's so
/// `--version` works from a shell. From Explorer the call fails and
/// nothing is lost.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(windows))]
fn attach_parent_console() {}

/// WebKitGTK DMA-BUF and Nvidia on Wayland: blank window, process gone
/// in under a second (`Gdk-Message: Error 71`). Turning the renderer off
/// is the only known escape. Only where both are present, and never over
/// a choice already made.
#[cfg(target_os = "linux")]
fn disable_dmabuf_renderer() {
    const VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(VAR).is_some() {
        return;
    }
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland");
    // The kernel module, loaded by both the proprietary and the open build.
    let nvidia = std::path::Path::new("/sys/module/nvidia_drm").exists();
    if wayland && nvidia {
        std::env::set_var(VAR, "1");
    }
}

#[cfg(not(target_os = "linux"))]
fn disable_dmabuf_renderer() {}

fn main() {
    // Before the window. `args_os`: `args` panics on non-UTF-8, and a
    // launcher passing one should still open the app.
    if std::env::args_os()
        .skip(1)
        .any(|a| a == "--version" || a == "-V")
    {
        attach_parent_console();
        println!("sharkfin {}", sharkfin_core::registry::build_id());
        return;
    }
    // A word is a command for the shell, not a request for the window.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if sharkfin_cli::wants(&args) {
        attach_parent_console();
        std::process::exit(sharkfin_cli::main(&args));
    }
    disable_dmabuf_renderer();
    sharkfin_lib::run()
}
