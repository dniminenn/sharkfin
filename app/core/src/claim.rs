// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! One process talks to a keyboard at a time.
//!
//! Two on one board stall its endpoint. The window and the command line
//! agree through two lock files, which the system releases when their
//! holder exits however it exits:
//!
//! | File | Window | Command |
//! |---|---|---|
//! | `sharkfin.lock` | exclusive, for as long as it runs | shared, for one command |
//! | `sharkfin-cli.lock` | not taken | exclusive, for one command |
//!
//! So a command refuses while the window is open, the window waits out a
//! command, and commands run one after another. Nothing is ever written to
//! either file: the second one's modification time carries the quiet the
//! last write still needs, whichever program made it. A write under way
//! stamps a time no quiet reaches, and a program killed in one leaves that
//! behind: the next to look waits the longest quiet there is.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// No write asks for a longer quiet, and a clock that jumped is not obeyed
/// past this.
pub const MAX_QUIET: Duration = Duration::from_secs(15);

/// Stamped while a write is under way. Further ahead than any quiet.
const UNDER_WAY: Duration = Duration::from_secs(3600);

/// What a caller is told when another program has the keyboard.
pub const HELD: &str = "Another sharkfin program has the keyboard. Close it first.";

const APP_LOCK: &str = "sharkfin.lock";
const CLI_LOCK: &str = "sharkfin-cli.lock";

/// A per-user directory that does not outlive the session where there is
/// one. The temp directory is per-user on Windows and macOS; elsewhere the
/// name carries the user.
fn path(name: &str) -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir).join(name);
    }
    let dir = std::env::temp_dir();
    if cfg!(any(windows, target_os = "macos")) {
        return dir.join(name);
    }
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_default();
    let user: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    dir.join(format!("{user}-{name}"))
}

fn open(name: &str) -> std::io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path(name))
}

/// The window's hold on the keyboard. Dropping it lets commands run.
pub struct App(#[allow(dead_code)] File);

pub enum AppClaim {
    Held(App),
    /// A command is running, or the quiet after its write is. Either ends
    /// within seconds; ask again.
    Busy,
    /// No lock file could be made. Nothing to agree through, so nothing
    /// is refused.
    Unavailable,
}

pub fn app() -> AppClaim {
    let Ok(file) = open(APP_LOCK) else {
        return AppClaim::Unavailable;
    };
    match file.try_lock() {
        // A command that has ended can still be owed its quiet.
        Ok(()) if !owed(SystemTime::now()).is_zero() => AppClaim::Busy,
        Ok(()) => AppClaim::Held(App(file)),
        Err(TryLockError::WouldBlock) => AppClaim::Busy,
        Err(TryLockError::Error(_)) => AppClaim::Unavailable,
    }
}

/// One command's turn. Dropping it lets the next command, or the window, in.
pub struct Cli {
    _shared: Option<File>,
    _turn: Option<File>,
}

/// The window is open.
#[derive(Debug)]
pub struct AppOpen;

/// Waits for any running command, then for the quiet its write asked for.
pub fn cli() -> Result<Cli, AppOpen> {
    let shared = match open(APP_LOCK) {
        Ok(file) => match file.try_lock_shared() {
            Ok(()) => Some(file),
            Err(TryLockError::WouldBlock) => return Err(AppOpen),
            Err(TryLockError::Error(_)) => None,
        },
        Err(_) => None,
    };
    let turn = open(CLI_LOCK).ok().filter(|f| f.lock().is_ok());
    let claim = Cli {
        _shared: shared,
        _turn: turn,
    };
    std::thread::sleep(owed(SystemTime::now()));
    Ok(claim)
}

/// A write is about to start. Whatever ends the program, the next one
/// waits. The core says this for every write (`Host::owes`).
pub fn writing() {
    stamp(SystemTime::now() + UNDER_WAY);
}

/// The write ended: the next program starts no sooner than `quiet` from
/// now.
pub fn owe(quiet: Duration) {
    stamp(SystemTime::now() + quiet.min(MAX_QUIET));
}

fn stamp(until: SystemTime) {
    if let Ok(f) = open(CLI_LOCK) {
        let _ = f.set_modified(until);
    }
}

/// The quiet the last write still needs, whoever asks. Asked only by a
/// program that holds a lock the writer would have held, so a write found
/// under way is one that was cut off.
fn owed(now: SystemTime) -> Duration {
    let Ok(until) = std::fs::metadata(path(CLI_LOCK)).and_then(|m| m.modified()) else {
        return Duration::ZERO;
    };
    quiet_left(until, now).unwrap_or_else(|| {
        // Counted once, from now: every later look sees an ordinary quiet.
        stamp(now + MAX_QUIET);
        MAX_QUIET
    })
}

/// What is left of a quiet. `None` past the longest one: a write cut off
/// under way, or a clock that jumped.
fn quiet_left(until: SystemTime, now: SystemTime) -> Option<Duration> {
    let left = until.duration_since(now).unwrap_or_default();
    (left <= MAX_QUIET).then_some(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_in_the_past_is_nothing_and_a_write_under_way_is_not_a_quiet() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        assert_eq!(
            quiet_left(now - Duration::from_secs(5), now),
            Some(Duration::ZERO)
        );
        assert_eq!(
            quiet_left(now + Duration::from_millis(700), now),
            Some(Duration::from_millis(700))
        );
        assert_eq!(quiet_left(now + MAX_QUIET, now), Some(MAX_QUIET));
        assert_eq!(quiet_left(now + UNDER_WAY, now), None);
    }
}
