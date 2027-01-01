// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! Handshake device ID -> board spec, shipped as data.
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceFeatures {
    #[serde(default)]
    pub knob: Vec<String>,
    #[serde(default)]
    pub debounce: bool,
    #[serde(default)]
    pub sleep24: bool,
    #[serde(default, rename = "sleepBT")]
    pub sleep_bt: bool,
    #[serde(default)]
    pub magnetic_switches: bool,
    #[serde(default)]
    pub screen: bool,
    /// Physical edge light. Firmware answers `0x88` regardless; this flag is
    /// the only reliable signal.
    #[serde(default)]
    pub side_light: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSpec {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub company: String,
    pub vendor: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub internal_name: String,
    pub key_layout: String,
    pub light_layout: String,
    #[serde(default)]
    pub side_light_layout: String,
    pub profiles: u8,
    #[serde(default)]
    pub magnetic: bool,
    #[serde(default = "family_unknown")]
    pub family: String,
    /// This board's firmware has no single-slot key write (`0x13`, `0x15`):
    /// the dispatcher drops them. Key writes go through the whole-layer
    /// `0x09`/`0x10` upload instead, which lands in flash. yc500 only; on a
    /// board whose family is still unknown it waits for the family to settle.
    #[serde(default)]
    pub bulk_keymap: bool,
    /// The owner set a switch, felt it, restored it and felt it again. An
    /// explicit true in a hand-added record stands in for the lineage name
    /// on a board the vendor tables do not carry.
    #[serde(default)]
    pub hall_round_trip: bool,
    /// Display size and pixel format. 128x128, 160x80, 240x135 and 320x172
    /// all ship; nothing may assume a default.
    #[serde(default)]
    pub screen: Option<ScreenSpec>,
    /// Vendor travel ranges, millimetres. Most magnetic records carry none;
    /// the driver then keys defaults on firmware revision, read at connect.
    #[serde(default)]
    pub travel: Option<TravelSpec>,
    #[serde(default)]
    pub switch_replaceable: bool,
    /// The switch models the vendor's UI offers for this board, in its
    /// order. Empty on most boards; a dual-mode board lists mechanical.
    #[serde(default)]
    pub switch_types: Vec<SwitchType>,
    pub features: DeviceFeatures,
    /// Built from the board's own answers (`derive.rs`). Never true for a
    /// shipped entry. The app asks before the first write.
    #[serde(default)]
    pub unregistered: bool,
    /// Absent: the common set.
    #[serde(default, skip_deserializing)]
    pub light: Option<LightLayoutSpec>,
    /// This board reads the LEDPARAM flags nibble the other way round: 8 is
    /// a fixed colour and 7 is the rainbow, and the seven preset colours
    /// differ. An explicit true in a hand-added record is hardware evidence.
    /// Otherwise read out of each board's own
    /// firmware into `data/led-flags.json` by `tools/led_flags.py`, else
    /// out of the vendor driver's class for the board into
    /// `data/led-flags.vendor.json` by `tools/vendor_led_flags.py`, and
    /// attached here at load. The owner can say otherwise from the Lighting
    /// page, which overrides this for the open board
    /// (`set_led_flags_swapped`). Most boards keep 7 fixed, 8 rainbow
    /// (docs/PROTOCOL.md).
    #[serde(default)]
    pub led_flags_swapped: bool,
    /// This board reads 6 as the rainbow and 7 as the packet colour, with
    /// six preset colours below them; 8 paints nothing defined. Set by a
    /// firmware or vendor record whose rainbow is 6, or by a hand-added
    /// record that cites the vendor driver's class for the board. The
    /// owner's swap does not apply to it (docs/PROTOCOL.md).
    #[serde(default)]
    pub led_flags_low: bool,
    /// "hardware", "firmware", "vendor driver", or empty for the default.
    #[serde(default, skip_deserializing)]
    pub led_flags_source: &'static str,
    /// The backlight reads back each colour channel at this fraction of 255
    /// of what was written (`LedWire::colour_scale`). Absent: verbatim.
    #[serde(default)]
    pub led_colour_scale: Option<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSpec {
    pub w: u16,
    pub h: u16,
    /// `16` is RGB565, `24` is three bytes a pixel.
    pub mode: String,
    #[serde(default)]
    pub layers: u8,
    /// Geometry is known, but this board's image-upload path lacks evidence.
    #[serde(default)]
    pub read_only: bool,
}

/// `None` is omitted, not zero.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TravelRange {
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub default: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightEffectSpec {
    pub mode: u8,
    /// Highest speed the vendor offers; absent for effects with no motion.
    #[serde(default)]
    pub speed_max: Option<u8>,
    /// Takes a colour; effects without this are always rainbow.
    #[serde(default)]
    pub rgb: bool,
    /// Direction or variant names by option index; a null keeps the index
    /// and marks a direction this board does not have.
    #[serde(default)]
    pub options: Option<Vec<Option<String>>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightLayoutSpec {
    pub rgb: bool,
    pub brightness_max: u8,
    pub effects: Vec<LightEffectSpec>,
}

/// One switch model: the byte magnetic sub-op 252 takes and the vendor's
/// English for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchType {
    pub code: u8,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TravelSpec {
    #[serde(default)]
    pub travel: Option<TravelRange>,
    #[serde(default)]
    pub fire_press: Option<TravelRange>,
    /// Rapid trigger release sensitivity.
    #[serde(default)]
    pub fire_lift: Option<TravelRange>,
    /// Bottom dead zone.
    #[serde(default)]
    pub deadzone: Option<TravelRange>,
}

fn family_unknown() -> String {
    "unknown".into()
}

/// Families whose command set is established. Anything else is read-only:
/// the two families' opcodes collide and a misaddressed write is live.
const KNOWN_FAMILIES: &[&str] = &["yc500", "gen2"];

impl DeviceSpec {
    /// What a human calls this board.
    pub fn label(&self) -> String {
        let name = if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        };
        let brand = if self.company.is_empty() {
            &self.vendor
        } else {
            &self.company
        };
        if brand.is_empty() {
            name.clone()
        } else {
            format!("{brand} {name}")
        }
    }

    /// How this board reads a LEDPARAM packet: the flags-nibble lineage, the
    /// family's speed range and the light table's brightness range.
    pub fn led_wire(&self) -> crate::protocol::LedWire {
        crate::protocol::LedWire {
            swapped: self.led_flags_swapped,
            low: self.led_flags_low,
            speed_max: if self.family == "gen2" { 4 } else { 5 },
            brightness_max: self
                .light
                .as_ref()
                .map(|l| l.brightness_max)
                .unwrap_or(4)
                .max(1),
            colour_scale: self.led_colour_scale.unwrap_or(255),
        }
    }

    pub fn writes_supported(&self) -> bool {
        KNOWN_FAMILIES.contains(&self.family.as_str())
    }

    /// The first yc500 firmware with per-key switch columns. The vendor's
    /// driver gates on the same number; the K85 at 1.07 has no `0x65` at
    /// all, the ER75 at 2.00 has the columns.
    pub const YC500_HALL_REVISION: u16 = 0x0200;

    /// Whether the magnetic-switch settings can be read: a magnetic gen2
    /// board, or a magnetic yc500 board whose firmware is 2.00 or later.
    /// The read is a raw page copy with no side effects. `revision` is the
    /// `0x80` reply as a u16, None when the board did not answer.
    pub fn hall_reads(&self, revision: Option<u16>) -> bool {
        self.magnetic
            && match self.family.as_str() {
                "gen2" => true,
                "yc500" => revision.is_some_and(|r| r >= Self::YC500_HALL_REVISION),
                _ => false,
            }
    }

    /// Whether they can be written: the lineages whose handler and save
    /// path were read out of their own images (ry5088 on gen2, three
    /// images; yc3121 on yc500, the ER75's 2.00 image). The other gen2
    /// lineages share the family, not the evidence. A recorded round trip
    /// on the board itself counts too.
    pub fn hall_writes(&self, revision: Option<u16>) -> bool {
        self.hall_reads(revision)
            && (self.hall_round_trip
                || match self.family.as_str() {
                    "gen2" => self.internal_name.starts_with("ry5088_"),
                    "yc500" => self.internal_name.starts_with("yc3121_"),
                    _ => false,
                })
    }

    /// Whether `code` is a switch model the vendor offers for this board.
    /// The column is written only with a listed code: an unlisted one is
    /// what the firmware reports before any is set, and goes back as is.
    pub fn lists_switch_type(&self, code: u8) -> bool {
        self.switch_types.iter().any(|t| t.code == code)
    }

    /// A yc500 magnetic board below 2.00 keeps one board-wide record
    /// (`0x1A`) instead of columns. Read out of the K85's 1.07 image; the
    /// ER75's 2.00 image has the same handler beside its columns.
    pub fn hall_global(&self, revision: Option<u16>) -> bool {
        self.magnetic
            && self.family == "yc500"
            && self.internal_name.starts_with("yc3121_")
            && revision.is_some_and(|r| r < Self::YC500_HALL_REVISION)
    }

    /// What drawing is allowed on this board's display, or `None` when the
    /// path is not evidenced. The board's own firmware must be known to
    /// parse frames itself; most gen2 boards instead hand the request to a
    /// display chip whose protocol is not established, and stay refused.
    ///
    /// Three lineages qualify (docs/PROTOCOL.md, "Screens"):
    ///
    /// - The yc500 family, except K75 V110. These images read length as u16 and
    ///   never the high bytes, so frames past 65535 bytes are refused.
    ///   Modes 16 and 24 each have a firmware image behind them.
    /// - yc3123-lineage gen2 boards, named by the `internalName` prefix.
    ///   Their images read the length as a u32 and stream through banked
    ///   RAM, so the big panels fit. Mode 16 only; no yc3123 image
    ///   evidences mode 24.
    /// - ry5088-lineage gen2 boards. These hand the frame to a display
    ///   chip, but that chip's own firmware parses the layout sharkfin
    ///   already builds, and the keyboard forwards only the packet's first
    ///   twelve bytes, so the length is a u16 there too. Mode 16 only; the
    ///   gen2 dispatcher has no mode 24 opcode at all.
    ///
    /// The remaining gen2 lineages (ry6602, ry6609, pan1086) sit in the
    /// same family and are refused: only ry5088 keyboard firmware was
    /// disassembled, and a shared family is not evidence.
    pub fn screen_draw(&self) -> Option<ScreenDrawRules> {
        if self.screen.as_ref().is_some_and(|screen| screen.read_only) {
            return None;
        }
        match self.family.as_str() {
            // K75 V110 reads the high length bytes and streams 4 KiB banks.
            "yc500" if self.id == 1195 => Some(ScreenDrawRules {
                max_frame: 240 * 240 * 2,
                max_dim: 255,
                mode24: false,
                anim_frames: 0,
            }),
            "yc500" => Some(ScreenDrawRules {
                max_frame: usize::from(u16::MAX),
                max_dim: 255,
                mode24: true,
                anim_frames: self.anim_frames(),
            }),
            "gen2" if self.internal_name.starts_with("yc3123_") => Some(ScreenDrawRules {
                max_frame: u32::MAX as usize,
                max_dim: u16::MAX,
                mode24: false,
                anim_frames: 0,
            }),
            "gen2" if self.internal_name.starts_with("ry5088_") => Some(ScreenDrawRules {
                max_frame: usize::from(u16::MAX),
                max_dim: 255,
                mode24: false,
                anim_frames: 0,
            }),
            _ => None,
        }
    }

    /// Frames an animation may hold on this board, 0 where the path has no
    /// evidence.
    ///
    /// The RT100 display chip (1379 `oledv104`) keeps the five stills at
    /// the top of an 8 MiB flash, from `0x7B7000`, and writes animation
    /// frames upward from `0x1000`, one 4 KiB block at a time, with no
    /// bound of its own. Past the cap a frame lands on the stills. The
    /// vendor's cap, computed here, is the same number: 141 on the RT100.
    ///
    /// The update service has no K8 image. Its driver runs the RT100's display
    /// class and applies this formula. The driver knows two flash sizes, 7
    /// and 8 MiB, and the K8's record names neither, so the K8 is counted
    /// against the smaller.
    fn anim_frames(&self) -> usize {
        let flash = match self.id {
            1379 => 8 << 20,
            1055 => 7 << 20,
            _ => return 0,
        };
        let Some(screen) = self.screen.as_ref().filter(|s| s.mode == "16") else {
            return 0;
        };
        let frame = usize::from(screen.w) * usize::from(screen.h) * 2;
        let stride = (frame / ANIM_BLOCK + 1) * ANIM_BLOCK;
        ((flash - ANIM_BLOCK) / stride)
            .saturating_sub(ANIM_STILLS)
            .min(ANIM_MAX)
    }
}

impl DeviceSpec {
    /// Whether the display's stored pictures can be erased on request.
    ///
    /// RT100 (1379, `v108_oledv104`): the keyboard answers `0xAC` with
    /// `AA AA 55 55` and passes the display chip `0x25`. The chip sends its
    /// picture flash the chip erase and waits for it to end
    /// (docs/PROTOCOL.md). The vendor's driver runs the K8 on the same
    /// display class and sends it the same report, and an owner's K8 took
    /// stills and an animation built from the RT100's rules (issue #178).
    /// The update service has no K8 image.
    ///
    /// Every other board is refused. The opcode is not sent on the word of
    /// a family.
    pub fn screen_clear(&self) -> bool {
        self.family == "yc500"
            && matches!(self.id, 1379 | 1055)
            && self.screen.as_ref().is_some_and(|s| !s.read_only)
    }
}

const ANIM_BLOCK: usize = 4096;
const ANIM_STILLS: usize = 5;
/// The vendor's ceiling. The frame index is one byte.
const ANIM_MAX: usize = 250;

/// Limits `screen_draw` grants: max frame the firmware can count, max panel
/// the bounding box can address, whether mode 24 is evidenced, and how many
/// frames an animation may hold.
///
/// `max_dim` is not cosmetic. yc500 and ry5088 read the box from its low
/// bytes and subtract; a 320-wide panel arrives as width 64. yc3123 reads
/// the high bytes and has no such limit.
pub struct ScreenDrawRules {
    pub max_frame: usize,
    pub max_dim: u16,
    pub mode24: bool,
    pub anim_frames: usize,
}

/// What a data bundle calls this build. Version alone is not enough: the
/// browser app deploys from master. `SHARKFIN_COMMIT` comes from the build
/// script and is absent in a release tarball.
pub fn build_id() -> String {
    match option_env!("SHARKFIN_COMMIT") {
        Some(commit) => format!("{} ({commit})", env!("CARGO_PKG_VERSION")),
        None => env!("CARGO_PKG_VERSION").to_string(),
    }
}

static DEVICES_JSON: &str = include_str!("../../src-tauri/data/devices.json");
static LIGHT_LAYOUTS_JSON: &str = include_str!("../../src-tauri/data/light-layouts.json");
static LIGHT_LAYOUTS_EXTRA_JSON: &str =
    include_str!("../../src-tauri/data/light-layouts.extra.json");
static LED_FLAGS_JSON: &str = include_str!("../../src-tauri/data/led-flags.json");
static LED_FLAGS_VENDOR_JSON: &str = include_str!("../../src-tauri/data/led-flags.vendor.json");

/// One board's LEDPARAM flags reading. `rainbow` is the nibble that paints
/// the rainbow: 8 on most boards, 7 on some, 6 on the oldest lineage.
#[derive(Deserialize)]
struct LedFlagRecord {
    rainbow: u8,
}

fn light_layouts(json: &str, file: &str) -> std::collections::HashMap<String, LightLayoutSpec> {
    match serde_json::from_str(json) {
        Ok(v) => v,
        Err(e) => {
            log::error!("data/{file} failed to parse: {e}");
            Default::default()
        }
    }
}

fn led_flag_records(json: &str, file: &str) -> std::collections::HashMap<String, LedFlagRecord> {
    match serde_json::from_str(json) {
        Ok(v) => v,
        Err(e) => {
            log::error!("data/{file} failed to parse: {e}");
            Default::default()
        }
    }
}

/// The bundle's line on how this board's flags nibble is read: the two
/// values, the evidence, and the owner's override when there is one.
pub fn led_flags_note(spec: &DeviceSpec, owner: Option<bool>) -> String {
    let source = if spec.led_flags_source.is_empty() {
        "default"
    } else {
        spec.led_flags_source
    };
    if spec.led_flags_low {
        return format!("6 rainbow, 7 fixed ({source})");
    }
    let swapped = owner.unwrap_or(spec.led_flags_swapped);
    let pair = if swapped {
        "7 rainbow, 8 fixed"
    } else {
        "7 fixed, 8 rainbow"
    };
    match owner {
        Some(o) if o != spec.led_flags_swapped => {
            format!("{pair} (owner swapped; {source} says otherwise)")
        }
        _ => format!("{pair} ({source})"),
    }
}

/// A malformed registry must not take the app down. Callers treat the board
/// as unknown.
pub fn all() -> Vec<DeviceSpec> {
    let mut devices: Vec<DeviceSpec> = match serde_json::from_str(DEVICES_JSON) {
        Ok(v) => v,
        Err(e) => {
            log::error!("data/devices.json failed to parse: {e}");
            return Vec::new();
        }
    };
    let mut lights = light_layouts(LIGHT_LAYOUTS_JSON, "light-layouts.json");
    // Tables for boards the vendor's current build no longer lists. The
    // generated file is keyed by minified names, which these avoid.
    lights.extend(light_layouts(
        LIGHT_LAYOUTS_EXTRA_JSON,
        "light-layouts.extra.json",
    ));
    let firmware = led_flag_records(LED_FLAGS_JSON, "led-flags.json");
    let vendor = led_flag_records(LED_FLAGS_VENDOR_JSON, "led-flags.vendor.json");
    for d in &mut devices {
        d.light = lights.get(&d.light_layout).cloned();
        let id = d.id.to_string();
        let (rainbow, source) = if d.led_flags_swapped {
            (FLAGS_SWAPPED_RAINBOW, "hardware")
        } else if d.led_flags_low {
            (FLAGS_LOW_RAINBOW, "vendor driver")
        } else {
            match (firmware.get(&id), vendor.get(&id)) {
                (Some(r), _) => (r.rainbow, "firmware"),
                (None, Some(r)) => (r.rainbow, "vendor driver"),
                (None, None) => (0, ""),
            }
        };
        d.led_flags_swapped = rainbow == FLAGS_SWAPPED_RAINBOW;
        d.led_flags_low = rainbow == FLAGS_LOW_RAINBOW;
        d.led_flags_source = source;
    }
    devices
}

/// The flags nibble that paints the rainbow on the boards that read it the
/// other way round.
const FLAGS_SWAPPED_RAINBOW: u8 = 7;
/// The rainbow nibble on the lineage that keeps 7 for the packet colour.
const FLAGS_LOW_RAINBOW: u8 = 6;

pub fn by_id(id: u32) -> Option<DeviceSpec> {
    all().into_iter().find(|d| d.id == id)
}

/// Every USB vendor ID in the registry. Most boards are 0x3151; a minority
/// ship under the brand's own ID. Derived from the registry so the two
/// cannot disagree.
pub fn vendor_ids() -> &'static [u16] {
    static IDS: OnceLock<Vec<u16>> = OnceLock::new();
    IDS.get_or_init(|| {
        let mut v: Vec<u16> = all().iter().map(|d| d.vendor_id).collect();
        v.sort_unstable();
        v.dedup();
        v
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn akko_5075b_plus_matches_the_hardware_report() {
        let d = by_id(1042).expect("5075B Plus present");
        assert_eq!((d.vendor_id, d.product_id), (0x3151, 0x4015));
        assert_eq!(d.family, "yc500");
        assert!(d.led_wire().swapped);
        assert_eq!(d.led_flags_source, "hardware");
        assert!(d.features.side_light);
        // v104 SET 0x12 and GET 0x92 address the same four timer fields.
        assert!(d.features.sleep24);
        assert!(d.features.sleep_bt);
        assert_eq!(d.key_layout, "Unknown");
        let rainbow =
            crate::protocol::LedParam::from_reply_for(&[0x87, 5, 2, 1, 7, 255, 0, 0], d.led_wire())
                .unwrap();
        assert!(rainbow.dazzle);
        let red =
            crate::protocol::LedParam::from_reply_for(&[0x87, 5, 2, 1, 8, 255, 0, 0], d.led_wire())
                .unwrap();
        assert!(!red.dazzle);
        assert_eq!(red.to_packet_for(d.led_wire())[4] & 15, 8);
        let side = crate::protocol::SledParam::from_reply_on(
            &[0x88, 5, 1, 0, 8, 255, 128, 0],
            d.led_wire().swapped,
        )
        .unwrap();
        assert!(!side.dazzle);
        assert_eq!(side.to_packet_on(d.led_wire().swapped)[4] & 15, 8);
    }

    /// v118 stores the backlight colour at 102/255 and reads it back so.
    #[test]
    fn keydous_nj87_reads_its_colour_back_scaled() {
        let d = by_id(1151).expect("NJ87 present");
        assert_eq!(d.family, "yc500");
        assert_eq!(d.led_colour_scale, Some(102));
        assert_eq!(d.led_wire().colour_scale, 102);
        let stored =
            crate::protocol::LedParam::from_reply_for(&[0x87, 1, 3, 4, 7, 102, 0, 9], d.led_wire())
                .unwrap();
        assert_eq!((stored.r, stored.g, stored.b), (255, 0, 23));
        assert_eq!(by_id(1042).unwrap().led_wire().colour_scale, 255);
    }

    #[test]
    fn akko_3098b_matches_the_hardware_report() {
        let d = by_id(69).expect("3098B present");
        assert_eq!(d.label(), "Akko 3098B");
        assert_eq!((d.vendor_id, d.product_id), (0x3151, 0x4002));
        assert_eq!(d.family, "yc500");
        assert_eq!(d.profiles, 4);
        assert!(d.bulk_keymap);
        assert!(!d.unregistered);
        assert_eq!(d.key_layout, "Local98_Akko_3098B");
        assert!(d.led_wire().swapped);
        assert_eq!(d.led_flags_source, "hardware");
        let mut led = crate::protocol::LedParam::from_reply_for(
            &[0x87, 10, 3, 4, 7, 255, 0, 0],
            d.led_wire(),
        )
        .unwrap();
        assert!(led.dazzle, "the owner's red test produced a rainbow");
        assert_eq!(led.to_packet_for(d.led_wire())[4] & 15, 7);
        led.dazzle = false;
        assert_eq!(led.to_packet_for(d.led_wire())[4] & 15, 8);
        assert!(!d.magnetic && !d.features.side_light && !d.features.screen);
        assert!(!d.features.debounce && !d.features.sleep24 && !d.features.sleep_bt);
    }

    #[test]
    fn akko_3098b_layout_has_fixed_slots() {
        let layout: serde_json::Value = serde_json::from_str(include_str!(
            "../../src/lib/layouts/vendor/Local98_Akko_3098B.json"
        ))
        .unwrap();
        let keys = layout["keys"].as_array().unwrap();
        assert_eq!(keys.len(), 98);
        let slots: std::collections::HashSet<_> = keys
            .iter()
            .map(|k| k["matrixIndex"].as_u64().unwrap())
            .collect();
        assert_eq!(slots.len(), 98);
        for (code, slot) in [
            ("Escape", 0),
            ("ControlLeft", 5),
            ("NumLock", 85),
            ("NumpadDecimal", 101),
        ] {
            let key = keys.iter().find(|k| k["code"] == code).unwrap();
            assert_eq!(key["matrixIndex"], slot);
        }
    }

    #[test]
    fn devices_json_parses() {
        let devices = all();
        assert!(devices.len() > 500);
        let x86 = by_id(1967).expect("X86 present");
        assert_eq!(x86.internal_name, "yc3121_x86_soc");
        assert_eq!(x86.family, "yc500");
        assert_eq!(x86.key_layout, "Common80_k72x86");
        assert_eq!(x86.profiles, 3);
        assert!(!x86.magnetic);
        assert!(
            !x86.features.side_light,
            "the X86 has no edge light; the firmware answering 0x88 is not evidence"
        );
        assert!(x86.writes_supported());
        assert_eq!(x86.label(), "AttackShark X86");
    }

    /// The write gate is per family and lineage together. A `yc3121_` name
    /// on a gen2 board (the JEDEL KL166, issue #41) is not the yc500 lineage
    /// whose image was read, and 0.7.1 let it through.
    #[test]
    fn switch_writes_need_the_lineage_in_its_own_family() {
        let kl166 = by_id(2729).expect("KL166 present");
        assert_eq!(kl166.family, "gen2");
        assert!(kl166.internal_name.starts_with("yc3121_"));
        assert!(kl166.hall_reads(Some(0x0300)));
        assert!(!kl166.hall_writes(Some(0x0300)));
        let er75 = by_id(1618).expect("ER75 present");
        assert!(er75.hall_writes(Some(0x0200)));
        assert!(!er75.hall_writes(Some(0x0107)));
        assert!(!er75.hall_reads(None));
        let x65 = all()
            .into_iter()
            .find(|d| d.id == 2268)
            .expect("X65HE present");
        assert!(x65.hall_writes(None));
        // No vendor name: the owner's recorded round trip (issue #158).
        let shine = by_id(2744).expect("Shine60 2744 present");
        assert!(!shine.internal_name.starts_with("ry5088_"));
        assert!(shine.hall_writes(None));
        let mut plain = shine.clone();
        plain.hall_round_trip = false;
        assert!(!plain.hall_writes(None));
    }

    /// The vendor's light table names every layout the registry uses, bar
    /// one board whose name the bundle no longer defines; a board with a
    /// name and no table silently gets the common set.
    #[test]
    fn light_layouts_cover_the_registry() {
        let x86 = by_id(1967).expect("X86 present");
        let light = x86.light.expect("X86 has a light table");
        assert_eq!(light.effects.len(), 18);
        assert!(light
            .effects
            .iter()
            .any(|e| e.mode == 4 && e.options.as_ref().is_some_and(|o| o.len() == 4)));
        let m3 = by_id(2585).expect("M3 V5 present");
        let light = m3.light.expect("M3 V5 has a light table");
        assert!(light.effects.iter().any(|e| e.mode == 23));
        assert!(light.effects.iter().any(|e| e.mode == 24));
        let missing: Vec<u32> = all()
            .iter()
            .filter(|d| !d.light_layout.is_empty() && d.light.is_none())
            .map(|d| d.id)
            .collect();
        assert_eq!(
            missing,
            vec![2872],
            "boards named to a layout the table lacks"
        );
    }

    /// The flags nibble comes from each board's own firmware, not from the
    /// record. Both boards whose owners reported an inverted rainbow toggle
    /// are in the file; the X86, whose lineage reads 8 as the rainbow, is
    /// not. Boards the scan could not read take the vendor driver's
    /// constant: the FUN60 PRO (2600, issue #49) has no published firmware
    /// and its driver class sends 7 for the rainbow. The X65HE (2268) is the
    /// one board where the two disagree, and the firmware wins.
    #[test]
    fn led_flags_come_from_the_firmware_scan() {
        for id in [606, 1308, 2268] {
            let d = by_id(id).unwrap_or_else(|| panic!("device {id} present"));
            assert!(d.led_flags_swapped, "device {id} reads 7 as the rainbow");
            assert_eq!(d.led_flags_source, "firmware");
            assert!(d.led_wire().swapped);
        }
        let fun60 = by_id(2600).expect("FUN60 PRO present");
        assert!(fun60.led_flags_swapped);
        assert_eq!(fun60.led_flags_source, "vendor driver");
        let x86 = by_id(1967).expect("X86 present");
        assert!(
            !x86.led_flags_swapped,
            "the X86 lineage reads 8 as the rainbow"
        );
        assert!(!x86.led_wire().swapped);
    }

    /// The oldest lineage: 6 is the rainbow, 7 the packet colour, and 8
    /// paints nothing defined (MK680 `150_v207`). The LK67 is the vendor's
    /// older driver record for device 149, the Swift68 Knob its current one.
    #[test]
    fn the_oldest_lineage_sends_six_for_the_rainbow() {
        use crate::protocol::LedParam;
        let reply = |packet: &[u8]| {
            let mut r = packet.to_vec();
            r[0] = 0x87;
            r
        };
        for id in [149, 4037] {
            let d = by_id(id).expect("board present");
            assert!(d.led_flags_low, "device {id}");
            assert!(!d.led_flags_swapped, "device {id}");
            assert_eq!(d.led_flags_source, "vendor driver");
            let wire = d.led_wire();
            assert_eq!(wire.brightness_max, 6, "device {id}");
            let mut led = LedParam {
                mode: 4,
                speed: 2,
                brightness: 6,
                option: 1,
                dazzle: true,
                r: 10,
                g: 20,
                b: 30,
            };
            let rainbow = led.to_packet_for(wire);
            assert_eq!(rainbow[3], 6, "brightness is not clamped to 4");
            assert_eq!(rainbow[4], 0x16, "option 1, rainbow 6");
            assert!(
                LedParam::from_reply_for(&reply(&rainbow), wire)
                    .unwrap()
                    .dazzle
            );
            led.dazzle = false;
            let fixed = led.to_packet_for(wire);
            assert_eq!(fixed[4], 0x17, "option 1, packet colour 7");
            let back = LedParam::from_reply_for(&reply(&fixed), wire).unwrap();
            assert!(!back.dazzle);
            assert_eq!((back.r, back.g, back.b), (10, 20, 30));
            // Preset 3 is this lineage's orange, not the common table's.
            let mut preset = fixed;
            preset[4] = 0x03;
            let back = LedParam::from_reply_for(&reply(&preset), wire).unwrap();
            assert_eq!((back.r, back.g, back.b), (0xFF, 0x50, 0x00));
            assert_eq!(
                led_flags_note(&d, None),
                "6 rainbow, 7 fixed (vendor driver)"
            );
            assert_eq!(
                led_flags_note(&d, Some(true)),
                "6 rainbow, 7 fixed (vendor driver)"
            );
        }
        let lk67 = by_id(149).unwrap().light.expect("LK67 table");
        let modes: Vec<u8> = lk67.effects.iter().map(|e| e.mode).collect();
        assert_eq!(modes, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16]);
    }

    /// Drawing is granted per lineage, never per family alone. yc3123 boards
    /// live in gen2 beside ry5088 boards that forward frames to a display
    /// chip, so the prefix test is what keeps those refused.
    #[test]
    fn k8_draws_under_the_yc500_rules() {
        let k8 = by_id(1055).expect("K8 present");
        assert_eq!(k8.family, "yc500");
        let screen = k8.screen.as_ref().expect("driver records the screen");
        assert_eq!((screen.w, screen.h, screen.layers), (128, 128, 5));
        assert_eq!(screen.mode, "16");
        assert!(!screen.read_only);
        let rules = k8.screen_draw().expect("K8 draws");
        assert_eq!(rules.max_frame, usize::from(u16::MAX));
        assert!(128 * 128 * 2 <= rules.max_frame);
        // A read-only record still refuses, whatever the family.
        let mut held = k8.clone();
        held.screen.as_mut().unwrap().read_only = true;
        assert!(held.screen_draw().is_none());
    }

    /// 141 frames of 0xE000 end exactly where the RT100's stills begin.
    #[test]
    fn animation_cap_stays_below_the_stills() {
        let rt100 = by_id(1379).expect("RT100 present");
        let cap = rt100.screen_draw().unwrap().anim_frames;
        assert_eq!(cap, 141);
        assert_eq!(0x1000 + cap * 0xE000, 0x7B7000);
        assert_eq!(by_id(1055).unwrap().screen_draw().unwrap().anim_frames, 194);
        // Same panel and family as the RT100, but no image was read.
        let grid98 = by_id(4038).expect("Grid98 present");
        assert_eq!(grid98.screen_draw().unwrap().anim_frames, 0);
        assert_eq!(by_id(1195).unwrap().screen_draw().unwrap().anim_frames, 0);
        assert_eq!(by_id(2895).unwrap().screen_draw().unwrap().anim_frames, 0);
        // Mode 24 has no animation evidence, whatever the id.
        let mut wide = rt100.clone();
        wide.screen.as_mut().unwrap().mode = "24".into();
        assert_eq!(wide.screen_draw().unwrap().anim_frames, 0);
    }

    #[test]
    fn k75_wide_frames_are_device_specific() {
        let k75 = by_id(1195).unwrap();
        let rules = k75.screen_draw().unwrap();
        assert_eq!(rules.max_frame, 115200);
        assert_eq!(rules.max_dim, 255);
        assert!(!rules.mode24);
        let mut other = k75.clone();
        other.id = 1196;
        assert_eq!(other.screen_draw().unwrap().max_frame, 65535);
        other.family = "unknown".into();
        assert!(other.screen_draw().is_none());
        assert!(by_id(333).unwrap().bulk_keymap);
        assert_eq!(by_id(938).unwrap().screen.unwrap().w, 96);
    }

    #[test]
    fn only_the_two_evidenced_displays_are_cleared() {
        for id in [1379, 1055] {
            assert!(by_id(id).expect("present").screen_clear(), "{id}");
        }
        // A display that draws is not thereby one that is erased.
        for id in [1195, 2895, 2454, 1724] {
            assert!(!by_id(id).expect("present").screen_clear(), "{id}");
        }
    }

    #[test]
    fn screen_draw_follows_the_lineage() {
        let rt85 = by_id(2895).expect("RT85 present");
        assert_eq!(rt85.family, "gen2");
        assert!(rt85.internal_name.starts_with("yc3123_"));
        let rules = rt85.screen_draw().expect("yc3123 draws");
        let screen = rt85.screen.expect("RT85 has a screen");
        // 320x172 RGB565 is 110080 bytes: over the u16, within the u32.
        assert!(usize::from(screen.w) * usize::from(screen.h) * 2 <= rules.max_frame);
        assert!(!rules.mode24, "mode 24 has no yc3123 image behind it");

        let rt100 = by_id(1379).expect("RT100 present");
        assert_eq!(rt100.family, "yc500");
        let rules = rt100.screen_draw().expect("yc500 draws");
        assert_eq!(rules.max_frame, usize::from(u16::MAX));
        assert!(rules.mode24);

        // The k2401e is yc3121-lineage with a 121552-byte panel and no
        // published firmware; its frame must still exceed the u16 limit.
        let k2401e = by_id(3430).expect("k2401e present");
        assert_eq!(k2401e.family, "yc500");
        let rules = k2401e.screen_draw().expect("family gate passes");
        let screen = k2401e.screen.expect("k2401e has a screen");
        assert!(usize::from(screen.w) * usize::from(screen.h) * 2 > rules.max_frame);

        // The ry5088 display chip parses the same layout, evidenced from
        // its own firmware, but reads the box as low bytes only.
        let nj81 = by_id(2454).expect("NJ81-CP present");
        assert_eq!(nj81.family, "gen2");
        let rules = nj81.screen_draw().expect("ry5088 draws");
        assert_eq!(rules.max_frame, usize::from(u16::MAX));
        assert_eq!(rules.max_dim, 255);
        assert!(!rules.mode24, "gen2 has no mode 24 opcode at all");

        // A gen2 lineage whose firmware was never disassembled stays
        // refused, family alone is not evidence.
        let other = all()
            .into_iter()
            .find(|d| {
                d.family == "gen2"
                    && d.screen.is_some()
                    && (d.internal_name.starts_with("ry6609_")
                        || d.internal_name.starts_with("ry6602_"))
            })
            .expect("an ry66xx screen board is in the registry");
        assert!(other.screen_draw().is_none(), "{}", other.internal_name);
    }

    /// The 320px ry5088 panels arrive at the chip as a width of 64, because
    /// it reads the box's low byte and subtracts. They must be refused on
    /// size, not drawn wrong.
    #[test]
    fn oversized_panels_are_refused_where_the_box_is_a_low_byte() {
        for id in [3728u32, 4051, 4161] {
            let d = by_id(id).unwrap_or_else(|| panic!("device {id} present"));
            let rules = d.screen_draw().expect("ry5088 lineage draws");
            let screen = d.screen.expect("has a screen");
            assert!(
                screen.w > rules.max_dim || screen.h > rules.max_dim,
                "device {id} should trip the dimension limit"
            );
        }
    }

    #[test]
    fn every_device_has_a_family_and_unevidenced_ones_are_read_only() {
        for d in all() {
            assert!(!d.family.is_empty(), "device {} has no family", d.id);
            let known = matches!(d.family.as_str(), "yc500" | "gen2");
            assert_eq!(d.writes_supported(), known, "device {}", d.id);
        }
    }

    /// Boards and corrections the vendor bundle cannot supply: one the vendor
    /// removed, one it never listed, and boards it points at the wrong layout.
    /// `tools/extract_vendor_data.py` merges `data/devices.extra.json` into the
    /// registry it writes, so regenerating without the extras silently drops
    /// real hardware or reinstates a layout known to be wrong. Fail instead.
    ///
    /// Whole entries are checked field by field. An `_override` entry carries
    /// only the fields it replaces, so each is compared on its own terms.
    #[test]
    fn hand_added_boards_survive_a_regeneration() {
        static EXTRA_JSON: &str = include_str!("../../src-tauri/data/devices.extra.json");
        let entries: Vec<serde_json::Value> =
            serde_json::from_str(EXTRA_JSON).expect("devices.extra.json parses");
        assert!(!entries.is_empty(), "extras file is empty");
        let mut wholes = 0;
        let mut overrides = 0;
        for e in entries {
            let id = e["id"].as_u64().expect("every entry has an id") as u32;
            let got = by_id(id)
                .unwrap_or_else(|| panic!("device {id} is in the extras but not the registry"));
            if e.get("_override")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                overrides += 1;
                let have = serde_json::to_value(&got).unwrap();
                for (key, want) in e.as_object().unwrap() {
                    if key.starts_with('_') || key == "id" {
                        continue;
                    }
                    assert_eq!(
                        &have[key], want,
                        "device {id} field {key} lost its override"
                    );
                }
            } else {
                wholes += 1;
                let want: DeviceSpec =
                    serde_json::from_value(e).expect("whole entry parses as DeviceSpec");
                assert_eq!(got.family, want.family, "device {id} family");
                assert_eq!(got.vendor_id, want.vendor_id, "device {id} vendor id");
                assert_eq!(got.product_id, want.product_id, "device {id} product id");
                // The extractor may point a board at its own keymap's copy of
                // the picture the entry names, `Name~k2`; the name still holds.
                // An entry may also name a copy outright, for a board whose
                // keymap is known but whose id the extractor cannot group.
                let base = got.key_layout.split("~k").next().unwrap_or("");
                assert!(
                    got.key_layout == want.key_layout || base == want.key_layout,
                    "device {id} layout: {} is not {}",
                    got.key_layout,
                    want.key_layout
                );
            }
        }
        assert!(wholes > 0 && overrides > 0, "expected both kinds of entry");
    }

    /// A layout named `Local*` is hand-maintained from hardware evidence for a
    /// board no vendor layout fits. It survives regeneration only because the
    /// file says `"local": true`; a tool that rewrites one and drops the flag
    /// leaves a file the next extraction deletes, and the boards pointing at it
    /// fall back to a bare slot grid with nothing failing in between.
    #[test]
    fn local_layouts_stay_local() {
        static LOCAL: &[(&str, &str)] = &[
            (
                "Local70_Epomaker_ShadowX",
                include_str!("../../src/lib/layouts/vendor/Local70_Epomaker_ShadowX.json"),
            ),
            (
                "Local83_Feker_K75",
                include_str!("../../src/lib/layouts/vendor/Local83_Feker_K75.json"),
            ),
            (
                "Local108_Siukie_PL108W",
                include_str!("../../src/lib/layouts/vendor/Local108_Siukie_PL108W.json"),
            ),
            (
                "Local109_Akko_5108BPlus_Nordic",
                include_str!("../../src/lib/layouts/vendor/Local109_Akko_5108BPlus_Nordic.json"),
            ),
            (
                "Local100_Epomaker_RT100_Wired",
                include_str!("../../src/lib/layouts/vendor/Local100_Epomaker_RT100_Wired.json"),
            ),
            (
                "Local61_Veekos_Shine60",
                include_str!("../../src/lib/layouts/vendor/Local61_Veekos_Shine60.json"),
            ),
            (
                "Local98_Rongyuan_940v3",
                include_str!("../../src/lib/layouts/vendor/Local98_Rongyuan_940v3.json"),
            ),
            (
                "Local69_Akko_3068BPlus",
                include_str!("../../src/lib/layouts/vendor/Local69_Akko_3068BPlus.json"),
            ),
            (
                "Local82_MonsGeek_M1_V5_TMR",
                include_str!("../../src/lib/layouts/vendor/Local82_MonsGeek_M1_V5_TMR.json"),
            ),
            (
                "Local82_MonsGeek_M1_V5_TMR_V2",
                include_str!("../../src/lib/layouts/vendor/Local82_MonsGeek_M1_V5_TMR_V2.json"),
            ),
            (
                "Local81_Keydous_NJ81_MAX_CP",
                include_str!("../../src/lib/layouts/vendor/Local81_Keydous_NJ81_MAX_CP.json"),
            ),
            (
                "Local87_Akko_5087S",
                include_str!("../../src/lib/layouts/vendor/Local87_Akko_5087S.json"),
            ),
            (
                "Local64_Epomaker_EP64",
                include_str!("../../src/lib/layouts/vendor/Local64_Epomaker_EP64.json"),
            ),
            (
                "Local81_Darmoshark_K8",
                include_str!("../../src/lib/layouts/vendor/Local81_Darmoshark_K8.json"),
            ),
            (
                "Local67_GamaKay_LK67",
                include_str!("../../src/lib/layouts/vendor/Local67_GamaKay_LK67.json"),
            ),
            (
                "Local81_Miller_GM081",
                include_str!("../../src/lib/layouts/vendor/Local81_Miller_GM081.json"),
            ),
            (
                "Local68_CAROTMAS_Mars68_PRO",
                include_str!("../../src/lib/layouts/vendor/Local68_CAROTMAS_Mars68_PRO.json"),
            ),
            (
                "Local82_Akko_MU02",
                include_str!("../../src/lib/layouts/vendor/Local82_Akko_MU02.json"),
            ),
            (
                "Local98_1stPlayer_T98",
                include_str!("../../src/lib/layouts/vendor/Local98_1stPlayer_T98.json"),
            ),
            (
                "Local98_RoyalAxe_Y98",
                include_str!("../../src/lib/layouts/vendor/Local98_RoyalAxe_Y98.json"),
            ),
            (
                "Local87_Akko_5087V5TMR",
                include_str!("../../src/lib/layouts/vendor/Local87_Akko_5087V5TMR.json"),
            ),
            (
                "Local68_Ajazz_ALUX68_Plus",
                include_str!("../../src/lib/layouts/vendor/Local68_Ajazz_ALUX68_Plus.json"),
            ),
            (
                "Local98_Akko_3098B",
                include_str!("../../src/lib/layouts/vendor/Local98_Akko_3098B.json"),
            ),
            (
                "Local68_Chronos68",
                include_str!("../../src/lib/layouts/vendor/Local68_Chronos68.json"),
            ),
            (
                "Local81_DarmosharkTop75",
                include_str!("../../src/lib/layouts/vendor/Local81_DarmosharkTop75.json"),
            ),
            (
                "Local87_KiiP_Y87",
                include_str!("../../src/lib/layouts/vendor/Local87_KiiP_Y87.json"),
            ),
            (
                "Local82_K600B82",
                include_str!("../../src/lib/layouts/vendor/Local82_K600B82.json"),
            ),
            (
                "Local87_Typhoon_TKL",
                include_str!("../../src/lib/layouts/vendor/Local87_Typhoon_TKL.json"),
            ),
            (
                "Local81_KOODO_Solar",
                include_str!("../../src/lib/layouts/vendor/Local81_KOODO_Solar.json"),
            ),
            (
                "Local82_VGN_Neon75_Extreme",
                include_str!("../../src/lib/layouts/vendor/Local82_VGN_Neon75_Extreme.json"),
            ),
            (
                "Local82_Akko_5075B_Plus_S",
                include_str!("../../src/lib/layouts/vendor/Local82_Akko_5075B_Plus_S.json"),
            ),
            (
                "Local81_Atas_A75",
                include_str!("../../src/lib/layouts/vendor/Local81_Atas_A75.json"),
            ),
            (
                "Local61_Luminkey60_Pro",
                include_str!("../../src/lib/layouts/vendor/Local61_Luminkey60_Pro.json"),
            ),
            (
                "Local68_Akko_MOD68",
                include_str!("../../src/lib/layouts/vendor/Local68_Akko_MOD68.json"),
            ),
            (
                "Local105_Siukie_ACH105W",
                include_str!("../../src/lib/layouts/vendor/Local105_Siukie_ACH105W.json"),
            ),
            (
                "Local80_Epomaker_TH80",
                include_str!("../../src/lib/layouts/vendor/Local80_Epomaker_TH80.json"),
            ),
            (
                "Local98_Epomaker_RT100_Wired",
                include_str!("../../src/lib/layouts/vendor/Local98_Epomaker_RT100_Wired.json"),
            ),
            (
                "Local83_Akko_Air01",
                include_str!("../../src/lib/layouts/vendor/Local83_Akko_Air01.json"),
            ),
            (
                "Local80_Gamakay_TK75_PRO",
                include_str!("../../src/lib/layouts/vendor/Local80_Gamakay_TK75_PRO.json"),
            ),
            (
                "Local80_Keydous_NJ80_AP500",
                include_str!("../../src/lib/layouts/vendor/Local80_Keydous_NJ80_AP500.json"),
            ),
            (
                "Local86_SIKAKEYB_SK5_Wired",
                include_str!("../../src/lib/layouts/vendor/Local86_SIKAKEYB_SK5_Wired.json"),
            ),
            (
                "Local88_Cherry_MX82_TMR_DE",
                include_str!("../../src/lib/layouts/vendor/Local88_Cherry_MX82_TMR_DE.json"),
            ),
            (
                "Local102_AttackShark_X98HE",
                include_str!("../../src/lib/layouts/vendor/Local102_AttackShark_X98HE.json"),
            ),
            (
                "Local84_Keydous_NJ87",
                include_str!("../../src/lib/layouts/vendor/Local84_Keydous_NJ87.json"),
            ),
            (
                "Local82_Feker_IK75_Pro",
                include_str!("../../src/lib/layouts/vendor/Local82_Feker_IK75_Pro.json"),
            ),
            (
                "Local66_Ousaid_DK67_V2",
                include_str!("../../src/lib/layouts/vendor/Local66_Ousaid_DK67_V2.json"),
            ),
            (
                "Local87_Siukie_PL87W",
                include_str!("../../src/lib/layouts/vendor/Local87_Siukie_PL87W.json"),
            ),
            (
                "Local81_Nyfter_HE82K",
                include_str!("../../src/lib/layouts/vendor/Local81_Nyfter_HE82K.json"),
            ),
            (
                "Local84_CoolKiller_CK75",
                include_str!("../../src/lib/layouts/vendor/Local84_CoolKiller_CK75.json"),
            ),
            (
                "Local97_Akko_MOD003",
                include_str!("../../src/lib/layouts/vendor/Local97_Akko_MOD003.json"),
            ),
        ];
        for (name, text) in LOCAL {
            let v: serde_json::Value = serde_json::from_str(text).expect("parses");
            assert_eq!(
                v["local"],
                serde_json::json!(true),
                "{name} lost its local flag"
            );
            assert!(
                all().iter().any(|d| d.key_layout == *name),
                "no board points at {name}, so nothing keeps it honest"
            );
        }
        for d in all().iter().filter(|d| d.key_layout.starts_with("Local")) {
            assert!(
                LOCAL.iter().any(|(name, _)| *name == d.key_layout),
                "device {} names a local layout this test does not check exists",
                d.id
            );
        }
    }

    /// A bundle has to name the build it came from, or a report from between
    /// two releases cannot be placed. The commit is absent in a tarball build,
    /// so only the version prefix is guaranteed.
    #[test]
    fn build_id_starts_with_the_version() {
        let id = build_id();
        println!("build id: {id}");
        assert!(
            id.starts_with(env!("CARGO_PKG_VERSION")),
            "build id {id} does not start with the crate version"
        );
    }

    #[test]
    fn bulk_keymap_boards_are_plain_yc500() {
        for d in all().iter().filter(|d| d.bulk_keymap) {
            assert_ne!(
                d.family, "gen2",
                "device {} bulk keymap on a gen2 board",
                d.id
            );
            assert!(!d.magnetic, "device {} bulk keymap with sub-layers", d.id);
        }
    }

    #[test]
    fn side_light_flag_tracks_the_registry_layout() {
        for d in all() {
            assert_eq!(
                d.features.side_light,
                !d.side_light_layout.is_empty(),
                "device {} disagrees about its edge light",
                d.id
            );
        }
    }

    #[test]
    fn discovery_covers_every_vendor_in_the_registry() {
        let ids = vendor_ids();
        assert!(
            ids.contains(&crate::protocol::VENDOR_ID),
            "the ROYUAN OEM id"
        );
        // A board whose vendor id is not scanned for can never be found, no
        // matter what the support list says about it.
        for d in all() {
            assert!(
                ids.contains(&d.vendor_id),
                "device {} ({:04x}) is in the registry but would never be discovered",
                d.id,
                d.vendor_id
            );
        }
        assert!(
            ids.len() > 1,
            "the registry has boards under several vendor ids; do not hardcode one"
        );
    }

    /// The udev rule is written out in three places and has drifted in two of
    /// them already. A vendor id missing from any one of them leaves that
    /// board's node owned by root, and the app reports "no device" with the
    /// keyboard plugged in, which reads as the rule having failed rather than
    /// being incomplete.
    #[test]
    fn every_copy_of_the_udev_rule_covers_the_whole_registry() {
        let copies = [
            // installed by the .deb, .rpm and Arch packages
            (
                "packaging/70-sharkfin.rules",
                include_str!("../../../packaging/70-sharkfin.rules"),
            ),
            // offered for pasting by the Linux permission panel
            (
                "app/src/components/PermissionNotice.tsx",
                include_str!("../../src/components/PermissionNotice.tsx"),
            ),
            // inlined in every release's notes
            (
                ".github/release-notes.md",
                include_str!("../../../.github/release-notes.md"),
            ),
        ];
        for (what, text) in copies {
            for vid in vendor_ids() {
                assert!(
                    text.contains(&format!("{vid:04x}")),
                    "vendor {vid:04x} is missing from the udev rule in {what}"
                );
            }
        }
    }

    #[test]
    fn labels_are_never_empty() {
        for d in all() {
            assert!(!d.label().trim().is_empty(), "device {} has no label", d.id);
        }
    }
}
