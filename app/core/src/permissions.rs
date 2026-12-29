// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(target_os = "macos")]
const LISTEN_EVENT: u32 = 1;

#[cfg(target_os = "macos")]
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOHIDCheckAccess(request_type: u32) -> u32;
    fn IOHIDRequestAccess(request_type: u32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum InputMonitoringStatus {
    Unknown,
    Denied,
    Granted,
}

#[cfg(any(target_os = "macos", test))]
impl InputMonitoringStatus {
    fn from_access(value: u32) -> Self {
        match value {
            0 => Self::Granted,
            1 => Self::Denied,
            _ => Self::Unknown,
        }
    }
}

/// None on platforms without macOS Input Monitoring. Checking never prompts.
pub fn input_monitoring() -> Option<InputMonitoringStatus> {
    #[cfg(target_os = "macos")]
    // SAFETY: IOKit takes an enum value, with no pointers or ownership.
    return Some(InputMonitoringStatus::from_access(unsafe {
        IOHIDCheckAccess(LISTEN_EVENT)
    }));
    #[cfg(not(target_os = "macos"))]
    None
}

/// Ask macOS for Input Monitoring. A false result can mean the prompt is
/// still pending. False everywhere else.
pub fn request_input_monitoring_access() -> bool {
    #[cfg(target_os = "macos")]
    // SAFETY: macOS owns the consent dialog; the call takes an enum value.
    return unsafe { IOHIDRequestAccess(LISTEN_EVENT) };
    #[cfg(not(target_os = "macos"))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_each_macos_permission_state() {
        for (raw, expected) in [(0, "granted"), (1, "denied"), (2, "unknown")] {
            assert_eq!(
                serde_json::to_value(InputMonitoringStatus::from_access(raw)).unwrap(),
                expected
            );
        }
    }
}
