// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! sharkfin from a shell.
//!
//! Three ways in, one core underneath (`sharkfin-core`):
//!
//! | | For |
//! |---|---|
//! | `info`, `lighting`, `profile`, `export`, `import` | a person at a prompt |
//! | `call METHOD [JSON]`, `methods` | a script: every operation the window has |
//! | `serve` | another program: the same operations over a pipe, one JSON object per line |
//!
//! A command that runs once takes a turn (`claim::cli`) and keeps it until
//! the quiet its write asked for is over, so a loop in a script writes no
//! faster than the window could. `serve` stays, and holds the keyboard the
//! way the window does.

use std::ffi::OsString;
use std::io::{BufRead, Read, Write};

use serde_json::{json, Value};

use sharkfin_core::api::{self, Kind};
use sharkfin_core::board::{self, ConnectedDevice, ScanResult};
use sharkfin_core::claim;
use sharkfin_core::hid::Link;
use sharkfin_core::lighting::{self, apply, lights, Colour, LightChange, Lights, SPEED_MAX};
use sharkfin_core::ops::format_revision;
use sharkfin_core::permissions::InputMonitoringStatus;
use sharkfin_core::protocol::LedParam;
use sharkfin_core::wire::block_on;
use sharkfin_core::AppState;

const HELP: &str = "\
Settings for the connected keyboard, from a shell or a script.

  sharkfin                      open the window
  sharkfin info                 the connected keyboard
  sharkfin lighting             the lighting now, and the effects this board has
  sharkfin lighting CHANGES     change it, with any of:
      --effect N|NAME             an effect, by number or name
      --direction N|NAME          the effect's direction
      --brightness N              0 is off
      --speed N                   0 to 4
      --color RRGGBB              one color
      --rainbow                   every color
  sharkfin profile              the active profile
  sharkfin profile N            switch to profile N
  sharkfin export FILE          save keys, settings and lighting to a file
  sharkfin import FILE          restore them, on the same model of board

For scripts and other programs, everything the window can do:

  sharkfin methods              every operation, with its parameters
  sharkfin call METHOD [JSON]   run one; JSON is its parameters, or - for stdin
  sharkfin serve                stay open and take one JSON request per line

  sharkfin --version

Add --json to info, lighting, profile or methods for output a script can read.
Close the window first: one sharkfin program talks to a keyboard at a time.
";

const WINDOW_OPEN: &str =
    "Another sharkfin program has the keyboard: the window, or sharkfin serve. Close it first.";

const COMMANDS: &[&str] = &[
    "help", "info", "lighting", "profile", "export", "import", "methods", "call", "serve",
];

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Info {
        json: bool,
    },
    Lighting {
        json: bool,
        change: LightChange,
    },
    Profile {
        json: bool,
        set: Option<u8>,
    },
    Export {
        path: String,
    },
    Import {
        path: String,
    },
    Methods {
        json: bool,
    },
    /// `params` is the JSON text as typed, `-` for stdin, or nothing.
    Call {
        method: String,
        params: Option<String>,
    },
    Serve,
}

impl Command {
    /// What the command does to the board, or `None` for one that needs no
    /// board at all.
    fn kind(&self) -> Option<Kind> {
        match self {
            Self::Lighting { change, .. } if !change.is_empty() => Some(Kind::Write),
            Self::Profile { set: Some(_), .. } => Some(Kind::Write),
            Self::Import { .. } => Some(Kind::Flash),
            Self::Info { .. }
            | Self::Lighting { .. }
            | Self::Profile { .. }
            | Self::Export { .. } => Some(Kind::Read),
            Self::Call { method, .. } => match method.as_str() {
                "build_id" => None,
                name => Some(api::method(name).map_or(Kind::Read, |m| m.kind)),
            },
            Self::Help | Self::Methods { .. } | Self::Serve => None,
        }
    }
}

