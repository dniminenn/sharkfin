// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-FileCopyrightText: Shiroki Satsuki <me@shirok1.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! Every operation on a board, with its gates and its pacing, written once.
//! The desktop build and the browser build both run this file: each brings a
//! [`Host`], which is its transport, its clock and the few things only it has.
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;

use crate::ops::{self, check_macro_slot, key_write_packet, need};
use crate::protocol::hall;
use crate::protocol::{
    cmd, family_cmds, Checksum, FamilyCmds, KbOptions, LedParam, Macro, SledParam, SleepTimes,
};
use crate::registry::{self, DeviceSpec};
use crate::session::{switch_access, DeviceSettings, OwnerRecord, SavedConfig, SwitchAccess};
use crate::wire::{LinkKind as Link, Wire, WireError as HidError};

/// What a build brings. `desktop.rs` has one; the browser build has the other.
#[allow(async_fn_in_trait)]
pub trait Host: Sized + 'static {
    /// How this build reaches a board.
    type Link: Wire;
    /// What this build keeps beside the session.
    type Extra: Default;
    /// Appended to "data bundle" in a bundle's first line.
    const BUNDLE_TAG: &'static str = "";

    /// Monotonic, counted from any fixed start.
    fn now() -> Duration;
    async fn sleep(d: Duration);

    /// What recently reached the wire, for the log when a board stalls.
    fn wire_trace() -> String {
        String::new()
    }
    /// The session's board is gone: stalled, unplugged or replaced.
    fn closed(_extra: &mut Self::Extra) {}
    /// A write began (`None`), or ended and asks for this much quiet. A
    /// host that shares the keyboard with other programs tells them.
    fn owes(_extra: &mut Self::Extra, _quiet: Option<Duration>) {}

    /// Finds, opens and identifies a board. The window polls this.
    async fn scan(state: &State<Self>) -> Result<ScanResult, String>;
    /// Opens a found board the registry does not know, for its bundle.
    fn open_unlisted(state: &State<Self>, path: &str) -> Result<(Found, Self::Link), String>;
    /// Starts readers on the board's travel reports, or stops them with `None`.
    fn travel_readers(state: &State<Self>, usb: Option<(u16, u16)>) -> Result<(), String>;
    /// The last travel count seen for each slot.
    fn travel_snapshot(state: &State<Self>) -> Result<Vec<u16>, String>;
    /// A file by path, where the build has files.
    fn save(path: &str, text: &str) -> Result<(), String>;
    fn load(path: &str) -> Result<String, String>;
}

pub struct State<H: Host> {
    pub(crate) inner: Mutex<Inner<H>>,
}

pub(crate) struct Inner<H: Host> {
    pub(crate) open: Option<OpenDevice<H::Link>>,
    /// An exchange is in flight and has the transport (`Turn`).
    busy: bool,
    /// Calls from outside that have begun and not ended (`Call`).
    calls: usize,
    /// Counts the sessions that ended under a caller: a stall, an unplug.
    /// An adoption that began before one does not go through.
    ended: u64,
    last_flash: Option<Duration>,
    /// Last write claim: when, and the quiet that write required after itself.
    last_write: Option<(Duration, Duration)>,
    /// Firmware stalled. Reopen does not recover it; extra traffic pins it.
    /// Scan stops until the device leaves the bus (a replug).
    pub(crate) stalled: bool,
    /// Unregistered board: owner allowed writes this session. Cleared with the handle.
    unregistered_ok: bool,
    /// Owner override for the LEDPARAM flags nibble. Kept off the spec so
    /// the spec still describes the board as shipped. Cleared with the handle.
    led_swap: Option<bool>,
    /// Check answers, applied by the frontend on connect. Cleared with the handle.
    owner: OwnerRecord,
    /// Slot the check may write switch columns to during its felt test.
    /// Nothing else opens. Cleared with the handle.
    switch_trial: Option<u8>,
    /// The last picture upload, for the bundle. Keyed by device id, so it
    /// outlives the handle and never describes another board.
    screen_write: Option<ops::ScreenOutcome>,
    pub(crate) extra: H::Extra,
}

pub(crate) struct OpenDevice<L> {
    path: String,
    /// With the session, except while an exchange has it out (`Turn`).
    transport: Option<L>,
    /// Cable or receiver, settled at connect.
    link: Link,
    pub(crate) spec: DeviceSpec,
    /// Last time the device demonstrably answered.
    pub(crate) last_ok: Duration,
    /// Reported by the receiver alongside identify; there is no such number
    /// by cable.
    pub(crate) battery: Option<u8>,
    usage: u16,
    /// The `0x80` reply as a u16, read once at connect. Gates the yc500
    /// switch columns, which arrived with firmware 2.00.
    revision: Option<u16>,
    /// Highest profile the board has itself reported. A board sitting on a
    /// profile proves that profile exists, whatever the registry claims.
    seen_profile: u8,
}

impl<L> OpenDevice<L> {
    fn connected(&self, unregistered_ok: bool, owner_hall: bool) -> ConnectedDevice {
        let read_only =
            !self.spec.writes_supported() || (self.spec.unregistered && !unregistered_ok);
        ConnectedDevice {
            path: self.path.clone(),
            device_id: self.spec.id,
            read_only,
            switches: switch_access(&self.spec, self.revision, read_only, owner_hall),
            revision: self.revision,
            spec: self.spec.clone(),
            link: self.link,
            battery: self.battery,
        }
    }

    /// Whether this board addresses profiles as `profile * 4 + sublayer`.
    fn scaled_profiles(&self) -> bool {
        ops::scaled_profiles(&self.spec)
    }
}

/// Per-key colour and macros land in flash. X86: 7 reports / 500 ms dies
/// after ~13; 3 s survives. Enforced here so no caller can skip it.
pub const FLASH_COOLDOWN: Duration = Duration::from_secs(10);

/// Gap between pages of one upload. Transport's 12 ms floor would dump a
/// batch in under 100 ms.
const FLASH_PAGE_GAP: Duration = Duration::from_millis(100);

/// Idle after a flash batch. Vendor waits 500 ms; two uploads at that pace
/// stalled an X86. The exchange keeps its turn so poll stays off the wire.
const FLASH_SETTLE: Duration = Duration::from_secs(2);

/// The two above, for uploads that run inside `ops`.
const FLASH_PACE: ops::FlashPace = ops::FlashPace {
    page_gap_ms: FLASH_PAGE_GAP.as_millis() as u64,
    settle_ms: FLASH_SETTLE.as_millis() as u64,
};

/// Single-slot key writes are flash. X86: nine at 150 ms stalled. One per
/// click is fine; a loop is not.
const KEY_GAP: Duration = Duration::from_millis(400);

/// Lighting is flash (`factory_reset` wipes it). 1 s floor. Frontend writes
/// on release, so a gesture is one packet.
const LIGHT_GAP: Duration = Duration::from_millis(1000);

/// Profile, debounce, sleep, auto-OS, reset: flash, same 1 s floor. Too
/// short wedges; too long makes a slider lag.
const SETTING_GAP: Duration = Duration::from_millis(1000);

/// How often a caller looks again while another exchange has the board.
const TURN_POLL: Duration = Duration::from_millis(5);

impl<H: Host> Default for State<H> {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                open: None,
                busy: false,
                calls: 0,
                ended: 0,
                last_flash: None,
                last_write: None,
                stalled: false,
                unregistered_ok: false,
                led_swap: None,
                owner: OwnerRecord::default(),
                switch_trial: None,
                screen_write: None,
                extra: H::Extra::default(),
            }),
        }
    }
}

/// What discovery saw of a node before anything was asked of it.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product: String,
    /// The settings collection's usage on the vendor page.
    pub usage: u16,
}

/// What a node said it is.
pub enum Probe {
    Board {
        spec: Box<DeviceSpec>,
        battery: Option<u8>,
        revision: Option<u16>,
    },
    /// It answered identify with an id nothing here can place.
    Unlisted(u32),
}

/// Identify a node and work out what it supports. An entry from the vendor's
/// older table knows the board but not its command set; the board says which.
pub async fn probe<L: Wire>(t: &L, found: &Found) -> Result<Probe, HidError> {
    let id = t.identify().await?;
    let sweep = || ops::derive_sweep(t, id, found.vendor_id, found.product_id, &found.product);
    let spec = match registry::by_id(id) {
        Some(spec) if spec.family == "unknown" => match sweep().await {
            Some(derived) => Some(crate::derive::settle_family(spec, &derived)),
            None => Some(spec),
        },
        Some(spec) => Some(spec),
        None => sweep().await,
    };
    let Some(spec) = spec else {
        return Ok(Probe::Unlisted(id));
    };
    let battery = if t.link() == Link::Receiver {
        receiver_battery(t).await
    } else {
        None
    };
    let revision = ops::read_revision(t, &spec).await;
    Ok(Probe::Board {
        spec: Box::new(spec),
        battery,
        revision,
    })
}

pub(crate) async fn receiver_battery<L: Wire>(t: &L) -> Option<u8> {
    t.receiver_status()
        .await
        .ok()
        .flatten()
        .map(|s| s.keyboard_battery)
}

/// One caller's hold on the board. Two exchanges at once corrupt both, and a
/// poll in the middle of a flash batch stalls the endpoint, so everything
/// that reaches the wire holds one of these from its first report to its
/// last. It has the transport out of the session meanwhile.
pub struct Turn<'a, H: Host> {
    state: &'a State<H>,
    pub(crate) link: Option<H::Link>,
    /// `Inner::ended` as this turn last saw it.
    ended: u64,
}

impl<H: Host> Turn<'_, H> {
    /// The open board's transport, if there is one.
    pub fn link(&self) -> Option<&H::Link> {
        self.link.as_ref()
    }

    /// The board stopped answering or left: drop the handle with the turn.
    pub(crate) fn discard(&mut self) {
        self.link = None;
        let mut inner = self.state.inner.lock();
        inner.open = None;
        inner.ended += 1;
        self.ended = inner.ended;
        H::closed(&mut inner.extra);
    }
}

