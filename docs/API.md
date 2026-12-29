# The sharkfin API

Everything sharkfin does to a keyboard is one entry of a method table:
a name, parameters, a result. The window and the browser build call that
table and nothing else, so another program can do everything they can.

| Way in | For | How |
|---|---|---|
| `sharkfin call METHOD [JSON]` | a script | one method per run |
| `sharkfin serve` | a program in any language | one JSON request per line, held open |
| the `sharkfin-core` crate | a program in Rust | `api::call`, or the functions in `board` |

`sharkfin` here is the installed app, which takes these commands when it is
given one. `sharkfin-cli` is the same commands with no window in it. On
Windows it is installed beside the app and is the one to use there, because
the app has no console. Anywhere, `cargo build -p sharkfin-cli` in
`app/src-tauri` builds it.

## What holds for every caller

| Rule | |
|---|---|
| Unknown command set | A board whose family sharkfin has not established is read and never written. |
| Unlisted board | A board that is not in the registry is read-only until its owner allows changes (`allow_unregistered`), for that session. |
| Pacing | Settings land in the board's flash. After one, the board is left alone for a second; batches into flash are ten seconds apart. The core waits; a caller cannot shorten it. |
| One program | One sharkfin program talks to a keyboard at a time. A second one gets `busy` from `scan`, or a refusal. The quiet after one program's last write is waited out by the next. |
| Stalls | A board that stops answering is dropped and `scan` reports `stalled` until it is replugged. Nothing is retried. |
| Keys and profiles | A yc500 board writes a base-layer key to the profile it is on, whatever profile the request names. On those boards `set_key` refuses a profile the keyboard is not on: `set_profile` first. `import_config` restores the keys of the profile the keyboard is on and names the other profiles that differ from the file: switch to each and run it again. A gen2 board is sent each key for the profile the request names. |

A value no board's field can hold is refused before anything is sent: a
profile past 7, a key slot past 127, an effect past 25, an edge light effect
past 5. A file to restore is checked whole the same way. Inside that, sending
is not checking. `set_led_param` sends the effect it is given;
`light_options` says which effects, directions and ranges the board has.
`set_profile` refuses a profile past the board's count, reads the profile
back and fails when the board did not take it. Profiles, slots and layers
count from 0.

## One method per run

```sh
sharkfin methods                              # the table below, from the program itself
sharkfin call get_led_param
sharkfin call set_profile '{"profile": 1}'
sharkfin call write_macro - < macro.json      # parameters from stdin
```

Each run finds the keyboard first, so there is no separate `scan` to make.
The result is one line of JSON on stdout. The exit code is 0, or 1 with a
sentence on stderr. A run that changes something returns once the board's
quiet time is over, so runs in a loop pace themselves.

`local` methods change what a session allows, and a single run is a whole
session: `allow_unregistered` followed by another run allows nothing. A
board that needs them needs `serve`.

## `sharkfin serve`

Requests on stdin, answers on stdout, one JSON object per line, in order.
It ends when stdin closes.

```
> (started)
< {"protocol":1,"sharkfin":"0.13.8"}
> {"id":1,"method":"scan"}
< {"id":1,"result":{"connected":{"deviceId":1379,"readOnly":false,...},"busy":false,...}}
> {"id":2,"method":"set_led_param","params":{"param":{"mode":4,"speed":2,"brightness":3,"option":0,"dazzle":false,"r":0,"g":200,"b":200}}}
< {"id":2,"result":null}
> {"id":3,"method":"get_profile"}
< {"id":3,"error":"no device connected"}
```

| Field | |
|---|---|
| `id` | Any JSON value. The answer carries it back. |
| `method` | A name from the table, or `methods` for the table itself. |
| `params` | One object, keys as the table spells them. May be left out when there are none. |
| `result` | What the method returned. `null` for a method that returns nothing. |
| `error` | A sentence for a person, in place of `result`. |

