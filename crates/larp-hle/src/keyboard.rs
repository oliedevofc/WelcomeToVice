//! Welcome to Vice: the keyboard played natively (B5, 7/12). With
//! `VICTORY_KEYS_NATIVE=1` the title plays its own keyboard: W, S, A and D
//! walk, Shift runs, Space jumps, F gets in and out of a car, E does what
//! the place offers, and in a car W, S, A, D and Space drive, through the
//! title's own inputs ([`GIVEN_KEYS`]), as actions of their own beside the
//! pad's. No pad is made up for them: the keyboard's stand-in pad leaves
//! those keys alone.
//!
//! Two parts, both of the title's own machinery (1.0.2.1 only):
//!
//! - the actions: walking reads two inputs (MOVE_UD, MOVE_LR), and what
//!   reads an input takes only the first value each of its actions gives (a
//!   binding's second record is a second value, which walking never reads),
//!   the greatest of its actions'. So each input given keys gets one action
//!   more, made by the maker of the input's own first action (the pad's)
//!   from a binding of ours of one record (two keys for an axis, W and S, A
//!   and D: the first goes back, the second ahead, as the title's own
//!   two-code records do; one for a button), and put in the input's list by the title's own
//!   function, which grows the list, the input's values and its codes as it
//!   does when it builds them. Done on the title's thread, under the inputs'
//!   own lock, at a key pressed when the input lacks it (the title rebuilds
//!   its inputs, and frees what it made, at times of its own);
//! - the node: the title's keyboard device tells its listeners of each key,
//!   but its list is empty on the console, so the keys went nowhere. A node
//!   of ours puts the title's own queue of input in that list, through
//!   [`hear`]. The queue keeps each code's state in one map, by code alone
//!   (the device is not part of it), and the actions read that map: a key the
//!   queue heard is one an action bound to its code reads.
//!
//! `VICTORY_KEYS_NATIVE=read` puts the node without the actions: the keys
//! reach the queue, but no action reads them (the control run). The control
//! file is only checked ([`control_file`]; `VICTORY_KEYS_NATIVE_FILE=1` gives
//! it the keys as more records, the first way, which walking does not read).
//! `VICTORY_KEYS_NATIVE_WATCH=1` logs the state of the keys' codes and of the
//! left stick's in that map, and where the player is, whenever any of it
//! changes, the given inputs' actions, and once in the world every input of
//! the title (diagnostics, for runs nobody plays).

mod control_file;
pub(crate) mod keymap;
pub(crate) mod mechanics;
mod readwatch;
#[allow(unused_imports)]
pub(crate) use readwatch::watch_places;

pub(crate) use control_file::retouch as control_file;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_READWRITE, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    /// The control file checked and left as it came; the node put.
    Read,
    /// The control file changed; the node put.
    On,
}

/// The keys the prompts' key caps show for each gamepad control, when the
/// keyboard is played natively (`VICTORY_KEYS_NATIVE=1`): the rows' keys
/// by the control whose icon the title shows for the row's input
/// ([`keymap::PADS`]), the rows on foot first, for the caps drawn in place
/// of the pad's pictures (`LARP_PROMPTS=keys`). `None` with the keyboard
/// not played natively.
pub fn prompt_keys() -> Option<Vec<(larp_core::pad::PadControl, Vec<u8>)>> {
    (mode() == Mode::On).then(|| gathered_prompt_keys(&|i| keymap::key(i)))
}

/// The controls the title's menus prompt with (select, back, the tabs, the
/// pause menu): their caps show the stand-in pad's keys, which the menus
/// answer (Enter, Backspace, Q, E...), not a row's (A is also the jump, B the
/// turbo). The right stick is the mouse and keeps its picture.
const MENU_CONTROLS: [larp_core::pad::PadControl; 9] = {
    use larp_core::pad::PadControl as C;
    [C::A, C::B, C::X, C::LeftShoulder, C::RightShoulder, C::Menu, C::View, C::Up, C::Down]
};

/// Each control of [`keymap::PADS`] with its rows' keys (`key(row)`), in the
/// rows' order, each key once; the controls of [`MENU_CONTROLS`], and the
/// pad's left, with the stand-in pad's key.
fn gathered_prompt_keys(key: &dyn Fn(usize) -> u8) -> Vec<(larp_core::pad::PadControl, Vec<u8>)> {
    use larp_core::pad::{PadControl as C, fallback_key};
    let mut gathered: Vec<(larp_core::pad::PadControl, Vec<u8>)> =
        MENU_CONTROLS.iter().chain(&[C::Left]).map(|&c| (c, vec![fallback_key(c)])).collect();
    for (row, control) in keymap::PADS.iter().enumerate() {
        let (Some(control), vk) = (*control, key(row)) else { continue };
        if vk == 0 || MENU_CONTROLS.contains(&control) {
            continue;
        }
        match gathered.iter_mut().find(|(c, _)| *c == control) {
            Some((_, keys)) if !keys.contains(&vk) => keys.push(vk),
            Some(_) => {}
            None => gathered.push((control, vec![vk])),
        }
    }
    gathered
}

/// Whether the prompts are to show the keyboard's keys, beside the pad's
/// pictures ([`keys_shown`]): with it played natively, unless
/// `LARP_PROMPTS` picks a style.
pub fn prompt_keys_wanted() -> bool {
    mode() == Mode::On && std::env::var("LARP_PROMPTS").is_err()
}

/// The key of the stand-in pad that presses `control`, unless the title
/// plays it itself ([`bound`]): then none does.
pub(crate) fn stand_in_key(control: larp_core::pad::PadControl) -> Option<u8> {
    let vk = larp_core::pad::fallback_key(control);
    (!bound(vk)).then_some(vk)
}

/// Whether a pad was used last, not the keyboard ([`note_input`]).
static PAD_LAST: AtomicBool = AtomicBool::new(false);
/// Changes of the device used last (the first few logged).
static SWITCHES: AtomicU32 = AtomicU32::new(0);

/// Notes what a reading of the input had: a key held, or a real pad
/// pressed (not the keyboard's stand-in). The keyboard wins a tie.
pub(crate) fn note_input(keys: bool, pad: bool) {
    if !keys && !pad {
        return;
    }
    let was = PAD_LAST.swap(!keys, Relaxed);
    if was == keys && SWITCHES.fetch_add(1, Relaxed) < 40 {
        tracing::info!(device = if keys { "keyboard" } else { "pad" }, "the prompts' icons: the device used last");
    }
}

/// A number that changes whenever the prompts' icons would: the device
/// used last changed ([`note_input`]) or a key of the layout did.
pub(crate) fn icons_generation() -> u32 {
    SWITCHES.load(Relaxed).wrapping_add(keymap::version())
}

/// Whether the prompts show the keyboard's keys: with it played natively
/// and used after any pad (see `crate::game_menu::key_icons`).
pub(crate) fn keys_shown() -> bool {
    mode() == Mode::On && !PAD_LAST.load(Relaxed)
}

fn parse(text: &str) -> Mode {
    match text.trim() {
        "1" => Mode::On,
        "read" => Mode::Read,
        _ => Mode::Off,
    }
}

pub(crate) fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let text = std::env::var("VICTORY_KEYS_NATIVE").unwrap_or_default();
        let mode = parse(&text);
        if !text.is_empty() {
            tracing::info!(text, ?mode, "the keyboard played natively (VICTORY_KEYS_NATIVE)");
        }
        mode
    })
}

/// The keys of [`GIVEN_KEYS`] at first (the layout's rows have them,
/// [`keymap::ROWS`]).
const SHIFT: u8 = 0xa0;
const SPACE: u8 = 0x20;
const COMMA: u8 = 0xbc;
const PERIOD: u8 = 0xbe;
const NUM_4: u8 = 0x64;
const NUM_5: u8 = 0x65;
const NUM_6: u8 = 0x66;
const NUM_8: u8 = 0x68;
const LCTRL: u8 = 0xa2;

/// Whether the title plays `vk` itself (a row of the layout has it now,
/// [`keymap`]), or a key is being chosen, so the stand-in pad must not.
pub(crate) fn bound(vk: u8) -> bool {
    mode() != Mode::Off
        && (keymap::has(vk) || keymap::capturing().is_some() || keymap::swallowed(vk) || (MENU_KEYS.contains(&vk) && menu_shown()))
}

/// The keys of the title's menus (arrows, Enter, Backspace, Q; E is a row's
/// key, always the title's): the title plays
/// them itself, as its `FRONTEND_*` inputs ([`GIVEN_KEYS`]), while one of its
/// menus is shown; else they stay the stand-in pad's (the arrows are its
/// cross, in play).
const MENU_KEYS: [u8; 8] = [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, ENTER, VK_BACK, b'Q', b'E'];
const VK_UP: u8 = 0x26;
const VK_DOWN: u8 = 0x28;
const VK_LEFT: u8 = 0x25;
const VK_RIGHT: u8 = 0x27;
const VK_BACK: u8 = 0x08;
/// The arrows as the title's keyboard hands them on: it reads a key by its
/// place (scan code) without the extended mark, so the arrows are the
/// number pad's 8, 2, 4 and 6 to it (run F7, 08/12).
const ARROW_UP: u8 = 0x68;
const ARROW_DOWN: u8 = 0x62;
const ARROW_LEFT: u8 = 0x64;
const ARROW_RIGHT: u8 = 0x66;
/// Of 1.0.2.1, bytes of the image's data: the frontend's, the player's
/// pause, the menu's pause, the system's pause. With the pause menu shown
/// (and what opens from it) only the last is set (run F2, 08/12); the
/// frontend's is read too. Each change is told.
const MENU_FLAGS: [usize; 4] = [0x0984_8c01, 0x0abb_e2e0, 0x0abb_e2e1, 0x0744_6278];
static SAID_SHOWN: AtomicU32 = AtomicU32::new(u32::MAX);

/// Whether the title shows one of its menus now.
pub(crate) fn menu_shown() -> bool {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return false;
    }
    // SAFETY: bytes of the image's own data, there while it is loaded.
    let flags = MENU_FLAGS.map(|at| unsafe { *((base + at) as *const u8) });
    let bits = flags.iter().enumerate().fold(0u32, |b, (i, &f)| b | (u32::from(f != 0) << i));
    if SAID_SHOWN.swap(bits, Relaxed) != bits {
        tracing::info!(?flags, "the keyboard played natively: the title's menus shown or not (their keys follow)");
    }
    bits & 0b1001 != 0
}

/// Of 1.0.2.1: the title's table of 32 input devices (the keyboard in slot
/// 0) and the keyboard's class; the title's queue of input (a global of the
/// image, made before anything else and undone only at the process's exit),
/// its class and the function a device's notice calls on it.
const DEVICES: usize = 0x09ab_14c8;
const KEYBOARD_CLASS: usize = 0x065f_2100;
const QUEUE: usize = 0x0ab7_7b90;
const QUEUE_CLASS: usize = 0x065b_4a10;
const QUEUE_HEAR: usize = 0x041c_94d0;
/// In a device: the head of its list of listeners, nodes of [`Node`].
const LISTENERS: usize = 0x8;
/// In the queue: its set of dropped categories' table (0 once undone).
const DROPPED_TABLE: usize = 0x26d0;
/// The map of each code's state the queue fills and the actions read
/// (`{groups, .., table}`), groups of 16 control bytes and 16 entries.
const CODES_MAP: usize = 0x0ab7_7e80;
const MAP_GROUP: usize = 0x790;
const MAP_ENTRY: usize = 0x78;

/// A node of a device's list of listeners: the listener, the function the
/// notice calls with it and the event, the next node (0 at the end).
#[repr(C)]
struct Node {
    #[allow(dead_code, reason = "read by the title's notices")]
    listener: usize,
    #[allow(dead_code, reason = "read by the title's notices")]
    hear: usize,
    next: AtomicUsize,
}

/// An event of a device, as its notice hands it on: `{(code << 8) | slot,
/// 7 pressed / 11 let go / 3 an axis, .., value}`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Event {
    #[allow(dead_code, reason = "read by the title's queue")]
    id: u32,
    kind: u32,
    #[allow(dead_code, reason = "read by the title's queue")]
    extra: u32,
    #[allow(dead_code, reason = "read by the title's queue")]
    value: f32,
}

/// The queue's own function, once checked; whether [`hear`] hands on.
static QUEUE_HEARS: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
/// Keys pressed and let go handed on, others, held back with our menu shown.
static PASSED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static HELD_BACK: AtomicU32 = AtomicU32::new(0);
/// The title's image, once the node is put; the inputs of [`GIVEN_KEYS`], as
/// the thread that keeps an eye found them (0 until then).
static BASE: AtomicUsize = AtomicUsize::new(0);
static INPUTS_AT: [AtomicUsize; GIVEN] = [const { AtomicUsize::new(0) }; GIVEN];

/// Called by the keyboard's notice, on the thread that updates it, once for
/// each event: hands it to the queue's own function, but for a key pressed
/// or an axis while our menu (F10/F1) is shown, or once the title undid the
/// queue (at the process's exit). Atomics and one read of the queue only.
///
/// The notices call a listener directly (`call rax`) with it in RCX and the
/// event in RDX; all four arguments go on as they came, and the notices do
/// not use what comes back.
unsafe extern "system" fn hear(queue: usize, event: *const Event, third: usize, fourth: usize) -> u64 {
    // SAFETY: the title's global queue (checked when ours was put), in its
    // image; its set's table is an aligned word, 0 only once undone.
    let alive = unsafe { std::ptr::read_volatile((queue + DROPPED_TABLE) as *const usize) } != 0;
    // SAFETY: as the notice gave them.
    unsafe { hand_on(queue, event, third, fourth, crate::settings::menu_open(), alive) }
}

/// Whether an event of `kind` goes on with our menu shown or not: with it
/// shown, only a key let go (11), so none is left held.
fn passes(kind: u32, menu: bool) -> bool {
    !menu || kind == 11
}

