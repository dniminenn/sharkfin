// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
//! The board operations against a board that is not there: a small model of
//! a yc500 keyboard and a clock that only moves when something sleeps. The
//! model writes keys the way the X85PRO firmware does, into the profile the
//! board is on (docs/PROTOCOL.md).

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};
use std::time::Duration;

use super::*;
use crate::protocol::REPORT_LEN;
use crate::wire::{block_on, Node};

thread_local! {
    static CLOCK: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

fn now() -> Duration {
    CLOCK.with(|c| c.get())
}

/// Lets whatever else is running have a go, then moves the clock.
struct Pass(Option<Duration>);

impl Future for Pass {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        match self.0.take() {
            Some(d) => {
                CLOCK.with(|c| c.set(c.get() + d));
                cx.waker().wake_by_ref();
                Poll::Pending
            }
            None => Poll::Ready(()),
        }
    }
}

#[derive(Default)]
struct Model {
    active: u8,
    base: Vec<Vec<u8>>,
    fn_layers: Vec<Vec<u8>>,
    debounce: u8,
    /// Whether the board answers the display erase.
    erases: bool,
    /// The board takes reports and answers nothing.
    mute: bool,
    sleep: [u8; 8],
    led: [u8; 7],
    reply: Vec<u8>,
    /// When each report arrived, and its first three bytes.
    log: Vec<(Duration, [u8; 3])>,
}

#[derive(Clone)]
struct Board {
    model: Rc<RefCell<Model>>,
}

impl Board {
    fn new() -> Self {
        let model = Model {
            base: vec![vec![0; 512]; 8],
            fn_layers: vec![vec![0; 512]; 8],
            debounce: 2,
            reply: vec![0; REPORT_LEN],
            ..Model::default()
        };
        Self {
            model: Rc::new(RefCell::new(model)),
        }
    }

    fn sent(&self, opcode: u8) -> Vec<(Duration, [u8; 3])> {
        let m = self.model.borrow();
        m.log
            .iter()
            .filter(|(_, h)| h[0] == opcode)
            .copied()
            .collect()
    }

    fn key(&self, profile: usize, slot: usize) -> Vec<u8> {
        self.model.borrow().base[profile][slot * 4..slot * 4 + 4].to_vec()
    }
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
        now().as_secs_f64() * 1000.0
    }
    async fn sleep_ms(&self, ms: u64) {
        Pass(Some(Duration::from_millis(ms))).await
    }

    async fn raw_send(&self, buf: &[u8; REPORT_LEN]) -> Result<(), HidError> {
        let mut m = self.model.borrow_mut();
        m.log.push((now(), [buf[0], buf[1], buf[2]]));
        let page = |layer: &[u8], page: u8| {
            let at = usize::from(page) * 64;
            layer[at..at + 64].to_vec()
        };
        let slot = usize::from(buf[2]) * 4;
        m.reply = match buf[0] {
            cmd::GET_PROFILE => vec![cmd::GET_PROFILE, m.active],
            cmd::SET_PROFILE => {
                m.active = buf[1];
                buf.to_vec()
            }
            cmd::GET_KEYMATRIX => page(&m.base[usize::from(buf[1])], buf[2]),
            cmd::GET_FN => page(&m.fn_layers[usize::from(buf[1])], buf[2]),
            cmd::SET_KEY_ONE => {
                // The profile byte is not what decides.
                let active = usize::from(m.active);
                m.base[active][slot..slot + 4].copy_from_slice(&buf[8..12]);
                buf.to_vec()
            }
            cmd::SET_FN_ONE => {
                m.fn_layers[usize::from(buf[1])][slot..slot + 4].copy_from_slice(&buf[8..12]);
                buf.to_vec()
            }
            cmd::GET_DEBOUNCE => vec![cmd::GET_DEBOUNCE, 0, m.debounce],
            cmd::SET_DEBOUNCE => {
                m.debounce = buf[2];
                buf.to_vec()
            }
            cmd::SCREEN_ERASE if m.erases => vec![cmd::SCREEN_ERASE, 0xAA, 0xAA, 0x55, 0x55],
            cmd::GET_SLEEPTIME => [&[cmd::GET_SLEEPTIME][..], &m.sleep].concat(),
            cmd::SET_SLEEPTIME => {
                m.sleep.copy_from_slice(&buf[8..16]);
                buf.to_vec()
            }
            cmd::GET_LEDPARAM => [&[cmd::GET_LEDPARAM][..], &m.led].concat(),
            cmd::SET_LEDPARAM => {
                m.led.copy_from_slice(&buf[1..8]);
                buf.to_vec()
            }
            _ => buf.to_vec(),
        };
        if m.mute {
            m.reply.clear();
        }
        m.reply.resize(REPORT_LEN, 0);
        Ok(())
    }

    async fn raw_read(&self) -> Result<[u8; REPORT_LEN], HidError> {
        Ok(self.model.borrow().reply.as_slice().try_into().unwrap())
    }
}

