// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! What only a program on the desktop has: hidapi, files, and the lock
//! against other sharkfin programs. The operations themselves are `board.rs`
//! and are shared with the browser build.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::board::{probe, DiscoveredUnknown, Found, Host, Probe, ScanResult, State};
use crate::hid::{self, HidError, Link, Transport};
use crate::wire::block_on;

/// How long a successful exchange vouches for the connection. `scan` answers
/// from cache inside this window. Frontend polls; another identify per poll
/// stalls the endpoint.
const LIVENESS_TTL: Duration = Duration::from_secs(20);

/// The desktop build's [`Host`].
pub struct Desktop;

/// The state of one desktop program: the window, `sharkfin serve`, or one
/// command.
pub type AppState = State<Desktop>;

#[derive(Default)]
pub struct Extra {
    api: Option<hidapi::HidApi>,
    /// Readers on the board's vendor input collections while the `0x1B`
    /// travel stream is on. Cleared with the handle.
    travel: Option<hid::TravelStream>,
    /// Set for a program that stays: the window, or `sharkfin serve`.
    resident: bool,
    /// A resident's hold on the keyboard against other sharkfin programs
    /// (`claim.rs`). Taken at the first scan and kept.
    claim: Option<crate::claim::App>,
}

impl Extra {
    fn api(&mut self) -> Result<&hidapi::HidApi, String> {
        if self.api.is_none() {
            self.api = Some(hidapi::HidApi::new().map_err(|e| e.to_string())?);
        } else if let Some(api) = self.api.as_mut() {
            api.refresh_devices().map_err(|e| e.to_string())?;
        }
        Ok(self.api.as_ref().unwrap())
    }
}

impl State<Desktop> {
    /// For a program that stays open: the window, or `sharkfin serve`. It
    /// takes the keyboard at its first scan and keeps it until it exits. The
    /// default state is for one command, which holds a turn instead
    /// (`claim::cli`).
    pub fn resident() -> Self {
        let state = Self::default();
        state.inner.lock().extra.resident = true;
        state
    }

    /// False while another sharkfin program has the keyboard.
    fn claim(&self) -> bool {
        let mut inner = self.inner.lock();
        let extra = &mut inner.extra;
        if !extra.resident || extra.claim.is_some() {
            return true;
        }
        match crate::claim::app() {
            crate::claim::AppClaim::Held(held) => {
                extra.claim = Some(held);
                true
            }
            crate::claim::AppClaim::Busy => false,
            crate::claim::AppClaim::Unavailable => true,
        }
    }
}

fn found(d: &hid::DiscoveredDevice) -> Found {
    Found {
        path: d.path.clone(),
        vendor_id: d.vendor_id,
        product_id: d.product_id,
        product: d.product.clone(),
        usage: d.usage,
    }
}

impl Host for Desktop {
    type Link = Transport;
    type Extra = Extra;

    fn now() -> Duration {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed()
    }

    // Nothing else runs on this thread, so waiting is sleeping. Each caller
    // drives its own operation to the end with `block_on`.
    async fn sleep(d: Duration) {
        std::thread::sleep(d);
    }

    fn wire_trace() -> String {
        hid::wire_trace()
    }

    fn closed(extra: &mut Extra) {
        extra.travel = None;
    }

    // Writes are spaced inside a program. The quiet after its last one is
    // owed by whoever talks to the keyboard next, so it goes where the next
    // program reads it, from a program that stays and from one command
    // alike.
    fn owes(_: &mut Extra, quiet: Option<Duration>) {
        match quiet {
            None => crate::claim::writing(),
            Some(quiet) => crate::claim::owe(quiet),
        }
    }