unsafe fn hand_on(queue: usize, event: *const Event, third: usize, fourth: usize, menu: bool, alive: bool) -> u64 {
    if !ON.load(Relaxed) || !alive {
        return 0;
    }
    // SAFETY: the notice hands on an event of its own.
    let e = unsafe { event.read_unaligned() };
    if !passes(e.kind, menu) {
        HELD_BACK.fetch_add(1, Relaxed);
        return 0;
    }
    PASSED[match e.kind {
        7 => 0,
        11 => 1,
        _ => 2,
    }]
    .fetch_add(1, Relaxed);
    let own = QUEUE_HEARS.load(Relaxed);
    if own == 0 {
        return 0;
    }
    if mode() == Mode::On && e.kind != 3 {
        // A key being chosen (Settings > Mapeamento de teclas): the keys
        // go to the choice only; a key let go still goes on.
        let vk = (e.id >> 8) as u8;
        if e.kind == 11 {
            keymap::released(vk);
        }
        if keymap::capturing().is_some() {
            if e.kind == 7 && keymap::pressed(vk) {
                crate::game_menu::keys_layout_changed();
            }
            if e.kind != 11 {
                HELD_BACK.fetch_add(1, Relaxed);
                return 0;
            }
        } else if e.kind == 7
            && vk == ENTER
            && let Some(row) = crate::game_menu::keys_row_focused()
        {
            keymap::capture(row);
            crate::game_menu::keys_layout_changed();
            HELD_BACK.fetch_add(1, Relaxed);
            return 0;
        } else if e.kind == 7
            && vk == ENTER
            && let Some(option) = crate::game_menu::option_focused()
        {
            // An option of the mechanics (Settings > Teclado / Mouse): its next value.
            mechanics::next(option);
            crate::game_menu::options_changed(option);
            HELD_BACK.fetch_add(1, Relaxed);
            return 0;
        }
    }
    if e.kind == 7 && mode() == Mode::On {
        // SAFETY: on the title's thread that updates its keyboard.
        unsafe {
            retell();
            give_keys();
        }
    }
    if (e.kind == 7 || e.kind == 11) && mode() == Mode::On && (e.id >> 8) as u8 == NUDGE {
        // Our tap of a key no one has ([`mouse_stick`]): the lock picks
        // given our actions above, ours go first while the mouse's stick is
        // held; the tap goes no further.
        if e.kind == 7 {
            NUDGES_HEARD.fetch_add(1, Relaxed);
            if first_while_held_on() {
                for side in STICK.into_iter().filter(|&s| is_held(u32::from(s))) {
                    // SAFETY: on the title's thread that updates its keyboard.
                    unsafe { first_while_held(side, true) };
                }
            }
        }
        return 0;
    }
    if (e.kind == 7 || e.kind == 11) && mode() == Mode::On {
        let vk = (e.id >> 8) as u8;
        if vk == TAB {
            tell_tab(e.kind);
        }
        if first_while_held_on() {
            set_held(vk, e.kind == 7);
            // SAFETY: on the title's thread that updates its keyboard.
            unsafe { first_while_held(vk, e.kind == 7) };
        }
    }
    // SAFETY: the queue's own function (checked against the image), given
    // what the notice gave us, as a notice calls it for a pad's event.
    let own: unsafe extern "system" fn(usize, *const Event, usize, usize) -> u64 = unsafe { std::mem::transmute(own) };
    let id = mouse_as_slot(e.id, e.kind, mouse_slot());
    if id != e.id {
        // A mouse button's key as the device in another slot: the queue
        // copies the event, so ours lives on this stack.
        let moved = Event { id, ..e };
        // SAFETY: as above, with an event of ours of the same shape.
        return unsafe { own(queue, &moved, third, fourth) };
    }
    // SAFETY: as above.
    unsafe { own(queue, event, third, fourth) }
}

/// The slot the mouse's buttons' keys are handed on as, if not the
/// keyboard's (diagnostics, `VICTORY_KEYS_MOUSE_SLOT=<0..31>`, 10/12: the
/// pad's RT shoots and the click does not, both putting shooting's actions
/// on; an event's low byte is its device's slot, the pad's 1, the keyboard's
/// 0, and a place keeps it).
fn mouse_slot() -> Option<u32> {
    static SLOT: OnceLock<Option<u32>> = OnceLock::new();
    *SLOT.get_or_init(|| {
        let slot = std::env::var("VICTORY_KEYS_MOUSE_SLOT").ok()?.trim().parse::<u32>().ok().filter(|&s| s < 32)?;
        tracing::info!(slot, "the keyboard played natively: the mouse's buttons handed on as the device in this slot");
        Some(slot)
    })
}

/// The id a key's event goes on with: a mouse button's key pressed or let
/// go (`keymap::MOUSE_AS_KEY`) as the device in `slot`, any other as it came.
fn mouse_as_slot(id: u32, kind: u32, slot: Option<u32>) -> u32 {
    let code = (id >> 8) as u8;
    match slot {
        Some(slot) if (kind == 7 || kind == 11) && keymap::MOUSE_AS_KEY.iter().any(|m| m.1 == code) => (id & !0xFF) | slot,
        _ => id,
    }
}

/// Whether our actions go first in their inputs' lists while one of their
/// keys is held, and back after (on unless `VICTORY_KEYS_FIRST=0`). 10/12,
/// the read watch: the weapon's pull (+0x1736ef0, +0x56c5bb0) takes the
/// first action of the input named by the controls' +0x2b1c (shooting's
/// handle; the queue's +0x3d3f80 copies that input's list) and reads its
/// value at +0x48 once it is on, so the pad's RT, first, shot and our click,
/// after it, did not; going first while held, the click shot (his test).
/// The same reading of the first action alone is done with the controls'
/// table (+0x2a50, a handle for each of the title's numbers) for the melee's
/// light and heavy blows (+0x18a7fc0), one more of the RT's on foot
/// (0x2277fae9) and one other (0xb238fe0b, +0xbc4e40), and by functions given
/// a number from outside (+0x22d97d0 and its like, the scripts'): the weapon
/// wheel's (Tab) opened once, then held again it only changed the weapon.
fn first_while_held_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_KEYS_FIRST").map_or(true, |v| v.trim() != "0"))
}

/// Whether `vk` is one of a record's keys (its first or second code).
fn held_key(vk: u8, (first, second): (u32, u32)) -> bool {
    let vk = u32::from(vk);
    vk != 0 && (first == vk || (second != NONE && second == vk))
}

/// The two codes our record of the input at `k` of [`GIVEN_KEYS`] has now
/// (as its action reads them).
fn record_codes(k: usize) -> (u32, u32) {
    // SAFETY: ours, made by `bindings` and never freed (changed in place
    // only by `retell`, on this same thread).
    let record = unsafe { &*(*(bindings()[k] as *const Binding)).records };
    (record.first, record.second)
}

/// The keys held now, a bit for each code (only from [`hand_on`]).
static HELD: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn set_held(vk: u8, held: bool) {
    let bit = 1u64 << (vk & 63);
    if held {
        HELD[usize::from(vk >> 6)].fetch_or(bit, Relaxed);
    } else {
        HELD[usize::from(vk >> 6)].fetch_and(!bit, Relaxed);
    }
}

fn is_held(code: u32) -> bool {
    code < 256 && HELD[(code >> 6) as usize].load(Relaxed) & (1u64 << (code & 63)) != 0
}

/// The mouse's stick for the lock picks (11/12, his ask: a car's lock
/// picked "like GTA V's yoga", the keys the left stick, the mouse the
/// right): four codes no key has (Windows leaves 0x3A to 0x3D unassigned),
/// each a side of a stick the mouse puts and leaves where it is
/// (`gameinput::mouse`), handed to the title's queue as a pad's stick's
/// are: an axis's events (kind 3) with the side's value. The lock picks
/// read them as two codes a record, as the keys' axes ([`GIVEN_KEYS`]).
pub(crate) const STICK_LEFT: u8 = 0x3A;
const STICK_RIGHT: u8 = 0x3B;
const STICK_UP: u8 = 0x3C;
const STICK_DOWN: u8 = 0x3D;
const STICK: [u8; 4] = [STICK_LEFT, STICK_RIGHT, STICK_UP, STICK_DOWN];
/// A key no one has (F20), tapped on the host's keyboard
/// ([`nudge_held`]) so that the keyboard's notice comes: our actions are
/// given, and put first, on the title's thread only, at a key's event, and
/// the title makes a lock's inputs anew (without ours) as the lock starts.
pub(crate) const NUDGE: u8 = 0x83;
const NUDGE_HOLD_MS: u64 = 80;
const NUDGE_EVERY_MS: u64 = 300;

/// The values each side was last handed on with (f32 bits; none at first).
static STICK_SENT: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
/// The stick's events handed on, the taps asked and heard (logged with the
/// queue's counts).
static STICK_EVENTS: AtomicU32 = AtomicU32::new(0);
static NUDGES_ASKED: AtomicU32 = AtomicU32::new(0);
static NUDGES_HEARD: AtomicU32 = AtomicU32::new(0);
/// The tap held until (ms of [`since_start`]), and the next not before.
static NUDGE_UNTIL: AtomicU64 = AtomicU64::new(0);
static NUDGE_NEXT: AtomicU64 = AtomicU64::new(0);
/// Whether a lock pick lacked our action at the last look (its changes
/// told, with whether the camera took the mouse).
static LACKED: AtomicBool = AtomicBool::new(false);
static LACK_TOLD: AtomicU32 = AtomicU32::new(0);
static STICK_TOLD: AtomicU32 = AtomicU32::new(0);

/// The places of the lock picks in [`GIVEN_KEYS`].
const LOCK_PICKS: [usize; 4] = [
    place("LOCKPICK_RIGHT_LR"),
    place("LOCKPICK_RIGHT_UD"),
    place("LOCKPICK_SINGLE_STICK_LR"),
    place("LOCKPICK_SINGLE_STICK_UD"),
];

fn since_start() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    u64::try_from(START.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The sides' values of a stick at `(x, y)` (y up, each -1 to 1), a 128th
/// apart: left, right, up, down.
fn stick_sides((x, y): (f32, f32)) -> [f32; 4] {
    let side = |v: f32| (v.clamp(0.0, 1.0) * 128.0).round() / 128.0;
    [side(-x), side(x), side(y), side(-y)]
}

/// Whether a lock pick the title has (as the watch found it) lacks our
/// action: the title made its actions anew.
fn lock_picks_lacking() -> bool {
    let ours = bindings();
    LOCK_PICKS.iter().any(|&k| {
        let at = INPUTS_AT[k].load(Acquire);
        at != 0 && has_ours(at, ours[k]) == Some(false)
    })
}

/// In an action: its state (4 once the title turned it on).
const ACTION_STATE: usize = 0x1c;
/// Whether the title plays a lock pick now ([`lock_pick_on`]), as the poll
/// last found it, and its changes told.
static LOCK_ON: AtomicBool = AtomicBool::new(false);
static LOCK_ON_TOLD: AtomicU32 = AtomicU32::new(0);

/// Whether the title plays a lock pick now: its own action of one of the
/// lock picks' inputs is on (4 in its state), as from a lock's start to its
/// end (11/12, run D8F2: on while a door's lock was picked and while the car
/// was hotwired, off else; the lock's camera still asks for the mouse, so
/// the camera's turning is held while one is on, `crate::mousehook`).
pub(crate) fn lock_pick_on() -> bool {
    LOCK_ON.load(Relaxed)
}

/// Whether one of `input`'s actions other than ours (of `ours`) is on.
fn title_action_on(input: usize, ours: usize) -> bool {
    let (Some(count), Some(list)) = (word(input + 4), pointer(input + 8)) else { return false };
    if count > 16 || list == 0 {
        return false;
    }
    (0..count as usize)
        .filter_map(|i| pointer(list + i * 8))
        .filter(|&action| pointer(action + ACTION_BINDING) != Some(ours))
        .any(|action| word(action + ACTION_STATE).is_some_and(|state| state & 4 != 0))
}

/// [`lock_pick_on`] read now: the lock picks given ours and those that follow
/// walking's keys.
fn lock_picks_on() -> bool {
    let ours = bindings();
    if LOCK_PICKS.iter().any(|&k| {
        let at = INPUTS_AT[k].load(Acquire);
        at != 0 && title_action_on(at, ours[k])
    }) {
        return true;
    }
    FOLLOWERS.try_lock().is_ok_and(|followers| {
        followers.iter().any(|f| {
            LOCK_FOLLOWERS.contains(&f.number)
                && word(f.at + INPUT_NUMBER) == Some(f.number)
                && title_action_on(f.at, ours[f.leader])
        })
    })
}

/// Whether the tap of [`NUDGE`] is held now (read as the host's keyboard is).
pub(crate) fn nudge_held() -> bool {
    since_start() < NUDGE_UNTIL.load(Relaxed)
}

/// Hands on the mouse's stick at `at` (y up; centered unless `free`: a lock
/// pick played, no map, wheel or menu having the mouse): each side whose value
/// changed, as an event of the keyboard's slot, to the title's queue by the
/// queue's own function (it takes the queue's own lock), as a notice calls
/// it; our actions of the lock picks first while a side is held, as a key's
/// ([`first_while_held`]); a lock pick lacking ours while `free` brings a
/// tap ([`NUDGE`]). From the thread that polls the host's input (one that
/// runs the title's code), never under the input's own lock.
pub(crate) fn mouse_stick(free: bool, at: (f32, f32)) {
    if mode() != Mode::On || !ON.load(Relaxed) {
        LOCK_ON.store(false, Relaxed);
        return;
    }
    let base = BASE.load(Relaxed);
    let own = QUEUE_HEARS.load(Relaxed);
    if base == 0 || own == 0 {
        LOCK_ON.store(false, Relaxed);
        return;
    }
    let on = lock_picks_on();
    if LOCK_ON.swap(on, Relaxed) != on && LOCK_ON_TOLD.fetch_add(1, Relaxed) < 80 {
        tracing::info!(on, free, "the keyboard played natively: a lock pick played or done (the mouse's stick, the camera held)");
    }
    let queue = base + QUEUE;
    // SAFETY: as in `hear`: the title's global queue, its set's table an
    // aligned word, 0 only once undone.
    let alive = unsafe { std::ptr::read_volatile((queue + DROPPED_TABLE) as *const usize) } != 0;
    if !alive {
        return;
    }
    let lacking = lock_picks_lacking();
    if LACKED.swap(lacking, Relaxed) != lacking && LACK_TOLD.fetch_add(1, Relaxed) < 60 {
        tracing::info!(
            lacking,
            free,
            camera = crate::mousehook::camera_live(),
            "the keyboard played natively: the lock picks lack our action or have it again (the mouse's stick)"
        );
    }
    if lacking && free {
        let now = since_start();
        if now >= NUDGE_NEXT.load(Relaxed) {
            NUDGE_NEXT.store(now + NUDGE_EVERY_MS, Relaxed);
            NUDGE_UNTIL.store(now + NUDGE_HOLD_MS, Relaxed);
            NUDGES_ASKED.fetch_add(1, Relaxed);
        }
    }
    let values = stick_sides(if free { at } else { (0.0, 0.0) });
    let sent: [f32; 4] = std::array::from_fn(|i| f32::from_bits(STICK_SENT[i].load(Relaxed)));
    if values == sent {
        return;
    }
    let held = |v: &[f32; 4]| v.iter().any(|&s| s > 0.0);
    if held(&values) != held(&sent) && STICK_TOLD.fetch_add(1, Relaxed) < 60 {
        tracing::info!(
            held = held(&values),
            sides = ?values,
            camera = crate::mousehook::camera_live(),
            lacking,
            "the keyboard played natively: the mouse's stick (the lock picks)"
        );
    }
    // SAFETY: the queue's own function (checked against the image when our
    // node was put), with an event of ours of the shape a notice gives (the
    // queue copies it).
    let own: unsafe extern "system" fn(usize, *const Event, usize, usize) -> u64 = unsafe { std::mem::transmute(own) };
    for (i, (&value, &was)) in values.iter().zip(&sent).enumerate() {
        if value != was {
            let event = Event { id: u32::from(STICK[i]) << 8, kind: 3, extra: 0, value };
            // SAFETY: as above.
            unsafe { own(queue, &event, 0, 0) };
            STICK_SENT[i].store(value.to_bits(), Relaxed);
            STICK_EVENTS.fetch_add(1, Relaxed);
        }
    }
    if first_while_held_on() {
        // The sides held now first, then those let go: one let go while
        // another is held keeps ours first.
        for (i, side) in STICK.into_iter().enumerate() {
            if sent[i] == 0.0 && values[i] > 0.0 {
                set_held(side, true);
                // SAFETY: under the title's own lock of the inputs, which
                // any thread of the title's code takes.
                unsafe { first_while_held(side, true) };
            }
        }
        for (i, side) in STICK.into_iter().enumerate() {
            if sent[i] > 0.0 && values[i] == 0.0 {
                set_held(side, false);
                // SAFETY: as above.
                unsafe { first_while_held(side, false) };
            }
        }
    }
}

/// Where our action of an input came from when put first, by the input's
/// address (only from [`hand_on`]).
static FIRST_FROM: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());
static FIRST_TOLD: AtomicU32 = AtomicU32::new(0);

