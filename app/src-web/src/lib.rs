// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! Browser build. The operations, their gates and their pacing are the
//! core's, the same code the desktop app runs. This file is what only a
//! browser has: WebHID as the transport, and a page that hands over the
//! device its owner picked.

use std::time::Duration;

use sharkfin_core::api;
use sharkfin_core::board::{self, Found, Host, Probe, ScanResult, State, STALL_MESSAGE};
use sharkfin_core::protocol::{REPORT_LEN, USAGE_PAGE};
use sharkfin_core::registry;
use sharkfin_core::wire::{self, Node, WireError};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

// ---------------------------------------------------------------------------
// JS interop

#[wasm_bindgen(inline_js = "
export function js_sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
export function js_now() { return performance.now(); }
")]
extern "C" {
    fn js_sleep(ms: f64) -> js_sys::Promise;
    fn js_now() -> f64;
}

async fn sleep_ms(ms: f64) {
    if ms > 0.0 {
        let _ = JsFuture::from(js_sleep(ms)).await;
    }
}

#[wasm_bindgen]
extern "C" {
    /// A WebHID HIDDevice, selected and permission-granted on the JS side.
    #[wasm_bindgen(js_name = HIDDevice)]
    pub type JsHidDevice;

    #[wasm_bindgen(method, getter)]
    fn opened(this: &JsHidDevice) -> bool;
    #[wasm_bindgen(method, getter, js_name = productName)]
    fn product_name(this: &JsHidDevice) -> String;
    #[wasm_bindgen(method, getter, js_name = productId)]
    fn product_id(this: &JsHidDevice) -> u16;
    #[wasm_bindgen(method, getter, js_name = vendorId)]
    fn vendor_id(this: &JsHidDevice) -> u16;
    #[wasm_bindgen(method, getter)]
    fn collections(this: &JsHidDevice) -> js_sys::Array;
    #[wasm_bindgen(method)]
    fn open(this: &JsHidDevice) -> js_sys::Promise;
    #[wasm_bindgen(method, js_name = sendFeatureReport)]
    fn send_feature_report(
        this: &JsHidDevice,
        report_id: u8,
        data: &js_sys::Uint8Array,
    ) -> js_sys::Promise;
    #[wasm_bindgen(method, js_name = receiveFeatureReport)]
    fn receive_feature_report(this: &JsHidDevice, report_id: u8) -> js_sys::Promise;
}

fn js_err_text(e: JsValue) -> String {
    e.as_string()
        .or_else(|| {
            js_sys::Reflect::get(&e, &"message".into())
                .ok()
                .and_then(|m| m.as_string())
        })
        .unwrap_or_else(|| "unknown WebHID error".into())
}

// ---------------------------------------------------------------------------
// Transport: WebHID feature reports, paced to the floor `wire.rs` sets

const MIN_WRITE_GAP_MS: f64 = wire::MIN_WRITE_GAP as f64;

pub struct Transport {
    dev: JsHidDevice,
    last_write: std::cell::Cell<f64>,
    /// Set once identify has succeeded through the receiver's relay; every
    /// send and read then goes through the select/release handshake.
    relay: std::cell::Cell<bool>,
    /// The receiver keeps its relay target until told otherwise.
    selected: std::cell::Cell<bool>,
}

impl Transport {
    fn new(dev: JsHidDevice) -> Self {
        Self {
            dev,
            last_write: std::cell::Cell::new(js_now() - MIN_WRITE_GAP_MS),
            relay: std::cell::Cell::new(false),
            selected: std::cell::Cell::new(false),
        }
    }

    async fn pace(&self) {
        let since = js_now() - self.last_write.get();
        if since < MIN_WRITE_GAP_MS {
            sleep_ms(MIN_WRITE_GAP_MS - since).await;
        }
        self.last_write.set(js_now());
    }
}

impl Node for Transport {
    fn relay(&self) -> bool {
        self.relay.get()
    }

    fn set_relay(&self, on: bool) {
        self.relay.set(on);
    }

    fn selected(&self) -> bool {
        self.selected.get()
    }

    fn set_selected(&self, on: bool) {
        self.selected.set(on);
    }

    fn now_ms(&self) -> f64 {
        js_now()
    }