Call `scan` first and whenever a call fails: it opens the keyboard, and it
is how a replug, a sleeping wireless board or another program's hold is
reported. `serve` takes the keyboard at its first `scan` and keeps it until
it exits, as the window does.

## From Rust

```rust
use sharkfin_core::{api, AppState};

let state = AppState::resident();
let scan = api::call(&state, "scan", serde_json::Value::Null)?;
let lighting = api::call(&state, "get_led_param", serde_json::Value::Null)?;
```

`sharkfin_core::board` has the same operations as typed functions.
`AppState::resident()` is for a program that stays open; a program that
runs once uses `AppState::default()` inside a turn from `claim::cli()`.
Either way the core records the quiet each write asks for where the next
program reads it, so nothing more is needed to keep two programs apart.
The crate lives in `app/core` and is not published separately.

## Methods

| Kind | Meaning |
|---|---|
| local | Sends nothing. |
| read | Asks the board and changes nothing. |
| write | Changes one setting. |
| flash | Writes a batch into the board's flash. |

| Method | Kind | Parameters | Result | |
|---|---|---|---|---|
| `scan` | read | none | ScanResult | Finds the keyboard, opens it and says what it is. Call it first, and again whenever a call fails: it is also how a replug is noticed. |
| `build_id` | local | none | string | The version and commit of this build. |
| `allow_unregistered` | local | none | null | Allows changes to a board that is not in the registry, for this session. The owner has to have agreed. |
| `apply_owner_record` | local | `record`: OwnerRecord | null | Applies the owner's Setup answers for this session. |
| `set_switch_trial` | local | `slot`: number or null | null | Opens one key slot for a switch trial, or closes it with null. |
| `set_led_flags_swapped` | local | `swapped`: boolean | null | Says this board reads rainbow and fixed colour the other way round, for this session. |
| `light_options` | local | none | Lights | The effects, directions and ranges this board's lighting takes. |
| `get_led_param` | read | none | LedParam | The lighting now. |
| `set_led_param` | write | `param`: LedParam | null | Sets the lighting. Nothing is checked against `light_options`. |
| `set_side_light` | write | `param`: SledParam | null | Sets the edge lighting, on a board that has it. |
| `write_per_key` | flash | `colors`: array of numbers, `activate`: boolean | null | Paints every key: 384 bytes, 128 slots of red, green, blue. `activate` switches the board to the mode that shows it. |
| `get_profile` | read | none | number | The active profile, counted from 0. |
| `set_profile` | write | `profile`: number | null | Switches profile, counted from 0, and confirms the board took it. Refused past the board's count. |
| `read_keymap` | read | `profile`: number | array of numbers | A profile's base layer: 512 bytes, four per key slot. |
| `read_keymap_layer` | read | `profile`: number, `sublayer`: number | array of numbers | One sub-layer of a profile, on boards that have them. |
| `read_fn_keymap` | read | `layer`: number | array of numbers | An Fn layer. |
| `set_key` | write | `profile`: number, `slot`: number, `value`: array of 4 numbers, `fnLayer`: boolean | boolean | Sets one key. On a yc500 board a base-layer key has to be on the profile the keyboard is on: switch first. True when the board needed its whole layer rewritten. |
| `set_key_layer` | write | `profile`: number, `sublayer`: number, `slot`: number, `value`: array of 4 numbers, `fnLayer`: boolean | boolean | Sets one key on a sub-layer, under the same rule. True when the board needed its whole layer rewritten. |
| `get_settings` | read | none | DeviceSettings | Debounce, sleep times, options, firmware revision and edge lighting. |
| `set_debounce` | write | `value`: number | null | Sets debounce, 1 to 10. |
| `set_sleep` | write | `sleep`: SleepTimes | null | Sets the sleep times. |
| `set_options` | write | `options`: KbOptions | null | Sets the option switches: Windows-key lock, WASD swap and the rest. |
| `set_auto_os` | write | `enabled`: boolean | null | Turns host-OS detection on or off. |
| `set_clock` | write | `year`: number, `month`: number, `day`: number, `hour`: number, `minute`: number, `second`: number | null | Sets the clock of a board with a display. |
| `factory_reset` | flash | none | null | Puts the board back as it shipped. By cable only. |
| `get_screen_version` | read | none | number or null | The display's firmware version, or null with no display. |
| `write_screen_image` | flash | `rgb`: array of numbers, `slot`: number | null | Sends one picture to the display: RGB bytes at the display's size. |
| `write_screen_animation` | flash | `rgb`: array of numbers, `frames`: number, `delay`: number | null | Sends an animation to the display: `frames` pictures end to end. |
| `clear_screen` | flash | none | null | Erases every picture and the animation the display stores. About a minute. By cable only. |
| `read_macro` | read | `slot`: number | Macro | A macro slot's events. |
| `write_macro` | flash | `slot`: number, `data`: Macro | null | Stores a macro in a slot. |
| `get_switches` | read | none | SwitchSettings | Every key's magnetic switch settings. |
| `set_switch_key` | write | `key`: KeySwitch | null | Sets one key's switch settings. |
| `set_switch_keys` | write | `keys`: array of KeySwitch | null | Sets several keys' switch settings. |
| `set_switches_all` | write | `key`: KeySwitch, `modes`: array of numbers, `switchType`: number or null | null | Sets every key's switch settings from one. |
| `get_switch_preset` | read | none | number or null | The active switch preset, or null. |
| `set_switch_preset` | write | `preset`: number | null | Picks a switch preset. |
| `set_switches_global` | write | `key`: KeySwitch, `all`: boolean | null | Sets the one board-wide switch record, on boards with no columns. |
| `travel_stream` | write | `on`: boolean | null | Turns the live key-travel stream on or off. |
| `travel_read` | read | none | array of numbers | The latest travel of every key while the stream is on. |
| `export_config` | read | `path`: string | string | Saves keys, settings and lighting to a file. |
| `export_text` | read | none | string | The same, as the file's contents. |
| `import_config` | flash | `path`: string | string | Restores a file made by `export_config` on the same model of board. On a yc500 board the keys of profiles the keyboard is not on are left, and the answer names them. |
| `import_text` | flash | `text`: string | string | Restores from the contents of such a file. |
| `contribution_bundle` | read | `path`: string or null | string | The read-only report a board's owner pastes into an issue. `path` reaches a found board the registry does not know. |