/// Whether these arguments ask for a command and not the window. A word is
/// a command, known or not, so a typo is an error and never a window; a
/// flag other than help is left to the window, as before.
pub fn wants(args: &[OsString]) -> bool {
    match args.first().and_then(|a| a.to_str()) {
        Some("--help" | "-h") => true,
        Some(first) => !first.starts_with('-'),
        None => false,
    }
}

pub fn parse(args: &[OsString]) -> Result<Command, String> {
    let mut words = Vec::with_capacity(args.len());
    for a in args {
        words.push(
            a.to_str()
                .ok_or("an argument is not valid text")?
                .to_string(),
        );
    }
    let mut rest = words.iter().map(String::as_str);
    let name = rest.next().ok_or("no command given")?;
    if matches!(name, "help" | "--help" | "-h") {
        return Ok(Command::Help);
    }
    if !COMMANDS.contains(&name) {
        return Err(format!("there is no command called {name}"));
    }
    let mut json = false;
    let mut change = LightChange::default();
    let mut plain: Vec<&str> = Vec::new();
    while let Some(word) = rest.next() {
        let mut value = |flag: &str| {
            rest.next()
                .filter(|v| !v.starts_with("--"))
                .ok_or(format!("{flag} needs a value"))
        };
        match word {
            "--help" | "-h" => return Ok(Command::Help),
            "--json" if matches!(name, "info" | "lighting" | "profile" | "methods") => json = true,
            // After the method name everything is the method's, braces and all.
            _ if name == "call" => plain.push(word),
            "--effect" | "--mode" if name == "lighting" => {
                change.effect = Some(value(word)?.to_string())
            }
            "--direction" if name == "lighting" => {
                change.direction = Some(value(word)?.to_string())
            }
            "--brightness" if name == "lighting" => {
                change.brightness = Some(number(word, value(word)?)?)
            }
            "--speed" if name == "lighting" => change.speed = Some(number(word, value(word)?)?),
            "--color" | "--colour" if name == "lighting" => {
                if change.colour == Some(Colour::Rainbow) {
                    return Err("--color and --rainbow cannot go together".into());
                }
                change.colour = Some(colour(value(word)?)?)
            }
            "--rainbow" if name == "lighting" => {
                if matches!(change.colour, Some(Colour::Rgb(..))) {
                    return Err("--color and --rainbow cannot go together".into());
                }
                change.colour = Some(Colour::Rainbow)
            }
            flag if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("{name} has no option {flag}"))
            }
            other => plain.push(other),
        }
    }
    let takes = match name {
        "profile" | "export" | "import" => 1,
        "call" => 2,
        _ => 0,
    };
    if plain.len() > takes {
        return Err(format!("{name} does not take {}", plain[takes]));
    }
    Ok(match name {
        "info" => Command::Info { json },
        "lighting" => Command::Lighting { json, change },
        "profile" => Command::Profile {
            json,
            set: match plain.first() {
                Some(n) => match number("the profile", n)? {
                    0 => return Err("profiles are numbered from 1".into()),
                    n => Some(n),
                },
                None => None,
            },
        },
        "export" | "import" => {
            let path = plain
                .first()
                .ok_or(format!("{name} needs a file name"))?
                .to_string();
            if name == "export" {
                Command::Export { path }
            } else {
                Command::Import { path }
            }
        }
        "methods" => Command::Methods { json },
        "serve" => Command::Serve,
        "call" => Command::Call {
            method: plain
                .first()
                .ok_or("call needs a method name. sharkfin methods lists them")?
                .to_string(),
            params: plain.get(1).map(|p| p.to_string()),
        },
        _ => unreachable!("checked against COMMANDS"),
    })
}

fn number(what: &str, text: &str) -> Result<u8, String> {
    text.parse()
        .map_err(|_| format!("{what} takes a small whole number, not {text}"))
}

fn colour(text: &str) -> Result<Colour, String> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    let bad = || format!("a color is six hex digits like ff8800, not {text}");
    if hex.len() != 6 || !hex.is_ascii() {
        return Err(bad());
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
    Ok(Colour::Rgb(part(0)?, part(2)?, part(4)?))
}