impl<H: Host> Drop for Turn<'_, H> {
    fn drop(&mut self) {
        let mut inner = self.state.inner.lock();
        // Back to the session it came out of. A session adopted during the
        // turn has its own handle, and this one closes instead.
        if let (Some(link), Some(open)) = (self.link.take(), inner.open.as_mut()) {
            if open.transport.is_none() {
                open.transport = Some(link);
            }
        }
        inner.busy = false;
    }
}

/// One call from outside, from its first look at the session to its end.
/// `State::adopt` waits for these.
pub struct Call<'a, H: Host>(&'a State<H>);

impl<H: Host> Drop for Call<'_, H> {
    fn drop(&mut self) {
        self.0.inner.lock().calls -= 1;
    }
}

impl<H: Host> State<H> {
    /// Waits for whoever has the board, then takes it.
    pub async fn turn(&self) -> Turn<'_, H> {
        loop {
            {
                let mut inner = self.inner.lock();
                if !inner.busy {
                    inner.busy = true;
                    let link = inner.open.as_mut().and_then(|o| o.transport.take());
                    return Turn {
                        state: self,
                        link,
                        ended: inner.ended,
                    };
                }
            }
            H::sleep(TURN_POLL).await;
        }
    }

    /// A call from outside begins. Hold the answer until it ends.
    pub fn enter(&self) -> Call<'_, H> {
        self.inner.lock().calls += 1;
        Call(self)
    }

    /// Makes a probed board the session's board. Whatever the last one was
    /// allowed is forgotten, and its handle closes.
    ///
    /// A call reads the session before it waits for its turn, so a board
    /// adopted in between would get reports worked out for the last one.
    /// This waits until no call is in flight. The turn is given up while it
    /// waits: those calls need it to finish. One of them can stall the board,
    /// and the board can be unplugged: a session that ended since the turn
    /// was taken is not brought back by a probe made before it ended.
    pub async fn adopt<'a>(
        &'a self,
        mut turn: Turn<'a, H>,
        found: Found,
        link: H::Link,
        spec: DeviceSpec,
        battery: Option<u8>,
        revision: Option<u16>,
    ) -> Result<ConnectedDevice, String> {
        let began = turn.ended;
        let mut open = OpenDevice {
            path: found.path,
            link: link.link(),
            transport: Some(link),
            spec,
            last_ok: H::now(),
            battery,
            usage: found.usage,
            revision,
            seen_profile: 0,
        };
        let connected = open.connected(false, false);
        loop {
            {
                let mut inner = self.inner.lock();
                if inner.stalled {
                    return Err(STALL_MESSAGE.into());
                }
                if inner.ended != began {
                    return Err("The keyboard left while it was being opened.".into());
                }
                if inner.calls == 0 {
                    let last = turn.link.take();
                    open.last_ok = H::now();
                    inner.unregistered_ok = false;
                    inner.led_swap = None;
                    inner.owner = OwnerRecord::default();
                    inner.switch_trial = None;
                    inner.open = Some(open);
                    drop(inner);
                    drop(last);
                    return Ok(connected);
                }
            }
            drop(turn);
            H::sleep(TURN_POLL).await;
            turn = self.turn().await;
        }
    }

    /// The session's board as the window shows it. Sends nothing.
    pub fn connected(&self) -> Option<ConnectedDevice> {
        let inner = self.inner.lock();
        inner
            .open
            .as_ref()
            .map(|o| o.connected(inner.unregistered_ok, inner.owner.switch_writes))
    }

    /// The firmware stalled and the board has not been replugged since.
    pub fn stalled(&self) -> bool {
        self.inner.lock().stalled
    }

    /// The stalled board left the bus, which is what a replug does.
    pub fn clear_stall(&self) {
        self.inner.lock().stalled = false;
    }

    /// The board was unplugged.
    pub fn drop_session(&self) {
        let mut inner = self.inner.lock();
        inner.open = None;
        inner.ended += 1;
        H::closed(&mut inner.extra);
    }

    /// How long the board must be left alone after what this process last
    /// wrote. A one-shot command waits this out before it exits, so the
    /// floors above hold from one command to the next.
    pub fn quiet(&self) -> Duration {
        self.inner.lock().quiet()
    }
}