struct Sim;

impl Host for Sim {
    type Link = Board;
    /// What the core told the host about its writes (`Host::owes`).
    type Extra = Vec<Option<Duration>>;

    fn now() -> Duration {
        now()
    }
    fn owes(told: &mut Self::Extra, quiet: Option<Duration>) {
        told.push(quiet);
    }
    async fn sleep(d: Duration) {
        Pass(Some(d)).await
    }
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
    fn open_unlisted(_: &State<Self>, _: &str) -> Result<(Found, Board), String> {
        Err("none".into())
    }
    fn travel_readers(_: &State<Self>, _: Option<(u16, u16)>) -> Result<(), String> {
        Ok(())
    }
    fn travel_snapshot(_: &State<Self>) -> Result<Vec<u16>, String> {
        Err("off".into())
    }
    fn save(_: &str, _: &str) -> Result<(), String> {
        Err("no files".into())
    }
    fn load(_: &str) -> Result<String, String> {
        Err("no files".into())
    }
}

/// An X85PRO on the bench: three profiles, yc500, in the registry.
fn plug(state: &State<Sim>, board: &Board) {
    let spec = registry::by_id(1724).expect("the X85PRO is in the registry");
    assert_eq!((spec.family.as_str(), spec.profiles), ("yc500", 3));
    plug_as(state, board, spec);
}

/// Connects a board the way a scan does.
fn plug_as(state: &State<Sim>, board: &Board, spec: registry::DeviceSpec) {
    let found = Found {
        path: "sim".into(),
        vendor_id: spec.vendor_id,
        product_id: spec.product_id,
        product: "sim".into(),
        usage: 1,
    };
    block_on(async {
        let turn = state.turn().await;
        state
            .adopt(turn, found, board.clone(), spec, None, None)
            .await
            .unwrap();
    });
}

fn bench() -> (State<Sim>, Board) {
    let board = Board::new();
    let state = State::<Sim>::default();
    plug(&state, &board);
    (state, board)
}