    async fn sleep_ms(&self, ms: u64) {
        sleep_ms(ms as f64).await;
    }

    /// One feature report to whatever is on the other end of the node: the
    /// keyboard by cable, or the receiver itself.
    async fn raw_send(&self, buf: &[u8; REPORT_LEN]) -> Result<(), WireError> {
        self.pace().await;
        let arr = js_sys::Uint8Array::new_with_length(REPORT_LEN as u32);
        arr.copy_from(buf);
        JsFuture::from(self.dev.send_feature_report(0, &arr))
            .await
            .map(|_| ())
            .map_err(|e| WireError::Stall(js_err_text(e)))
    }

    async fn raw_read(&self) -> Result<[u8; REPORT_LEN], WireError> {
        let dv = JsFuture::from(self.dev.receive_feature_report(0))
            .await
            .map_err(|e| WireError::Stall(js_err_text(e)))?;
        let dv: js_sys::DataView = dv.unchecked_into();
        let n = dv.byte_length();
        if n < 8 {
            return Err(WireError::ShortRead(n));
        }
        let mut wire = vec![0u8; n];
        for (i, b) in wire.iter_mut().enumerate() {
            *b = dv.get_uint8(i);
        }
        let mut out = [0u8; REPORT_LEN];
        // Some platforms keep the report-ID byte, as on the desktop.
        if wire[0] == 0 && n == REPORT_LEN + 1 {
            out.copy_from_slice(&wire[1..]);
        } else {
            let take = n.min(REPORT_LEN);
            out[..take].copy_from_slice(&wire[..take]);
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// The browser as a host for the core

pub struct Web;

impl Host for Web {
    type Link = Transport;
    type Extra = ();
    const BUNDLE_TAG: &'static str = " (web)";

    fn now() -> Duration {
        Duration::from_secs_f64(js_now().max(0.0) / 1000.0)
    }

    async fn sleep(d: Duration) {
        sleep_ms(d.as_secs_f64() * 1000.0).await;
    }

    /// The page owns the device list: it asks this for the session's board
    /// and, when there is none, hands granted devices to `connect`.
    async fn scan(state: &State<Self>) -> Result<ScanResult, String> {
        Ok(ScanResult {
            connected: state.connected(),
            unknown: vec![],
            open_failed: false,
            input_monitoring: None,
            stalled: state.stalled(),
            busy: false,
            keyboard_offline: false,
        })
    }

    fn open_unlisted(_: &State<Self>, _: &str) -> Result<(Found, Transport), String> {
        Err("the page hands over the device for this".into())
    }

    /// The page holds the device and listens for the reports itself.
    fn travel_readers(_: &State<Self>, _: Option<(u16, u16)>) -> Result<(), String> {
        Ok(())
    }

    fn travel_snapshot(_: &State<Self>) -> Result<Vec<u16>, String> {
        Err("the page reads travel reports itself".into())
    }

    fn save(_: &str, _: &str) -> Result<(), String> {
        Err("a page has no files: use export_text".into())
    }

    fn load(_: &str) -> Result<String, String> {
        Err("a page has no files: use import_text".into())
    }
}

thread_local! {
    // One board, like the desktop app. Leaked so a call can hold it across
    // an await; there is one per page and it lives as long as the page.
    static STATE: &'static State<Web> = Box::leak(Box::new(State::default()));
}

fn state() -> &'static State<Web> {
    STATE.with(|s| *s)
}

/// The usage the device's vendor-page collection reports, 0 when none.
fn vendor_usage(device: &JsHidDevice) -> u16 {
    for c in device.collections().iter() {
        let get = |k: &str| {
            js_sys::Reflect::get(&c, &JsValue::from_str(k))
                .ok()
                .and_then(|v| v.as_f64())
        };
        if get("usagePage") == Some(f64::from(USAGE_PAGE)) {
            if let Some(u) = get("usage") {
                return u as u16;
            }
        }
    }
    0
}

fn found(device: &JsHidDevice) -> Found {
    Found {
        path: "webhid".into(),
        vendor_id: device.vendor_id(),
        product_id: device.product_id(),
        product: device.product_name(),
        usage: vendor_usage(device),
    }
}

fn json<T: serde::Serialize>(v: &T) -> Result<JsValue, JsValue> {
    serde_json::to_string(v)
        .map(JsValue::from)
        .map_err(|e| JsValue::from(e.to_string()))
}

// ---------------------------------------------------------------------------
// What the page calls

/// One method of the table, by name: the same table the desktop app, the
/// command line and `sharkfin serve` call. Parameters and result are JSON.
#[wasm_bindgen]
pub async fn call(method: String, params: String) -> Result<JsValue, JsValue> {
    let params = if params.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(&params).map_err(|e| JsValue::from(e.to_string()))?
    };
    let result = api::dispatch(state(), &method, params)
        .await
        .map_err(JsValue::from)?;
    json(&result)
}

/// The table itself: names, kinds, parameters and results.
#[wasm_bindgen]
pub fn methods() -> Result<JsValue, JsValue> {
    #[derive(serde::Serialize)]
    struct Row {
        name: &'static str,
        kind: api::Kind,
        params: Vec<(String, String)>,
        returns: String,
        about: &'static str,
    }
    let rows: Vec<Row> = api::METHODS
        .iter()
        .map(|m| Row {
            name: m.name,
            kind: m.kind,
            params: m.params(),
            returns: m.result(),
            about: m.about,
        })
        .collect();
    json(&rows)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnectFailure {
    kind: &'static str,
    device_id: Option<u32>,
    message: String,
}

fn connect_err(kind: &'static str, device_id: Option<u32>, message: String) -> JsValue {
    serde_json::to_string(&ConnectFailure {
        kind,
        device_id,
        message,
    })
    .map(JsValue::from)
    .unwrap_or_else(|_| JsValue::from(kind))
}

/// Open and identify a picker-granted device; keeps it as the session board
/// when the registry knows it, or the board's own answers describe it.
#[wasm_bindgen]
pub async fn connect(device: JsHidDevice) -> Result<JsValue, JsValue> {
    let state = state();
    let turn = state.turn().await;
    if state.stalled() {
        return Err(connect_err("stalled", None, STALL_MESSAGE.into()));
    }
    if !device.opened() {
        JsFuture::from(device.open())
            .await
            .map_err(|e| connect_err("openFailed", None, js_err_text(e)))?;
    }
    let found = found(&device);
    let transport = Transport::new(device);
    match board::probe(&transport, &found).await {
        Ok(Probe::Board {
            spec,
            battery,
            revision,
        }) => match state
            .adopt(turn, found, transport, *spec, battery, revision)
            .await
        {
            Ok(connected) => json(&connected),
            Err(why) if state.stalled() => Err(connect_err("stalled", None, why)),
            Err(why) => Err(connect_err("openFailed", None, why)),
        },
        Ok(Probe::Unlisted(id)) => Err(connect_err(
            "unknownId",
            Some(id),
            format!("device id {id} is not in the registry"),
        )),
        Err(WireError::KeyboardOffline) => Err(connect_err(
            "keyboardOffline",
            None,
            WireError::KeyboardOffline.to_string(),
        )),
        Err(e) => Err(connect_err("noHandshake", None, e.to_string())),
    }
}

/// Bundle for a picker-granted board whose identify answer is not in the
/// registry.
#[wasm_bindgen]
pub async fn unknown_bundle(device: JsHidDevice) -> Result<JsValue, JsValue> {
    if !device.opened() {
        JsFuture::from(device.open())
            .await
            .map_err(|e| JsValue::from(js_err_text(e)))?;
    }
    let found = found(&device);
    let transport = Transport::new(device);
    board::unlisted_bundle(state(), &found, &transport)
        .await
        .map(JsValue::from)
        .map_err(JsValue::from)
}

/// Every USB vendor ID the registry knows about. The JS side needs these to
/// build WebHID filters; hardcoding `0x3151` there would hide every board
/// that ships under its brand's own ID.
#[wasm_bindgen]
pub fn vendor_ids() -> Vec<u16> {
    registry::vendor_ids().to_vec()
}

/// The board was unplugged.
#[wasm_bindgen]
pub fn drop_session() {
    state().drop_session();
}

/// The JS side calls this once the stalled board has left the bus, which is
/// what a replug does; the desktop's scan does the same.
#[wasm_bindgen]
pub fn clear_stall() {
    state().clear_stall();
}
