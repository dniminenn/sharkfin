// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! Every operation by name: JSON in, JSON out.
//!
//! This table is the whole interface. The window calls it, the command line
//! calls it, and `sharkfin serve` puts it on a pipe for a program in any
//! language. Nothing reaches a board another way, so nothing the window can
//! do is closed to anyone else, and no caller gets around a gate.
//!
//! Parameters are one JSON object, keys in camelCase. A result is whatever
//! the function returns, serialised; an error is a sentence for a person.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::board::{self, Host, State};
use crate::protocol::hall;
use crate::protocol::{KbOptions, LedParam, Macro, SledParam, SleepTimes};
use crate::session::OwnerRecord;

/// What a method does to the board, which is what its pacing follows from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Sends nothing. Most of these change what this session allows, so
    /// they only mean something to a program that stays open.
    Local,
    /// Asks the board and changes nothing.
    Read,
    /// One setting. It lands in the board's flash and wants a second of
    /// quiet after it.
    Write,
    /// A batch into flash. Ten seconds apart.
    Flash,
}

/// One entry of the table.
#[derive(Clone, Copy, Debug)]
pub struct Method {
    pub name: &'static str,
    pub kind: Kind,
    /// Parameter names and types as the code spells them. A caller wants
    /// [`Method::params`].
    args: &'static [(&'static str, &'static str)],
    returns: &'static str,
    pub about: &'static str,
}

impl Method {
    /// Parameter names as a caller writes them, with what each holds.
    pub fn params(&self) -> Vec<(String, String)> {
        self.args
            .iter()
            .map(|(n, t)| (camel(n), shape(t)))
            .collect()
    }

    /// What the result holds.
    pub fn result(&self) -> String {
        shape(self.returns)
    }
}

/// A Rust type as someone writing JSON would call it. Anything not listed
/// is an object, named as the reference names it.
fn shape(ty: &str) -> String {
    let ty: String = ty.split_whitespace().collect();
    if let Some(inner) = ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
        return format!("{} or null", shape(inner));
    }
    if let Some(inner) = ty.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) {
        return match shape(inner).as_str() {
            "number" => "array of numbers".into(),
            other => format!("array of {other}"),
        };
    }
    match ty.as_str() {
        "u8" | "u16" | "usize" => "number".into(),
        "bool" => "boolean".into(),
        "String" => "string".into(),
        "()" => "null".into(),
        "[u8;4]" => "array of 4 numbers".into(),
        path => path.rsplit("::").next().unwrap_or(path).to_string(),
    }
}

/// `fn_layer` to `fnLayer`: the spelling the window has always sent.
fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut up = false;
    for c in name.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

struct Args {
    method: &'static str,
    map: Map<String, Value>,
}

impl Args {
    fn new(method: &'static str, params: Value) -> Result<Self, String> {
        match params {
            Value::Object(map) => Ok(Self { method, map }),
            Value::Null => Ok(Self {
                method,
                map: Map::new(),
            }),
            _ => Err(format!(
                "{method}: parameters are one JSON object, like {{\"name\": value}}"
            )),
        }
    }

    /// A missing key is null, so an `Option` parameter may be left out.
    fn take<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, String> {
        let key = camel(name);
        let value = self.map.remove(&key).unwrap_or(Value::Null);
        let missing = value.is_null();
        serde_json::from_value(value).map_err(|e| {
            if missing {
                format!("{}: {key} is missing", self.method)
            } else {
                format!("{}: {key} is not what it takes ({e})", self.method)
            }
        })
    }

    /// A key nothing took is a misspelling, and a misspelt optional
    /// parameter would otherwise be silently dropped.
    fn done(self) -> Result<(), String> {
        match self.map.keys().next() {
            Some(extra) => Err(format!("{}: there is no parameter {extra}", self.method)),
            None => Ok(()),
        }
    }
}

/// What `dispatch` says of parameters given to a method that takes none.
pub fn takes_nothing(method: &'static str, params: Value) -> Result<(), String> {
    Args::new(method, params)?.done()
}

fn value<T: Serialize>(result: Result<T, String>) -> Result<Value, String> {
    serde_json::to_value(result?).map_err(|e| e.to_string())
}