/// The places of an input's list two actions take when `ours` (at `at`)
/// goes first, or back to `from` (`None`: nothing to do).
fn first_swap(ours_first: bool, at: Option<usize>, from: usize, count: usize) -> Option<(usize, usize)> {
    match (ours_first, at) {
        (true, Some(i)) if i != 0 && i < count => Some((0, i)),
        (false, Some(0)) if from != 0 && from < count => Some((0, from)),
        _ => None,
    }
}

/// Puts our action first in each input whose record has `vk` (pressed), or
/// back where it was once none of the record's keys is held (let go), under
/// the inputs' lock (the one the queue's copy of a list takes): the given
/// inputs and their followers. Only from [`hand_on`], on the title's thread.
unsafe fn first_while_held(vk: u8, pressed: bool) {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    let ours = bindings();
    let followers = followers();
    let mut targets: Vec<(usize, usize, usize)> = Vec::new();
    for k in 0..GIVEN {
        let codes = record_codes(k);
        if !held_key(vk, codes) || (!pressed && (is_held(codes.0) || (codes.1 != NONE && is_held(codes.1)))) {
            continue;
        }
        let at = INPUTS_AT[k].load(Acquire);
        if at != 0 {
            targets.push((at, ours[k], k));
        }
        for f in followers.iter().filter(|f| f.leader == k && word(f.at + INPUT_NUMBER) == Some(f.number)) {
            targets.push((f.at, ours[k], k));
        }
    }
    if targets.is_empty() {
        return;
    }
    // SAFETY: as in `give_keys`.
    let lock: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(base + LOCK) };
    let unlock: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(base + UNLOCK) };
    unsafe { lock(base + INPUTS_LOCK) };
    let mut from = FIRST_FROM.lock().unwrap_or_else(|e| e.into_inner());
    let mut moved = Vec::new();
    for &(input, binding, k) in &targets {
        // SAFETY: under the lock, on the title's thread.
        if let Some(place) = unsafe { first_one(input, binding, pressed, &mut from) } {
            moved.push((k, input, place));
        }
    }
    drop(from);
    unsafe { unlock(base + INPUTS_LOCK) };
    for (k, input, place) in moved {
        if FIRST_TOLD.fetch_add(1, Relaxed) < 24 {
            tracing::info!(
                leader = GIVEN_KEYS[k].0,
                number = format_args!("{:08x}", word(input + INPUT_NUMBER).unwrap_or(0)),
                ours_first = pressed,
                place,
                "the keyboard played natively: our action first while its key is held (VICTORY_KEYS_FIRST)"
            );
        }
    }
}

/// [`first_while_held`] for one input: the place our action came from or
/// goes back to, if it moved.
unsafe fn first_one(input: usize, binding: usize, ours_first: bool, from: &mut Vec<(usize, usize)>) -> Option<usize> {
    let count = word(input + 4)? as usize;
    let list = pointer(input + 8)?;
    if !(2..=16).contains(&count) || list == 0 {
        return None;
    }
    let actions: Vec<usize> = (0..count).map_while(|i| pointer(list + i * 8)).collect();
    if actions.len() != count {
        return None;
    }
    let at = actions.iter().position(|&a| pointer(a + ACTION_BINDING) == Some(binding));
    let was = match from.iter().position(|e| e.0 == input) {
        Some(i) if !ours_first => from.swap_remove(i).1,
        _ => usize::MAX,
    };
    let (a, b) = first_swap(ours_first, at, was, count)?;
    // SAFETY: the list's places, just read, under its lock: each place an
    // aligned word the list owns.
    unsafe {
        std::ptr::write_volatile((list + a * 8) as *mut usize, actions[b]);
        std::ptr::write_volatile((list + b * 8) as *mut usize, actions[a]);
    }
    if ours_first {
        from.retain(|e| e.0 != input);
        from.push((input, b));
    }
    Some(b)
}

/// Tab pressed and let go, with when (`VICTORY_KEYS_NATIVE_WATCH=1`, the
/// first 400): 10/12 he held it a second time and the wheel did not open.
fn tell_tab(kind: u32) {
    static WATCH: OnceLock<bool> = OnceLock::new();
    static TOLD: AtomicU32 = AtomicU32::new(0);
    if *WATCH.get_or_init(|| std::env::var("VICTORY_KEYS_NATIVE_WATCH").is_ok_and(|v| v.trim() == "1"))
        && TOLD.fetch_add(1, Relaxed) < 400
    {
        tracing::info!(pressed = kind == 7, "the keyboard played natively: Tab");
    }
}

/// Of 1.0.2.1: the inputs' lock (the queue's: one of the title's that its
/// owning thread may take again), the title's functions that take it and
/// leave it, and the function that puts one more action in an input (the
/// title's building of an input, +0x1405470, makes each action with its
/// maker's fifth function, whatever the maker, then calls it). In an input:
/// its number as an action's handle gives it (`u16`, `u8`). Where the
/// image's code is (a maker's function must be in it) and its read-only data
/// (where a class is).
const INPUTS_LOCK: usize = 0x0ab7_7b98;
const LOCK: usize = 0x0000_4b40;
const UNLOCK: usize = 0x04d9_dab0;
const ADD_ACTION: usize = 0x0140_5790;
const CODE: std::ops::Range<usize> = 0x0000_1000..0x05f4_0966;
const CLASSES: std::ops::Range<usize> = 0x05f4_1000..0x067e_1c0c;
const INPUT_HANDLE: usize = 0x12c;
/// In an action: its maker (an object whose class's fifth function makes
/// one), its binding.
const ACTION_MAKER: usize = 0x8;
const ACTION_BINDING: usize = 0x10;
/// Of 1.0.2.1, what the title does with each action of an input once it has
/// built them: gathers its binding's codes, asks whether the input may have
/// them, turns it on, and puts it in the list of each of its codes' entry in
/// the codes' map (made if missing), so that a code that changes updates it.
const GATHER_CODES: usize = 0x0524_67c0;
const INPUT_MAY: usize = 0x001d_6ab0;
const TURN_ON: usize = 0x001d_6990;
const FIND_OR_MAKE: usize = 0x0509_1ff0;
const LISTEN: usize = 0x001d_69d0;

/// The key that starts choosing a row's key, on a row of the menu.
const ENTER: u8 = 0x0D;

/// The rows whose key changed ([`keymap`]): each of their inputs' records
/// of ours gets the new codes, and our action in the input, if there is one,
/// leaves the old codes' lists and joins the new ones'. Only from [`hear`],
/// on the title's thread, under the inputs' lock.
unsafe fn retell() {
    let changed = keymap::take_changed();
    let base = BASE.load(Relaxed);
    if changed == 0 || base == 0 {
        return;
    }
    let ours = bindings();
    // SAFETY: as in `give_keys`.
    let lock: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(base + LOCK) };
    let unlock: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(base + UNLOCK) };
    unsafe { lock(base + INPUTS_LOCK) };
    for (i, row) in keymap::ROWS.iter().enumerate().filter(|(i, _)| changed & (1u128 << i) != 0) {
        for &(name, _) in row.uses {
            let Some(k) = GIVEN_KEYS.iter().position(|g| g.0 == name) else { continue };
            let (first, second) = keymap::codes(name, NONE);
            // SAFETY: ours, made by `bindings` and never freed.
            let record = unsafe { (*(ours[k] as *const Binding)).records as *mut Record };
            let mut actions = actions_of(INPUTS_AT[k].load(Acquire), ours[k]);
            for f in followers().iter().filter(|f| f.leader == k && word(f.at + INPUT_NUMBER) == Some(f.number)) {
                actions.extend(actions_of(f.at, ours[k]));
            }
            for &action in &actions {
                // SAFETY: under the lock, on the title's thread; the old codes as gathered from the record.
                unsafe { unlisten(base, action, &gathered(base, ours[k])) };
            }
            // SAFETY: as above.
            unsafe {
                (*record).first = first;
                (*record).second = second;
            }
            for &action in &actions {
                // SAFETY: as above, the new codes.
                unsafe { listen_to_codes(base, action, &gathered(base, ours[k])) };
            }
            tracing::info!(row = row.id, input = name, first, second, actions = actions.len(), "the keyboard's layout: an input follows its row");
        }
        let _ = i;
    }
    // SAFETY: as above.
    unsafe { unlock(base + INPUTS_LOCK) };
}

/// Our actions of `binding` in `input`'s list (none if unreadable).
fn actions_of(input: usize, binding: usize) -> Vec<usize> {
    let (Some(count), Some(list)) = (word(input + 4), pointer(input + 8)) else { return Vec::new() };
    if input == 0 || count > 16 || list == 0 {
        return Vec::new();
    }
    (0..count as usize)
        .filter_map(|i| pointer(list + i * 8))
        .filter(|&a| pointer(a + ACTION_BINDING) == Some(binding))
        .collect()
}

/// The codes `binding`'s records gather now.
unsafe fn gathered(base: usize, binding: usize) -> Codes {
    // SAFETY: ours, made by `bindings`; the title's function as in `codes_if_may`.
    let b = unsafe { &*(binding as *const Binding) };
    let mut codes = Codes { room: 32, count: 0, codes: [0; 32] };
    let gather: unsafe extern "system" fn(u32, *const Record, *mut Codes) = unsafe { std::mem::transmute(base + GATHER_CODES) };
    unsafe { gather(b.count, b.records, &mut codes) };
    codes
}

/// `action` leaves the lists of the codes' entries (both of each), as
/// [`listen_to_codes`] put it in.
unsafe fn unlisten(base: usize, action: usize, codes: &Codes) {
    // SAFETY: the title's function, as in `listen_to_codes`.
    let find_or_make: unsafe extern "system" fn(usize, *mut [u64; 4], *const u32) =
        unsafe { std::mem::transmute(base + FIND_OR_MAKE) };
    let count = (codes.count as usize).min(codes.codes.len());
    for &code in &codes.codes[..count] {
        let mut found = [0u64; 4];
        unsafe { find_or_make(base + CODES_MAP, &mut found, &code) };
        let table = found[0] as usize;
        let index = (found[1] >> 32) as usize;
        if table == 0 {
            continue;
        }
        let entry = table + (index >> 4) * MAP_GROUP + 0x10 + (index & 0xf) * MAP_ENTRY;
        for list in [entry + 8, entry + 0x18] {
            let (Some(n), Some(data)) = (word(list + 4), pointer(list + 8)) else { continue };
            if data == 0 || n > 4096 {
                continue;
            }
            let mut kept = 0usize;
            for j in 0..n as usize {
                let Some(a) = pointer(data + j * 8) else { continue };
                if a != action {
                    // SAFETY: the list's own words, under the lock.
                    unsafe { ((data + kept * 8) as *mut usize).write(a) };
                    kept += 1;
                }
            }
            // SAFETY: as above.
            unsafe { ((list + 4) as *mut u32).write(kept as u32) };
        }
    }
}

/// The codes a binding gathers, as the title keeps them on its stack.
#[repr(C)]
struct Codes {
    room: u32,
    count: u32,
    codes: [u32; 32],
}

/// A binding's record as the title's actions read it: two codes and a mode
/// (with two codes and mode 0, the first's value goes back and the
/// second's ahead, the greater of the two given).
#[repr(C)]
struct Record {
    first: u32,
    second: u32,
    mode: u8,
    pad: [u8; 3],
}

/// A binding as an action keeps it: room, count, its records.
#[repr(C)]
struct Binding {
    room: u32,
    count: u32,
    records: *const Record,
}

/// No second code in a record.
const NONE: u32 = 0xf000;