impl<H: Host> Inner<H> {
    fn quiet(&self) -> Duration {
        let write = self.last_write.map(|(at, min)| at + min);
        let flash = self.last_flash.map(|at| at + FLASH_COOLDOWN);
        write
            .max(flash)
            .map(|until| until.saturating_sub(H::now()))
            .unwrap_or_default()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedDevice {
    pub path: String,
    pub device_id: u32,
    pub spec: DeviceSpec,
    /// Families whose opcodes aren't established never accept writes.
    pub read_only: bool,
    pub switches: SwitchAccess,
    /// Firmware revision, e.g. 0x0200 for 2.00. From `0x80`, or on gen2 the
    /// identify reply.
    pub revision: Option<u16>,
    /// Cable, or the 2.4 GHz receiver's relay. Factory reset needs the cable.
    pub link: Link,
    /// Percent, receiver link only.
    pub battery: Option<u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredUnknown {
    pub path: String,
    pub product_id: u16,
    pub product: String,
    pub device_id: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub connected: Option<ConnectedDevice>,
    pub unknown: Vec<DiscoveredUnknown>,
    /// A keyboard was found but its device node could not be opened. On
    /// Linux that is almost always a missing udev rule; without saying so
    /// the app reports "no device" with the keyboard plugged in.
    pub open_failed: bool,
    /// None outside macOS. A status check never requests access.
    pub input_monitoring: Option<crate::permissions::InputMonitoringStatus>,
    /// The firmware stalled and the board must be replugged. Nothing is
    /// retried while this is set.
    pub stalled: bool,
    /// Another sharkfin program has the keyboard: the window, `sharkfin
    /// serve`, or a command that is still running. Nothing was looked for.
    pub busy: bool,
    /// A receiver is plugged in and paired, but its keyboard is asleep or
    /// switched off. A key press wakes it; so does the cable.
    pub keyboard_offline: bool,
}

pub const STALL_MESSAGE: &str =
    "The keyboard stopped responding. Unplug it, wait ten seconds, and plug it back in.";

fn err_str<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Session grant: writes allowed on this unregistered board. Sends nothing.
pub async fn allow_unregistered<H: Host>(state: &State<H>) -> Result<(), String> {
    let mut inner = state.inner.lock();
    match &inner.open {
        Some(open) if open.spec.unregistered => {
            inner.unregistered_ok = true;
            Ok(())
        }
        Some(_) => Err("this board is in the registry; nothing to allow".into()),
        None => Err("no device connected".into()),
    }
}

/// Apply check answers. Sends nothing. Frontend stores the record by device
/// id and applies it on every connect.
pub async fn apply_owner_record<H: Host>(
    state: &State<H>,
    record: OwnerRecord,
) -> Result<(), String> {
    let mut inner = state.inner.lock();
    let open = inner.open.as_mut().ok_or("no device connected")?;
    if open.spec.unregistered {
        // The derived spec says no; the record is the only other word, so
        // it sets the flag both ways and a withdrawn yes goes back to no.
        open.spec.magnetic = record.magnetic;
        open.spec.features.magnetic_switches = record.magnetic;
        if let Some(side) = record.side_light {
            open.spec.features.side_light = side;
        }
        if let Some(n) = record.profiles {
            open.spec.profiles = n.clamp(1, 8);
        }
        if record.allowed {
            inner.unregistered_ok = true;
        }
    }
    // A record lands after a test, never during one, so no trial outlives it.
    inner.switch_trial = None;
    inner.owner = record;
    Ok(())
}

/// Open one slot for the check's switch felt test, or close it. Sends nothing.
/// The test writes, reads back, asks, and restores; only then may the record
/// allow switch writes.
pub async fn set_switch_trial<H: Host>(state: &State<H>, slot: Option<u8>) -> Result<(), String> {
    let mut inner = state.inner.lock();
    let open = inner.open.as_ref().ok_or("no device connected")?;
    if slot.is_some() && !open.spec.hall_reads(open.revision) {
        return Err(format!(
            "{} has no magnetic switches sharkfin can read",
            open.spec.label()
        ));
    }
    inner.switch_trial = slot;
    Ok(())
}

/// Whether the open board addresses profiles as `profile * 4 + sublayer`
/// (`protocol::yc500_profile_slot`). False with no board open.
fn scaled_profiles<H: Host>(state: &State<H>) -> bool {
    let inner = state.inner.lock();
    inner.open.as_ref().is_some_and(|o| o.scaled_profiles())
}

/// How the open board reads a LEDPARAM packet (`DeviceSpec::led_wire`).
/// The yc500 defaults with no board open; the command then fails on the
/// missing device anyway.
fn led_wire<H: Host>(state: &State<H>) -> crate::protocol::LedWire {
    let inner = state.inner.lock();
    let mut wire = inner
        .open
        .as_ref()
        .map(|o| o.spec.led_wire())
        .unwrap_or(crate::protocol::LedWire::YC500);
    if let Some(swapped) = inner.led_swap {
        wire.swapped = swapped;
    }
    wire
}

pub async fn get_led_param<H: Host>(state: &State<H>) -> Result<LedParam, String> {
    let wire = led_wire(state);
    with_open(state, async |t, _| ops::read_led_param(t, wire).await).await
}

/// The bounds below are what a field can hold on the wire. The pages never
/// send past them, and other callers reach these functions too.
///
/// A profile number past the highest any board has.
fn check_profile(profile: u8) -> Result<(), String> {
    if profile >= MAX_PROFILES {
        return Err(format!("profile out of range (0..{})", MAX_PROFILES - 1));
    }
    Ok(())
}

/// How many profiles the open board may be switched between: the registry's
/// count, or one past the highest the board has reported. The picker in the
/// window offers the same. A board the registry does not list is tried up to
/// four, which is how Setup finds its count. The firmware is no backstop:
/// the X85PRO image stores whatever number it is sent.
fn profile_count(spec: &DeviceSpec, seen: u8) -> u8 {
    let known = spec.profiles.max(1).max(seen.saturating_add(1));
    let limit = if spec.unregistered {
        known.max(4)
    } else {
        known
    };
    limit.min(MAX_PROFILES)
}

/// A keymap layer is 128 slots.
fn check_slot(slot: u8) -> Result<(), String> {
    if slot >= 128 {
        return Err("slot out of range (0..127)".into());
    }
    Ok(())
}

/// Effects are numbered to 25, and the direction shares a byte with the
/// colour flags.
fn check_light(mode: u8, option: u8) -> Result<(), String> {
    if mode > 25 {
        return Err("effect out of range (0..25)".into());
    }
    if option > 15 {
        return Err("direction out of range (0..15)".into());
    }
    Ok(())
}

/// The edge light has six effects of its own, 0 to 5.
fn check_side_light(param: &SledParam) -> Result<(), String> {
    if param.mode > 5 {
        return Err("edge light effect out of range (0..5)".into());
    }
    if param.option > 15 {
        return Err("direction out of range (0..15)".into());
    }
    Ok(())
}

fn check_clock(
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> Result<(), String> {
    let ok = (2000..=2099).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    if !ok {
        return Err("that is not a date and time".into());
    }
    Ok(())
}

pub async fn set_led_param<H: Host>(state: &State<H>, param: LedParam) -> Result<(), String> {
    check_light(param.mode, param.option)?;
    let wire = led_wire(state);
    with_writable(state, Pace::Gap(LIGHT_GAP), async |t, _| {
        t.send(&param.to_packet_for(wire)).await?;
        Ok(())
    })
    .await
}

/// Owner override for the LEDPARAM flags nibble. Sends nothing; lasts as
/// long as the handle. Wrong way round shows a solid colour where rainbow
/// was asked for.
pub async fn set_led_flags_swapped<H: Host>(state: &State<H>, swapped: bool) -> Result<(), String> {
    let mut inner = state.inner.lock();
    if inner.open.is_none() {
        return Err("no device connected".into());
    }
    inner.led_swap = Some(swapped);
    Ok(())
}

pub async fn get_profile<H: Host>(state: &State<H>) -> Result<u8, String> {
    let scaled = scaled_profiles(state);
    let profile = with_open(state, async |t, fc| {
        let reply = t
            .roundtrip(need(fc)?.get_profile, &[], Checksum::Bit7)
            .await?;
        Ok(crate::protocol::yc500_profile_from_slot(scaled, reply[1]))
    })
    .await?;
    if profile < MAX_PROFILES {
        if let Some(open) = state.inner.lock().open.as_mut() {
            open.seen_profile = open.seen_profile.max(profile);
        }
    }
    Ok(profile)
}

/// Display firmware version, or `None`. `0xAD` is shared across families.
/// Unimplemented commands echo the previous reply, so a board that never
/// answers with the opcode has no display.
pub async fn get_screen_version<H: Host>(state: &State<H>) -> Result<Option<u16>, String> {
    with_open(state, async |t, _| {
        let reply = match t
            .roundtrip(crate::protocol::cmd::GET_OLED_VERSION, &[], Checksum::Bit7)
            .await
        {
            Ok(reply) => reply,
            Err(HidError::NoHandshake) => return Ok(None),
            Err(e) => return Err(e),
        };
        let version = u16::from(reply[1]) | (u16::from(reply[2]) << 8);
        Ok((version != 0).then_some(version))
    })
    .await
}

pub async fn set_profile<H: Host>(state: &State<H>, profile: u8) -> Result<(), String> {
    check_profile(profile)?;
    {
        let inner = state.inner.lock();
        let open = inner.open.as_ref().ok_or("no device connected")?;
        let count = profile_count(&open.spec, open.seen_profile);
        if profile >= count {
            return Err(format!(
                "{} has {count} profiles, counted from 0",
                open.spec.label()
            ));
        }
    }
    let profile = crate::protocol::yc500_profile_slot(scaled_profiles(state), profile, 0);
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, fc| {
        let fc = need(fc)?;
        let pkt = crate::protocol::packet(fc.set_profile, &[profile], Checksum::Bit7);
        t.send(&pkt).await?;
        // The switch lands in flash and gets no ack, and anything on the
        // wire during the commit can stall the endpoint. GET_PROFILE is no
        // probe of the commit either: it answers within 25 ms while the
        // commit is still going. So the full quiet comes first and the
        // confirmation after, with the device lock held throughout, like a
        // flash batch.
        H::sleep(SETTING_GAP).await;
        let reply = t.roundtrip(fc.get_profile, &[], Checksum::Bit7).await?;
        if reply[1] != profile {
            return Err(HidError::Protocol(
                "the board did not take the profile switch".into(),
            ));
        }
        Ok(())
    })
    .await
}

pub async fn build_id<H: Host>(_state: &State<H>) -> Result<String, String> {
    Ok(registry::build_id())
}

/// What the open board's lighting takes (`lighting.rs`). Sends nothing.
pub async fn light_options<H: Host>(state: &State<H>) -> Result<crate::lighting::Lights, String> {
    let inner = state.inner.lock();
    let open = inner.open.as_ref().ok_or("no device connected")?;
    Ok(crate::lighting::lights(&open.spec))
}

pub async fn read_keymap<H: Host>(state: &State<H>, profile: u8) -> Result<Vec<u8>, String> {
    check_profile(profile)?;
    let profile = crate::protocol::yc500_profile_slot(scaled_profiles(state), profile, 0);
    with_open(state, async |t, fc| {
        ops::read_matrix(t, need(fc)?, profile, 0, false).await
    })
    .await
}

/// Sub-layer 0 is the keymap; 1..3 are DKS, mod-tap, toggle on magnetic boards.
pub async fn read_keymap_layer<H: Host>(
    state: &State<H>,
    profile: u8,
    sublayer: u8,
) -> Result<Vec<u8>, String> {
    if sublayer > 3 {
        return Err("sub-layer out of range (0..3)".into());
    }
    check_profile(profile)?;
    let scaled = scaled_profiles(state);
    let profile = crate::protocol::yc500_profile_slot(scaled, profile, sublayer);
    with_open(state, async |t, fc| {
        ops::read_matrix(t, need(fc)?, profile, sublayer, false).await
    })
    .await
}

pub async fn read_fn_keymap<H: Host>(state: &State<H>, layer: u8) -> Result<Vec<u8>, String> {
    check_profile(layer)?;
    with_open(state, async |t, fc| {
        ops::read_matrix(t, need(fc)?, layer, 0, true).await
    })
    .await
}

/// One slot: [op, profile, slot, 0.., ck7, value×4]. True when the whole
/// layer was uploaded instead (`bulk_keymap`, or a yc500 board that dropped
/// the single-slot write and is switched over for the rest of the session).
pub async fn set_key<H: Host>(
    state: &State<H>,
    profile: u8,
    slot: u8,
    value: [u8; 4],
    fn_layer: bool,
) -> Result<bool, String> {
    set_key_layer(state, profile, 0, slot, value, fn_layer).await
}

/// Sub-layers past 0: magnetic only. Fn has none.
pub async fn set_key_layer<H: Host>(
    state: &State<H>,
    profile: u8,
    sublayer: u8,
    slot: u8,
    value: [u8; 4],
    fn_layer: bool,
) -> Result<bool, String> {
    if sublayer > 3 || (sublayer > 0 && fn_layer) {
        return Err("sub-layer out of range".into());
    }
    check_profile(profile)?;
    check_slot(slot)?;
    // yc500 firmware writes a base-layer key into the profile the board is
    // on, whatever profile the packet names: the X85PRO image's commit takes
    // the slot from the report and the profile from its own state, and an
    // X86 over the receiver drops the write. So the board has to be on the
    // profile first, and it is asked every time: its own Fn keys switch it.
    let yc500 = {
        let inner = state.inner.lock();
        inner
            .open
            .as_ref()
            .is_some_and(|o| o.spec.family == "yc500")
    };
    if yc500 && !fn_layer && get_profile(state).await? != profile {
        return Err(
            "The keyboard is not on that profile. Switch to it first: a key change lands on the profile the keyboard is on."
                .into(),
        );
    }
    if sublayer > 0 {
        let inner = state.inner.lock();
        let open = inner.open.as_ref().ok_or("no device connected")?;
        if !matches!(
            switch_access(&open.spec, open.revision, false, inner.owner.switch_writes),
            SwitchAccess::Write | SwitchAccess::Global
        ) {
            return Err(format!(
                "{} has no keymap sub-layers sharkfin can write",
                open.spec.label()
            ));
        }
    }
    let bulk = {
        let inner = state.inner.lock();
        inner.open.as_ref().is_some_and(|o| o.spec.bulk_keymap)
    };
    let wire_profile = if fn_layer {
        profile
    } else {
        crate::protocol::yc500_profile_slot(scaled_profiles(state), profile, sublayer)
    };
    if !bulk {
        let landed = with_writable(state, Pace::Gap(KEY_GAP), async |t, fc| {
            let landed = ops::write_slot_checked(
                t,
                need(fc)?,
                wire_profile,
                sublayer,
                slot,
                value,
                fn_layer,
            )
            .await?;
            Ok(landed)
        })
        .await?;
        if landed {
            return Ok(false);
        }
        // Dropped: this firmware has no single-slot write. Every later key
        // write this session takes the upload, where the upload is safe.
        let mut inner = state.inner.lock();
        let open = inner.open.as_mut().ok_or("no device connected")?;
        if !ops::bulk_fallback_allowed(&open.spec, sublayer, slot) {
            return Err(format!("{} did not take the key write", open.spec.label()));
        }
        open.spec.bulk_keymap = true;
    }
    // The whole layer goes to flash, so it is paced like any upload.
    with_writable(state, Pace::Flash, async |t, fc| {
        ops::write_slot_bulk(
            t,
            need(fc)?,
            wire_profile,
            slot,
            value,
            fn_layer,
            FLASH_PACE,
        )
        .await?;
        Ok(true)
    })
    .await
}

pub async fn get_settings<H: Host>(state: &State<H>) -> Result<DeviceSettings, String> {
    let has_side_light = {
        let inner = state.inner.lock();
        inner
            .open
            .as_ref()
            .map(|o| o.spec.features.side_light)
            .unwrap_or(false)
    };
    let swapped = led_wire(state).swapped;
    with_open(state, async |t, fc| {
        ops::read_settings(t, need(fc)?, has_side_light, swapped).await
    })
    .await
}

pub async fn set_debounce<H: Host>(state: &State<H>, value: u8) -> Result<(), String> {
    let value = value.clamp(1, 10);
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, fc| {
        let fc = need(fc)?;
        // yc500 pads with a zero byte before the value; gen2 does not.
        let payload: &[u8] = if fc.debounce_at == 1 {
            &[value]
        } else {
            &[0, value]
        };
        let pkt = crate::protocol::packet(fc.set_debounce, payload, Checksum::Bit7);
        t.send(&pkt).await
    })
    .await
}

pub async fn set_sleep<H: Host>(state: &State<H>, sleep: SleepTimes) -> Result<(), String> {
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, fc| {
        t.send(&sleep.to_packet_as(need(fc)?.set_sleeptime)).await
    })
    .await
}

/// Read-modify-write so bits sharkfin doesn't model survive untouched.
pub async fn set_options<H: Host>(state: &State<H>, options: KbOptions) -> Result<(), String> {
    // The Lighting page toggles these, and this one costs two reports, so
    // it belongs under the same floor as the sliders beside it.
    with_writable(state, Pace::Gap(LIGHT_GAP), async |t, fc| {
        let (set, get) = need(fc)?.kboption.ok_or_else(|| {
            HidError::Protocol(
                "keyboard options are not decoded for this board's protocol family".into(),
            )
        })?;
        let cur = t.roundtrip(get, &[0], Checksum::Bit7).await?;
        t.send(&options.to_packet_as(set, cur[2], cur[3], cur[4]))
            .await
    })
    .await
}

pub async fn set_side_light<H: Host>(state: &State<H>, param: SledParam) -> Result<(), String> {
    check_side_light(&param)?;
    {
        let inner = state.inner.lock();
        let spec = inner
            .open
            .as_ref()
            .map(|o| &o.spec)
            .ok_or("no device connected")?;
        if !spec.features.side_light {
            return Err(format!("{} has no edge light", spec.label()));
        }
    }
    let swapped = led_wire(state).swapped;
    with_writable(state, Pace::Gap(LIGHT_GAP), async |t, fc| {
        need(fc)?.sled.ok_or_else(|| {
            HidError::Protocol("edge light opcodes unknown for this family".into())
        })?;
        t.send(&param.to_packet_on(swapped)).await
    })
    .await
}

pub async fn set_auto_os<H: Host>(state: &State<H>, enabled: bool) -> Result<(), String> {
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, fc| {
        let (set, _) = need(fc)?.auto_os.ok_or_else(|| {
            HidError::Protocol("host-OS auto-detect opcodes unknown for this family".into())
        })?;
        let pkt = crate::protocol::packet(set, &[enabled as u8], Checksum::Bit7);
        t.send(&pkt).await
    })
    .await
}