## Objects

A parameter or result that is not a number, a string or an array is an
object. Each read method returns the object its write method takes, so
reading one is the quickest way to see its shape.

| Object | Read it with | Fields |
|---|---|---|
| `LedParam` | `get_led_param` | `mode` (the effect's number), `speed` 0 to 4, `brightness`, `option` (the direction), `dazzle` (true for the rainbow), `r`, `g`, `b` |
| `Lights` | `light_options` | `effects` (each with `mode`, `name`, `color`, `speedMax`, `directions`), `brightnessMax`, `color` |
| `ScanResult` | `scan` | `connected` (the board, or null), `unknown`, `openFailed`, `inputMonitoring`, `stalled`, `busy`, `keyboardOffline` |
| `DeviceSettings` | `get_settings` | `debounce`, `sleep`, `options`, `revision`, `autoOs`, `sideLight` |
| `SwitchSettings`, `KeySwitch` | `get_switches` | per-key magnetic switch settings |
| `Macro` | `read_macro` | a slot's events |
| `OwnerRecord` | none | `allowed`, `magnetic`, `sideLight`, `switchWrites`, `profiles`: the owner's Setup answers |

Keymaps are 512 bytes, four per key slot, in the board's matrix order.
[`PROTOCOL.md`](PROTOCOL.md) has the byte layouts.