/// Both to the end, a step of each in turn.
async fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let mut a = std::pin::pin!(a);
    let mut b = std::pin::pin!(b);
    let (mut ra, mut rb) = (None, None);
    std::future::poll_fn(|cx| {
        if ra.is_none() {
            if let Poll::Ready(v) = a.as_mut().poll(cx) {
                ra = Some(v);
            }
        }
        if rb.is_none() {
            if let Poll::Ready(v) = b.as_mut().poll(cx) {
                rb = Some(v);
            }
        }
        if ra.is_some() && rb.is_some() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    (ra.unwrap(), rb.unwrap())
}

#[test]
fn a_key_is_only_sent_for_the_profile_the_board_is_on() {
    let (state, board) = bench();
    let refused = block_on(set_key(&state, 1, 9, [0, 0, 5, 0], false)).unwrap_err();
    assert!(refused.starts_with("The keyboard is not on that profile"));
    assert!(board.sent(cmd::SET_KEY_ONE).is_empty());

    block_on(set_profile(&state, 1)).unwrap();
    assert!(!block_on(set_key(&state, 1, 9, [0, 0, 5, 0], false)).unwrap());
    assert_eq!(board.key(1, 9), [0, 0, 5, 0]);
    assert_eq!(board.key(0, 9), [0, 0, 0, 0]);
}

#[test]
fn an_fn_key_goes_to_the_layer_it_names() {
    let (state, board) = bench();
    assert!(!block_on(set_key(&state, 1, 9, [0, 0, 6, 0], true)).unwrap());
    let m = board.model.borrow();
    assert_eq!(m.fn_layers[1][36..40], [0, 0, 6, 0]);
    assert_eq!(m.fn_layers[0][36..40], [0, 0, 0, 0]);
}

#[test]
fn a_profile_past_the_boards_count_is_not_sent() {
    let (state, board) = bench();
    assert_eq!(
        block_on(set_profile(&state, 3)).unwrap_err(),
        "AttackShark X85PRO has 3 profiles, counted from 0"
    );
    assert!(board.sent(cmd::SET_PROFILE).is_empty());
    block_on(set_profile(&state, 2)).unwrap();
    assert_eq!(block_on(get_profile(&state)).unwrap(), 2);
}

#[test]
fn a_board_found_on_a_higher_profile_can_go_back_to_it() {
    let (state, board) = bench();
    board.model.borrow_mut().active = 4;
    assert_eq!(block_on(get_profile(&state)).unwrap(), 4);
    block_on(set_profile(&state, 0)).unwrap();
    block_on(set_profile(&state, 4)).unwrap();
    assert!(block_on(set_profile(&state, 5)).is_err());
}

#[test]
fn an_unlisted_board_is_tried_up_to_four_profiles() {
    let mut spec = registry::by_id(1724).unwrap();
    spec.unregistered = true;
    spec.profiles = 1;
    assert_eq!(profile_count(&spec, 0), 4);
    spec.unregistered = false;
    assert_eq!(profile_count(&spec, 0), 1);
    assert_eq!(profile_count(&spec, 2), 3);
    assert_eq!(profile_count(&spec, 200), MAX_PROFILES);
}

fn saved(profiles: &[Vec<u8>]) -> String {
    serde_json::json!({
        "version": 1, "deviceId": 1724, "family": "yc500", "board": "AttackShark X85PRO",
        "profiles": profiles, "fnLayers": vec![vec![0u8; 512]; 3],
        "led": {"mode": 4, "speed": 3, "brightness": 4, "option": 0, "dazzle": true, "r": 255, "g": 255, "b": 255},
        "sideLight": null, "debounce": 5,
        "sleep": {"sleepBt": 300, "sleep24": 300, "deepBt": 1800, "deep24": 1800},
        "options": null,
    })
    .to_string()
}

/// An RT100 on the bench, the board whose firmware evidences the erase.
fn bench_with_a_display(erases: bool) -> (State<Sim>, Board) {
    let board = Board::new();
    board.model.borrow_mut().erases = erases;
    let state = State::<Sim>::default();
    plug_as(&state, &board, registry::by_id(1379).expect("the RT100"));
    (state, board)
}

#[test]
fn a_display_is_erased_once_and_left_alone_while_it_erases() {
    let (state, board) = bench_with_a_display(true);
    // What the board had been sent by the time the erase was over.
    let clear = async {
        let out = clear_screen(&state).await;
        (out, board.model.borrow().log.len())
    };
    let ((cleared, sent_by_then), read) = block_on(both(clear, get_profile(&state)));
    cleared.unwrap();
    read.unwrap();
    let erase = board.sent(cmd::SCREEN_ERASE);
    assert_eq!(erase.len(), 1);
    assert_eq!(erase[0].1, [cmd::SCREEN_ERASE, 0, 0]);
    // The read waited for the erase to be over, not only for the clock.
    assert_eq!(sent_by_then, 1);
    let read = board.sent(cmd::GET_PROFILE)[0].0;
    assert!(read - erase[0].0 >= SCREEN_CLEAR_HOLD);
}

#[test]
fn an_erase_with_no_answer_is_waited_out_all_the_same() {
    let (state, board) = bench_with_a_display(true);
    board.model.borrow_mut().mute = true;
    block_on(clear_screen(&state)).unwrap_err();
    let erase = board.sent(cmd::SCREEN_ERASE);
    assert_eq!(erase.len(), 1);
    assert!(now() - erase[0].0 >= SCREEN_CLEAR_HOLD);
}

#[test]
fn an_erase_the_board_does_not_answer_is_not_repeated() {
    let (state, board) = bench_with_a_display(false);
    let refused = block_on(clear_screen(&state)).unwrap_err();
    assert!(refused.contains("did not accept the erase"), "{refused}");
    assert_eq!(board.sent(cmd::SCREEN_ERASE).len(), 1);
}

#[test]
fn a_display_without_evidence_is_not_erased() {
    let (state, board) = bench();
    board.model.borrow_mut().erases = true;
    let refused = block_on(clear_screen(&state)).unwrap_err();
    assert!(refused.contains("cannot clear"), "{refused}");
    assert!(board.model.borrow().log.is_empty());
}

#[test]
fn a_restore_writes_the_profile_the_board_is_on_and_names_the_rest() {
    let (state, board) = bench();
    block_on(set_profile(&state, 1)).unwrap();
    let mut profiles = vec![vec![0u8; 512]; 3];
    for (p, layer) in profiles.iter_mut().enumerate() {
        layer[(p + 1) * 4 + 2] = 10 + p as u8;
    }
    let said = block_on(import_text(&state, saved(&profiles))).unwrap();
    assert!(
        said.starts_with(
            "restored 1 keys, settings and lighting from AttackShark X85PRO. Profiles 1 and 3 differ"
        ),
        "{said}"
    );
    assert_eq!(board.key(1, 2), [0, 0, 11, 0]);
    for p in 0..3 {
        for slot in (1..4).filter(|slot| (p, *slot) != (1, 2)) {
            assert_eq!(board.key(p, slot), [0, 0, 0, 0], "profile {p} slot {slot}");
        }
    }
    assert_eq!(board.sent(cmd::SET_PROFILE).len(), 1, "only the test's own");
    let m = board.model.borrow();
    assert_eq!(m.active, 1);
    assert_eq!(m.debounce, 5);
}

#[test]
fn a_restore_of_one_other_profile_names_it() {
    let (state, _board) = bench();
    let mut profiles = vec![vec![0u8; 512]; 3];
    profiles[2][6] = 9;
    let said = block_on(import_text(&state, saved(&profiles))).unwrap();
    assert!(
        said.contains(". Profile 3 differs from the file and was left"),
        "{said}"
    );
}

#[test]
fn a_restore_with_nothing_to_change_says_only_that() {
    let (state, board) = bench();
    let said = block_on(import_text(&state, saved(&vec![vec![0u8; 512]; 3]))).unwrap();
    assert_eq!(
        said,
        "restored 0 keys, settings and lighting from AttackShark X85PRO"
    );
    assert!(board.sent(cmd::SET_PROFILE).is_empty());
    assert!(board.sent(cmd::SET_KEY_ONE).is_empty());
}

#[test]
fn a_restore_writes_the_settings_that_differ_a_second_apart() {
    let (state, board) = bench();
    let file = saved(&vec![vec![0u8; 512]; 3]);
    block_on(import_text(&state, file.clone())).unwrap();
    let settings = [cmd::SET_DEBOUNCE, cmd::SET_SLEEPTIME, cmd::SET_LEDPARAM];
    let first = {
        let m = board.model.borrow();
        let first = m.log.iter().position(|(_, h)| settings.contains(&h[0]));
        let written = &m.log[first.expect("the file differs from the board")..];
        assert_eq!(
            written.iter().map(|(_, h)| h[0]).collect::<Vec<_>>(),
            settings,
            "each once, and no read after a write"
        );
        for pair in written.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= SETTING_GAP);
        }
        m.log.len()
    };
    // The board now holds what the file holds.
    block_on(import_text(&state, file)).unwrap();
    let m = board.model.borrow();
    assert!(m.log[first..]
        .iter()
        .all(|(_, h)| !settings.contains(&h[0])));
}