/// Highest profile count any registry entry claims. A backup must cover all
/// of them.
pub const MAX_PROFILES: u8 = 8;

/// Wipes every onboard profile, keymap, macro and light setting. Firmware
/// needs a few seconds; the frontend re-reads afterwards.
pub async fn factory_reset<H: Host>(state: &State<H>) -> Result<(), String> {
    require_cable(state)?;
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, fc| {
        let pkt = crate::protocol::packet(need(fc)?.set_reset, &[], Checksum::Bit7);
        t.send(&pkt).await
    })
    .await
}

/// The display's clock. The frontend passes the host's local time, the way
/// the vendor's app does.
pub async fn set_clock<H: Host>(
    state: &State<H>,
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> Result<(), String> {
    check_clock(year, month, day, hour, minute, second)?;
    require_cable(state)?;
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, fc| {
        // Shared across both families, so no opcode is taken from the table,
        // but resolving it still refuses a board whose family is unknown.
        need(fc)?;
        t.send(&crate::protocol::clock_packet(
            year, month, day, hour, minute, second,
        ))
        .await
    })
    .await
}

/// 384 bytes of per-key colour (128 slots x RGB, matrix order). Optionally
/// switch to the pattern mode that shows it. gen2 carries 126 of 128 slots.
/// `GET_USERPIC` does not reflect the write; the host keeps the pattern.
pub async fn write_per_key<H: Host>(
    state: &State<H>,
    colors: Vec<u8>,
    activate: bool,
) -> Result<(), String> {
    if colors.len() != crate::protocol::PER_KEY_BYTES {
        return Err(format!(
            "expected {} colour bytes, got {}",
            crate::protocol::PER_KEY_BYTES,
            colors.len()
        ));
    }
    let wire = led_wire(state);
    let out = with_writable(state, Pace::Flash, async |t, fc| {
        let fc = need(fc)?;
        // Decide about the mode switch before the upload: asking afterwards
        // means talking to a board that is still writing flash.
        let switch = if activate {
            let current = ops::read_led_param(t, wire).await.ok();
            crate::session::per_key_switch(fc.name, current, wire)
        } else {
            None
        };

        if fc.name == "gen2" {
            // Slot 0, matching the option nibble in the mode switch below.
            for pkt in crate::protocol::gen2::userpic_packets(0, &colors) {
                t.send(&pkt).await?;
                H::sleep(FLASH_PAGE_GAP).await;
            }
        } else {
            for page in 0..7u8 {
                t.send(&crate::protocol::userpic_write_packet(page, &colors))
                    .await?;
                H::sleep(FLASH_PAGE_GAP).await;
            }
        }
        H::sleep(FLASH_SETTLE).await;

        if let Some(pkt) = switch {
            t.send(&pkt).await?;
        }
        Ok(())
    })
    .await;
    out
}

/// Screen page gap. A 240x135 frame is over a thousand pages; flash-style
/// pacing would take minutes.
const SCREEN_PAGE_GAP: Duration = Duration::from_millis(5);
/// How long the board is given to answer the announce, polled the way the
/// vendor polls it.
const SCREEN_READY_TRIES: u32 = 10;
const SCREEN_READY_GAP: Duration = Duration::from_millis(100);

/// One still frame into one of the display's slots. `rgb` is `w * h * 3`
/// row-major; column order and pixel format are applied here.
pub async fn write_screen_image<H: Host>(
    state: &State<H>,
    rgb: Vec<u8>,
    slot: u8,
) -> Result<(), String> {
    require_cable(state)?;
    let (device, screen, rules) = {
        let inner = state.inner.lock();
        let spec = &inner.open.as_ref().ok_or("no keyboard connected")?.spec;
        (
            spec.id,
            spec.screen
                .clone()
                .ok_or("this board has no display sharkfin knows the size of")?,
            spec.screen_draw(),
        )
    };
    if screen.read_only {
        return Err("image uploads have not been verified for this board".into());
    }
    let slots = ops::screen_slots(&screen);
    if slot >= slots {
        return Err(format!("this display has {slots} picture slots"));
    }
    // Only boards whose own firmware parses the frame: the announce handler
    // stores the geometry and the page handler checks every page against it.
    // Most gen2 boards do not do that. Their handler builds a short message,
    // copies twelve bytes of the request into it and checksums it, which is
    // the keyboard passing the request to the display chip that carries its
    // own firmware. What that chip then expects is not established, and the
    // two are not interchangeable. screen_draw in registry.rs draws the line.
    let Some(rules) = rules else {
        return Err(
            "sharkfin can only draw on this family of board so far. This one hands \
             the picture to a separate display chip, and that path is not worked out."
                .into(),
        );
    };
    // Each pair is evidenced against the firmware of a board that declares
    // that mode: 0xA5/0x25 by the RT100 image (mode 16) and two yc3123
    // images, 0xA9/0x29 by the Dynatab75X image (mode 24). Each image
    // rejects the other pair, so the registry's mode picks the pair and
    // nothing else may. No yc3123 image handles the mode 24 pair, which is
    // why screen_draw withholds it there.
    let (announce, page_op) = match screen.mode.as_str() {
        "16" => (0xA5_u8, 0x25_u8),
        "24" if rules.mode24 => (0xA9_u8, 0x29_u8),
        other => {
            return Err(format!(
                "sharkfin cannot draw on a mode {other} display yet"
            ))
        }
    };
    // Checked before the pixels are packed: a panel whose bounding box does
    // not fit the bytes the firmware reads would be drawn at the wrong size
    // rather than refused. See ScreenDrawRules::max_dim.
    if screen.w > rules.max_dim || screen.h > rules.max_dim {
        return Err("this display is larger than sharkfin can address on this board".into());
    }
    let data = crate::protocol::screen_pixels(&rgb, screen.w, screen.h, &screen.mode)?;
    // The frame limit is firmware-specific: most yc500 and ry5088 images read the
    // length as a u16 and nothing wider, yc3123 images read a u32. A frame
    // past what the firmware can count would truncate silently, so it is
    // refused instead.
    if data.len() > rules.max_frame {
        return Err(format!(
            "this picture is {} bytes; the board's firmware only counts up to {}",
            data.len(),
            rules.max_frame
        ));
    }

    let announce = crate::protocol::screen_announce_packet(
        announce,
        slot,
        1,
        0,
        data.len() as u32,
        (0, 0, screen.w, screen.h),
        0,
    );
    let pages = crate::protocol::screen_page_packets(page_op, slot, 1, 0, &data);
    let outcome = ops::ScreenOutcome {
        device,
        slot,
        slots,
        frames: 1,
        accepted: false,
        pages: 0,
    };
    screen_upload(state, &announce, &pages, outcome).await
}

