// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! The console program. The window's own program takes the same commands;
//! this one has no window in it, so it is what a shell on Windows wants and
//! what a machine with no display can build.

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        std::process::exit(sharkfin_cli::main(&["help".into()]));
    }
    if args[0] == "--version" || args[0] == "-V" {
        println!("sharkfin {}", sharkfin_core::registry::build_id());
        return;
    }
    std::process::exit(sharkfin_cli::main(&args));
}