/// The inputs given keys, the keyboard's layout (the one table a menu of
/// the keyboard's keys would show and change): the input's name, its number
/// (`joaat` of `INPUT_` and the name, as the title names its inputs) and our
/// record's two codes. With a second code (mode 0), the first's value goes
/// back and the second's ahead, as the title's own two-code records do;
/// without, the key is a button's (a stick's half, a trigger: its value,
/// 1 held).
///
/// Each kind of vehicle reads its own inputs (the title's own sets: a car's
/// `VEH_CAR_*`, a boat's `VEH_BOAT_*`, a plane's `VEH_PLANE_*`, a
/// helicopter's `VEH_FLY_*`, a bicycle's `VEH_PUSHBIKE_*`), and the title
/// lets them have keys only while the player is in one (see [`give`]). The
/// keys are a PC's usual: W/S/A/D, Space the handbrake, E the horn, H the
/// lights, comma and period the radio, the number pad's 4/6 and 8/5 to roll
/// and pitch.
const GIVEN_KEYS: [(&str, u32, u32, u32); GIVEN] = [
    key2("MOVE_UD", b'W', b'S'),
    key2("MOVE_LR", b'A', b'D'),
    key("SPRINT", SHIFT),
    key("JUMP", SPACE),
    key("ENTER", b'F'),
    key("CONTEXT_Y", b'E'),
    key("VEH_EXIT", b'F'),
    key("VEH_ACCELERATE", b'W'),
    key("VEH_BRAKE", b'S'),
    key2("VEH_MOVE_LR", b'A', b'D'),
    key("VEH_MOVE_LEFT_ONLY", b'A'),
    key("VEH_MOVE_RIGHT_ONLY", b'D'),
    key("VEH_HANDBRAKE", SPACE),
    key("VEH_HORN", b'E'),
    key("VEH_HEADLIGHT", b'H'),
    key("VEH_NEXT_RADIO", PERIOD),
    key("VEH_PREV_RADIO", COMMA),
    key("VEH_CAR_ACCELERATE", b'W'),
    key("VEH_CAR_BRAKE", b'S'),
    key2("VEH_CAR_TURN_LR", b'A', b'D'),
    key("VEH_CAR_TURN_LEFT_ONLY", b'A'),
    key("VEH_CAR_TURN_RIGHT_ONLY", b'D'),
    key("VEH_CAR_BOOST", SHIFT),
    key("VEH_BOAT_ACCELERATE", b'W'),
    key("VEH_BOAT_BRAKE", b'S'),
    key2("VEH_BOAT_TURN_LR", b'A', b'D'),
    key("VEH_BOAT_TURN_LEFT_ONLY", b'A'),
    key("VEH_BOAT_TURN_RIGHT_ONLY", b'D'),
    key("VEH_PLANE_THROTTLE_UP", b'W'),
    key("VEH_PLANE_THROTTLE_DOWN", b'S'),
    key("VEH_PLANE_YAW_LEFT", b'A'),
    key("VEH_PLANE_YAW_RIGHT", b'D'),
    key2("VEH_PLANE_ROLL_LR", NUM_4, NUM_6),
    key("VEH_PLANE_ROLL_LEFT_ONLY", NUM_4),
    key("VEH_PLANE_ROLL_RIGHT_ONLY", NUM_6),
    key2("VEH_PLANE_PITCH_UD", NUM_8, NUM_5),
    key("VEH_PLANE_PITCH_UP_ONLY", NUM_5),
    key("VEH_PLANE_PITCH_DOWN_ONLY", NUM_8),
    key("VEH_FLY_THROTTLE_UP", b'W'),
    key("VEH_FLY_THROTTLE_DOWN", b'S'),
    key("VEH_FLY_YAW_LEFT", b'A'),
    key("VEH_FLY_YAW_RIGHT", b'D'),
    key2("VEH_FLY_ROLL_LR", NUM_4, NUM_6),
    key("VEH_FLY_ROLL_LEFT_ONLY", NUM_4),
    key("VEH_FLY_ROLL_RIGHT_ONLY", NUM_6),
    key2("VEH_FLY_PITCH_UD", NUM_8, NUM_5),
    key("VEH_FLY_PITCH_UP_ONLY", NUM_5),
    key("VEH_FLY_PITCH_DOWN_ONLY", NUM_8),
    key("VEH_PUSHBIKE_PEDAL", b'W'),
    key("VEH_PUSHBIKE_SPRINT", 0x14),
    key("VEH_PUSHBIKE_REAR_BRAKE", b'S'),
    key("VEH_PUSHBIKE_JUMP", SPACE),
    key("FRONTEND_UP", ARROW_UP),
    key("FRONTEND_DOWN", ARROW_DOWN),
    key("FRONTEND_LEFT", ARROW_LEFT),
    key("FRONTEND_RIGHT", ARROW_RIGHT),
    key("FRONTEND_ACCEPT", ENTER),
    key("FRONTEND_CANCEL", VK_BACK),
    key("FRONTEND_NAV_UP", ARROW_UP),
    key("FRONTEND_NAV_DOWN", ARROW_DOWN),
    key("FRONTEND_NAV_LEFT", ARROW_LEFT),
    key("FRONTEND_NAV_RIGHT", ARROW_RIGHT),
    // The tabs: Q and E, as the pad's LB and RB, to every input of the
    // menus the pad's shoulders are (the named and those of the class of
    // taps whose names are not known, by number; run K13's list).
    key("FRONTEND_LB", KEY_Q),
    key("FRONTEND_RB", KEY_E),
    // (Of K13's, the pad's LB on foot left 08/12: the wheel, its quick
    // equip and the holster, `OPEN_WHEEL_MENU`, `QUICK_EQUIP_ITEM`,
    // `TOGGLE_HOLSTER`, Tab's now, as RDR2 has them; Q is the cover's.)
    numbered("FRONTEND_LB_088CF0EB", 0x088c_f0eb, KEY_Q),
    numbered("FRONTEND_RB_16F0C00F", 0x16f0_c00f, KEY_E),
    numbered("FRONTEND_RB_7358E790", 0x7358_e790, KEY_E),
    numbered("FRONTEND_RB_2B3CB3D5", 0x2b3c_b3d5, KEY_E),
    // On foot, a PC's keys as RDR2 has them (08/12, his ask; its list of
    // default keys: E interacts and enters, F hits and is the negative
    // answer, R reloads, takes, blocks and is the positive one, Q covers).
    key("RELOAD", b'R'),
    key("MELEE_ATTACK_LIGHT", b'R'),
    key("MELEE_ATTACK_HEAVY", b'R'),
    key("MELEE_ATTACK", b'R'),
    key("COVER", KEY_Q),
    key("DUCK", LCTRL),
    key("LOOK_BEHIND", b'C'),
    key("NEXT_CAMERA", b'V'),
    key("DETONATE", b'G'),
    key("CONTEXT_X", b'R'),
    key("PICKUP", b'H'),
    key("TOGGLE_HOLSTER", b'H'),
    key("PICKUP_CARRIABLE", SPACE),
    key("PICKUP_CARRIABLE2", SPACE),
    key("DROP", SPACE),
    key("MELEE_COUNTER", SPACE),
    key("INTERACT_LOCKON_POS", SPACE),
    key("SHOP_SELL", b'G'),
    key("QUICK_SWAP_WEAPON", b'1'),
    key("SWITCH_SHOULDER", b'X'),
    key("PLAYER_MENU", b'L'),
    // The wheel (RDR2's: Tab opens it, R its next wheel, the run Y5's "R1";
    // E and Q its items; I uses one at once), quick use, the vehicles'
    // reloading.
    key("OPEN_WHEEL_MENU", TAB),
    key("HUD_QUICK_SELECT_NEXT_WHEEL", b'R'),
    key("HUD_QUICK_SELECT_NEXT_ITEM", KEY_E),
    key("HUD_QUICK_SELECT_PREV_ITEM", KEY_Q),
    key("QUICK_USE_ITEM", b'I'),
    key("HUD_QUICK_SELECT_QUICK_USE_PRIMARY", b'I'),
    key("HUD_QUICK_SELECT_QUICK_USE_SECONDARY", b'U'),
    key("VEH_RELOAD", b'R'),
    // The game menu's extra options and second tabs (RDR2's menus: Space, F;
    // X and Z).
    key("GAME_MENU_OPTION", SPACE),
    key("GAME_MENU_EXTRA_OPTION", b'F'),
    key("GAME_MENU_TAB_RIGHT_SECONDARY", b'X'),
    key("GAME_MENU_TAB_LEFT_SECONDARY", b'Z'),
    // The mouse's buttons (08/12, run M1): shooting and aiming, on foot
    // and from a vehicle (the driver's are the pad's RB and LB, a
    // passenger's its triggers), as RDR2's left and right buttons. The
    // codes are the keys the buttons are handed on as (`keymap::MOUSE_AS_KEY`).
    key("ATTACK", MOUSE_LEFT), key("VEH_ATTACK", MOUSE_LEFT), key("VEH_CAR_ATTACK", MOUSE_LEFT),
    key("VEH_PASSENGER_ATTACK", MOUSE_LEFT),
    key("AIM", MOUSE_RIGHT), key("VEH_AIM", MOUSE_RIGHT), key("VEH_CAR_AIM", MOUSE_RIGHT),
    key("VEH_PASSENGER_AIM", MOUSE_RIGHT),
    // The pad's RB on foot (a follower of the cover's until 08/12, M2):
    // Alt, as GTA V's switch of character on PC.
    // The switch is two keys, as the game's own help says ("Segure
    // ~INPUT_SHOW_SWITCH_CHARACTER~ e aperte ~INPUT_SWITCH_CHARACTER~ para
    // alternar personagens", data.rpf): this one held (the cross's right),
    // SWITCH_CHARACTER (RB) the cover's key, Q, as the pad.
    key("SHOW_SWITCH_CHARACTER", 0xA4),
    // GTA V's own PC keys (08/12, his: "use os mesmos comandos do GTA V,
    // alguns que não tem no GTA use do RDR2"), the inputs of the same name.
    key("MELEE_BLOCK", SPACE),
    key("DIVE", SPACE),
    key("SPECIAL_ABILITY", 0x14),
    key("PHONE", 0x7E),
    key("MAP", b'M'),
    key("CONTEXT_SECONDARY", b'X'),
    key("WEAPON_SPECIAL_TWO", b'G'),
    key("SKIP_CUTSCENE", SPACE),
    key("VEH_DUCK", b'X'),
    key("VEH_ROOF", b'H'),
    key("VEH_JUMP", SPACE),
    key("VEH_SHUFFLE", b'H'),
    key("VEH_GRAPPLING_HOOK", b'E'),
    key("VEH_NEXT_RADIO_TRACK", 0xBB),
    key("VEH_PREV_RADIO_TRACK", 0xBD),
    key("VEH_DROP_PROJECTILE", b'X'),
    key("VEH_PUSHBIKE_FRONT_BRAKE", b'Q'),
    key("VEH_FLY_SELECT_TARGET_LEFT", 0x67),
    key("VEH_FLY_SELECT_TARGET_RIGHT", 0x69),
    key("VEH_FLY_VERTICAL_FLIGHT_MODE", b'E'),
    key("VEH_FLY_ATTACK", MOUSE_RIGHT),
    key("PARACHUTE_DEPLOY", SPACE),
    key("PARACHUTE_DETACH", b'F'),
    key("PARACHUTE_SMOKE", b'X'),
    key("PARACHUTE_BRAKE_LEFT", b'Q'),
    key("PARACHUTE_BRAKE_RIGHT", b'E'),
    key2("PARACHUTE_PITCH_UD", b'W', b'S'),
    key("PARACHUTE_PITCH_UP_ONLY", b'W'),
    key("PARACHUTE_PITCH_DOWN_ONLY", b'S'),
    key2("PARACHUTE_TURN_LR", b'A', b'D'),
    key("PARACHUTE_TURN_LEFT_ONLY", b'A'),
    key("PARACHUTE_TURN_RIGHT_ONLY", b'D'),
    // 10/12, his run of 40 minutes (a mission's minigame asked for the pad's
    // RT, a car's lock for its sticks): the right stick of the scripts'
    // minigames and of the others' (a lock's picking, [`FOLLOWED`]) on the
    // arrows, as the title reads them (the number pad's), no row of its own;
    // the boat's and the parachute's shooting and aiming, the wheel's other
    // next wheel (`SELECT_NEXT_WHEEL`, the RB the wheel showed) as their
    // rows.
    key2("SCRIPT_RIGHT_AXIS_X", ARROW_LEFT, ARROW_RIGHT),
    key2("SCRIPT_RIGHT_AXIS_Y", ARROW_UP, ARROW_DOWN),
    key("VEH_BOAT_ATTACK", MOUSE_LEFT),
    key("PARACHUTE_ATTACK", MOUSE_LEFT),
    key("VEH_BOAT_AIM", MOUSE_RIGHT),
    key("SELECT_NEXT_WHEEL", b'R'),
    // 11/12, his ask (a car's lock picked "like GTA V's yoga": the keys the
    // left stick, the mouse the right): the lock picks' right stick and their
    // single stick the mouse's stick ([`mouse_stick`]), no row of their own;
    // their left stick follows walking's W A S D ([`FOLLOWED`]).
    key2("LOCKPICK_RIGHT_LR", STICK_LEFT, STICK_RIGHT),
    key2("LOCKPICK_RIGHT_UD", STICK_UP, STICK_DOWN),
    key2("LOCKPICK_SINGLE_STICK_LR", STICK_LEFT, STICK_RIGHT),
    key2("LOCKPICK_SINGLE_STICK_UD", STICK_UP, STICK_DOWN),
];
const GIVEN: usize = 152;
/// The mouse's left and right buttons as the title gets them (F13, F14).
const MOUSE_LEFT: u8 = 0x7C;
const MOUSE_RIGHT: u8 = 0x7D;
const TAB: u8 = 0x09;
const KEY_Q: u8 = b'Q';
const KEY_E: u8 = b'E';

/// An input known by its number only, as a button's place in [`GIVEN_KEYS`].
const fn numbered(name: &'static str, number: u32, code: u8) -> (&'static str, u32, u32, u32) {
    (name, number, code as u32, NONE)
}
/// Where the menus' stepping inputs are in [`GIVEN_KEYS`] (the title's
/// lists step by these, `FRONTEND_NAV_*`, not by `FRONTEND_UP` and the
/// like, run F3 08/12). Their own actions are of the class of taps.
const NAV: std::ops::Range<usize> = 58..62;

/// Whether the menus' stepping inputs get an action of their own maker (of
/// taps) rather than jumping's (diagnostics, `VICTORY_MENU_NAV_OWN=1`).
fn nav_own() -> bool {
    static OWN: OnceLock<bool> = OnceLock::new();
    *OWN.get_or_init(|| std::env::var("VICTORY_MENU_NAV_OWN").is_ok_and(|v| v.trim() == "1"))
}
/// Where jumping is in [`GIVEN_KEYS`]: its maker makes ours for inputs
/// whose first action is not a plain one, or that have none.
const JUMPING: usize = 3;
/// The place in [`GIVEN_KEYS`] of the input `name`.
const fn place(name: &str) -> usize {
    let n = input_number(name);
    let mut k = 0;
    while k < GIVEN {
        if GIVEN_KEYS[k].1 == n {
            return k;
        }
        k += 1;
    }
    panic!("not in GIVEN_KEYS")
}
/// Where the inputs that lead others are in [`GIVEN_KEYS`].
const CONTEXT_Y: usize = place("CONTEXT_Y");
/// Where shooting on foot and the weapon wheel are in [`GIVEN_KEYS`].
#[cfg(test)]
const SHOOTING: usize = place("ATTACK");
#[cfg(test)]
const WHEEL: usize = place("OPEN_WHEEL_MENU");
const CONTEXT_X: usize = place("CONTEXT_X");

/// The inputs' word at +0x130: 1 for those of the player on foot (and the
/// menus over the world), 0 for the others (the vehicles', swimming's, the
/// map's and the shops' menus...).
const ON_FOOT: u32 = 1;
const OTHERS: u32 = 0;