/// An animation into the display's animation store, which is separate from
/// the picture slots. `rgb` is every frame end to end, each `w * h * 3`
/// row-major. `delay` is how long each frame is held. Which boards take
/// one, and how many frames, is `ScreenDrawRules::anim_frames`.
pub async fn write_screen_animation<H: Host>(
    state: &State<H>,
    rgb: Vec<u8>,
    frames: usize,
    delay: u8,
) -> Result<(), String> {
    require_cable(state)?;
    let (device, slots, plan) = {
        let inner = state.inner.lock();
        let spec = &inner.open.as_ref().ok_or("no keyboard connected")?.spec;
        (
            spec.id,
            spec.screen.as_ref().map_or(1, ops::screen_slots),
            ops::screen_animation(spec, &rgb, frames, delay),
        )
    };
    let (announce, pages) = plan?;
    let outcome = ops::ScreenOutcome {
        device,
        slot: 0,
        slots,
        frames,
        accepted: false,
        pages: 0,
    };
    screen_upload(state, &announce, &pages, outcome).await
}

/// How long the display is left alone once the keyboard has taken the
/// erase. The display chip sits in its flash's chip erase and reads nothing
/// until that ends. The vendor's progress bar runs this long.
const SCREEN_CLEAR_HOLD: Duration = Duration::from_secs(55);
const SCREEN_CLEAR_ACK: [u8; 4] = [0xAA, 0xAA, 0x55, 0x55];

/// Erases everything the display stores: every picture slot and the
/// animation. The display has no erase of one slot. Sent once and never
/// repeated. Which boards is `DeviceSpec::screen_clear`.
pub async fn clear_screen<H: Host>(state: &State<H>) -> Result<(), String> {
    require_cable(state)?;
    {
        let inner = state.inner.lock();
        let spec = &inner.open.as_ref().ok_or("no keyboard connected")?.spec;
        if !spec.screen_clear() {
            return Err("sharkfin cannot clear this board's display yet".into());
        }
    }
    with_writable(state, Pace::Flash, async |t, _| {
        let erase = crate::protocol::packet(cmd::SCREEN_ERASE, &[], Checksum::Bit7);
        t.send(&erase).await?;
        // The board has the report from here on. Only an answer that is
        // not the acknowledgement says it is not erasing: an answer that
        // never comes is waited out like one that does.
        let answer = t.reply_to(cmd::SCREEN_ERASE).await;
        if matches!(&answer, Ok(reply) if reply[1..5] != SCREEN_CLEAR_ACK) {
            return Err(HidError::Protocol(
                "the keyboard did not accept the erase".into(),
            ));
        }
        H::sleep(SCREEN_CLEAR_HOLD).await;
        answer.map(|_| ())
    })
    .await
}

/// The wire half of a display upload: cooldown, announce, pages, settle.
/// Flash, so the cooldown applies. Poll the announce until ready; abandon
/// the pages if it never is, so a half-written frame does not go out. The
/// outcome is kept for the bundle.
async fn screen_upload<H: Host>(
    state: &State<H>,
    announce: &[u8; crate::protocol::REPORT_LEN],
    pages: &[[u8; crate::protocol::REPORT_LEN]],
    mut outcome: ops::ScreenOutcome,
) -> Result<(), String> {
    let out = with_writable(state, Pace::Flash, async |t, _| {
        let mut ready = false;
        for _ in 0..SCREEN_READY_TRIES {
            // The announce is a write dressed as a read: it answers, but
            // only once the display has room for the frame. Not ready looks
            // like a different answer or none at all; anything else is the
            // transport failing and is reported as that, not as a refusal.
            match t.roundtrip_packet(announce).await {
                Ok(reply) if reply[1] == 1 => {
                    ready = true;
                    break;
                }
                Ok(_) | Err(HidError::NoHandshake) => {}
                Err(e) => return Err(e),
            }
            H::sleep(SCREEN_READY_GAP).await;
        }
        if !ready {
            return Err(HidError::Protocol(
                "the display did not accept the picture".into(),
            ));
        }
        outcome.accepted = true;
        // The vendor waits after acceptance before sending pages.
        H::sleep(SCREEN_READY_GAP).await;
        for page in pages {
            t.send(page).await?;
            outcome.pages += 1;
            H::sleep(SCREEN_PAGE_GAP).await;
        }
        H::sleep(FLASH_SETTLE).await;
        Ok(())
    })
    .await;
    state.inner.lock().screen_write = Some(outcome);
    out
}

fn hall_format<H: Host>(state: &State<H>) -> Result<hall::Columns, String> {
    let inner = state.inner.lock();
    let open = inner.open.as_ref().ok_or("no device connected")?;
    ops::hall_format(&open.spec, open.revision)
}

/// Whether the open board's registry entry lists switch models, and if
/// `code` is one of them. Without a list the column is neither read nor
/// written.
fn switch_type_listed<H: Host>(state: &State<H>, code: Option<u8>) -> bool {
    let inner = state.inner.lock();
    inner.open.as_ref().is_some_and(|o| match code {
        Some(c) => o.spec.lists_switch_type(c),
        None => !o.spec.switch_types.is_empty(),
    })
}

pub async fn get_switches<H: Host>(state: &State<H>) -> Result<hall::SwitchSettings, String> {
    let f = hall_format(state)?;
    let cols = hall::read_columns(switch_type_listed(state, None));
    with_open(state, async |t, _| {
        if !ops::hall_answers(t, f).await? {
            return Err(HidError::Protocol(
                "the board did not answer the switch read".into(),
            ));
        }
        let column = async |subop: u8| -> Result<Vec<u8>, HidError> {
            let mut out = Vec::with_capacity(256);
            for page in 0..f.get_pages(subop) {
                out.extend_from_slice(
                    &t.read_raw_page(hall::GET, &f.get_payload(subop, page), Checksum::Bit7)
                        .await?,
                );
            }
            Ok(out)
        };
        let mut columns = Vec::new();
        for &subop in cols.iter() {
            columns.push((subop, f.decode(subop, &column(subop).await?)));
        }
        // Sub-op 10: four blocks of one byte a slot, two pages a block.
        let mut dks_all = Vec::with_capacity(4 * f.slots());
        for block in 0..4u8 {
            let mut raw = Vec::with_capacity(128);
            for page in [2 * block, 2 * block + 1] {
                raw.extend_from_slice(
                    &t.read_raw_page(
                        hall::GET,
                        &f.get_payload(hall::DKS_ACTIONS_ALL, page),
                        Checksum::Bit7,
                    )
                    .await?,
                );
            }
            dks_all.extend_from_slice(&raw[..f.slots()]);
        }
        Ok(hall::assemble(f, &columns, &dks_all))
    })
    .await
}

/// `slots`: the keys a write addresses, so the check's trial can open just
/// those; `None` is a write to every key, which no trial covers.
fn require_hall_writes<H: Host>(
    state: &State<H>,
    slots: Option<&[u8]>,
) -> Result<hall::Columns, String> {
    let inner = state.inner.lock();
    let open = inner.open.as_ref().ok_or("no device connected")?;
    if !crate::session::hall_write_allowed(
        &open.spec,
        open.revision,
        inner.owner.switch_writes,
        inner.switch_trial,
        slots,
    ) {
        return Err(crate::session::hall_write_refusal(&open.spec));
    }
    ops::hall_format(&open.spec, open.revision)
}

/// One key's switch settings. Last packet of the block is flagged (flash
/// erase and program), so the cooldown applies. Advanced kinds add columns
/// after the plain six; their keymap sub-layers are `set_key_layer`.
pub async fn set_switch_key<H: Host>(state: &State<H>, key: hall::KeySwitch) -> Result<(), String> {
    set_switch_keys(state, vec![key]).await
}

/// Several keys in one visit, a flash settle between them: a snap pair
/// needs both keys to carry each other's slot before either works.
pub async fn set_switch_keys<H: Host>(
    state: &State<H>,
    keys: Vec<hall::KeySwitch>,
) -> Result<(), String> {
    let slots: Vec<u8> = keys.iter().map(|k| k.slot).collect();
    let f = require_hall_writes(state, Some(&slots))?;
    if keys.is_empty() || keys.len() > 2 {
        return Err("one or two keys at a time".into());
    }
    if keys
        .iter()
        .any(|k| k.kind == hall::KIND_SNAP && usize::from(k.snap_partner) >= f.slots())
    {
        return Err("snap partner out of range".into());
    }
    let with_type: Vec<bool> = keys
        .iter()
        .map(|k| switch_type_listed(state, Some(k.switch_type)))
        .collect();
    let out = with_writable(state, Pace::Flash, async |t, _| {
        for (key, &with_type) in keys.iter().zip(&with_type) {
            let cols = hall::columns_for(key.kind, with_type);
            let n = cols.len();
            for (i, &subop) in cols.iter().enumerate() {
                let last = i + 1 == n;
                let pkt = if subop == hall::DKS_ACTIONS {
                    f.set_dks_actions(key.slot, last, key.dks_actions)
                } else {
                    f.set_one(subop, key.slot, last, key.wire(f, subop))
                }
                .ok_or_else(|| HidError::Protocol("slot out of range".into()))?;
                t.send(&pkt).await?;
            }
            H::sleep(FLASH_SETTLE).await;
        }
        Ok(())
    })
    .await;
    out
}

/// The same plain settings on every key. Six columns in bulk pages, the
/// final page of the final column flagged. Keys carrying an advanced kind
/// keep it: the mode column is written per slot from what was read. A
/// switch model, when given, goes on every key as a seventh column.
pub async fn set_switches_all<H: Host>(
    state: &State<H>,
    key: hall::KeySwitch,
    modes: Vec<u8>,
    switch_type: Option<u8>,
) -> Result<(), String> {
    let f = require_hall_writes(state, None)?;
    if switch_type.is_some_and(|c| !switch_type_listed(state, Some(c))) {
        return Err("switch model not offered for this board".into());
    }
    let mut cols = hall::WRITE_COLUMNS.to_vec();
    if switch_type.is_some() {
        cols.push(hall::SWITCH_TYPE);
    }
    let out = with_writable(state, Pace::Flash, async |t, _| {
        let n = cols.len();
        for (i, &subop) in cols.iter().enumerate() {
            let values: Vec<u16> = (0..f.slots())
                .map(|s| {
                    if subop == hall::SWITCH_TYPE {
                        u16::from(switch_type.unwrap_or(0))
                    } else if subop == hall::MODE {
                        let kind = modes.get(s).copied().unwrap_or(0) & 0x7F;
                        let rt = if key.rapid_trigger {
                            hall::MODE_RAPID_TRIGGER
                        } else {
                            0
                        };
                        u16::from(kind | rt)
                    } else {
                        key.wire(f, subop)
                    }
                })
                .collect();
            for pkt in f.set_all(subop, &values, i + 1 == n) {
                t.send(&pkt).await?;
                H::sleep(FLASH_PAGE_GAP).await;
            }
        }
        H::sleep(FLASH_SETTLE).await;
        Ok(())
    })
    .await;
    out
}