fn hex(p: &LedParam) -> String {
    format!("#{:02x}{:02x}{:02x}", p.r, p.g, p.b)
}

/// `full` adds the list of effects the board has.
fn lighting_text(lights: &Lights, p: &LedParam, full: bool) -> String {
    let effect = lights.effects.iter().find(|e| e.mode == p.mode);
    let mut out = String::new();
    let name = effect
        .map(|e| e.name)
        .unwrap_or("not one of the effects below");
    out += &format!("effect      {} {name}\n", p.mode);
    if let Some(Some(d)) = effect.and_then(|e| e.directions.get(usize::from(p.option))) {
        out += &format!("direction   {} {d}\n", p.option);
    }
    out += &format!(
        "brightness  {} of {}\n",
        p.brightness, lights.brightness_max
    );
    if let Some(max) = effect.map_or(Some(SPEED_MAX), |e| e.speed_max) {
        out += &format!("speed       {} of {max}\n", p.speed);
    }
    if lights.colour {
        let rainbow = p.dazzle || effect.is_some_and(|e| !e.colour);
        out += &format!(
            "color       {}\n",
            if rainbow { "rainbow".into() } else { hex(p) }
        );
    }
    if full {
        for (i, e) in lights.effects.iter().enumerate() {
            let lead = if i == 0 { "effects   " } else { "          " };
            out += &format!("{lead}  {} {}", e.mode, e.name);
            let dirs = lighting::list_directions(e);
            if !dirs.is_empty() {
                out += &format!(" ({dirs})");
            }
            out.push('\n');
        }
    }
    out
}

fn lighting_json(lights: &Lights, p: &LedParam, full: bool) -> serde_json::Value {
    let effect = lights.effects.iter().find(|e| e.mode == p.mode);
    let mut v = json!({
        "effect": p.mode,
        "name": effect.map(|e| e.name),
        "direction": p.option,
        "brightness": p.brightness,
        "brightnessMax": lights.brightness_max,
        "speed": p.speed,
        "speedMax": effect.map_or(Some(SPEED_MAX), |e| e.speed_max),
        "rainbow": p.dazzle || effect.is_some_and(|e| !e.colour),
        "color": hex(p),
    });
    if full {
        v["effects"] = lights
            .effects
            .iter()
            .map(|e| {
                json!({
                    "effect": e.mode,
                    "name": e.name,
                    "color": e.colour,
                    "speedMax": e.speed_max,
                    "directions": e.directions,
                })
            })
            .collect();
    }
    v
}

fn link_name(link: Link) -> &'static str {
    match link {
        Link::Usb => "cable",
        Link::Receiver => "receiver",
    }
}

/// Why commands will not change this board, or `None` when they will.
fn refusal(d: &ConnectedDevice) -> Option<String> {
    if !d.spec.writes_supported() {
        Some(format!(
            "sharkfin does not know this keyboard's command set, so it will not change {}.",
            d.spec.label()
        ))
    } else if d.read_only {
        Some(
            "This keyboard is not in sharkfin's list, so a single command only reads it. \
             A program that stays open can change it once its owner allows that: \
             the window after Setup, or sharkfin serve."
                .into(),
        )
    } else {
        None
    }
}

fn info_text(d: &ConnectedDevice) -> String {
    let mut out = format!("keyboard   {}\n", d.spec.label());
    out += &format!("device id  {}\n", d.device_id);
    out += &match d.battery {
        Some(b) => format!("link       {}, battery {b}%\n", link_name(d.link)),
        None => format!("link       {}\n", link_name(d.link)),
    };
    out += &format!("firmware   {}\n", format_revision(d.revision));
    out += &format!("profiles   {}\n", d.spec.profiles);
    out += &match refusal(d) {
        None => "changes    yes\n".to_string(),
        Some(why) => format!("changes    no. {why}\n"),
    };
    out
}

