// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything sharkfin knows about a ROYUAN keyboard, with no window in it.
//!
//! | Module | |
//! |---|---|
//! | [`api`] | every operation by name, JSON in and JSON out: what the window, the command line and `sharkfin serve` all call |
//! | [`board`] | the same operations as functions, with the gates and the pacing, for any build |
//! | [`desktop`] | what only a desktop program has: device discovery, files, the lock |
//! | [`lighting`] | what a board's lighting takes, and whether a change fits it |
//! | [`claim`] | one sharkfin program on a keyboard at a time |
//! | [`registry`], [`derive`] | which board this is, and what it supports |
//! | [`session`] | what a connected board lets its owner do |
//! | [`ops`], [`wire`], [`protocol`] | the conversations, the exchanges and the packets |
//! | [`hid`] | the desktop transport |
//!
//! A program built on this goes through [`api::call`] or [`board`], never
//! through [`hid`] directly: the gates and the pacing live above it.

pub mod api;
pub mod board;
#[cfg(not(target_arch = "wasm32"))]
pub mod claim;
pub mod derive;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
#[cfg(not(target_arch = "wasm32"))]
pub mod dev;
#[cfg(not(target_arch = "wasm32"))]
pub mod hid;
pub mod lighting;
pub mod ops;
pub mod permissions;
pub mod protocol;
pub mod registry;
pub mod session;
pub mod wire;

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::AppState;

/// The version every crate in this repository carries.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