/// yc500 only: which evaluator table the board is on, 0..2 built in, 3 the
/// columns. `None` on a board that does not answer `0x9D`.
pub async fn get_switch_preset<H: Host>(state: &State<H>) -> Result<Option<u8>, String> {
    {
        let inner = state.inner.lock();
        let open = inner.open.as_ref().ok_or("no device connected")?;
        if open.spec.family != "yc500" || !open.spec.magnetic {
            return Ok(None);
        }
    }
    with_open(state, async |t, _| {
        let reply = t.roundtrip(hall::GET_PRESET, &[], Checksum::Bit7).await?;
        Ok((reply[1] <= hall::PRESET_CUSTOM).then_some(reply[1]))
    })
    .await
}

/// yc500 only: `0x1D [preset]`. The handler stores the byte and re-runs
/// the apply; nothing lands in flash, so no cooldown.
pub async fn set_switch_preset<H: Host>(state: &State<H>, preset: u8) -> Result<(), String> {
    {
        let inner = state.inner.lock();
        let open = inner.open.as_ref().ok_or("no device connected")?;
        let access = switch_access(&open.spec, open.revision, false, inner.owner.switch_writes);
        // The check's trial puts the preset back after its one key.
        let trial = inner.switch_trial.is_some() && open.spec.hall_reads(open.revision);
        if open.spec.family != "yc500"
            || !(trial || matches!(access, SwitchAccess::Write | SwitchAccess::Global))
        {
            return Err(format!("{} has no switch presets", open.spec.label()));
        }
    }
    if preset > hall::PRESET_CUSTOM {
        return Err("preset out of range (0..3)".into());
    }
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, _| {
        t.send(&crate::protocol::packet(
            hall::SET_PRESET,
            &[preset],
            Checksum::Bit7,
        ))
        .await?;
        Ok(())
    })
    .await
}

/// yc500 boards below firmware 2.00: the one record their firmware takes,
/// for every key or one slot. The board saves it to flash and switches to
/// the custom preset; it cannot report the result, so the page keeps its
/// own copy.
pub async fn set_switches_global<H: Host>(
    state: &State<H>,
    key: hall::KeySwitch,
    all: bool,
) -> Result<(), String> {
    {
        let inner = state.inner.lock();
        let open = inner.open.as_ref().ok_or("no device connected")?;
        if switch_access(&open.spec, open.revision, false, false) != SwitchAccess::Global {
            return Err(format!(
                "{} takes its switch settings per key, not as one record",
                open.spec.label()
            ));
        }
    }
    if usize::from(key.slot) >= hall::Format::Yc500.slots() {
        return Err("slot out of range".into());
    }
    let out = with_writable(state, Pace::Flash, async |t, _| {
        t.send(&hall::global_packet(&key, all)).await?;
        H::sleep(FLASH_SETTLE).await;
        Ok(())
    })
    .await;
    out
}

/// 256-byte blob over four raw pages. Unlike `GET_USERPIC`, this read
/// reflects the last write, so the board is a source of truth for macros.
pub async fn read_macro<H: Host>(state: &State<H>, slot: u8) -> Result<Macro, String> {
    check_macro_slot(slot)?;
    with_open(state, async |t, _| {
        let mut blob = [0u8; crate::protocol::MACRO_BYTES];
        for page in 0..4u8 {
            let reply = t
                .read_raw_page(cmd::GET_MACRO, &[slot, page], Checksum::Bit7)
                .await?;
            blob[page as usize * 64..(page as usize + 1) * 64].copy_from_slice(&reply);
        }
        Ok(Macro::from_blob(&blob))
    })
    .await
}

/// Sends only the pages the blob occupies, last-page flag on the final one.
pub async fn write_macro<H: Host>(state: &State<H>, slot: u8, data: Macro) -> Result<(), String> {
    check_macro_slot(slot)?;
    let blob = data.to_blob()?;
    let out = with_writable(state, Pace::Flash, async |t, fc| {
        let opcode = need(fc)?.set_macro;
        let pages = crate::protocol::macro_pages(&blob);
        for page in 0..pages {
            t.send(&crate::protocol::macro_write_packet(
                opcode,
                slot,
                page,
                page + 1 == pages,
                &blob,
            ))
            .await?;
        }
        Ok(())
    })
    .await;
    out
}

/// Keys, settings and lighting as they are on the board now.
async fn read_config<H: Host>(state: &State<H>) -> Result<SavedConfig, String> {
    let spec = {
        let inner = state.inner.lock();
        inner
            .open
            .as_ref()
            .map(|o| o.spec.clone())
            .ok_or("no device connected")?
    };
    let scaled = ops::scaled_profiles(&spec);
    let wire = led_wire(state);
    with_open(state, async |t, fc| {
        let fc = need(fc)?;
        let n = spec.profiles.clamp(1, MAX_PROFILES);
        let mut profiles = Vec::new();
        let mut fn_layers = Vec::new();
        for p in 0..n {
            profiles.push(
                ops::read_matrix(
                    t,
                    fc,
                    crate::protocol::yc500_profile_slot(scaled, p, 0),
                    0,
                    false,
                )
                .await?,
            );
            fn_layers.push(ops::read_matrix(t, fc, p, 0, true).await?);
        }
        let led = ops::read_led_param(t, wire).await?;
        let deb = t.roundtrip(fc.get_debounce, &[], Checksum::Bit7).await?;
        let slp = t.roundtrip(fc.get_sleeptime, &[], Checksum::Bit7).await?;
        let opt = match fc.kboption {
            Some((_, get)) => Some(t.roundtrip(get, &[0], Checksum::Bit7).await?),
            None => None,
        };
        let sled = match (spec.features.side_light, fc.sled) {
            (true, Some((_, get))) => t
                .roundtrip(get, &[], Checksum::Bit7)
                .await
                .ok()
                .and_then(|r| SledParam::from_reply_on(&r, wire.swapped)),
            _ => None,
        };
        Ok(SavedConfig {
            version: 1,
            device_id: spec.id,
            family: spec.family.clone(),
            board: spec.label(),
            profiles,
            fn_layers,
            led,
            side_light: sled,
            debounce: deb[fc.debounce_at],
            sleep: SleepTimes::from_reply_expecting(&slp, fc.get_sleeptime, fc.sleep_reply_at)
                .ok_or_else(|| HidError::Protocol("bad SLEEPTIME reply".into()))?,
            options: match (opt, fc.kboption) {
                (Some(o), Some((_, get))) => KbOptions::from_reply_expecting(&o, get),
                _ => None,
            },
        })
    })
    .await
}

/// The same as a file's contents, for a caller with nowhere to put a file.
pub async fn export_text<H: Host>(state: &State<H>) -> Result<String, String> {
    let cfg = read_config(state).await?;
    serde_json::to_string_pretty(&cfg).map_err(err_str)
}

pub async fn export_config<H: Host>(state: &State<H>, path: String) -> Result<String, String> {
    let cfg = read_config(state).await?;
    let json = serde_json::to_string_pretty(&cfg).map_err(err_str)?;
    H::save(&path, &json)?;
    Ok(format!("saved {} profiles to {path}", cfg.profiles.len()))
}

/// Applies a saved config: only slots that differ are written, then the
/// settings and lighting that differ. Refuses configs from a different board model,
/// slot meanings follow the board's matrix.
pub async fn import_config<H: Host>(state: &State<H>, path: String) -> Result<String, String> {
    import_text(state, H::load(&path)?).await
}

/// A file is refused whole, before anything is sent: more layers than a
/// board has profiles, a layer that is not 512 bytes, lighting outside its
/// fields.
fn check_config(cfg: &SavedConfig) -> Result<(), String> {
    for (name, layers) in [("profile", &cfg.profiles), ("Fn layer", &cfg.fn_layers)] {
        if layers.len() > MAX_PROFILES as usize {
            return Err(format!(
                "the file has {} {name}s, and no board has more than {MAX_PROFILES}",
                layers.len()
            ));
        }
        if let Some((p, layer)) = layers.iter().enumerate().find(|(_, l)| l.len() != 512) {
            return Err(format!(
                "{name} {p} in the file is {} bytes, expected 512",
                layer.len()
            ));
        }
    }
    check_light(cfg.led.mode, cfg.led.option)?;
    if let Some(side) = &cfg.side_light {
        check_side_light(side)?;
    }
    Ok(())
}

/// What a restore says about the profiles it did not write, numbered the
/// way the window numbers them.
fn left_said(left: &[usize]) -> String {
    let names: Vec<String> = left.iter().map(|p| (p + 1).to_string()).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => format!(
            ". Profile {one} differs from the file and was left: keys are written to the profile the keyboard is on. Switch to it and restore again."
        ),
        [most @ .., last] => format!(
            ". Profiles {} and {last} differ from the file and were left: keys are written to the profile the keyboard is on. Switch to each and restore again.",
            most.join(", ")
        ),
    }
}