#[test]
fn a_file_from_another_board_is_refused() {
    let (state, board) = bench();
    let text = saved(&vec![vec![0u8; 512]; 3]).replace("\"deviceId\":1724", "\"deviceId\":1967");
    assert!(block_on(import_text(&state, text))
        .unwrap_err()
        .contains("is connected"));
    assert!(board.model.borrow().log.is_empty());
}

#[test]
fn a_file_is_checked_whole_before_anything_is_sent() {
    let (state, board) = bench();
    let good = saved(&vec![vec![0u8; 512]; 3]);
    for (file, why) in [
        (
            good.replace("\"mode\":4", "\"mode\":26"),
            "effect out of range",
        ),
        (
            good.replace("\"option\":0", "\"option\":16"),
            "direction out of range",
        ),
        (saved(&vec![vec![0u8; 512]; 9]), "9 profiles"),
        (
            saved(&[vec![0u8; 512], vec![0u8; 8]]),
            "profile 1 in the file is 8 bytes",
        ),
    ] {
        let refused = block_on(import_text(&state, file)).unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    assert!(board.model.borrow().log.is_empty());
}

#[test]
fn a_write_tells_the_host_when_it_begins_and_what_it_leaves() {
    let (state, _board) = bench();
    block_on(set_debounce(&state, 4)).unwrap();
    assert_eq!(state.inner.lock().extra, [None, Some(SETTING_GAP)]);
    // A refusal after the turn was taken still ends what it began.
    state.drop_session();
    block_on(set_debounce(&state, 5)).unwrap_err();
    assert_eq!(state.inner.lock().extra.len(), 4);
    assert!(state.inner.lock().extra[3].is_some());
}

#[test]
fn settings_are_a_second_apart_and_a_read_waits_for_the_quiet() {
    let (state, board) = bench();
    block_on(set_debounce(&state, 3)).unwrap();
    block_on(set_debounce(&state, 4)).unwrap();
    let writes = board.sent(cmd::SET_DEBOUNCE);
    assert!(writes[1].0 - writes[0].0 >= SETTING_GAP);
    block_on(get_profile(&state)).unwrap();
    let read = board.sent(cmd::GET_PROFILE)[0].0;
    assert!(read - writes[1].0 >= SETTING_GAP);
    assert_eq!(state.quiet(), Duration::ZERO);
}

#[test]
fn two_callers_at_once_do_not_share_the_wire() {
    let (state, board) = bench();
    let mut profiles = vec![vec![0u8; 512]; 3];
    for layer in profiles.iter_mut() {
        layer[6] = 9;
    }
    // A restore across three profiles, and a poll that arrives in the
    // middle of it.
    let (restored, polled) = block_on(both(import_text(&state, saved(&profiles)), async {
        Sim::sleep(Duration::from_millis(1500)).await;
        get_profile(&state).await
    }));
    restored.unwrap();
    polled.unwrap();
    let m = board.model.borrow();
    let last_of_restore = m
        .log
        .iter()
        .rposition(|(_, h)| h[0] == cmd::SET_LEDPARAM)
        .unwrap();
    let poll = m
        .log
        .iter()
        .rposition(|(_, h)| h[0] == cmd::GET_PROFILE)
        .unwrap();
    assert!(
        poll > last_of_restore,
        "the poll waited for the restore to finish"
    );
}

#[test]
fn writers_behind_a_long_exchange_keep_their_spacing() {
    let (state, board) = bench();
    let mut profiles = vec![vec![0u8; 512]; 3];
    for layer in profiles.iter_mut() {
        layer[6] = 9;
    }
    // Two settings asked for while a restore has the board.
    let late = async |value| {
        Sim::sleep(Duration::from_millis(300)).await;
        set_debounce(&state, value).await
    };
    let (restored, (a, b)) = block_on(both(
        import_text(&state, saved(&profiles)),
        both(late(7), late(8)),
    ));
    restored.unwrap();
    a.unwrap();
    b.unwrap();
    let m = board.model.borrow();
    let at = |opcode: u8, value: Option<u8>| {
        m.log
            .iter()
            .rfind(|(_, h)| h[0] == opcode && value.is_none_or(|v| h[2] == v))
            .map(|(t, _)| *t)
            .unwrap()
    };
    let restore_end = at(cmd::SET_LEDPARAM, None);
    let (first, second) = {
        let (a, b) = (
            at(cmd::SET_DEBOUNCE, Some(7)),
            at(cmd::SET_DEBOUNCE, Some(8)),
        );
        (a.min(b), a.max(b))
    };
    assert!(first - restore_end >= KEY_GAP, "spaced from the restore");
    assert!(second - first >= SETTING_GAP, "and from each other");
}

#[test]
fn a_second_board_gets_its_own_handle() {
    let (state, first) = bench();
    let second = Board::new();
    // The turn that adopts it has the first board's handle out.
    plug(&state, &second);
    block_on(set_debounce(&state, 6)).unwrap();
    assert!(first.sent(cmd::SET_DEBOUNCE).is_empty());
    assert_eq!(second.model.borrow().debounce, 6);
}

#[test]
fn a_board_is_not_adopted_under_a_call_in_flight() {
    use serde_json::json;
    let (state, first) = bench();
    let second = Board::new();
    block_on(set_debounce(&state, 3)).unwrap();
    // This one has looked at the first board and is waiting out the second
    // between settings when the other board arrives.
    let call = crate::api::dispatch(&state, "set_debounce", json!({ "value": 4 }));
    let swap = async {
        let turn = state.turn().await;
        let spec = registry::by_id(1724).unwrap();
        let found = Found {
            path: "sim".into(),
            vendor_id: spec.vendor_id,
            product_id: spec.product_id,
            product: "sim".into(),
            usage: 1,
        };
        state
            .adopt(turn, found, second.clone(), spec, None, None)
            .await
            .unwrap();
        now()
    };
    let (called, adopted_at) = block_on(both(call, swap));
    called.unwrap();
    assert_eq!(first.model.borrow().debounce, 4);
    assert!(second.model.borrow().log.is_empty());
    assert!(adopted_at >= first.sent(cmd::SET_DEBOUNCE)[1].0);
}

#[test]
fn an_adoption_does_not_bring_back_a_session_that_ended() {
    let (state, _first) = bench();
    let second = Board::new();
    // A call is in flight, so the adoption waits. The board is unplugged
    // before the call ends.
    let call = state.enter();
    let swap = async {
        let turn = state.turn().await;
        let spec = registry::by_id(1724).unwrap();
        let found = Found {
            path: "sim".into(),
            vendor_id: spec.vendor_id,
            product_id: spec.product_id,
            product: "sim".into(),
            usage: 1,
        };
        state
            .adopt(turn, found, second.clone(), spec, None, None)
            .await
    };
    let unplug = async {
        Pass(Some(TURN_POLL)).await;
        state.drop_session();
        drop(call);
    };
    let (adopted, ()) = block_on(both(swap, unplug));
    assert!(adopted.is_err());
    assert!(state.connected().is_none());
}

#[test]
fn a_range_refusal_needs_no_board() {
    let state = State::<Sim>::default();
    let edge = SledParam {
        mode: 6,
        speed: 0,
        brightness: 0,
        option: 0,
        dazzle: false,
        r: 0,
        g: 0,
        b: 0,
    };
    assert_eq!(
        block_on(set_side_light(&state, edge)).unwrap_err(),
        "edge light effect out of range (0..5)"
    );
    assert_eq!(
        block_on(set_key(&state, 0, 200, [0; 4], false)).unwrap_err(),
        "slot out of range (0..127)"
    );
    assert_eq!(
        block_on(read_keymap(&state, 200)).unwrap_err(),
        "profile out of range (0..7)"
    );
}