fn info_json(d: &ConnectedDevice) -> serde_json::Value {
    json!({
        "keyboard": d.spec.label(),
        "deviceId": d.device_id,
        "family": d.spec.family,
        "link": link_name(d.link),
        "battery": d.battery,
        "firmware": d.revision.map(|_| format_revision(d.revision)),
        "profiles": d.spec.profiles,
        "changes": refusal(d).is_none(),
    })
}

/// Why there is no board to talk to, in the order the window explains it.
fn absent(scan: &ScanResult) -> String {
    if scan.busy {
        WINDOW_OPEN.into()
    } else if scan.stalled {
        board::STALL_MESSAGE.into()
    } else if scan.input_monitoring == Some(InputMonitoringStatus::Denied) {
        "macOS has not allowed sharkfin to see keyboards. Open the window once: it shows where to allow it."
            .into()
    } else if scan.keyboard_offline {
        "The receiver is plugged in, but the keyboard is asleep or switched off. Press a key and try again."
            .into()
    } else if scan.open_failed {
        "A keyboard is plugged in but could not be opened. On Linux that is almost always a missing udev rule. Open the window once: it shows the command that adds it."
            .into()
    } else if let Some(u) = scan.unknown.first() {
        match u.device_id {
            Some(id) => format!(
                "Found a keyboard sharkfin could not read (device id {id}). Open the window to set it up."
            ),
            None => "Found a keyboard that did not answer. Open the window to see what it is.".into(),
        }
    } else {
        "No keyboard found.".into()
    }
}

fn show(json: bool, text: String, value: serde_json::Value) -> String {
    if json {
        format!("{value}\n")
    } else {
        text
    }
}

fn execute(state: &AppState, d: &ConnectedDevice, cmd: &Command) -> Result<String, String> {
    match cmd {
        Command::Info { json } => Ok(show(*json, info_text(d), info_json(d))),
        Command::Lighting { json, change } => {
            let lights = lights(&d.spec);
            let now = block_on(board::get_led_param(state))?;
            if change.is_empty() {
                return Ok(show(
                    *json,
                    lighting_text(&lights, &now, true),
                    lighting_json(&lights, &now, true),
                ));
            }
            let next = apply(&lights, now, change)?;
            block_on(board::set_led_param(state, next))?;
            Ok(show(
                *json,
                lighting_text(&lights, &next, false),
                lighting_json(&lights, &next, false),
            ))
        }
        Command::Profile { json, set } => {
            let count = d.spec.profiles.max(1);
            let active = match set {
                None => block_on(board::get_profile(state))? + 1,
                Some(n) if *n > count => {
                    return Err(if count == 1 {
                        "This keyboard has one profile.".into()
                    } else {
                        format!("This keyboard has profiles 1 to {count}.")
                    })
                }
                Some(n) => {
                    block_on(board::set_profile(state, n - 1))?;
                    *n
                }
            };
            Ok(show(
                *json,
                format!("profile  {active} of {count}\n"),
                json!({ "profile": active, "profiles": count }),
            ))
        }
        Command::Export { path } => {
            block_on(board::export_config(state, path.clone())).map(|m| format!("{m}\n"))
        }
        Command::Import { path } => {
            block_on(board::import_config(state, path.clone())).map(|m| format!("{m}\n"))
        }
        Command::Call { method, params } => {
            api::call(state, method, params_value(params.as_deref())?).map(|v| format!("{v}\n"))
        }
        Command::Help | Command::Methods { .. } | Command::Serve => {
            unreachable!("these need no board")
        }
    }
}

/// A call's parameters: JSON text, `-` for stdin, or nothing.
fn params_value(text: Option<&str>) -> Result<Value, String> {
    let owned;
    let text = match text {
        None => return Ok(Value::Null),
        Some("-") => {
            let mut all = String::new();
            std::io::stdin()
                .read_to_string(&mut all)
                .map_err(|e| format!("could not read the parameters ({e})"))?;
            owned = all;
            owned.as_str()
        }
        Some(text) => text,
    };
    serde_json::from_str(text).map_err(|e| format!("the parameters are not JSON ({e})"))
}