/// `import_config` from the file's contents.
pub async fn import_text<H: Host>(state: &State<H>, text: String) -> Result<String, String> {
    let cfg: SavedConfig = serde_json::from_str(&text).map_err(err_str)?;
    let spec = {
        let inner = state.inner.lock();
        inner
            .open
            .as_ref()
            .map(|o| o.spec.clone())
            .ok_or("no device connected")?
    };
    let wire = led_wire(state);
    if cfg.device_id != spec.id {
        return Err(format!(
            "this config was exported from {} (device id {}), but {} (id {}) is connected",
            cfg.board,
            cfg.device_id,
            spec.label(),
            spec.id
        ));
    }
    check_config(&cfg)?;
    let scaled = ops::scaled_profiles(&spec);
    let mut bulk = spec.bulk_keymap;
    let pace = if bulk {
        Pace::Flash
    } else {
        Pace::Batch(KEY_GAP)
    };
    let out = with_writable(state, pace, async |t, fc| {
        let fc = need(fc)?;
        let mut keys_written = 0usize;
        let mut layers_uploaded = 0usize;
        // The first write of the import is read back; a drop switches the
        // rest of it to whole layers.
        let mut checked = false;
        // A yc500 board writes base-layer keys into the profile it is on,
        // whatever the packet names (see `set_key_layer`). The import does
        // not switch profiles to reach the others. X86: a restore that
        // switched three times, a second from the key writes around each,
        // stalled within a second of the third. Their base layers are left,
        // and the answer says so.
        let on = if fc.name == "yc500" {
            Some(t.roundtrip(fc.get_profile, &[], Checksum::Bit7).await?[1])
        } else {
            None
        };
        let mut left: Vec<usize> = Vec::new();
        {
            for (fn_layer, layers) in [(false, &cfg.profiles), (true, &cfg.fn_layers)] {
                for (p, target) in layers.iter().enumerate() {
                    let wire = if fn_layer {
                        p as u8
                    } else {
                        crate::protocol::yc500_profile_slot(scaled, p as u8, 0)
                    };
                    let current = ops::read_matrix(t, fc, wire, 0, fn_layer).await?;
                    let differ: Vec<usize> = (0..128usize)
                        .filter(|s| current[s * 4..s * 4 + 4] != target[s * 4..s * 4 + 4])
                        .collect();
                    if differ.is_empty() {
                        continue;
                    }
                    if !fn_layer && on.is_some_and(|cur| cur != wire) {
                        left.push(p);
                        continue;
                    }
                    let whole: [u8; 512] = target.as_slice().try_into().unwrap();
                    if !bulk {
                        let mut i = 0;
                        while i < differ.len() {
                            let slot = differ[i];
                            let want: [u8; 4] = whole[slot * 4..slot * 4 + 4].try_into().unwrap();
                            if checked {
                                t.send(&key_write_packet(fc, wire, 0, slot as u8, want, fn_layer)?)
                                    .await?;
                            } else {
                                checked = true;
                                let landed = ops::write_slot_checked(
                                    t, fc, wire, 0, slot as u8, want, fn_layer,
                                )
                                .await?;
                                if !landed {
                                    if !ops::bulk_fallback_allowed(&spec, 0, slot as u8) {
                                        return Err(HidError::Protocol(format!(
                                            "{} did not take the key write",
                                            spec.label()
                                        )));
                                    }
                                    bulk = true;
                                    H::sleep(FLASH_COOLDOWN).await;
                                    break;
                                }
                            }
                            keys_written += 1;
                            H::sleep(KEY_GAP).await;
                            i += 1;
                        }
                        if !bulk {
                            continue;
                        }
                    }
                    if layers_uploaded > 0 {
                        H::sleep(FLASH_COOLDOWN).await;
                    }
                    ops::write_layer_bulk(t, fc, wire, &whole, fn_layer, FLASH_PACE).await?;
                    keys_written += differ.len();
                    layers_uploaded += 1;
                }
            }
        }
        // Settings and lighting are flash too. What the board holds is read
        // first, all of it, so no read follows a write. What differs is
        // written a second after the write before it, and the turn is kept
        // for a second after the last. X86: debounce 400 ms after the
        // options write timed out and stalled the board.
        let mut writes: Vec<[u8; crate::protocol::REPORT_LEN]> = Vec::new();
        if let (Some(opts), Some((set, get))) = (cfg.options, fc.kboption) {
            let cur = t.roundtrip(get, &[0], Checksum::Bit7).await?;
            let want = opts.to_packet_as(set, cur[2], cur[3], cur[4]);
            let held = KbOptions::from_reply_expecting(&cur, get)
                .map(|held| held.to_packet_as(set, cur[2], cur[3], cur[4]));
            if held != Some(want) {
                writes.push(want);
            }
        }
        let deb = cfg.debounce.clamp(1, 10);
        let cur = t.roundtrip(fc.get_debounce, &[], Checksum::Bit7).await?;
        if cur[fc.debounce_at] != deb {
            let payload: &[u8] = if fc.debounce_at == 1 {
                &[deb]
            } else {
                &[0, deb]
            };
            writes.push(crate::protocol::packet(
                fc.set_debounce,
                payload,
                Checksum::Bit7,
            ));
        }
        let cur = t.roundtrip(fc.get_sleeptime, &[], Checksum::Bit7).await?;
        let held = SleepTimes::from_reply_expecting(&cur, fc.get_sleeptime, fc.sleep_reply_at);
        if held != Some(cfg.sleep) {
            writes.push(cfg.sleep.to_packet_as(fc.set_sleeptime));
        }
        if let (Some(sled), true, Some((_, get))) =
            (cfg.side_light, spec.features.side_light, fc.sled)
        {
            let cur = t.roundtrip(get, &[], Checksum::Bit7).await?;
            let want = sled.to_packet_on(wire.swapped);
            let held = SledParam::from_reply_on(&cur, wire.swapped)
                .map(|held| held.to_packet_on(wire.swapped));
            if held != Some(want) {
                writes.push(want);
            }
        }
        let cur = t.roundtrip(cmd::GET_LEDPARAM, &[], Checksum::Bit7).await?;
        let want = cfg.led.to_packet_for(wire);
        let held = LedParam::from_reply_for(&cur, wire).map(|held| held.to_packet_for(wire));
        if held != Some(want) {
            writes.push(want);
        }
        let mut wrote = keys_written > 0;
        for report in &writes {
            if wrote {
                H::sleep(SETTING_GAP).await;
            }
            t.send(report).await?;
            wrote = true;
        }
        if !writes.is_empty() {
            H::sleep(SETTING_GAP).await;
        }
        Ok(format!(
            "restored {keys_written} keys, settings and lighting from {}{}",
            cfg.board,
            left_said(&left)
        ))
    })
    .await;
    if bulk && !spec.bulk_keymap {
        let mut inner = state.inner.lock();
        if let Some(o) = inner.open.as_mut() {
            o.spec.bulk_keymap = true;
        }
    }
    out
}

/// Read probes, both families. Unimplemented opcodes echo the previous reply.
///
/// Everything a developer needs from a board they don't own, as text the
/// owner pastes into a GitHub issue. Read-only. `path` reaches a discovered
/// board the registry does not know; without it the open board is used.
pub async fn contribution_bundle<H: Host>(
    state: &State<H>,
    path: Option<String>,
) -> Result<String, String> {
    use std::fmt::Write;
    let open = {
        let inner = state.inner.lock();
        inner.open.as_ref().map(|o| {
            (
                o.spec.clone(),
                o.usage,
                inner.led_swap,
                inner.screen_write.clone(),
            )
        })
    };
    let Some((spec, usage, led_swap, screen_write)) = open else {
        let path = path.ok_or("no device connected")?;
        if state.stalled() {
            return Err(STALL_MESSAGE.into());
        }
        let (found, link) = H::open_unlisted(state, &path)?;
        return unlisted_bundle(state, &found, &link).await;
    };
    with_open(state, async |t, _| {
        let mut out = String::new();
        let _ = writeln!(out, "```");
        let _ = writeln!(
            out,
            "sharkfin {} data bundle{}",
            registry::build_id(),
            H::BUNDLE_TAG
        );
        if spec.unregistered {
            let _ = writeln!(out, "board  : {} (not in the registry)", spec.label());
            let _ = writeln!(
                out,
                "usb    : {:04x}:{:04x}  collection usage {usage}",
                spec.vendor_id, spec.product_id
            );
            let _ = writeln!(out, "identify: device id {}", spec.id);
            let _ = writeln!(out, "family : {} (detected from this sweep)", spec.family);
        } else {
            let _ = writeln!(out, "board  : {} (device id {})", spec.label(), spec.id);
            let _ = writeln!(
                out,
                "usb    : {:04x}:{:04x}  internal {}  collection usage {usage}",
                spec.vendor_id, spec.product_id, spec.internal_name
            );
            let _ = writeln!(
                out,
                "family : {} (writes {})",
                spec.family,
                if spec.writes_supported() {
                    "yes"
                } else {
                    "read-only"
                }
            );
            let _ = writeln!(
                out,
                "flags  : {}",
                registry::led_flags_note(&spec, led_swap)
            );
        }
        if let Some(o) = screen_write.filter(|o| o.device == spec.id) {
            let _ = writeln!(out, "screen : {}", o.note());
        }
        // A stall has to surface: swallowing it hands the owner a bundle that
        // simply stops, with no marker that it was cut short, and leaves the
        // session believing the handle is still good. Anything else is worth
        // less than the bundle, so it goes in the bundle.
        if let Err(e) = ops::probe_sweep(t, &mut out).await {
            if e.is_stall() {
                return Err(e);
            }
            let _ = writeln!(out, "sweep  : {e}");
        }
        let _ = writeln!(out, "```");
        Ok(out)
    })
    .await
}

/// Factory reset and screen frames: cable only. Bare opcode, no read-back;
/// the receiver drops a packet if the board dozed. A screen frame is a
/// thousand pages.
fn require_cable<H: Host>(state: &State<H>) -> Result<(), String> {
    let inner = state.inner.lock();
    match &inner.open {
        Some(open) if open.link == Link::Receiver => {
            Err("Not over the receiver yet: connect the keyboard by cable for this.".into())
        }
        _ => Ok(()),
    }
}