/// The pad's buttons whose many inputs have no row of their own (the
/// world's prompts: a door's keypad's "Inserir código", run of 08/12, is
/// one of the Y's, `INPUTHC_0x7c0162c0`; a mug's "Beber", 08/12, an RB's)
/// and the input of [`GIVEN_KEYS`] whose key they take, sharing its binding
/// (so a row's new key is theirs too). Each button's inputs take the key of
/// a row the same button already is (the pad itself presses them together,
/// so the title already tells which one a moment wants): on foot Y Interagir's (E), the
/// cross's right the character switch's (Alt: his run of 08/12, E switched
/// and Y's are the world's own, a mailbox's), X the negative answer's (F, RDR2's), A
/// the jump's, B crouching's, RB the cover's (Q), LB the wheel's (Tab), the
/// right stick's click looking behind's, the left's sprinting's; in a
/// vehicle the exit's (E), the handbrake's, the boost's, reloading's, the
/// horn's (G), the headlights' (O); on foot the triggers shooting's and
/// aiming's (the mouse's buttons, run M1). The cross's other three (its arrows) and the
/// menu button (Esc, P; M opens the map, the pause menu) are left as they
/// were (the stand-in pad's: the arrows are its cross).
///
/// 10/12, his run of 40 minutes: the keys the stand-in pad gave the others
/// went with the keys the title plays itself (it leaves a key that is a
/// row's), so a mission's minigame took the pad's RT alone (a sink's
/// wrench) and a car's lock its sticks. Now the left stick is the walking
/// keys' (W, S, A, D), on foot (the scripts' and the menus' own left stick)
/// and not; View the map's (M: a notice's "interagir", the world's); and
/// for the others the triggers the mouse's (shooting's and aiming's, as the
/// scripts' RT and LT are in GTA V) and the right stick the arrows
/// (`SCRIPT_RIGHT_AXIS_*`; on foot the mouse turns the camera).
///
/// 11/12, his rule ("each key independent: Tab the weapons' wheel, F the
/// car"): a key plays one pad button where it plays, never two (F was Y's
/// enter and X's twenty-odd, a door opened and closed; Tab the wheel and
/// the holster). On foot Y's follow `CONTEXT_Y` (E; F is entering's
/// alone), X's reloading's (R, the melee's too), LB's the holster's (H;
/// Tab is the wheel's alone).
const FOLLOWED: [(u32, u32, usize); 28] = [
    (ON_FOOT, 0x3004, CONTEXT_Y),
    (ON_FOOT, 0x3007, place("RELOAD")),
    (ON_FOOT, 0x3001, place("SHOW_SWITCH_CHARACTER")),
    (ON_FOOT, 0x3006, place("JUMP")),
    (ON_FOOT, 0x3005, place("DUCK")),
    (ON_FOOT, 0x300b, place("COVER")),
    (ON_FOOT, 0x3008, place("TOGGLE_HOLSTER")),
    (ON_FOOT, 0x300d, place("LOOK_BEHIND")),
    (ON_FOOT, 0x300a, place("SPRINT")),
    (ON_FOOT, 0x300c, place("ATTACK")),
    (ON_FOOT, 0x3009, place("AIM")),
    (ON_FOOT, 0x3010, place("MOVE_LR")),
    (ON_FOOT, 0x3011, place("MOVE_UD")),
    (ON_FOOT, 0x300e, place("MAP")),
    (OTHERS, 0x3004, place("VEH_EXIT")),
    (OTHERS, 0x3006, place("VEH_HANDBRAKE")),
    (OTHERS, 0x3005, place("VEH_CAR_BOOST")),
    (OTHERS, 0x3007, place("VEH_RELOAD")),
    (OTHERS, 0x300a, place("VEH_HORN")),
    (OTHERS, 0x300d, place("LOOK_BEHIND")),
    (OTHERS, 0x3001, place("VEH_HEADLIGHT")),
    (OTHERS, 0x300c, place("ATTACK")),
    (OTHERS, 0x3009, place("AIM")),
    (OTHERS, 0x3010, place("MOVE_LR")),
    (OTHERS, 0x3011, place("MOVE_UD")),
    (OTHERS, 0x3012, place("SCRIPT_RIGHT_AXIS_X")),
    (OTHERS, 0x3013, place("SCRIPT_RIGHT_AXIS_Y")),
    (OTHERS, 0x300e, place("MAP")),
];
/// Followers whose leader is not their button's. (`INPUTHC_0xf2bb78bb` is
/// NOT the switch: it is the world's interactions, a mailbox's..., 08/12.)
/// 10/12: the game menu's tabs and cross (its previous tab followed the
/// wheel's Tab, its next one nothing, its right the switch's Alt) as the
/// menus' own Q, E and arrows; the scripts' shoulders Q and E too; the
/// menus' click of the right stick Ctrl (GTA V's).
const LED_BY: [(u32, usize); 9] = [
    (input_number("GAME_MENU_TAB_LEFT"), place("FRONTEND_LB")),
    (input_number("GAME_MENU_TAB_RIGHT"), place("FRONTEND_RB")),
    (input_number("GAME_MENU_UP"), place("FRONTEND_UP")),
    (input_number("GAME_MENU_DOWN"), place("FRONTEND_DOWN")),
    (input_number("GAME_MENU_LEFT"), place("FRONTEND_LEFT")),
    (input_number("GAME_MENU_RIGHT"), place("FRONTEND_RIGHT")),
    (input_number("SCRIPT_LB"), place("FRONTEND_LB")),
    (input_number("SCRIPT_RB"), place("FRONTEND_RB")),
    (input_number("FRONTEND_RS"), place("DUCK")),
];
/// Inputs of those buttons left to the pad's stand-in: the menus' own (the
/// game menu's, the map's, the cursor's), whose keys are
/// the menus' (Enter, Backspace, the tabs...). And since 10/12 the
/// vehicles' leaning (on the pad's sticks: GTA V's Ctrl and Shift, not the
/// walking keys nor the arrows) and the game menu's right stick (its
/// panels' scrolling: the arrows step its rows).
const NOT_FOLLOWING: [u32; 26] = [
    input_number("HUD_QUICK_SELECT_DROP_TARGET"),
    input_number("GAME_MENU_CANCEL"),
    input_number("GAME_MENU_SELECT"),
    input_number("GAME_MENU_UP_ALT"),
    input_number("GAME_MENU_DOWN_ALT"),
    input_number("GAME_MENU_LEFT_ALT"),
    input_number("GAME_MENU_RIGHT_ALT"),
    input_number("MAP_POI"),
    input_number("MAP_MENU_ACCEPT"),
    input_number("MAP_MENU_CANCEL"),
    input_number("MAP_MENU_OPTION"),
    input_number("MAP_MENU_SELECT"),
    input_number("MAP_MENU_LS"),
    input_number("MAP_MENU_RS"),
    input_number("CURSOR_ACCEPT"),
    input_number("CURSOR_CANCEL"),
    input_number("CURSOR_X"),
    input_number("CURSOR_Y"),
    input_number("FRONTEND_SOCIAL_CLUB"),
    input_number("FRONTEND_LT"),
    input_number("FRONTEND_RT"),
    input_number("VEH_MOVE_UD"),
    input_number("VEH_MOVE_UP_ONLY"),
    input_number("VEH_MOVE_DOWN_ONLY"),
    input_number("GAME_MENU_RIGHT_AXIS_X"),
    input_number("GAME_MENU_RIGHT_AXIS_Y"),
];

/// An input that takes a leader's key ([`FOLLOWED`]): where it is, its
/// number, its leader's place in [`GIVEN_KEYS`].
#[derive(Clone, Copy, Debug)]
struct Follower {
    at: usize,
    number: u32,
    leader: usize,
}

/// The followers, as the thread that keeps an eye found them with the
/// inputs of [`GIVEN_KEYS`].
static FOLLOWERS: std::sync::Mutex<Vec<Follower>> = std::sync::Mutex::new(Vec::new());

fn followers() -> Vec<Follower> {
    FOLLOWERS.lock().map(|f| f.clone()).unwrap_or_default()
}

/// The keys a prompt of the input `number` shows, if it follows a leader
/// (the leader's key now, its row's or its own: [`given_keys`]). Never
/// waits for the list.
pub(crate) fn follower_keys(number: u32) -> Option<Vec<u8>> {
    let leader = FOLLOWERS.try_lock().ok()?.iter().find(|f| f.number == number)?.leader;
    given_keys(GIVEN_KEYS[leader].1)
}

/// The key a prompt of the input `number` shows, if it is one of
/// [`GIVEN_KEYS`] with no row (the menus' own: the tabs' Q and E, Enter,
/// Backspace, the arrows, which the title reads as the number pad's).
pub(crate) fn given_keys(number: u32) -> Option<Vec<u8>> {
    let &(name, _, first, _) = GIVEN_KEYS.iter().find(|g| g.1 == number)?;
    let code = match keymap::codes(name, NONE).0 {
        NONE => match u8::try_from(first).ok()? {
            ARROW_UP => VK_UP,
            ARROW_DOWN => VK_DOWN,
            ARROW_LEFT => VK_LEFT,
            ARROW_RIGHT => VK_RIGHT,
            k => k,
        },
        row => keymap::row_key(u8::try_from(row).ok()?),
    };
    (code != 0).then(|| vec![code])
}

/// The inputs that are none of [`GIVEN_KEYS`] nor of [`NOT_FOLLOWING`] and
/// whose first action is bound to one of [`FOLLOWED`]'s buttons alone (as
/// their word at +0x130 says: on foot, or not).
fn followers_found(base: usize) -> Vec<Follower> {
    let Some((count, inputs)) = inputs_of(base) else { return Vec::new() };
    let mut found = Vec::new();
    for i in 0..count {
        let at = inputs + i * INPUT;
        let Some(number) = word(at + INPUT_NUMBER) else { continue };
        if GIVEN_KEYS.iter().any(|g| g.1 == number) || NOT_FOLLOWING.contains(&number) {
            continue;
        }
        if let Some(&(_, leader)) = LED_BY.iter().find(|l| l.0 == number) {
            found.push(Follower { at, number, leader });
            continue;
        }
        let (Some(kind), Some(code)) = (word(at + 0x130), lone_code(at)) else { continue };
        if let Some(&(_, _, leader)) = FOLLOWED.iter().find(|&&(k, c, _)| k == kind && c == code) {
            found.push(Follower { at, number, leader });
        }
    }
    found
}

/// The one code of the binding of `input`'s first action of its own (the
/// pad's: ours are skipped, which go first while their key is held), if it
/// has one record with no second code. (Run of 10/12 23:44: read from the
/// first action, an input looked at while its key was held lost its leader
/// for good, walking's on foot all of them.)
fn lone_code(input: usize) -> Option<u32> {
    let ours = bindings();
    let count = (word(input + 4)? as usize).min(16);
    let list = pointer(input + 8)?;
    let binding = (0..count)
        .filter_map(|i| pointer(list + i * 8))
        .filter_map(|action| pointer(action + ACTION_BINDING))
        .find(|binding| !ours.contains(binding))?;
    let records = pointer(binding + 8)?;
    if word(binding + 4)? != 1 || word(records + 4)? != NONE {
        return None;
    }
    word(records)
}

/// A button's place in [`GIVEN_KEYS`].
const fn key(name: &'static str, code: u8) -> (&'static str, u32, u32, u32) {
    (name, input_number(name), code as u32, NONE)
}

/// An axis's place in [`GIVEN_KEYS`]: `back` goes back (or left), `ahead`
/// ahead (or right).
const fn key2(name: &'static str, back: u8, ahead: u8) -> (&'static str, u32, u32, u32) {
    (name, input_number(name), back as u32, ahead as u32)
}