    async fn scan(state: &State<Self>) -> Result<ScanResult, String> {
        let input_monitoring = crate::permissions::input_monitoring();
        let result =
            |connected, unknown, open_failed, stalled, busy, keyboard_offline| ScanResult {
                connected,
                unknown,
                open_failed,
                input_monitoring,
                stalled,
                busy,
                keyboard_offline,
            };
        if !state.claim() {
            return Ok(result(None, vec![], false, false, true, false));
        }
        let mut turn = state.turn().await;

        let fresh = {
            let inner = state.inner.lock();
            inner
                .open
                .as_ref()
                .map(|o| Self::now().saturating_sub(o.last_ok) < LIVENESS_TTL)
        };
        if let Some(fresh) = fresh {
            let alive = match turn.link() {
                Some(_) if fresh => true,
                Some(t) => t.identify().is_ok(),
                None => false,
            };
            if alive {
                // The receiver answers this itself, so it costs the keyboard
                // nothing; the number drifts while the board charges.
                let battery = match turn.link() {
                    Some(t) if t.link() == Link::Receiver => {
                        Some(crate::board::receiver_battery(t).await)
                    }
                    _ => None,
                };
                if let Some(open) = state.inner.lock().open.as_mut() {
                    if !fresh {
                        open.last_ok = Self::now();
                    }
                    if let Some(battery) = battery {
                        open.battery = battery;
                    }
                }
                return Ok(result(
                    state.connected(),
                    vec![],
                    false,
                    false,
                    false,
                    false,
                ));
            }
            turn.discard();
        }

        let discovered = {
            let mut inner = state.inner.lock();
            let api = inner.extra.api()?;
            hid::discover(api)
        };

        if state.stalled() {
            // Reopen does not recover a stall; extra traffic pins it. Wait for
            // the device to leave the bus (a replug).
            if discovered.is_empty() {
                state.clear_stall();
            } else {
                return Ok(result(None, vec![], false, true, false, false));
            }
        }

        let mut unknown = Vec::new();
        let mut connected = None;
        let mut open_failed = false;
        let mut keyboard_offline = false;
        for d in discovered {
            let opened = {
                let inner = state.inner.lock();
                Transport::open(inner.extra.api.as_ref().unwrap(), &d.path)
            };
            let transport = match opened {
                Ok(t) => t,
                Err(e) => {
                    log::warn!("open {} failed: {e}", d.path);
                    open_failed = true;
                    continue;
                }
            };
            let unlisted = |device_id| DiscoveredUnknown {
                path: d.path.clone(),
                product_id: d.product_id,
                product: d.product.clone(),
                device_id,
            };
            match probe(&transport, &found(&d)).await {
                Ok(Probe::Board {
                    spec,
                    battery,
                    revision,
                }) => {
                    let adopted = state
                        .adopt(turn, found(&d), transport, *spec, battery, revision)
                        .await;
                    connected = match adopted {
                        Ok(connected) => Some(connected),
                        // A call stalled the board while this waited for it.
                        Err(_) if state.stalled() => {
                            return Ok(result(None, vec![], false, true, false, false))
                        }
                        Err(why) => return Err(why),
                    };
                    break;
                }
                Ok(Probe::Unlisted(id)) => unknown.push(unlisted(Some(id))),
                Err(HidError::KeyboardOffline) => keyboard_offline = true,
                Err(_) => unknown.push(unlisted(None)),
            }
        }

        Ok(result(
            connected,
            unknown,
            open_failed,
            false,
            false,
            keyboard_offline,
        ))
    }

    fn open_unlisted(state: &State<Self>, path: &str) -> Result<(Found, Transport), String> {
        // Reached without a scan too, and the board may be another
        // program's.
        if !state.claim() {
            return Err(crate::claim::HELD.into());
        }
        let mut inner = state.inner.lock();
        let api = inner.extra.api()?;
        let d = hid::discover(api)
            .into_iter()
            .find(|d| d.path == path)
            .ok_or("that keyboard is no longer there")?;
        let t = Transport::open(api, path).map_err(|e| e.to_string())?;
        Ok((found(&d), t))
    }

    fn travel_readers(state: &State<Self>, usb: Option<(u16, u16)>) -> Result<(), String> {
        let mut inner = state.inner.lock();
        let Some((vid, pid)) = usb else {
            inner.extra.travel = None;
            return Ok(());
        };
        let api = inner.extra.api()?;
        let stream = hid::TravelStream::start(api, vid, pid).map_err(|e| e.to_string())?;
        inner.extra.travel = Some(stream);
        Ok(())
    }

    fn travel_snapshot(state: &State<Self>) -> Result<Vec<u16>, String> {
        let inner = state.inner.lock();
        inner
            .extra
            .travel
            .as_ref()
            .map(|s| s.snapshot())
            .ok_or_else(|| "live travel is off".to_string())
    }

    fn save(path: &str, text: &str) -> Result<(), String> {
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    fn load(path: &str) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }
}

/// Runs one method on `state` and waits for it. `params` is a JSON object or
/// null. This is `api::dispatch`, driven to the end on the calling thread.
pub fn call(
    state: &AppState,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    block_on(crate::api::dispatch(state, method, params))
}