/// Run `f` on the open device, then record liveness. A stall invalidates the
/// handle. Retrying forever is worse than reconnecting.
async fn run<H: Host, T>(
    state: &State<H>,
    pace: Option<Pace>,
    f: impl AsyncFnOnce(&H::Link, Option<&'static FamilyCmds>) -> Result<T, HidError>,
) -> Result<T, String> {
    let require_writable = pace.is_some();
    let mut turn = match pace {
        Some(pace) => write_turn(state, pace).await,
        None => {
            // Reads share the wire with flash writes. A read in a write's
            // quiet window stalls the same way: X86, keymap read 120 ms
            // after a profile switch. It waits with the turn held.
            let turn = state.turn().await;
            let until = state.inner.lock().last_write.map(|(prev, min)| prev + min);
            if let Some(until) = until {
                let now = H::now();
                if until > now {
                    H::sleep(until - now).await;
                }
            }
            turn
        }
    };
    // A write's turn told the host a write began. Every way out of here
    // tells it what quiet the write left behind.
    let settle = |batch_ended: bool| {
        if let Some(pace) = pace {
            let mut inner = state.inner.lock();
            if batch_ended && matches!(pace, Pace::Batch(_) | Pace::Flash) {
                inner.last_write = Some((H::now(), KEY_GAP));
            }
            let quiet = inner.quiet();
            H::owes(&mut inner.extra, Some(quiet));
        }
    };
    let fc = {
        let inner = state.inner.lock();
        match inner.open.as_ref() {
            None => Err("no device connected".to_string()),
            Some(open) if require_writable && !open.spec.writes_supported() => Err(format!(
                "sharkfin doesn't know the {} command set, so it will not write to {}",
                open.spec.family,
                open.spec.label(),
            )),
            Some(open) if require_writable && open.spec.unregistered && !inner.unregistered_ok => {
                Err("This keyboard is not in sharkfin's list. Allow changes to it first.".into())
            }
            Some(open) => Ok(family_cmds(&open.spec.family)),
        }
    };
    let (fc, link) = match (fc, turn.link.as_ref()) {
        (Ok(fc), Some(link)) => (fc, link),
        (Err(why), _) => {
            settle(false);
            return Err(why);
        }
        (Ok(_), None) => {
            settle(false);
            return Err("no device connected".into());
        }
    };
    let out = f(link, fc).await;
    settle(true);
    match out {
        Ok(v) => {
            if let Some(open) = state.inner.lock().open.as_mut() {
                open.last_ok = H::now();
            }
            Ok(v)
        }
        Err(e) => {
            if e.is_stall() {
                log::warn!("device stalled, dropping handle: {e}");
                log::warn!("wire before the stall: {}", H::wire_trace());
                turn.discard();
                state.inner.lock().stalled = true;
                Err(STALL_MESSAGE.into())
            } else {
                Err(e.to_string())
            }
        }
    }
}

async fn with_open<H: Host, T>(
    state: &State<H>,
    f: impl AsyncFnOnce(&H::Link, Option<&'static FamilyCmds>) -> Result<T, HidError>,
) -> Result<T, String> {
    run(state, None, f).await
}

/// Writes only on a verified family. The other family's opcodes land on
/// different registers; a keymap page write is not recoverable.
async fn with_writable<H: Host, T>(
    state: &State<H>,
    pace: Pace,
    f: impl AsyncFnOnce(&H::Link, Option<&'static FamilyCmds>) -> Result<T, HidError>,
) -> Result<T, String> {
    run(state, Some(pace), f).await
}

/// How a write is spaced from the one before it.
#[derive(Clone, Copy)]
enum Pace {
    /// One report: this long after the last write, or that write's own
    /// floor when it is longer.
    Gap(Duration),
    /// A batch that spaces its own reports. What follows is spaced from its
    /// end, not from before it began.
    Batch(Duration),
    /// A batch into flash: `FLASH_COOLDOWN` after the last one as well.
    Flash,
}

/// A turn for a write, once its spacing has passed. One clock for every
/// write, and it is read with the turn held: writers that queued behind a
/// long exchange are spaced from its end and from each other. The wait
/// itself is spent without the turn, so reads go on meanwhile.
async fn write_turn<H: Host>(state: &State<H>, pace: Pace) -> Turn<'_, H> {
    let (min, flash) = match pace {
        Pace::Gap(min) | Pace::Batch(min) => (min, false),
        Pace::Flash => (FLASH_PAGE_GAP, true),
    };
    loop {
        let turn = state.turn().await;
        let wait = {
            let mut inner = state.inner.lock();
            let now = H::now();
            let mut until = inner
                .last_write
                .map(|(prev, prev_min)| prev + prev_min.max(min));
            if flash {
                until = until.max(inner.last_flash.map(|prev| prev + FLASH_COOLDOWN));
            }
            match until {
                Some(until) if until > now => until - now,
                _ => {
                    inner.last_write = Some((now, min));
                    if flash {
                        inner.last_flash = Some(now);
                    }
                    H::owes(&mut inner.extra, None);
                    Duration::ZERO
                }
            }
        };
        if wait.is_zero() {
            return turn;
        }
        drop(turn);
        H::sleep(wait).await;
    }
}

/// Finds, opens and identifies a board. Call it first, and again whenever a
/// call fails: it is also how a replug is noticed.
pub async fn scan<H: Host>(state: &State<H>) -> Result<ScanResult, String> {
    H::scan(state).await
}

/// Live travel on a magnetic gen2 board, by cable. `0x1B 01` starts the
/// board's stream and readers on its vendor input collections; `0x1B 00`
/// stops it. The board's flag lives in RAM, so a reboot also stops it.
pub async fn travel_stream<H: Host>(state: &State<H>, on: bool) -> Result<(), String> {
    require_cable(state)?;
    let usb = {
        let inner = state.inner.lock();
        let open = inner.open.as_ref().ok_or("no device connected")?;
        if ops::hall_format(&open.spec, open.revision)?.format != hall::Format::Gen2 {
            return Err("Live travel is read from gen2 boards only.".into());
        }
        (open.spec.vendor_id, open.spec.product_id)
    };
    if !on {
        H::travel_readers(state, None)?;
    }
    with_writable(state, Pace::Gap(SETTING_GAP), async |t, _| {
        t.send(&hall::travel_stream_packet(on)).await
    })
    .await?;
    if on {
        if let Err(e) = H::travel_readers(state, Some(usb)) {
            // Nothing is listening, so the stream goes back off. The reader
            // failure is what the caller hears about either way.
            let off = with_writable(state, Pace::Gap(SETTING_GAP), async |t, _| {
                t.send(&hall::travel_stream_packet(false)).await
            })
            .await;
            if let Err(off) = off {
                log::warn!("travel stream left on: {off}");
            }
            return Err(e);
        }
    }
    Ok(())
}

/// The last count seen for each of the 128 slots, in `unitMm` each; 0 is
/// released. An error when the stream is off.
pub async fn travel_read<H: Host>(state: &State<H>) -> Result<Vec<u16>, String> {
    H::travel_snapshot(state)
}

/// Bundle for a found board whose identify answer is not in the registry.
/// The same read-only probes; the header carries what discovery saw instead
/// of a registry entry.
pub async fn unlisted_bundle<H: Host>(
    state: &State<H>,
    found: &Found,
    t: &H::Link,
) -> Result<String, String> {
    use std::fmt::Write;
    let _turn = state.turn().await;
    if state.stalled() {
        return Err(STALL_MESSAGE.into());
    }
    let mut out = String::new();
    let _ = writeln!(out, "```");
    let _ = writeln!(
        out,
        "sharkfin {} data bundle{}",
        registry::build_id(),
        H::BUNDLE_TAG
    );
    let product = if found.product.is_empty() {
        "unnamed board"
    } else {
        &found.product
    };
    let _ = writeln!(out, "board  : {product} (not in the registry)");
    let _ = writeln!(
        out,
        "usb    : {:04x}:{:04x}  collection usage {}",
        found.vendor_id, found.product_id, found.usage
    );
    match t.identify().await {
        Ok(id) => {
            let _ = writeln!(out, "identify: device id {id}");
        }
        Err(e) if e.is_stall() => {
            state.inner.lock().stalled = true;
            return Err(STALL_MESSAGE.into());
        }
        Err(e) => {
            let _ = writeln!(out, "identify: {e}");
            let _ = writeln!(out, "sweep  : skipped because identification failed");
            let _ = writeln!(out, "```");
            return Ok(out);
        }
    }
    if let Err(e) = ops::probe_sweep(t, &mut out).await {
        if e.is_stall() {
            state.inner.lock().stalled = true;
            return Err(STALL_MESSAGE.into());
        }
        let _ = writeln!(out, "sweep  : {e}");
    }
    let _ = writeln!(out, "```");
    Ok(out)
}

#[cfg(test)]
#[path = "board_sim.rs"]
mod sim;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::AppState;
    use crate::wire::block_on;

    #[test]
    fn fields_past_the_wire_range_are_refused() {
        assert!(check_profile(MAX_PROFILES - 1).is_ok());
        assert!(check_profile(MAX_PROFILES).is_err());
        assert!(check_slot(127).is_ok());
        assert!(check_slot(128).is_err());
        assert!(check_light(25, 15).is_ok());
        assert!(check_light(26, 0).is_err());
        assert!(check_light(1, 16).is_err());
        assert!(check_clock(2026, 12, 27, 23, 59, 59).is_ok());
        assert!(check_clock(2026, 13, 1, 0, 0, 0).is_err());
        assert!(check_clock(2026, 1, 0, 0, 0, 0).is_err());
        assert!(check_clock(1999, 1, 1, 0, 0, 0).is_err());
        assert!(check_clock(2026, 1, 1, 24, 0, 0).is_err());
    }

    /// These refuse before anything is opened or sent.
    #[test]
    fn a_bad_field_is_refused_with_no_board() {
        let state = AppState::default();
        assert_eq!(
            block_on(set_profile(&state, 9)).unwrap_err(),
            "profile out of range (0..7)"
        );
        assert_eq!(
            block_on(read_keymap(&state, 200)).unwrap_err(),
            "profile out of range (0..7)"
        );
        assert_eq!(
            block_on(set_key(&state, 0, 200, [0; 4], false)).unwrap_err(),
            "slot out of range (0..127)"
        );
    }
}