macro_rules! methods {
    ($(
        $(#[doc = $about:literal])+
        $kind:ident $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty;
    )*) => {
        /// The table, in the order the documentation lists it.
        pub const METHODS: &[Method] = &[$(
            Method {
                name: stringify!($name),
                kind: Kind::$kind,
                args: &[$((stringify!($arg), stringify!($ty))),*],
                returns: stringify!($ret),
                about: concat!($($about),+),
            },
        )*];

        /// Runs one method on `state`. `params` is a JSON object or null.
        /// A desktop program wants [`call`], which waits for it.
        pub async fn dispatch<H: Host>(
            state: &State<H>,
            method: &str,
            params: Value,
        ) -> Result<Value, String> {
            match method {
                $(stringify!($name) => {
                    #[allow(unused_mut)]
                    let mut args = Args::new(stringify!($name), params)?;
                    $(let $arg: $ty = args.take(stringify!($arg))?;)*
                    args.done()?;
                    // `scan` is what adopts a board, and that waits for
                    // every call in flight.
                    let _call = (stringify!($name) != "scan").then(|| state.enter());
                    value::<$ret>(board::$name(state $(, $arg)*).await)
                })*
                other => Err(format!("there is no method called {other}")),
            }
        }
    };
}

methods! {
    /// Finds the keyboard, opens it and says what it is. Call it first, and
    /// again whenever a call fails: it is also how a replug is noticed.
    Read scan() -> board::ScanResult;
    /// The version and commit of this build.
    Local build_id() -> String;
    /// Allows changes to a board that is not in the registry, for this
    /// session. The owner has to have agreed.
    Local allow_unregistered() -> ();
    /// Applies the owner's Setup answers for this session.
    Local apply_owner_record(record: OwnerRecord) -> ();
    /// Opens one key slot for a switch trial, or closes it with null.
    Local set_switch_trial(slot: Option<u8>) -> ();
    /// Says this board reads rainbow and fixed colour the other way round,
    /// for this session.
    Local set_led_flags_swapped(swapped: bool) -> ();
    /// The effects, directions and ranges this board's lighting takes.
    Local light_options() -> crate::lighting::Lights;

    /// The lighting now.
    Read get_led_param() -> LedParam;
    /// Sets the lighting. Nothing is checked against `light_options`.
    Write set_led_param(param: LedParam) -> ();
    /// Sets the edge lighting, on a board that has it.
    Write set_side_light(param: SledParam) -> ();
    /// Paints every key: 384 bytes, 128 slots of red, green, blue.
    /// `activate` switches the board to the mode that shows it.
    Flash write_per_key(colors: Vec<u8>, activate: bool) -> ();

    /// The active profile, counted from 0.
    Read get_profile() -> u8;
    /// Switches profile, counted from 0, and confirms the board took it. Refused past the board's count.
    Write set_profile(profile: u8) -> ();

    /// A profile's base layer: 512 bytes, four per key slot.
    Read read_keymap(profile: u8) -> Vec<u8>;
    /// One sub-layer of a profile, on boards that have them.
    Read read_keymap_layer(profile: u8, sublayer: u8) -> Vec<u8>;
    /// An Fn layer.
    Read read_fn_keymap(layer: u8) -> Vec<u8>;
    /// Sets one key. On a yc500 board a base-layer key has to be on the profile the keyboard is on: switch first. True when the board needed its whole layer rewritten.
    Write set_key(profile: u8, slot: u8, value: [u8; 4], fn_layer: bool) -> bool;
    /// Sets one key on a sub-layer, under the same rule. True when the board needed its whole layer rewritten.
    Write set_key_layer(profile: u8, sublayer: u8, slot: u8, value: [u8; 4], fn_layer: bool) -> bool;

    /// Debounce, sleep times, options, firmware revision and edge lighting.
    Read get_settings() -> crate::session::DeviceSettings;
    /// Sets debounce, 1 to 10.
    Write set_debounce(value: u8) -> ();
    /// Sets the sleep times.
    Write set_sleep(sleep: SleepTimes) -> ();
    /// Sets the option switches: Windows-key lock, WASD swap and the rest.
    Write set_options(options: KbOptions) -> ();
    /// Turns host-OS detection on or off.
    Write set_auto_os(enabled: bool) -> ();
    /// Sets the clock of a board with a display.
    Write set_clock(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> ();
    /// Puts the board back as it shipped. By cable only.
    Flash factory_reset() -> ();

    /// The display's firmware version, or null with no display.
    Read get_screen_version() -> Option<u16>;
    /// Sends one picture to the display: RGB bytes at the display's size.
    Flash write_screen_image(rgb: Vec<u8>, slot: u8) -> ();
    /// Sends an animation to the display: `frames` pictures end to end.
    Flash write_screen_animation(rgb: Vec<u8>, frames: usize, delay: u8) -> ();
    /// Erases every picture and the animation the display stores. About a minute. By cable only.
    Flash clear_screen() -> ();

    /// A macro slot's events.
    Read read_macro(slot: u8) -> Macro;
    /// Stores a macro in a slot.
    Flash write_macro(slot: u8, data: Macro) -> ();

    /// Every key's magnetic switch settings.
    Read get_switches() -> hall::SwitchSettings;
    /// Sets one key's switch settings.
    Write set_switch_key(key: hall::KeySwitch) -> ();
    /// Sets several keys' switch settings.
    Write set_switch_keys(keys: Vec<hall::KeySwitch>) -> ();
    /// Sets every key's switch settings from one.
    Write set_switches_all(key: hall::KeySwitch, modes: Vec<u8>, switch_type: Option<u8>) -> ();
    /// The active switch preset, or null.
    Read get_switch_preset() -> Option<u8>;
    /// Picks a switch preset.
    Write set_switch_preset(preset: u8) -> ();
    /// Sets the one board-wide switch record, on boards with no columns.
    Write set_switches_global(key: hall::KeySwitch, all: bool) -> ();
    /// Turns the live key-travel stream on or off.
    Write travel_stream(on: bool) -> ();
    /// The latest travel of every key while the stream is on.
    Read travel_read() -> Vec<u16>;

    /// Saves keys, settings and lighting to a file.
    Read export_config(path: String) -> String;
    /// The same, as the file's contents.
    Read export_text() -> String;
    /// Restores a file made by `export_config` on the same model of board. On a yc500 board the keys of profiles the keyboard is not on are left, and the answer names them.
    Flash import_config(path: String) -> String;
    /// Restores from the contents of such a file.
    Flash import_text(text: String) -> String;
    /// The read-only report a board's owner pastes into an issue. `path`
    /// reaches a found board the registry does not know.
    Read contribution_bundle(path: Option<String>) -> String;
}

#[cfg(not(target_arch = "wasm32"))]
pub use crate::desktop::call;

/// The table entry for `name`.
pub fn method(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppState;
    use serde_json::json;

    #[test]
    fn names_are_spelt_the_way_the_window_sends_them() {
        assert_eq!(camel("fn_layer"), "fnLayer");
        assert_eq!(camel("switch_type"), "switchType");
        assert_eq!(camel("slot"), "slot");
        let m = method("set_key_layer").unwrap();
        let names: Vec<String> = m.params().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["profile", "sublayer", "slot", "value", "fnLayer"]);
    }

    #[test]
    fn types_read_as_json() {
        assert_eq!(shape("u8"), "number");
        assert_eq!(shape("Option < u8 >"), "number or null");
        assert_eq!(shape("Vec < u8 >"), "array of numbers");
        assert_eq!(shape("Vec < hall :: KeySwitch >"), "array of KeySwitch");
        assert_eq!(shape("[u8 ; 4]"), "array of 4 numbers");
        assert_eq!(shape("crate :: lighting :: Lights"), "Lights");
        assert_eq!(method("get_profile").unwrap().result(), "number");
        assert_eq!(method("set_profile").unwrap().result(), "null");
    }

    #[test]
    fn every_method_is_listed_once_and_described() {
        let mut names: Vec<&str> = METHODS.iter().map(|m| m.name).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        for m in METHODS {
            assert!(!m.about.trim().is_empty(), "{}", m.name);
            assert!(!m.about.contains('\u{2014}'), "{}", m.name);
        }
    }

    #[test]
    fn a_call_with_no_board_gets_as_far_as_the_board() {
        let state = AppState::default();
        assert_eq!(
            call(&state, "get_led_param", Value::Null).unwrap_err(),
            "no device connected"
        );
        assert_eq!(
            call(&state, "set_profile", json!({ "profile": 1 })).unwrap_err(),
            "no device connected"
        );
        assert!(call(&state, "build_id", json!({})).unwrap().is_string());
    }

    #[test]
    fn wrong_calls_are_refused_before_anything_is_sent() {
        let state = AppState::default();
        let err = |m: &str, p: Value| call(&state, m, p).unwrap_err();
        assert_eq!(
            err("lighting", json!({})),
            "there is no method called lighting"
        );
        assert_eq!(
            err("set_profile", json!({})),
            "set_profile: profile is missing"
        );
        assert!(err("set_profile", json!({ "profile": "two" }))
            .starts_with("set_profile: profile is not what it takes"));
        assert_eq!(
            err("set_profile", json!({ "profile": 1, "profle": 2 })),
            "set_profile: there is no parameter profle"
        );
        assert_eq!(
            err(
                "set_key",
                json!({ "profile": 0, "slot": 1, "value": [0, 0, 4, 0], "fn_layer": false })
            ),
            "set_key: fnLayer is missing"
        );
        assert!(err("get_profile", json!([1])).contains("one JSON object"));
        // An optional parameter may be left out.
        assert_eq!(err("set_switch_trial", json!({})), "no device connected");
    }
}