/// The number the title gives the input `name`: `joaat` of `INPUT_` and it.
pub(crate) const fn input_number(name: &str) -> u32 {
    const fn step(h: u32, c: u8) -> u32 {
        let h = h.wrapping_add(c.to_ascii_lowercase() as u32);
        let h = h.wrapping_add(h << 10);
        h ^ (h >> 6)
    }
    let mut h = 0u32;
    let prefix = b"INPUT_";
    let mut i = 0;
    while i < prefix.len() {
        h = step(h, prefix[i]);
        i += 1;
    }
    let name = name.as_bytes();
    i = 0;
    while i < name.len() {
        h = step(h, name[i]);
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The title's class of a plain action (a button's or an axis's value, as
/// long as it is held); the pad's sprint is another, an action of taps
/// (+0x65b4e00, which runs only when the button is tapped again and again).
const PLAIN_CLASS: usize = 0x065b_4c80;
/// The title's class of an action past a point of its travel (a trigger's:
/// the value from +0x4c on, 0.8 for the pad's RT). Only shooting on foot's
/// first action is one (10/12, his test): a plain action of ours there gets
/// the mouse's click (its value 1.0, its state on) and the title does not
/// shoot, though aiming's plain one aims; so ours is made by shooting's own
/// maker, a key's value 1.0 being past the point (`VICTORY_KEYS_ATTACK_OWN=0`:
/// jumping's, as before).
const PAST_POINT_CLASS: usize = 0x065b_4f20;

/// Whether an input whose first action is of [`PAST_POINT_CLASS`] gets an
/// action of its own maker (on unless `VICTORY_KEYS_ATTACK_OWN=0`).
fn past_point_own() -> bool {
    static OWN: OnceLock<bool> = OnceLock::new();
    *OWN.get_or_init(|| std::env::var("VICTORY_KEYS_ATTACK_OWN").map_or(true, |v| v.trim() != "0"))
}

/// Our bindings, one for each of [`GIVEN_KEYS`], made once and never freed
/// (an action does not own its binding; the title's are in its control
/// file).
fn bindings() -> [usize; GIVEN] {
    static MADE: OnceLock<[usize; GIVEN]> = OnceLock::new();
    *MADE.get_or_init(|| {
        GIVEN_KEYS.map(|(name, _, first, second)| {
            // The menus' keys have no row of the layout: their own.
            let (first, second) = match keymap::codes(name, NONE) {
                (NONE, NONE) => (first, second),
                codes => codes,
            };
            // (Never freed; changed in place when a row's key changes, see `retell`.)
            let record = Box::into_raw(Box::new(Record { first, second, mode: 0, pad: [0; 3] }));
            let binding: &'static Binding = Box::leak(Box::new(Binding { room: 1, count: 1, records: record }));
            binding as *const Binding as usize
        })
    })
}

static GAVE: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU32 = AtomicU32::new(0);

/// Each input of [`GIVEN_KEYS`] found that lacks our action gets it. Only
/// from [`hear`], on the title's thread (the title's lock and maker use its
/// thread's own storage), under the inputs' lock, which that thread may
/// already hold.
unsafe fn give_keys() {
    let base = BASE.load(Relaxed);
    let inputs: [usize; GIVEN] = std::array::from_fn(|k| INPUTS_AT[k].load(Acquire));
    if base == 0 {
        return;
    }
    let ours = bindings();
    let lacking = |k: usize| inputs[k] != 0 && has_ours(inputs[k], ours[k]) == Some(false);
    let followers = followers();
    let follower_lacking =
        |f: &Follower| word(f.at + INPUT_NUMBER) == Some(f.number) && has_ours(f.at, ours[f.leader]) == Some(false);
    if !(0..GIVEN).any(lacking) && !followers.iter().any(follower_lacking) {
        return;
    }
    // SAFETY: the title's functions of 1.0.2.1 (checked when the node was
    // put), each with what it takes: the lock's address.
    let lock: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(base + LOCK) };
    let unlock: unsafe extern "system" fn(usize) = unsafe { std::mem::transmute(base + UNLOCK) };
    unsafe { lock(base + INPUTS_LOCK) };
    for k in 0..GIVEN {
        if lacking(k) {
            let own = maker_of(base, inputs[k]).is_some_and(|(class, _, _)| {
                class == PLAIN_CLASS || (class == PAST_POINT_CLASS && past_point_own()) || (NAV.contains(&k) && nav_own())
            });
            let like = if own { inputs[k] } else { inputs[JUMPING] };
            if like == 0 {
                continue;
            }
            // SAFETY: under the lock, on the title's thread.
            let given = unsafe { give(base, inputs[k], like, ours[k]) };
            let n = if given { GAVE.fetch_add(1, Relaxed) } else { REFUSED.fetch_add(1, Relaxed) };
            if given && n < 40 {
                tracing::info!(
                    input = GIVEN_KEYS[k].0,
                    given,
                    own,
                    "the keyboard played natively: an input given an action of its keys"
                );
            }
        }
    }
    for f in followers.iter().filter(|f| follower_lacking(f)) {
        let own = maker_of(base, f.at).is_some_and(|(class, _, _)| class == PLAIN_CLASS);
        let like = if own { f.at } else { inputs[JUMPING] };
        if like == 0 {
            continue;
        }
        // SAFETY: as above.
        let given = unsafe { give(base, f.at, like, ours[f.leader]) };
        let n = if given { GAVE.fetch_add(1, Relaxed) } else { REFUSED.fetch_add(1, Relaxed) };
        if given && n < 400 {
            tracing::info!(
                number = format_args!("{:08x}", f.number),
                leader = GIVEN_KEYS[f.leader].0,
                "the keyboard played natively: an input with no name we know given its leader's keys"
            );
        }
    }
    // SAFETY: as above.
    unsafe { unlock(base + INPUTS_LOCK) };
}

/// Whether `input` has an action of `binding` (`None`: unreadable, or no
/// list yet).
fn has_ours(input: usize, binding: usize) -> Option<bool> {
    let count = word(input + 4)? as usize;
    let list = pointer(input + 8)?;
    if count == 0 || count > 16 || list == 0 {
        return None;
    }
    for i in 0..count {
        if pointer(pointer(list + i * 8)? + ACTION_BINDING)? == binding {
            return Some(true);
        }
    }
    Some(false)
}

/// The class of `input`'s first action and the function its maker makes one
/// with, both as offsets in the image, if they are where a class and code
/// are.
fn maker_of(base: usize, input: usize) -> Option<(usize, usize, usize)> {
    let first = pointer(input + 8).and_then(pointer)?;
    let class = pointer(first)?.checked_sub(base)?;
    let maker = pointer(first + ACTION_MAKER)?;
    let make = pointer(maker).and_then(|c| pointer(c + 0x20))?.checked_sub(base)?;
    (CLASSES.contains(&class) && CODE.contains(&make)).then_some((class, maker, make))
}

/// Makes the action of `binding` with the maker of `like`'s first action
/// (the pad's own, a plain one; else jumping's, see [`JUMPING`]) and puts
/// it in `input`'s list, as the title's building of an input does.
///
/// Only if the title lets the input have our keys' codes now (an input of
/// a car's does not on foot: the keys are walking's then), as the title
/// asks before it ties an action it built; else nothing is made, and the
/// next key pressed asks again.
unsafe fn give(base: usize, input: usize, like: usize, binding: usize) -> bool {
    let Some((class, maker, make)) = maker_of(base, like) else {
        return false;
    };
    // SAFETY: as `give` is called.
    let Some(codes) = (unsafe { codes_if_may(base, input, binding) }) else {
        return false;
    };
    let Some([a, b, c]) = read::<3>(input + INPUT_HANDLE) else {
        return false;
    };
    let handle = [a, b, c, 0];
    tracing::debug!(class = format_args!("{class:#x}"), make = format_args!("{make:#x}"), "the keyboard played natively: the maker");
    // SAFETY: the maker's own function and the title's function that puts
    // an action in an input, with what the title gives them when it builds
    // an input (its maker, a binding, the input's handle; the input, the
    // action made).
    let make: unsafe extern "system" fn(usize, usize, *const u8) -> usize = unsafe { std::mem::transmute(base + make) };
    let add: unsafe extern "system" fn(usize, usize) = unsafe { std::mem::transmute(base + ADD_ACTION) };
    let action = unsafe { make(maker, binding, handle.as_ptr()) };
    if action == 0 {
        return false;
    }
    unsafe { add(input, action) };
    // SAFETY: the action just made and put, as the title follows it.
    unsafe { listen_to_codes(base, action, &codes) }
}

/// Inputs (bits, by place in [`GIVEN_KEYS`]) already said to be refused.
static SAID_REFUSED: AtomicU64 = AtomicU64::new(0);

/// The codes `binding` gathers, if the title lets `input` have them now
/// (the start of its tying of an action it built).
unsafe fn codes_if_may(base: usize, input: usize, binding: usize) -> Option<Codes> {
    // SAFETY: ours, made by `bindings`.
    let b = unsafe { &*(binding as *const Binding) };
    let mut codes = Codes { room: 32, count: 0, codes: [0; 32] };
    // SAFETY: the title's functions of 1.0.2.1, given what it gives them.
    let gather: unsafe extern "system" fn(u32, *const Record, *mut Codes) = unsafe { std::mem::transmute(base + GATHER_CODES) };
    let may: unsafe extern "system" fn(usize, *const Codes) -> u8 = unsafe { std::mem::transmute(base + INPUT_MAY) };
    unsafe { gather(b.count, b.records, &mut codes) };
    if unsafe { may(input, &codes) } & 1 != 0 {
        return Some(codes);
    }
    let k = bindings().iter().position(|&o| o == binding).unwrap_or(63) as u32;
    // (The places past 63 share the last bit.)
    let bit = 1u64 << k.min(63);
    if SAID_REFUSED.fetch_or(bit, Relaxed) & bit == 0 {
        let count = (codes.count as usize).min(codes.codes.len());
        tracing::info!(
            input = GIVEN_KEYS.get(k as usize).map_or("?", |g| g.0),
            codes = ?&codes.codes[..count],
            "the keyboard played natively: the input may not have its keys' codes now (asked again at each key)"
        );
    }
    None
}

/// What the title does with an action it has just built in an input, once
/// the input may have its codes (the end of its tying, for this one action
/// only).
unsafe fn listen_to_codes(base: usize, action: usize, codes: &Codes) -> bool {
    // SAFETY: the title's functions of 1.0.2.1, given what it gives them
    // (`listen` gets the entry's list of actions twice, or that list and
    // the entry's second one, as the maker says).
    let turn_on: unsafe extern "system" fn(usize, u8) = unsafe { std::mem::transmute(base + TURN_ON) };
    let find_or_make: unsafe extern "system" fn(usize, *mut [u64; 4], *const u32) =
        unsafe { std::mem::transmute(base + FIND_OR_MAKE) };
    let listen: unsafe extern "system" fn(usize, usize, usize) = unsafe { std::mem::transmute(base + LISTEN) };
    let count = (codes.count as usize).min(codes.codes.len());
    unsafe { turn_on(action, 1) };
    let Some(maker) = pointer(action + ACTION_MAKER) else {
        return false;
    };
    let second = read::<1>(maker + 8).is_none_or(|[b]| b != 0) || {
        let Some(f) = pointer(maker).and_then(|class| pointer(class + 0x28)) else {
            return false;
        };
        // SAFETY: the maker's own function, as the title calls it.
        let f: unsafe extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(f) };
        let said = unsafe { f(maker) };
        said & 1 != 0
    };
    for &code in &codes.codes[..count] {
        let mut found = [0u64; 4];
        unsafe { find_or_make(base + CODES_MAP, &mut found, &code) };
        let table = found[0] as usize;
        let index = (found[1] >> 32) as usize;
        if table == 0 {
            return false;
        }
        let entry = table + (index >> 4) * MAP_GROUP + 0x10 + (index & 0xf) * MAP_ENTRY;
        let list = if second { entry + 0x18 } else { entry + 8 };
        unsafe { listen(entry + 8, list, action) };
    }
    true
}

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    if at < 0x1_0000 || at >> 47 != 0 {
        return None;
    }
    let mut out = [0u8; N];
    let mut got = 0;
    // SAFETY: room for N bytes; an address nothing is at makes the call fail.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), N, &mut got) };
    (ok != 0 && got == N).then_some(out)
}

fn pointer(at: usize) -> Option<usize> {
    read::<8>(at).map(|b| u64::from_le_bytes(b) as usize)
}

fn word(at: usize) -> Option<u32> {
    read::<4>(at).map(u32::from_le_bytes)
}

/// Whether `at` is committed memory that can be written, for the head's
/// compare-and-swap.
fn writable(at: usize) -> bool {
    // SAFETY: zeroed is a valid answer to fill.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: a plain query, with room for its answer.
    if unsafe { VirtualQuery(at as *const _, &mut info, size) } != size {
        return false;
    }
    info.State == MEM_COMMIT
        && info.Protect & PAGE_GUARD == 0
        && matches!(info.Protect & 0xff, PAGE_READWRITE | PAGE_EXECUTE_READWRITE)
}

/// Before the title runs: the thread that puts the node, if asked for.
pub fn install(base: usize) {
    if mode() == Mode::Off {
        return;
    }
    let watch = std::env::var("VICTORY_KEYS_NATIVE_WATCH").is_ok_and(|v| v.trim() == "1");
    if let Err(e) = std::thread::Builder::new().name("wtv-keyboard".into()).spawn(move || run(base, watch)) {
        tracing::warn!(%e, "the keyboard played natively: its thread did not start");
    }
}

/// Waits for the title's keyboard (it makes it once its input starts),
/// puts the node, then keeps an eye on it for the rest of the process.
fn run(base: usize, watch: bool) {
    let began = Instant::now();
    let keyboard = loop {
        std::thread::sleep(Duration::from_millis(500));
        if crate::travel::title() != Some(base) {
            if began.elapsed() > Duration::from_secs(5) {
                tracing::warn!("the keyboard played natively: not the executable it knows (1.0.2.1); nothing put");
                return;
            }
            continue;
        }
        let keyboard = pointer(base + DEVICES).filter(|&k| k != 0);
        if let Some(k) = keyboard
            && pointer(k) == Some(base + KEYBOARD_CLASS)
        {
            break k;
        }
        if began.elapsed() > Duration::from_secs(600) {
            tracing::warn!("the keyboard played natively: the title's keyboard never came; nothing put");
            return;
        }
    };
    let queue = base + QUEUE;
    let head_at = keyboard + LISTENERS;
    let fits = pointer(queue) == Some(base + QUEUE_CLASS)
        && pointer(queue + DROPPED_TABLE).is_some_and(|t| t != 0)
        && pointer(head_at) == Some(0)
        && head_at % 8 == 0
        && writable(head_at);
    if !fits {
        tracing::warn!(
            keyboard = format_args!("{keyboard:#x}"),
            head = ?pointer(head_at),
            "the keyboard played natively: the queue or the keyboard's list not as the executable was read; nothing put"
        );
        return;
    }
    QUEUE_HEARS.store(base + QUEUE_HEAR, Relaxed);
    BASE.store(base, Relaxed);
    ON.store(true, Relaxed);
    // Written whole before the head is set to it; never freed: a notice
    // that read the head before may still be walking it.
    let node: &'static Node = Box::leak(Box::new(Node {
        listener: queue,
        hear: hear as *const () as usize,
        next: AtomicUsize::new(0),
    }));
    let ours = node as *const Node as usize;
    // SAFETY: an aligned word of the title's keyboard, in memory that can be
    // written (checked just now), there as long as the title's devices are.
    let head = unsafe { AtomicUsize::from_ptr(head_at as *mut usize) };
    if let Err(was) = head.compare_exchange(0, ours, Release, Relaxed) {
        ON.store(false, Relaxed);
        tracing::warn!(was = format_args!("{was:#x}"), "the keyboard played natively: the title put a listener first; nothing put");
        return;
    }
    tracing::info!(
        mode = ?mode(),
        seconds = format_args!("{:.1}", began.elapsed().as_secs_f32()),
        "the keyboard played natively: the title's keyboard heard by its own queue of input"
    );
    let mut watcher = watch.then(|| Watch::new(base));
    let mut said = Instant::now();
    let mut looked = None;
    let mut jump = jump_asked();
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let still = pointer(base + DEVICES) == Some(keyboard)
            && pointer(queue) == Some(base + QUEUE_CLASS)
            && pointer(queue + DROPPED_TABLE).is_some_and(|t| t != 0);
        if !still {
            ON.store(false, Relaxed);
            tracing::info!("the keyboard played natively: the keyboard or the queue went (the title's exit?); stopped");
            return;
        }
        if head.load(Acquire) != ours || node.next.load(Acquire) != 0 {
            // The title tied its keyboard itself: ours hands nothing on, so
            // no key goes twice. It stays in the list (a notice may walk it).
            ON.store(false, Relaxed);
            tracing::warn!("the keyboard played natively: another listener in the keyboard's list; ours stopped");
            return;
        }
        look_for_inputs(base, &mut looked);
        if let Some((at, to)) = jump
            && began.elapsed() >= at
        {
            jump = None;
            let said = crate::travel::jump(to);
            tracing::info!(?to, %said, "the keyboard played natively: the player put where asked (VICTORY_KEYS_NATIVE_JUMP)");
        }
        if let Some(w) = watcher.as_mut() {
            w.look();
        }
        readwatch::look(base);
        if said.elapsed() >= Duration::from_secs(30) {
            said = Instant::now();
            tracing::info!(
                pressed = PASSED[0].load(Relaxed),
                let_go = PASSED[1].load(Relaxed),
                others = PASSED[2].load(Relaxed),
                held_back = HELD_BACK.load(Relaxed),
                given = GAVE.load(Relaxed),
                refused = REFUSED.load(Relaxed),
                stick_events = STICK_EVENTS.load(Relaxed),
                taps_asked = NUDGES_ASKED.load(Relaxed),
                taps_heard = NUDGES_HEARD.load(Relaxed),
                "the keyboard played natively: what went to the title's queue"
            );
        }
    }
}

/// `VICTORY_KEYS_NATIVE_JUMP=<s>:<x>,<y>,<z>` (diagnostics, for runs nobody
/// plays): the player put at that place that long after the start, by the
/// menu's own jump, to try a vehicle's keys by one.
fn jump_asked() -> Option<(Duration, [f32; 3])> {
    let text = std::env::var("VICTORY_KEYS_NATIVE_JUMP").ok()?;
    let asked = parse_jump(&text);
    tracing::info!(text, ?asked, "the keyboard played natively: a jump asked for (VICTORY_KEYS_NATIVE_JUMP)");
    asked
}

fn parse_jump(text: &str) -> Option<(Duration, [f32; 3])> {
    let (at, to) = text.trim().split_once(':')?;
    let at = Duration::try_from_secs_f32(at.trim().parse().ok()?).ok()?;
    let mut place = [0f32; 3];
    let mut parts = to.split(',');
    for p in &mut place {
        *p = parts.next()?.trim().parse().ok()?;
    }
    (parts.next().is_none() && place.iter().all(|v| v.is_finite())).then_some((at, place))
}

/// The codes the watch follows: the keys given and the left stick's axes.
const WATCHED: [(u32, &str); 21] = [
    (STICK_LEFT as u32, "stick_left"),
    (STICK_RIGHT as u32, "stick_right"),
    (STICK_UP as u32, "stick_up"),
    (STICK_DOWN as u32, "stick_down"),
    (TAB as u32, "Tab"),
    (0x3008, "pad_LB"),
    (ARROW_DOWN as u32, "Down"),
    (ENTER as u32, "Enter"),
    (0x3002, "pad_down"),
    (0x57, "W"),
    (0x53, "S"),
    (0x41, "A"),
    (0x44, "D"),
    (SHIFT as u32, "Shift"),
    (SPACE as u32, "Space"),
    (0x46, "F"),
    (0x45, "E"),
    (0x3011, "stick_ud"),
    (0x3010, "stick_lr"),
    (MOUSE_LEFT as u32, "LMB=F13"),
    (MOUSE_RIGHT as u32, "RMB=F14"),
];

