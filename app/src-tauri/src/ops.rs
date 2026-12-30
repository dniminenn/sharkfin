// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! The conversations a command has with a board.
//!
//! A command is three parts: read some state, talk to the board, write the
//! state back. The first and third differ between the two backends, because
//! one holds a `Mutex` on a worker thread and the other a `RefCell` in a
//! browser. The middle does not, so it lives here, once, over [`Wire`].

use crate::protocol::{
    cmd, family_cmds, gen2, hall, Checksum, FamilyCmds, KbOptions, LedParam, SledParam, SleepTimes,
    REPORT_LEN,
};
use crate::registry::{DeviceSpec, ScreenSpec};
use crate::session::DeviceSettings;
use crate::wire::{Wire, WireError};

/// A board whose family sharkfin does not know cannot be addressed: the
/// families share opcodes that mean different things.
pub fn need(fc: Option<&'static FamilyCmds>) -> Result<&'static FamilyCmds, WireError> {
    fc.ok_or_else(|| WireError::Protocol("this board's protocol family is unknown".into()))
}

pub fn check_macro_slot(slot: u8) -> Result<(), String> {
    if slot >= crate::protocol::MACRO_SLOTS {
        return Err(format!(
            "macro slot {slot} out of range (0..{})",
            crate::protocol::MACRO_SLOTS
        ));
    }
    Ok(())
}

/// The picture slots a display has: the vendor record's `layer` count,
/// at least one.
pub fn screen_slots(screen: &ScreenSpec) -> u8 {
    screen.layers.max(1)
}

/// What the last picture upload did. The bundle cannot say whether a
/// picture showed, but it can say whether the display took it, which is
/// the question a report from an unconfirmed lineage has to answer.
#[derive(Clone, Debug)]
pub struct ScreenOutcome {
    pub device: u32,
    pub slot: u8,
    pub slots: u8,
    /// 1 for a still. An animation has its own store and no slot.
    pub frames: usize,
    pub accepted: bool,
    pub pages: usize,
}

impl ScreenOutcome {
    pub fn note(&self) -> String {
        let what = if self.frames > 1 {
            format!("animation of {} frames", self.frames)
        } else {
            format!("slot {} of {}", self.slot + 1, self.slots)
        };
        if self.accepted {
            format!("{what} accepted, {} pages sent", self.pages)
        } else {
            format!("{what}: the display did not answer the announce")
        }
    }
}

/// The packets of an animation for this board, or why it takes none.
/// `rgb` is every frame end to end, each `w * h * 3` row-major, each the
/// full panel. The wire format is `protocol::screen_animation_packets`.
pub fn screen_animation(
    spec: &DeviceSpec,
    rgb: &[u8],
    frames: usize,
    delay: u8,
) -> Result<([u8; REPORT_LEN], Vec<[u8; REPORT_LEN]>), String> {
    let screen = spec
        .screen
        .as_ref()
        .ok_or("this board has no display sharkfin knows the size of")?;
    let cap = spec.screen_draw().map_or(0, |rules| rules.anim_frames);
    if cap == 0 {
        return Err("sharkfin cannot send an animation to this board yet".into());
    }
    if frames < 2 {
        return Err("an animation needs at least two frames".into());
    }
    if frames > cap {
        return Err(format!(
            "this display holds {cap} animation frames and this one has {frames}"
        ));
    }
    let each = usize::from(screen.w) * usize::from(screen.h) * 3;
    if rgb.len() != each * frames {
        return Err("the frames do not match the display size".into());
    }
    let data = rgb
        .chunks(each)
        .map(|frame| crate::protocol::screen_pixels(frame, screen.w, screen.h, &screen.mode))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(crate::protocol::screen_animation_packets(
        &data,
        delay,
        (0, 0, screen.w, screen.h),
    ))
}

/// Whether the board addresses profiles as `profile * 4 + sublayer`.
pub fn scaled_profiles(spec: &DeviceSpec) -> bool {
    spec.family == "yc500" && spec.magnetic
}

pub fn hall_format(spec: &DeviceSpec, revision: Option<u16>) -> Result<hall::Columns, String> {
    if !spec.hall_reads(revision) {
        return Err(format!(
            "{} has no magnetic switches sharkfin can read",
            spec.label()
        ));
    }
    hall::Columns::for_board(&spec.family, revision)
        .ok_or_else(|| "no switch column format for this family".to_string())
}

pub fn key_write_packet(
    fc: &'static FamilyCmds,
    profile: u8,
    sublayer: u8,
    slot: u8,
    value: [u8; 4],
    fn_layer: bool,
) -> Result<[u8; REPORT_LEN], WireError> {
    if fc.name == "gen2" {
        return Ok(if fn_layer {
            gen2::set_fn_key_packet(profile, slot, value)
        } else {
            gen2::set_layer_key_packet(profile, slot, sublayer, value)
        });
    }
    let opcode = if fn_layer {
        fc.set_fn_one
    } else {
        fc.set_key_one
    }
    .ok_or_else(|| WireError::Protocol("no single-slot key write for this family".into()))?;
    let mut pkt = crate::protocol::packet(opcode, &[profile, slot], Checksum::Bit7);
    pkt[8..12].copy_from_slice(&value);
    Ok(pkt)
}

/// How a flash upload is spaced: between pages, and after the last one.
/// The backends own the cooldown before it.
#[derive(Clone, Copy)]
pub struct FlashPace {
    pub page_gap_ms: u64,
    pub settle_ms: u64,
}

/// One whole layer through the yc500 bulk upload, for boards whose firmware
/// drops the single-slot write (`DeviceSpec::bulk_keymap`). Lands in flash
/// on page 8.
pub async fn write_layer_bulk<W: Wire>(
    w: &W,
    fc: &'static FamilyCmds,
    profile: u8,
    matrix: &[u8; 512],
    fn_layer: bool,
    pace: FlashPace,
) -> Result<(), WireError> {
    if fc.name != "yc500" {
        return Err(WireError::Protocol(
            "bulk keymap writes are a yc500 path".into(),
        ));
    }
    for pkt in crate::protocol::yc500_bulk_layer_packets(profile, matrix, fn_layer) {
        w.send(&pkt).await?;
        w.sleep_ms(pace.page_gap_ms).await;
    }
    w.sleep_ms(pace.settle_ms).await;
    Ok(())
}

/// Read the layer, change one slot, write it back whole. Slots 126 and 127
/// are past what the upload carries.
pub async fn write_slot_bulk<W: Wire>(
    w: &W,
    fc: &'static FamilyCmds,
    profile: u8,
    slot: u8,
    value: [u8; 4],
    fn_layer: bool,
    pace: FlashPace,
) -> Result<(), WireError> {
    if slot >= 126 {
        return Err(WireError::Protocol(format!(
            "slot {slot} is past what this board's keymap upload carries"
        )));
    }
    let mut matrix: [u8; 512] = read_matrix(w, fc, profile, 0, fn_layer)
        .await?
        .try_into()
        .map_err(|_| WireError::Protocol("keymap read came back short".into()))?;
    let at = usize::from(slot) * 4;
    matrix[at..at + 4].copy_from_slice(&value);
    write_layer_bulk(w, fc, profile, &matrix, fn_layer, pace).await
}

/// Whether a dropped single-slot write may switch this board to the
/// whole-layer upload. The upload is evidenced on plain yc500 images only,
/// its profile byte is not the scaled slot magnetic boards use, and it
/// never carries slots 126 and 127.
pub fn bulk_fallback_allowed(spec: &DeviceSpec, sublayer: u8, slot: u8) -> bool {
    spec.family == "yc500" && !spec.magnetic && sublayer == 0 && slot < 126
}

/// One slot through the single-slot write, then read back. `Ok(true)` when
/// the slot holds the value. yc500 firmware without the write drops the
/// packet, so a miss is the signal to switch the board to the whole-layer
/// upload; three looks with a growing gap so one slow answer does not. A
/// reply led by the write opcode is the board handing back our own report,
/// not a page. gen2 is not checked: its write is firmware evidenced and its
/// bulk shape is another register.
pub async fn write_slot_checked<W: Wire>(
    w: &W,
    fc: &'static FamilyCmds,
    profile: u8,
    sublayer: u8,
    slot: u8,
    value: [u8; 4],
    fn_layer: bool,
) -> Result<bool, WireError> {
    let pkt = key_write_packet(fc, profile, sublayer, slot, value, fn_layer)?;
    w.send(&pkt).await?;
    if fc.name != "yc500" {
        return Ok(true);
    }
    let opcode = if fn_layer {
        cmd::GET_FN
    } else {
        fc.get_keymatrix
    };
    let at = usize::from(slot % 16) * 4;
    for wait in [w.settle_ms(), 50, 150] {
        w.sleep_ms(wait).await;
        let page = w
            .read_raw_page(opcode, &[profile, slot / 16], Checksum::Bit7)
            .await?;
        if page[0] == pkt[0] {
            continue;
        }
        if page[at..at + 4] == value {
            return Ok(true);
        }
    }
    Ok(false)
}

/// One 512-byte keymap layer, eight raw pages.
pub async fn read_matrix<W: Wire>(
    w: &W,
    fc: &'static FamilyCmds,
    profile: u8,
    sublayer: u8,
    fn_layer: bool,
) -> Result<Vec<u8>, WireError> {
    let mut matrix = Vec::with_capacity(512);
    for page in 0..8u8 {
        let (opcode, payload): (u8, Vec<u8>) = match (fc.name == "gen2", fn_layer) {
            (true, false) => (
                fc.get_keymatrix,
                gen2::keymatrix_layer_read_payload(profile, page, sublayer).to_vec(),
            ),
            (true, true) => (cmd::GET_FN, gen2::fn_read_payload(profile, page).to_vec()),
            (false, false) => (fc.get_keymatrix, vec![profile, page]),
            (false, true) => (cmd::GET_FN, vec![profile, page]),
        };
        let reply = w.read_raw_page(opcode, &payload, Checksum::Bit7).await?;
        matrix.extend_from_slice(&reply);
    }
    Ok(matrix)
}

/// The firmware revision word, `None` when the family is unknown or the
/// board does not answer.
pub async fn read_revision<W: Wire>(w: &W, spec: &DeviceSpec) -> Option<u16> {
    read_revision_for(w, family_cmds(&spec.family)?).await
}

/// `0x80` bytes 1..3. gen2 answers that with zeros over the cable (the
/// vendor's gen2 driver calls it the RF version) and carries the keyboard's
/// version in the identify reply at bytes 7..9, so that is read next.
pub async fn read_revision_for<W: Wire>(w: &W, fc: &FamilyCmds) -> Option<u16> {
    let op = fc.get_revision?;
    let rev = w.roundtrip(op, &[], Checksum::Bit7).await.ok()?;
    if let Some(v) = revision_word(&rev, 1) {
        return Some(v);
    }
    if fc.name != "gen2" {
        return None;
    }
    let ident = w
        .roundtrip(cmd::GET_USB_VERSION, &[], Checksum::Bit7)
        .await
        .ok()?;
    revision_word(&ident, 7)
}

/// `(reply[at + 1] << 8) | reply[at]`. Zero counts as no answer.
pub fn revision_word(reply: &[u8], at: usize) -> Option<u16> {
    let v = (u16::from(*reply.get(at + 1)?) << 8) | u16::from(*reply.get(at)?);
    (v != 0).then_some(v)
}

/// Each nibble is a decimal digit: 0x0814 is "8.14", the digits the vendor's
/// package names carry.
pub fn format_revision(v: Option<u16>) -> String {
    match v {
        Some(v) => format!("{:x}.{:02x}", v >> 8, v & 0xFF),
        None => "unknown".into(),
    }
}

/// The sweep a board answers when it is not in the registry: enough for
/// `derive` to name its family and bake a picture.
pub async fn derive_sweep<W: Wire>(
    w: &W,
    id: u32,
    vendor_id: u16,
    product_id: u16,
    product: &str,
) -> Option<DeviceSpec> {
    let r89 = w.read_raw_page(0x89, &[0, 0], Checksum::Bit7).await.ok()?;
    let r8a = w
        .read_raw_page(0x8A, &[0, 0xFF, 0, 0], Checksum::Bit7)
        .await
        .ok()?;
    let r91 = w.read_raw_page(0x91, &[], Checksum::Bit7).await.ok()?;
    let r92 = w.read_raw_page(0x92, &[], Checksum::Bit7).await.ok()?;
    let family = crate::derive::detect_family(&r89, &r8a, &r91, &r92)?;
    let mut keymap = Vec::with_capacity(512);
    for page in 0..8u8 {
        let reply = if family == "gen2" {
            w.read_raw_page(0x8A, &gen2::keymatrix_read_payload(0, page), Checksum::Bit7)
                .await
                .ok()?
        } else {
            w.read_raw_page(0x89, &[0, page], Checksum::Bit7)
                .await
                .ok()?
        };
        keymap.extend_from_slice(&reply);
    }
    let before = w.read_raw_page(0x97, &[], Checksum::Bit7).await.ok()?;
    let oled = w.read_raw_page(0xAD, &[], Checksum::Bit7).await.ok()?;
    let sweep = crate::derive::Sweep {
        r89: &r89,
        r8a: &r8a,
        r91: &r91,
        r92: &r92,
        oled: &oled,
        before_oled: &before,
        keymap: &keymap,
    };
    log::info!("device id {id} is not in the registry; answers as {family}");
    Some(crate::derive::derive_spec(
        id, vendor_id, product_id, product, family, &sweep,
    ))
}

/// The effect block as the board reports it.
pub async fn read_led_param<W: Wire>(
    w: &W,
    wire: crate::protocol::LedWire,
) -> Result<LedParam, WireError> {
    let reply = w.roundtrip(cmd::GET_LEDPARAM, &[], Checksum::Bit7).await?;
    LedParam::from_reply_for(&reply, wire)
        .ok_or_else(|| WireError::Protocol("unexpected LED reply".into()))
}

/// The Device page in one exchange.
pub async fn read_settings<W: Wire>(
    w: &W,
    fc: &'static FamilyCmds,
    has_side_light: bool,
    swapped: bool,
) -> Result<DeviceSettings, WireError> {
    let deb = w.roundtrip(fc.get_debounce, &[], Checksum::Bit7).await?;
    let slp = w.roundtrip(fc.get_sleeptime, &[], Checksum::Bit7).await?;
    let opt = match fc.kboption {
        Some((_, get)) => Some(w.roundtrip(get, &[0], Checksum::Bit7).await?),
        None => None,
    };
    let revision = format_revision(read_revision_for(w, fc).await);
    let auto = match fc.auto_os {
        Some((_, get)) => w.roundtrip(get, &[], Checksum::Bit7).await.ok(),
        None => None,
    };
    let sled = match (has_side_light, fc.sled) {
        (true, Some((_, get))) => w
            .roundtrip(get, &[], Checksum::Bit7)
            .await
            .ok()
            .and_then(|r| SledParam::from_reply_on(&r, swapped)),
        _ => None,
    };
    Ok(DeviceSettings {
        debounce: deb[fc.debounce_at],
        sleep: SleepTimes::from_reply_expecting(&slp, fc.get_sleeptime, fc.sleep_reply_at)
            .ok_or_else(|| WireError::Protocol("bad SLEEPTIME reply".into()))?,
        options: match (opt, fc.kboption) {
            (Some(o), Some((_, get))) => Some(
                KbOptions::from_reply_expecting(&o, get)
                    .ok_or_else(|| WireError::Protocol("bad KBOPTION reply".into()))?,
            ),
            _ => None,
        },
        revision,
        auto_os: auto.map(|r| r[1] == 1).unwrap_or(false),
        side_light: sled,
    })
}

/// Do not sweep 0x80.. blind. gen2 0xAC erases the flash chip; on yc500 the
/// same byte is the 0x2C display erase. The sweep runs before the family is
/// known. Every entry must be a harmless read in both families.
///
/// Keymap pages go in so a report names the layout without a second trip.
const BUNDLE_PROBES: &[(&str, u8, &[u8])] = &[
    ("0x80 revision", 0x80, &[]),
    ("0x83 report rate (gen2)", 0x83, &[]),
    ("0x84 profile (gen2)", 0x84, &[]),
    ("0x85 profile (yc500)", 0x85, &[]),
    ("0x86 options/debounce", 0x86, &[0]),
    ("0x87 backlight", 0x87, &[]),
    ("0x88 edge light", 0x88, &[]),
    ("0x89 keymap/options p0", 0x89, &[0, 0]),
    ("0x89 keymap (yc500) p1", 0x89, &[0, 1]),
    ("0x89 keymap (yc500) p2", 0x89, &[0, 2]),
    ("0x89 keymap (yc500) p3", 0x89, &[0, 3]),
    ("0x89 keymap (yc500) p4", 0x89, &[0, 4]),
    ("0x89 keymap (yc500) p5", 0x89, &[0, 5]),
    ("0x89 keymap (yc500) p6", 0x89, &[0, 6]),
    ("0x89 keymap (yc500) p7", 0x89, &[0, 7]),
    ("0x89 keymap (yc500) p8", 0x89, &[0, 8]),
    ("0x8A keymap (gen2) p0", 0x8A, &[0, 0xFF, 0, 0]),
    ("0x8A keymap (gen2) p1", 0x8A, &[0, 0xFF, 1, 0]),
    ("0x8A keymap (gen2) p2", 0x8A, &[0, 0xFF, 2, 0]),
    ("0x8A keymap (gen2) p3", 0x8A, &[0, 0xFF, 3, 0]),
    ("0x8A keymap (gen2) p4", 0x8A, &[0, 0xFF, 4, 0]),
    ("0x8A keymap (gen2) p5", 0x8A, &[0, 0xFF, 5, 0]),
    ("0x8A keymap (gen2) p6", 0x8A, &[0, 0xFF, 6, 0]),
    ("0x8A keymap (gen2) p7", 0x8A, &[0, 0xFF, 7, 0]),
    ("0x8B macro s0 p0", 0x8B, &[0, 0]),
    ("0x8C userpic p0", 0x8C, &[0, 0]),
    ("0x8F identify", 0x8F, &[]),
    ("0x90 fn layer p0", 0x90, &[0, 0]),
    ("0x91 debounce/sleep", 0x91, &[]),
    ("0x92 sleep (yc500)", 0x92, &[]),
    ("0x97 auto-OS (yc500)", 0x97, &[]),
    ("0xAD OLED version", 0xAD, &[]),
    ("0xAE MLED version", 0xAE, &[]),
];

/// The read sweep a bundle carries: both families' GET opcodes, so a board
/// sharkfin does not know still says what it answers to. Read-only.
///
/// An opcode the board will not answer is written into `out` and the sweep
/// carries on, because a partial sweep is still worth reporting. `Err` is
/// for the case where carrying on is wrong: a stalled endpoint, where every
/// further probe makes it worse. Callers keep the bundle on any other error.
pub async fn probe_sweep<W: Wire>(w: &W, out: &mut String) -> Result<(), WireError> {
    use std::fmt::Write;
    let _ = writeln!(
        out,
        "\nread sweep, both families' GET opcodes; an unimplemented \
         command echoes the previous reply:"
    );
    for (label, opcode, payload) in BUNDLE_PROBES {
        match w.read_raw_page(*opcode, payload, Checksum::Bit7).await {
            Ok(reply) => {
                let hex: String = reply.iter().fold(String::new(), |mut s, b| {
                    let _ = write!(s, "{b:02x} ");
                    s
                });
                let _ = writeln!(out, "{label:<24} {}", hex.trim_end());
            }
            Err(e) => {
                if e.is_stall() {
                    return Err(e);
                }
                let _ = writeln!(out, "{label:<24} error: {e}");
            }
        }
    }
    Ok(())
}

/// Whether the board answers the switch column read. A board without the
/// columns stages nothing for `0xE5` and the read returns its previous
/// reply (1724 `v104`). A keymap page read that way decodes as travel on
/// most slots. So a reply that is no column is staged first, and a board
/// that hands it back has not answered.
pub async fn hall_answers<W: Wire>(w: &W, f: hall::Columns) -> Result<bool, WireError> {
    let mark = w
        .roundtrip(cmd::GET_USB_VERSION, &[], Checksum::Bit7)
        .await?;
    let page = w
        .read_raw_page(hall::GET, &f.get_payload(hall::TRAVEL, 0), Checksum::Bit7)
        .await?;
    Ok(page != mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The executor is the desktop's; the browser build has its own.
    #[cfg(not(target_arch = "wasm32"))]
    mod switch_read {
        use super::*;
        use crate::wire::{block_on, Node};
        use std::cell::RefCell;

        /// A board that stages a reply for the opcodes it has and leaves the
        /// last one in place for the rest, as the 1724 `v104` image does.
        struct Board {
            has: &'static [u8],
            reply: RefCell<[u8; REPORT_LEN]>,
        }

        impl Node for Board {
            fn relay(&self) -> bool {
                false
            }
            fn set_relay(&self, _: bool) {}
            fn selected(&self) -> bool {
                false
            }
            fn set_selected(&self, _: bool) {}
            fn now_ms(&self) -> f64 {
                0.0
            }
            async fn sleep_ms(&self, _: u64) {}
            async fn raw_send(&self, buf: &[u8; REPORT_LEN]) -> Result<(), WireError> {
                if self.has.contains(&buf[0]) {
                    let mut reply = [0u8; REPORT_LEN];
                    match buf[0] {
                        hall::GET => reply.fill(15),
                        op => reply[..3].copy_from_slice(&[op, 0xbc, 0x06]),
                    }
                    *self.reply.borrow_mut() = reply;
                }
                Ok(())
            }
            async fn raw_read(&self) -> Result<[u8; REPORT_LEN], WireError> {
                Ok(*self.reply.borrow())
            }
        }

        #[test]
        fn a_board_without_switch_columns_does_not_answer_the_read() {
            let f = hall::Columns::for_board("yc500", Some(0x0301)).unwrap();
            let board = |has| Board {
                has,
                reply: RefCell::new([0; REPORT_LEN]),
            };
            let plain = board(&[cmd::GET_USB_VERSION]);
            assert!(!block_on(hall_answers(&plain, f)).unwrap());
            let magnetic = board(&[cmd::GET_USB_VERSION, hall::GET]);
            assert!(block_on(hall_answers(&magnetic, f)).unwrap());
        }
    }

    /// X87 Ultra (3438) bundle: `0x80` answers zeros, identify carries v814.
    #[test]
    fn gen2_revision_sits_in_the_identify_reply() {
        let r80 = [0x80, 0, 0, 0, 0, 0, 0, 0x7f];
        let ident = [0x8f, 0x6e, 0x0d, 0, 0, 0, 0, 0x14, 0x08, 0];
        assert_eq!(revision_word(&r80, 1), None);
        assert_eq!(revision_word(&ident, 7), Some(0x0814));
        assert_eq!(format_revision(Some(0x0814)), "8.14");
        assert_eq!(format_revision(Some(0x0102)), "1.02");
        assert_eq!(format_revision(None), "unknown");
    }

    #[test]
    fn animation_is_refused_before_anything_is_built() {
        let k8 = crate::registry::by_id(1055).expect("K8 present");
        let each = 128 * 128 * 3;
        let go = |spec: &DeviceSpec, frames: usize| {
            screen_animation(spec, &vec![0; each * frames], frames, 100).map(|(_, p)| p.len())
        };
        // 586 pages a frame, as the driver sends them.
        assert_eq!(go(&k8, 2), Ok(1172));
        assert!(go(&k8, 1).unwrap_err().contains("at least two"));
        assert!(go(&k8, 195).unwrap_err().contains("holds 194"));
        assert_eq!(go(&k8, 194), Ok(194 * 586));
        assert!(screen_animation(&k8, &vec![0; each * 2 - 1], 2, 100)
            .unwrap_err()
            .contains("do not match"));
        // A still-only board, a board with no display, a held record.
        let k86 = crate::registry::by_id(2730).expect("K86 present");
        let frame = usize::from(k86.screen.as_ref().unwrap().w) * 135 * 3;
        assert!(screen_animation(&k86, &vec![0; frame * 2], 2, 100)
            .unwrap_err()
            .contains("cannot send an animation"));
        let mut held = k8.clone();
        held.screen.as_mut().unwrap().read_only = true;
        assert!(go(&held, 2)
            .unwrap_err()
            .contains("cannot send an animation"));
        held.screen = None;
        assert!(go(&held, 2).unwrap_err().contains("no display"));
    }

    #[test]
    fn the_bundle_tells_an_animation_from_a_still() {
        let mut o = ScreenOutcome {
            device: 1055,
            slot: 1,
            slots: 5,
            frames: 1,
            accepted: true,
            pages: 586,
        };
        assert_eq!(o.note(), "slot 2 of 5 accepted, 586 pages sent");
        o.frames = 3;
        o.pages = 1758;
        assert_eq!(o.note(), "animation of 3 frames accepted, 1758 pages sent");
        o.accepted = false;
        assert_eq!(
            o.note(),
            "animation of 3 frames: the display did not answer the announce"
        );
    }
}