fn methods_text() -> String {
    let mut out = String::new();
    for m in api::METHODS {
        let params: Vec<String> = m
            .params()
            .iter()
            .map(|(name, ty)| format!("{name}: {ty}"))
            .collect();
        out += &format!("{} ({})\n", m.name, params.join(", "));
        out += &format!(
            "    {}. Returns {}.\n    {}\n",
            kind_name(m.kind),
            m.result(),
            m.about.trim()
        );
    }
    out
}

fn methods_json() -> Value {
    api::METHODS
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "kind": m.kind,
                "params": m.params().iter().map(|(name, ty)| json!({ "name": name, "type": ty })).collect::<Vec<_>>(),
                "returns": m.result(),
                "about": m.about.trim(),
            })
        })
        .collect()
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Local => "Sends nothing",
        Kind::Read => "Reads",
        Kind::Write => "Changes a setting",
        Kind::Flash => "Writes a batch to flash",
    }
}

/// One command, start to finish, on its own turn at the keyboard.
fn run(cmd: &Command) -> Result<String, String> {
    match cmd {
        Command::Help => return Ok(HELP.into()),
        Command::Methods { json } => {
            return Ok(show(*json, methods_text(), methods_json()));
        }
        _ => {}
    }
    if let Command::Call { method, params } = cmd {
        // Before a turn is taken or a board is looked for.
        if api::method(method).is_none() {
            return Err(format!(
                "there is no method called {method}. sharkfin methods lists them"
            ));
        }
        if method == "scan" {
            // The scan every command starts with is its answer, so nothing
            // else looks at what it was given.
            api::takes_nothing("scan", params_value(params.as_deref())?)?;
        } else if params.as_deref() != Some("-") {
            params_value(params.as_deref())?;
        }
    }
    let Some(kind) = cmd.kind() else {
        // `call build_id`: no board, so no turn to take.
        let Command::Call { method, params } = cmd else {
            unreachable!("every other command has a kind or returned above")
        };
        return api::call(
            &AppState::default(),
            method,
            params_value(params.as_deref())?,
        )
        .map(|v| format!("{v}\n"));
    };
    let turn = claim::cli().map_err(|_| WINDOW_OPEN.to_string())?;
    let state = AppState::default();
    let scan = block_on(board::scan(&state))?;
    if matches!(cmd, Command::Call { method, .. } if method == "scan") {
        // The scan is the answer, whatever it found.
        return serde_json::to_string(&scan)
            .map(|s| format!("{s}\n"))
            .map_err(|e| e.to_string());
    }
    let Some(device) = &scan.connected else {
        // A board the registry does not know is never connected to, and its
        // bundle is how it gets listed: `scan` gives the path to pass.
        if let Command::Call { method, params } = cmd {
            if method == "contribution_bundle" {
                return api::call(&state, method, params_value(params.as_deref())?)
                    .map(|v| format!("{v}\n"));
            }
        }
        return Err(absent(&scan));
    };
    if !matches!(kind, Kind::Write | Kind::Flash) {
        return execute(&state, device, cmd);
    }
    if let Some(why) = refusal(device) {
        return Err(why);
    }
    // The core leaves each write's quiet for the next program, also when
    // this one is killed halfway. What is added here is a command's own.
    let out = execute(&state, device, cmd);
    let mut quiet = state.quiet();
    if kind == Kind::Flash && !quiet.is_zero() {
        // A batch into flash, whichever path it took.
        quiet = quiet.max(board::FLASH_COOLDOWN);
    }
    claim::owe(quiet);
    std::thread::sleep(quiet);
    drop(turn);
    out
}