/// The mix the title's map takes a code through (its find, +0x1d6bf0).
fn mix(code: u32) -> u32 {
    let mut h = (code >> 16) ^ code;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Where `code`'s entry is in a map of `groups` groups as `group` reads them
/// (each `MAP_GROUP` bytes): the group and the place in it, as the title's
/// find walks it.
fn find(code: u32, groups: u32, group: impl Fn(usize) -> Option<Vec<u8>>) -> Option<(usize, usize)> {
    if groups == 0 || !groups.is_power_of_two() {
        return None;
    }
    let h = mix(code);
    let tag = (h & 0x7f) as u8;
    let mut g = ((h >> 7) & (groups - 1)) as usize;
    for _ in 0..groups {
        let bytes = group(g)?;
        for i in 0..16 {
            if bytes[i] == tag {
                let at = 0x10 + i * MAP_ENTRY;
                if u32::from_le_bytes(bytes[at..at + 4].try_into().ok()?) == code {
                    return Some((g, i));
                }
            }
        }
        if bytes[..16].iter().any(|&b| b & 0x80 != 0) {
            return None;
        }
        g = (g + 1) & (groups as usize - 1);
    }
    None
}

/// One code's state in the map: the last event's id, its value now and
/// before, who claimed it, its flags.
#[derive(Clone, Copy, Debug, PartialEq)]
struct State {
    id: u32,
    value: f32,
    before: f32,
    claimed: u64,
    flags: u32,
}

fn state_of(entry: &[u8]) -> State {
    let u = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap_or_default());
    State {
        id: u(0x30),
        value: f32::from_bits(u(0x3c)),
        before: f32::from_bits(u(0x4c)),
        claimed: u64::from(u(0x6c)) | (u64::from(u(0x70)) << 32),
        flags: u(0x74),
    }
}

/// The title's inputs (its "contexts", 699 of 0x160 bytes: how many and
/// where), and in one its actions (how many, where), its number (`joaat` of
/// its name).
const INPUTS_COUNT: usize = 0x0ab7_7bd4;
const INPUTS: usize = 0x0ab7_7bd8;
const INPUT: usize = 0x160;
const INPUT_NUMBER: usize = 0x128;

/// The inputs of [`GIVEN_KEYS`] found among the title's, by number. Keeps
/// [`INPUTS_AT`]: checked each time, looked for again when one it holds is
/// not that input any more, every 5 s while one is not found or no input
/// follows a button yet, and every 30 s anyway (the followers by button need
/// their actions, which come after the inputs and may come late).
fn look_for_inputs(base: usize, looked: &mut Option<Instant>) {
    let held: [usize; GIVEN] = std::array::from_fn(|k| INPUTS_AT[k].load(Relaxed));
    let now_following = followers();
    let stale = held.iter().zip(GIVEN_KEYS).any(|(&at, (_, n, _, _))| at != 0 && word(at + INPUT_NUMBER) != Some(n))
        || now_following.iter().any(|f| word(f.at + INPUT_NUMBER) != Some(f.number));
    // (The followers too: the title's inputs are there before their actions,
    // and those led by name are found before them, run of 10/12 23:08,
    // where they alone were found and the search stopped.)
    let by_button = now_following.iter().any(|f| !LED_BY.iter().any(|l| l.0 == f.number));
    let since = |s: u64| looked.is_none_or(|t| t.elapsed() >= Duration::from_secs(s));
    let missing = ((held.contains(&0) || !by_button) && since(5)) || since(30);
    if !stale && !missing {
        return;
    }
    *looked = Some(Instant::now());
    let found = inputs_found(base).unwrap_or([0; GIVEN]);
    for (k, at) in found.into_iter().enumerate() {
        INPUTS_AT[k].store(at, Release);
    }
    let now = followers_found(base);
    if now.len() != followers().len() {
        let by: Vec<String> = FOLLOWED
            .iter()
            .map(|&(k, c, l)| format!("{k}/{c:x}/{}={}", GIVEN_KEYS[l].0, now.iter().filter(|f| f.leader == l && word(f.at + 0x130) == Some(k)).count()))
            .collect();
        tracing::info!(count = now.len(), ?by, "the keyboard played natively: inputs that follow a leader's key (by the pad's button)");
    }
    if let Ok(mut held) = FOLLOWERS.lock() {
        *held = now;
    }
}

/// Where each input of [`GIVEN_KEYS`] is (0: not found).
fn inputs_found(base: usize) -> Option<[usize; GIVEN]> {
    let (count, inputs) = inputs_of(base)?;
    let mut found = [0usize; GIVEN];
    for i in 0..count {
        let at = inputs + i * INPUT;
        let number = word(at + INPUT_NUMBER)?;
        for (k, &(_, n, _, _)) in GIVEN_KEYS.iter().enumerate() {
            if number == n {
                found[k] = at;
            }
        }
    }
    Some(found)
}

fn inputs_of(base: usize) -> Option<(usize, usize)> {
    let count = word(base + INPUTS_COUNT)? as usize;
    let inputs = pointer(base + INPUTS)?;
    (count != 0 && count <= 4096 && inputs != 0).then_some((count, inputs))
}

/// Every input of the title, once, a line each: its number, its words from
/// +0x130 on, its actions with their class, maker's function and records
/// (diagnostics: which inputs a pad's code is bound to).
fn dump_inputs(base: usize) -> bool {
    let Some((count, inputs)) = inputs_of(base) else {
        return false;
    };
    for i in 0..count {
        let at = inputs + i * INPUT;
        let words: Vec<String> = (0..8).map(|w| word(at + 0x130 + w * 4).map_or("?".into(), |v| format!("{v:x}"))).collect();
        let actions = word(at + 4).unwrap_or(0) as usize;
        let list = pointer(at + 8).unwrap_or(0);
        let all: Vec<String> = (0..actions.min(4))
            .map(|a| {
                let Some(action) = pointer(list + a * 8) else {
                    return "?".into();
                };
                let class = pointer(action).map_or(0, |c| c.wrapping_sub(base));
                let make = pointer(action + ACTION_MAKER)
                    .and_then(pointer)
                    .and_then(|c| pointer(c + 0x20))
                    .map_or(0, |m| m.wrapping_sub(base));
                format!("{class:#x}/{make:#x} [{}]", records_text(action).unwrap_or_default())
            })
            .collect();
        tracing::info!(
            i,
            number = format_args!("{:08x}", word(at + INPUT_NUMBER).unwrap_or(0)),
            words = %words.join(" "),
            actions,
            text = %all.join(" | "),
            "the keyboard played natively: an input of the title"
        );
    }
    true
}

/// An action's binding's records `code/second/mode`, six at most.
fn records_text(action: usize) -> Option<String> {
    let binding = pointer(action + ACTION_BINDING)?;
    let records = (word(binding + 4)?.min(6)) as usize;
    let first = pointer(binding + 8)?;
    let records: Vec<String> = (0..records)
        .map(|r| {
            let at = first + r * 12;
            match (word(at), word(at + 4), read::<1>(at + 8)) {
                (Some(c), Some(s), Some([m])) => format!("{c:x}/{s:x}/{m}"),
                _ => "?".into(),
            }
        })
        .collect();
    Some(records.join(" "))
}

/// An input's actions as a line shows them: each one's words, its binding's
/// records `code/second/mode`, its places of values `id/value` and its
/// states `kind/state`, each as many as it says (six at most).
fn input_text(input: usize) -> Option<String> {
    let actions = word(input + 4)?;
    let list = pointer(input + 8)?;
    let all: Vec<String> = (0..(actions as usize).min(4)).map(|i| pointer(list + i * 8).and_then(action_text).unwrap_or("?".into())).collect();
    Some(format!("actions={actions} {}", all.join(" | ")))
}

/// An action as [`input_text`] shows it.
fn action_text(action: usize) -> Option<String> {
    let words: Vec<String> = (0..0x60 / 4).map(|i| word(action + i * 4).map_or("?".into(), |w| format!("{w:x}"))).collect();
    let records = records_text(action)?;
    let pairs = |count: usize, at: usize, float: bool| -> Vec<String> {
        (0..count.min(6))
            .map(|i| match (word(at + i * 8), word(at + i * 8 + 4)) {
                (Some(a), Some(b)) if float => format!("{a:x}/{:.2}", f32::from_bits(b)),
                (Some(a), Some(b)) => format!("{a:x}/{:x}", b & 0xff),
                _ => "?".into(),
            })
            .collect()
    };
    let places = pairs(word(action + 0x2c)? as usize, pointer(action + 0x30)?, true);
    let states = pairs(word(action + 0x4c)? as usize, pointer(action + 0x50)?, false);
    Some(format!(
        "words=[{}] records=[{}] places=[{}] states=[{}]",
        words.join(" "),
        records,
        places.join(" "),
        states.join(" ")
    ))
}

struct Watch {
    base: usize,
    last: Vec<Option<State>>,
    place: Option<[f32; 3]>,
    lines: u32,
    dumped: bool,
    texts: [String; GIVEN],
    /// The followers' texts, by number (which of them a key moves: M4).
    followed: std::collections::HashMap<u32, String>,
    /// Lines told of each input, by number (11/12: the followers' alone
    /// filled the 40000 in 8 minutes).
    told: std::collections::HashMap<u32, u32>,
}

/// The lines told of one input at most (the lock picks', [`LOCK_LINES`]).
const INPUT_LINES: u32 = 40;
const LOCK_LINES: u32 = 400;

/// Whether another line of the input `number` is told, counted in `told`.
fn tell_input(told: &mut std::collections::HashMap<u32, u32>, number: u32) -> bool {
    let most = if LOCK_PICKS.iter().any(|&k| GIVEN_KEYS[k].1 == number) || LOCK_FOLLOWERS.contains(&number) {
        LOCK_LINES
    } else {
        INPUT_LINES
    };
    let n = told.entry(number).or_insert(0);
    *n += 1;
    *n <= most
}

/// The lock picks' left stick (they follow walking's keys): told as theirs.
const LOCK_FOLLOWERS: [u32; 2] = [input_number("LOCKPICK_LEFT_LR"), input_number("LOCKPICK_LEFT_UD")];

impl Watch {
    fn new(base: usize) -> Self {
        tracing::info!("the keyboard played natively: watching the keys' codes in the title's map (VICTORY_KEYS_NATIVE_WATCH)");
        Watch {
            base,
            last: vec![None; WATCHED.len()],
            place: None,
            lines: 0,
            dumped: false,
            texts: std::array::from_fn(|_| String::new()),
            followed: std::collections::HashMap::new(),
            told: std::collections::HashMap::new(),
        }
    }

