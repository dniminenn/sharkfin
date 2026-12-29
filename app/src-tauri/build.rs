// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later

// Keep in step with src-web/build.rs. Both crates report the same build id in
// data bundles, and src-web compiles registry.rs by path instead of linking
// this crate, so it needs its own copy.
fn main() {
    tauri_build::build()
}