/// One request line of `serve`, answered.
fn answer(state: &AppState, line: &str) -> Value {
    let request: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return json!({ "id": null, "error": format!("a request is one JSON object on one line ({e})") })
        }
    };
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        return json!({ "id": id, "error": "a request needs a method: {\"id\": 1, \"method\": \"scan\"}" });
    };
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "methods" => Ok(methods_json()),
        _ => api::call(state, method, params),
    };
    match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(error) => json!({ "id": id, "error": error }),
    }
}

/// Stays open: one JSON request per line on stdin, one answer per line on
/// stdout, in order. Ends when stdin closes. It holds the keyboard as the
/// window does, from its first `scan` until it exits.
fn serve() -> i32 {
    let state = AppState::resident();
    let mut out = std::io::stdout().lock();
    let hello = json!({ "sharkfin": sharkfin_core::registry::build_id(), "protocol": 1 });
    if writeln!(out, "{hello}").and_then(|()| out.flush()).is_err() {
        return 1;
    }
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { return 1 };
        if line.trim().is_empty() {
            continue;
        }
        let reply = answer(&state, &line);
        if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() {
            // Nobody is reading any more.
            return 0;
        }
    }
    0
}

/// Runs one command and returns the process exit code: 0 done, 1 the
/// keyboard or the board's rules said no, 2 the command line was wrong.
pub fn main(args: &[OsString]) -> i32 {
    let cmd = match parse(args) {
        Ok(cmd) => cmd,
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "sharkfin: {why}. Try: sharkfin help");
            return 2;
        }
    };
    if cmd == Command::Serve {
        return serve();
    }
    match run(&cmd) {
        Ok(text) => {
            let mut out = std::io::stdout().lock();
            // A script reading this must not take half an answer for one.
            match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
                Ok(()) => 0,
                Err(_) => 1,
            }
        }
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "sharkfin: {why}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharkfin_core::registry;

    fn args(line: &str) -> Vec<OsString> {
        line.split_whitespace().map(OsString::from).collect()
    }

    fn lit() -> LedParam {
        LedParam {
            mode: 4,
            speed: 2,
            brightness: 3,
            option: 1,
            dazzle: false,
            r: 0,
            g: 200,
            b: 200,
        }
    }

    /// The common set: a board the registry has no light table for.
    fn common() -> Lights {
        let mut spec = registry::by_id(1379).expect("the RT100");
        spec.light = None;
        lights(&spec)
    }

    #[test]
    fn a_word_is_a_command_and_a_flag_opens_the_window() {
        assert!(wants(&args("info")));
        assert!(wants(&args("lightning --rainbow")));
        assert!(wants(&args("--help")));
        assert!(!wants(&args("")));
        assert!(!wants(&args("--version")));
        assert!(!wants(&args("--flag-from-a-launcher")));
    }

    #[test]
    fn commands_parse() {
        assert_eq!(parse(&args("help")), Ok(Command::Help));
        assert_eq!(parse(&args("lighting --help")), Ok(Command::Help));
        assert_eq!(
            parse(&args("info --json")),
            Ok(Command::Info { json: true })
        );
        assert_eq!(
            parse(&args("profile 2")),
            Ok(Command::Profile {
                json: false,
                set: Some(2)
            })
        );
        assert_eq!(
            parse(&args("export board.json")),
            Ok(Command::Export {
                path: "board.json".into()
            })
        );
        assert_eq!(
            parse(&args(
                "lighting --effect wave --direction left --brightness 4 --speed 1 --color #FF8800"
            )),
            Ok(Command::Lighting {
                json: false,
                change: LightChange {
                    effect: Some("wave".into()),
                    direction: Some("left".into()),
                    brightness: Some(4),
                    speed: Some(1),
                    colour: Some(Colour::Rgb(0xFF, 0x88, 0x00)),
                }
            })
        );
    }

    #[test]
    fn wrong_command_lines_are_refused() {
        for line in [
            "lightning",
            "info extra",
            "info --rainbow",
            "profile 0",
            "profile two",
            "profile 1 2",
            "export",
            "import a b",
            "lighting --brightness",
            "lighting --brightness --json",
            "lighting --brightness 300",
            "lighting --color red",
            "lighting --color ff88",
            "lighting --color ff8800 --rainbow",
            "lighting --rainbow --color ff8800",
            "lighting --sparkle",
            "export --json out.json",
        ] {
            assert!(parse(&args(line)).is_err(), "{line}");
        }
    }

    #[test]
    fn scan_is_checked_like_any_call_before_a_board_is_looked_for() {
        let call = |params: &str| {
            run(&Command::Call {
                method: "scan".into(),
                params: Some(params.into()),
            })
            .unwrap_err()
        };
        assert_eq!(call(r#"{"typo":1}"#), "scan: there is no parameter typo");
        assert!(call("[]").contains("one JSON object"));
    }

    #[test]
    fn output_for_people_and_for_scripts() {
        let l = common();
        let text = lighting_text(&l, &lit(), true);
        assert!(text.starts_with(
            "effect      4 Wave\ndirection   1 Left\nbrightness  3 of 4\nspeed       2 of 4\ncolor       #00c8c8\neffects     1 Static\n"
        ));
        assert!(text.contains("            4 Wave (0 Right, 1 Left, 2 Down, 3 Up)\n"));
        let v = lighting_json(&l, &lit(), true);
        assert_eq!(v["effect"], 4);
        assert_eq!(v["name"], "Wave");
        assert_eq!(v["color"], "#00c8c8");
        assert_eq!(v["rainbow"], false);
        assert_eq!(v["effects"].as_array().unwrap().len(), 18);
        assert!(lighting_json(&l, &lit(), false).get("effects").is_none());
        // An effect that takes no colour reads as the rainbow.
        let spectrum = LedParam { mode: 3, ..lit() };
        assert!(lighting_text(&l, &spectrum, false).contains("color       rainbow"));
        assert!(!HELP.contains('\u{2014}'));
    }

    #[test]
    fn the_script_commands_parse() {
        assert_eq!(parse(&args("serve")), Ok(Command::Serve));
        assert_eq!(
            parse(&args("methods --json")),
            Ok(Command::Methods { json: true })
        );
        assert_eq!(
            parse(&args("call get_profile")),
            Ok(Command::Call {
                method: "get_profile".into(),
                params: None
            })
        );
        assert_eq!(
            parse(&[
                OsString::from("call"),
                OsString::from("set_profile"),
                OsString::from("{\"profile\": 1}")
            ]),
            Ok(Command::Call {
                method: "set_profile".into(),
                params: Some("{\"profile\": 1}".into())
            })
        );
        assert_eq!(
            parse(&args("call write_macro -")),
            Ok(Command::Call {
                method: "write_macro".into(),
                params: Some("-".into())
            })
        );
        for line in ["call", "call a {} extra", "serve now", "methods all"] {
            assert!(parse(&args(line)).is_err(), "{line}");
        }
    }

    #[test]
    fn a_command_is_paced_by_what_it_does() {
        let kind = |line: &str| parse(&args(line)).unwrap().kind();
        assert_eq!(kind("info"), Some(Kind::Read));
        assert_eq!(kind("lighting"), Some(Kind::Read));
        assert_eq!(kind("lighting --json"), Some(Kind::Read));
        assert_eq!(kind("profile"), Some(Kind::Read));
        assert_eq!(kind("export out.json"), Some(Kind::Read));
        assert_eq!(kind("lighting --brightness 0"), Some(Kind::Write));
        assert_eq!(kind("profile 1"), Some(Kind::Write));
        assert_eq!(kind("import in.json"), Some(Kind::Flash));
        assert_eq!(kind("call get_settings"), Some(Kind::Read));
        assert_eq!(kind("call set_debounce"), Some(Kind::Write));
        assert_eq!(kind("call write_macro"), Some(Kind::Flash));
        assert_eq!(kind("call light_options"), Some(Kind::Local));
        assert_eq!(kind("call build_id"), None);
        assert_eq!(kind("methods"), None);
        assert_eq!(kind("serve"), None);
    }

    #[test]
    fn parameters_are_json_or_nothing() {
        assert_eq!(params_value(None), Ok(Value::Null));
        assert_eq!(
            params_value(Some("{\"profile\": 1}")),
            Ok(json!({ "profile": 1 }))
        );
        assert!(params_value(Some("profile=1"))
            .unwrap_err()
            .starts_with("the parameters are not JSON"));
    }

    #[test]
    fn serve_answers_each_line_with_its_id() {
        let state = AppState::default();
        assert_eq!(
            answer(&state, "{\"id\": 7, \"method\": \"get_profile\"}"),
            json!({ "id": 7, "error": "no device connected" })
        );
        assert_eq!(
            answer(&state, "{\"id\": \"a\", \"method\": \"nope\"}"),
            json!({ "id": "a", "error": "there is no method called nope" })
        );
        let built = answer(&state, "{\"id\": 1, \"method\": \"build_id\"}");
        assert!(built["result"].is_string());
        assert_eq!(built["id"], 1);
        assert!(answer(&state, "not json")["error"]
            .as_str()
            .unwrap()
            .starts_with("a request is one JSON object"));
        assert!(answer(&state, "{\"id\": 2}")["error"]
            .as_str()
            .unwrap()
            .starts_with("a request needs a method"));
        let table = answer(&state, "{\"id\": 3, \"method\": \"methods\"}");
        assert_eq!(
            table["result"].as_array().unwrap().len(),
            api::METHODS.len()
        );
    }

    /// A release is one number in six files. Missing one ships a program
    /// that reports the last release's version.
    #[test]
    fn every_manifest_carries_the_same_version() {
        let app = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        for (file, key) in [
            ("src-tauri/Cargo.toml", "version = \""),
            ("core/Cargo.toml", "version = \""),
            ("src-web/Cargo.toml", "version = \""),
            ("package.json", "\"version\": \""),
            ("src-tauri/tauri.conf.json", "\"version\": \""),
        ] {
            let text = std::fs::read_to_string(format!("{app}/{file}")).expect(file);
            let at = text.find(key).expect(file) + key.len();
            let found = text[at..].split('"').next().unwrap();
            assert_eq!(found, env!("CARGO_PKG_VERSION"), "{file}");
        }
    }

    #[test]
    fn the_reference_lists_every_method_as_the_table_has_it() {
        let doc = include_str!("../../../docs/API.md");
        for m in api::METHODS {
            let params: Vec<String> = m
                .params()
                .iter()
                .map(|(name, ty)| format!("`{name}`: {ty}"))
                .collect();
            let params = if params.is_empty() {
                "none".to_string()
            } else {
                params.join(", ")
            };
            let kind = serde_json::to_value(m.kind).unwrap();
            let row = format!(
                "| `{}` | {} | {} | {} | {} |",
                m.name,
                kind.as_str().unwrap(),
                params,
                m.result(),
                m.about.trim()
            );
            assert!(doc.contains(&row), "docs/API.md is missing: {row}");
        }
        let section = doc
            .split_once("## Methods")
            .and_then(|(_, rest)| rest.split_once("## Objects"))
            .expect("the Methods section")
            .0;
        assert_eq!(
            section.matches("\n| `").count(),
            api::METHODS.len(),
            "docs/API.md lists a method the table does not have"
        );
    }

    #[test]
    fn the_method_list_names_every_method() {
        let text = methods_text();
        let list = methods_json();
        for m in api::METHODS {
            assert!(text.contains(&format!("{} (", m.name)), "{}", m.name);
        }
        let key = list
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == "set_key")
            .unwrap();
        assert_eq!(key["kind"], "write");
        assert_eq!(key["params"][3]["name"], "fnLayer");
    }
}