    fn look(&mut self) {
        if self.lines >= 40000 {
            return;
        }
        if !self.dumped && crate::travel::here().is_some() {
            self.dumped = dump_inputs(self.base);
        }
        for k in 0..GIVEN {
            let at = INPUTS_AT[k].load(Acquire);
            let text = if at == 0 { "not found".into() } else { input_text(at).unwrap_or_else(|| "unread".into()) };
            if text != self.texts[k] && tell_input(&mut self.told, GIVEN_KEYS[k].1) {
                self.lines += 1;
                tracing::info!(
                    input = GIVEN_KEYS[k].0,
                    at = format_args!("{at:#x}"),
                    %text,
                    "the keyboard played natively: an input's actions"
                );
                self.texts[k] = text;
            }
        }
        // The inputs following a leader whose actions changed (pressed, let
        // go): which one a key played.
        for f in followers() {
            if word(f.at + INPUT_NUMBER) != Some(f.number) {
                continue;
            }
            let text = input_text(f.at).unwrap_or_else(|| "unread".into());
            let was = self.followed.insert(f.number, text.clone());
            if was.is_some_and(|w| w != text) && tell_input(&mut self.told, f.number) {
                self.lines += 1;
                tracing::info!(
                    number = format_args!("{:08x}", f.number),
                    leader = GIVEN_KEYS[f.leader].0,
                    pad = format_args!("{:x}", lone_code(f.at).unwrap_or(0)),
                    %text,
                    "the keyboard played natively: a follower's actions changed"
                );
            }
        }
        let map = self.base + CODES_MAP;
        let (Some(groups), Some(table)) = (word(map), pointer(map + 8)) else {
            return;
        };
        let group = |g: usize| read::<MAP_GROUP>(table + g * MAP_GROUP).map(|b| b.to_vec());
        let now: Vec<Option<State>> = WATCHED
            .iter()
            .map(|&(code, _)| {
                let (g, i) = find(code, groups, group)?;
                let at = table + g * MAP_GROUP + 0x10 + i * MAP_ENTRY;
                read::<MAP_ENTRY>(at).map(|e| state_of(&e))
            })
            .collect();
        let here = crate::travel::here();
        let moved = match (here, self.place) {
            (Some(a), Some(b)) => (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt() > 0.05,
            (a, b) => a.is_some() != b.is_some(),
        };
        if now == self.last && !moved {
            return;
        }
        self.lines += 1;
        let text: Vec<String> = WATCHED
            .iter()
            .zip(&now)
            .map(|(&(_, name), s)| match s {
                None => format!("{name}=-"),
                Some(s) => format!(
                    "{name}={:#x}/{:.2}/{:.2}/{:#x}/{:#x}",
                    s.id, s.value, s.before, s.claimed, s.flags
                ),
            })
            .collect();
        tracing::info!(
            groups,
            codes = %text.join(" "),
            place = ?here.map(|p| [p[0].round() as i32, p[1].round() as i32, p[2].round() as i32]),
            exact = ?here,
            pressed = PASSED[0].load(Relaxed),
            let_go = PASSED[1].load(Relaxed),
            "the keyboard played natively: the codes in the title's map (id/value/before/claimed/flags)"
        );
        self.last = now;
        if moved || here.is_none() {
            self.place = here;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_prompts_get_each_control_once_with_the_rows_on_foot_first() {
        use larp_core::pad::PadControl as C;
        let keys = super::gathered_prompt_keys(&|i| super::keymap::ROWS[i].key);
        let of = |control| keys.iter().find(|(c, _)| *c == control).map(|(_, k)| k.clone());
        assert_eq!(of(C::A), Some(vec![0x0D]), "the menus' select, not the jump");
        assert_eq!(of(C::B), Some(vec![0x08]), "the menus' back, not the turbo");
        assert_eq!(of(C::Y), Some(vec![b'F', b'E', b'1']), "entering's (GTA V's F), then the world's and the last weapon's");
        assert_eq!(of(C::RightTrigger).map(|k| k[0]), Some(0x01), "shooting (the mouse's left) on foot before the gas");
        assert_eq!(of(C::LeftTrigger).map(|k| k[0]), Some(0x02));
        assert_eq!(of(C::LeftStick).map(|k| k[0]), Some(0xa0), "sprint on foot before the horn");
        assert_eq!(of(C::Right).map(|k| k[0]), Some(b'G'), "detonating on foot before the lights");
        assert_eq!(keys.iter().filter(|(c, _)| *c == C::A).count(), 1);
    }

    use super::*;

    #[test]
    fn the_key_is_read_as_written() {
        assert_eq!(parse(""), Mode::Off);
        assert_eq!(parse(" 1 "), Mode::On);
        assert_eq!(parse("read"), Mode::Read);
        assert_eq!(parse("on"), Mode::Off);
    }

    #[test]
    fn with_our_menu_shown_only_a_key_let_go_passes() {
        for kind in [7, 11, 3] {
            assert!(passes(kind, false));
        }
        assert!(passes(11, true));
        assert!(!passes(7, true) && !passes(3, true));
    }

    #[test]
    fn only_the_mouse_buttons_keys_go_on_as_another_slot() {
        // F13 (the left button's key) pressed and let go, as slot 1.
        assert_eq!(mouse_as_slot(0x7C00, 7, Some(1)), 0x7C01);
        assert_eq!(mouse_as_slot(0x7C00, 11, Some(1)), 0x7C01);
        assert_eq!(mouse_as_slot(0x7D00, 7, Some(1)), 0x7D01);
        // Not asked for, a key, an axis: as they came.
        assert_eq!(mouse_as_slot(0x7C00, 7, None), 0x7C00);
        assert_eq!(mouse_as_slot(0x5700, 7, Some(1)), 0x5700);
        assert_eq!(mouse_as_slot(0x7C00, 3, Some(1)), 0x7C00);
    }

    #[test]
    fn ours_goes_first_while_held_and_back_after() {
        // The left button's key, F13, as shooting's only key; a second key too.
        assert!(held_key(0x7C, (0x7C, NONE)));
        assert!(held_key(0x7C, (0x46, 0x7C)));
        assert!(!held_key(0x7D, (0x7C, NONE)));
        assert!(!held_key(0x00, (0x00, NONE)));
        // Pressed: ours (at 1 of 2) goes first; already first, nothing.
        assert_eq!(first_swap(true, Some(1), usize::MAX, 2), Some((0, 1)));
        assert_eq!(first_swap(true, Some(0), usize::MAX, 2), None);
        assert_eq!(first_swap(true, None, usize::MAX, 2), None);
        // Let go: back to where it came from, only if still first.
        assert_eq!(first_swap(false, Some(0), 1, 2), Some((0, 1)));
        assert_eq!(first_swap(false, Some(1), 1, 2), None);
        assert_eq!(first_swap(false, Some(0), usize::MAX, 2), None);
        assert_eq!(first_swap(false, Some(0), 3, 2), None, "a list made again since");
        assert_eq!(SHOOTING, place("ATTACK"));
        assert_eq!(GIVEN_KEYS[WHEEL].0, "OPEN_WHEEL_MENU");
        assert_eq!(record_codes(WHEEL).0, u32::from(TAB));
        // Held keys: a bit each, none past 255.
        set_held(0x7C, true);
        set_held(0x09, true);
        assert!(is_held(0x7C) && is_held(0x09) && !is_held(0x7D) && !is_held(NONE));
        set_held(0x7C, false);
        assert!(!is_held(0x7C) && is_held(0x09));
        set_held(0x09, false);
    }

    #[test]
    fn our_bindings_are_as_the_title_reads_them() {
        assert_eq!(std::mem::size_of::<Record>(), 12);
        assert_eq!(std::mem::size_of::<Binding>(), 16);
        let made = bindings();
        assert_eq!(bindings(), made);
        for (at, (_, _, first, second)) in made.into_iter().zip(GIVEN_KEYS) {
            // SAFETY: ours, made and leaked by `bindings`.
            let b = unsafe { &*(at as *const Binding) };
            assert_eq!((b.room, b.count), (1, 1));
            let r = unsafe { &*b.records };
            assert_eq!((r.first, r.second, r.mode), (first, second, 0));
        }
        assert_eq!(GIVEN_KEYS[0].2, u32::from(b'W'));
        assert_eq!(GIVEN_KEYS[2].2, 0xa0);
        assert_eq!(GIVEN_KEYS[4].3, NONE);
        assert_eq!(GIVEN_KEYS[JUMPING].0, "JUMP");
        assert_eq!(GIVEN_KEYS[CONTEXT_Y].0, "CONTEXT_Y");
        assert_eq!(GIVEN_KEYS[CONTEXT_X].0, "CONTEXT_X");
        assert_eq!(input_number("CONTEXT_X"), 0xe3bf_959b);
        assert_eq!(input_number("GAME_MENU_OPTION"), 0xfbd7_b3e6);
        // The door's keypad's prompt (run of 08/12) is none of ours: it follows.
        assert!(GIVEN_KEYS.iter().all(|g| g.1 != 0x7c01_62c0));
        assert_eq!(input_number("RELOAD"), 0xe30c_d707);
        // (The refusals said are bits of a u64: places past 63 share the last.)
        // As the title numbers them (read in its memory, 7/12).
        let read = [
            ("MOVE_UD", 0xfda8_3190),
            ("SPRINT", 0x8ffc_75d6),
            ("VEH_CAR_ACCELERATE", 0xb9f5_44b0),
            ("VEH_CAR_TURN_LR", 0x3bd3_8d43),
            ("VEH_BOAT_BRAKE", 0x428d_5f39),
            ("VEH_PLANE_ROLL_LR", 0xf8e0_f3be),
            ("VEH_FLY_PITCH_UD", 0xe67e_1e57),
            ("VEH_PUSHBIKE_PEDAL", 0xfd8d_64a7),
        ];
        for (name, number) in read {
            assert_eq!(GIVEN_KEYS.iter().find(|g| g.0 == name).map(|g| g.1), Some(number), "{name}");
        }
        let mut names: Vec<&str> = GIVEN_KEYS.iter().map(|g| g.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), GIVEN, "each input once");
    }

    #[test]
    fn the_map_is_walked_as_the_title_walks_it() {
        // Two groups; the code's group full of other tags, so it goes on to
        // the next one, where it sits at place 5.
        let code = 0x57;
        let h = mix(code);
        let (tag, first) = ((h & 0x7f) as u8, ((h >> 7) & 1) as usize);
        let mut full = vec![0u8; MAP_GROUP];
        for (i, b) in full[..16].iter_mut().enumerate() {
            *b = (tag + 1 + i as u8) & 0x7f;
        }
        let mut found = vec![0u8; MAP_GROUP];
        found[..16].fill(0x80);
        found[5] = tag;
        found[0x10 + 5 * MAP_ENTRY..0x10 + 5 * MAP_ENTRY + 4].copy_from_slice(&code.to_le_bytes());
        let groups = |g: usize| Some(if g == first { full.clone() } else { found.clone() });
        assert_eq!(find(code, 2, groups), Some((1 - first, 5)));
        // A group with a free place and no match ends the walk.
        let empty = |_g: usize| Some(vec![0x80u8; MAP_GROUP]);
        assert_eq!(find(code, 2, empty), None);
        assert_eq!(find(code, 0, empty), None);
        assert_eq!(find(code, 3, empty), None);
    }

    #[test]
    fn an_entry_is_read_where_the_title_keeps_it() {
        let mut e = vec![0u8; MAP_ENTRY];
        e[0x30..0x34].copy_from_slice(&0x5700u32.to_le_bytes());
        e[0x3c..0x40].copy_from_slice(&1.0f32.to_le_bytes());
        e[0x6c..0x70].copy_from_slice(&2u32.to_le_bytes());
        e[0x74..0x78].copy_from_slice(&1u32.to_le_bytes());
        let s = state_of(&e);
        assert_eq!((s.id, s.value, s.before, s.claimed, s.flags), (0x5700, 1.0, 0.0, 2, 1));
    }

    #[test]
    fn a_followers_button_is_its_own_actions_not_ours() {
        // An input of the pad's RB on foot with our action of the cover's
        // keys, ours first (its key held) or last: its button is the pad's.
        let pad_record = Record { first: 0x300b, second: NONE, mode: 0, pad: [0; 3] };
        let pad_binding = Binding { room: 1, count: 1, records: &pad_record };
        let ours = bindings()[place("COVER")];
        let pad_action = [0usize, 0, &pad_binding as *const Binding as usize, 0];
        let our_action = [0usize, 0, ours, 0];
        for list in [[our_action.as_ptr() as usize, pad_action.as_ptr() as usize], [pad_action.as_ptr() as usize, our_action.as_ptr() as usize]] {
            let mut input = [0u8; INPUT];
            input[4..8].copy_from_slice(&2u32.to_le_bytes());
            input[8..16].copy_from_slice(&(list.as_ptr() as usize).to_le_bytes());
            assert_eq!(lone_code(input.as_ptr() as usize), Some(0x300b));
        }
        // With ours alone, no button.
        let alone = [our_action.as_ptr() as usize];
        let mut input = [0u8; INPUT];
        input[4..8].copy_from_slice(&1u32.to_le_bytes());
        input[8..16].copy_from_slice(&(alone.as_ptr() as usize).to_le_bytes());
        assert_eq!(lone_code(input.as_ptr() as usize), None);
    }

    #[test]
    fn a_lock_pick_is_on_while_the_titles_own_action_is() {
        let ours = bindings()[LOCK_PICKS[0]];
        let pad_record = Record { first: 0x3012, second: NONE, mode: 2, pad: [0; 3] };
        let pad_binding = Binding { room: 1, count: 1, records: &pad_record };
        // An action's words: its binding at +0x10, its state at +0x1C.
        let action = |binding: usize, state: u32| {
            let mut words = [0u32; 24];
            words[4] = binding as u32;
            words[5] = (binding >> 32) as u32;
            words[7] = state;
            words
        };
        let input_of = |list: &[usize]| {
            let mut input = [0u8; INPUT];
            input[4..8].copy_from_slice(&(list.len() as u32).to_le_bytes());
            input[8..16].copy_from_slice(&(list.as_ptr() as usize).to_le_bytes());
            input
        };
        let pad = &pad_binding as *const Binding as usize;
        for (title_state, our_state, on) in [(4, 0, true), (0, 4, false), (0, 0, false), (7, 4, true)] {
            let title = action(pad, title_state);
            let mine = action(ours, our_state);
            let list = [mine.as_ptr() as usize, title.as_ptr() as usize];
            let input = input_of(&list);
            assert_eq!(title_action_on(input.as_ptr() as usize, ours), on, "{title_state} {our_state}");
        }
    }

    #[test]
    fn the_layout_gives_each_input_its_keys() {
        assert!(keymap::has(b'W') && keymap::has(b'Q') && !keymap::has(b'K'));
        for (name, _, first, second) in GIVEN_KEYS {
            // The menus' keys, the scripts' right stick and the lock picks'
            // mouse's stick have no row: their own codes.
            let own = name.starts_with("FRONTEND_") || name.starts_with("SCRIPT_") || name.starts_with("LOCKPICK_");
            let row = if own { (NONE, NONE) } else { (first, second) };
            assert_eq!(keymap::codes(name, NONE), row, "{name}");
        }
        assert!(GIVEN_KEYS[NAV].iter().all(|g| g.0.starts_with("FRONTEND_NAV_")));
        // Each leader shows a key (its followers' caps and keys follow it).
        for l in FOLLOWED.iter().map(|f| f.2).chain(LED_BY.iter().map(|f| f.1)) {
            assert!(given_keys(GIVEN_KEYS[l].1).is_some_and(|k| k.len() == 1 && k[0] != 0), "{}", GIVEN_KEYS[l].0);
        }
        // A pad's button is led once in each place; a follower by name is
        // none of the given nor of those left alone.
        for (i, f) in FOLLOWED.iter().enumerate() {
            assert!(FOLLOWED[..i].iter().all(|g| (g.0, g.1) != (f.0, f.1)), "{f:?}");
        }
        for &(number, _) in &LED_BY {
            assert!(!GIVEN_KEYS.iter().any(|g| g.1 == number) && !NOT_FOLLOWING.contains(&number), "{number:08x}");
        }
        assert!(!NOT_FOLLOWING.iter().any(|n| GIVEN_KEYS.iter().any(|g| g.1 == *n)));
        // The scripts' right stick: the arrows as the title reads them, and
        // a prompt shows the arrow itself.
        assert_eq!(GIVEN_KEYS[place("SCRIPT_RIGHT_AXIS_X")].2, ARROW_LEFT as u32);
        assert_eq!(given_keys(input_number("SCRIPT_RIGHT_AXIS_Y")), Some(vec![VK_UP]));
        assert_eq!(given_keys(input_number("SELECT_NEXT_WHEEL")), given_keys(input_number("HUD_QUICK_SELECT_NEXT_WHEEL")));
        assert_eq!(input_number("OPEN_WHEEL_MENU"), 0xac4b_d4f1);
        assert_eq!(input_number("HUD_QUICK_SELECT_NEXT_WHEEL"), 0x7bf4_4e8b);
        // The lock picks (11/12): their right and single sticks the mouse's
        // stick (y up: up is back, as W is walking's), their left walking's.
        assert_eq!(input_number("LOCKPICK_RIGHT_LR"), 0xbd20_44f6);
        assert_eq!(input_number("LOCKPICK_SINGLE_STICK_UD"), 0xbba2_a415);
        assert_eq!(LOCK_FOLLOWERS, [0xf742_c141, 0xd155_cccb]);
        let ud = GIVEN_KEYS[place("LOCKPICK_SINGLE_STICK_UD")];
        assert_eq!((ud.2, ud.3), (u32::from(STICK_UP), u32::from(STICK_DOWN)));
        assert_eq!(given_keys(input_number("LOCKPICK_RIGHT_LR")), Some(vec![STICK_LEFT]));
        assert_eq!(stick_sides((0.5, -1.0)), [0.0, 0.5, 0.0, 1.0]);
        assert_eq!(stick_sides((-0.001, 0.3)), [0.0, 0.0, 38.0 / 128.0, 0.0]);
        assert!(STICK.iter().all(|&s| !keymap::has(s)) && !keymap::has(NUDGE));
        // Every input and part of the rows is one of the given, once.
        let mut parts: Vec<(&str, keymap::Part)> = keymap::ROWS.iter().flat_map(|r| r.uses.iter().copied()).collect();
        assert!(parts.iter().all(|(n, _)| GIVEN_KEYS.iter().any(|g| g.0 == *n)));
        let n = parts.len();
        parts.sort_by_key(|&(name, part)| (name, part == keymap::Part::Second));
        parts.dedup();
        assert_eq!(parts.len(), n);
    }

    #[test]
    fn a_jump_is_read_as_written() {
        assert_eq!(parse_jump(" 95:-2336.5,-5537.5,3 "), Some((Duration::from_secs(95), [-2336.5, -5537.5, 3.0])));
        assert_eq!(parse_jump("95:1,2"), None);
        assert_eq!(parse_jump("95:1,2,3,4"), None);
        assert_eq!(parse_jump("x:1,2,3"), None);
    }

    #[test]
    fn the_numbers_are_the_names_hashed() {
        fn joaat(s: &str) -> u32 {
            let mut h = 0u32;
            for c in s.to_ascii_lowercase().bytes() {
                h = h.wrapping_add(u32::from(c));
                h = h.wrapping_add(h << 10);
                h ^= h >> 6;
            }
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            h.wrapping_add(h << 15)
        }
        for (name, number, _, _) in GIVEN_KEYS {
            // Those known by their number only carry it in their name.
            let named = match name.rsplit_once('_') {
                Some((_, hex)) if hex.len() == 8 && u32::from_str_radix(hex, 16) == Ok(number) => continue,
                _ => joaat(&format!("INPUT_{name}")),
            };
            assert_eq!(named, number, "{name}");
        }
    }
}
