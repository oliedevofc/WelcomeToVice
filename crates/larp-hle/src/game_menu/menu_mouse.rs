//! Welcome to Vice: the mouse in the title's menus (B5), as a PC's game has
//! it: the row under the pointer is focused, a left click picks it, a right
//! click goes back, the wheel steps up and down. Nothing of a pad: the row
//! is focused at once by the title's own focus (11/12: each element keeps
//! the holder of its focus, which focuses one of its elements as the
//! title's own arrows have it, [`focus_at_once`]); where the title keeps a
//! list's focus otherwise, the mouse presses the menus' own keys (the
//! arrows), which the title plays itself ([`crate::keyboard`], its
//! `FRONTEND_NAV_*`), a step at a time, until the focus is where the
//! pointer is. A click presses Enter (`FRONTEND_ACCEPT`), the right button
//! Backspace (`FRONTEND_CANCEL`).
//!
//! The title's menus, as its own code has them (1.0.2.1):
//!
//! - each screen is a scene of the interface's manager (`+0x8CD18` of the
//!   manager handed to its update, `+0xCAB280` each frame); the manager's
//!   own walk (`+0x4DE83E0`) calls a function of ours with each scene, whose
//!   root element is at `+0x18`;
//! - an element: its parent at `+0x70`, its children's count and list at
//!   `+0x16C`/`+0x170`, its size and place on a 3840 by 2160 screen at
//!   `+0x118`/`+0x120`, its id at `+0x134`; shown when its `+0x148` lacks
//!   0x400 and its bytes `+0x153` and `+0x155` are 1 (as `mapmouse` has it);
//! - the Settings' lists (and their tabs) keep their focus in a holder (of
//!   the class `+0x6311FE0`): the path of ids at `+0x1C0`, its length at
//!   `+0x1C8`, the focused element the one under it with the last id (runs
//!   S2, S3 of 08/12);
//! - the pause menu's list keeps it nowhere in its screen: its rows (960 by
//!   128) each have a background first, whose look's number at `+0x12C` is
//!   the focused one's on one row only (runs S4 to S6); a press of its
//!   arrows is the title's step (`+0x23303F0`), which asks its search
//!   (`+0x2A2B090`) for the element it leads to and focuses that one
//!   (`+0x230B6E0`, run E521 of 11/12): the search is ours at that call
//!   ([`pick`]), and gives the row under the pointer in place of the next
//!   one, so that one press goes to it at once.
//!
//! The pointer is the window's (the game's own mouse is let go while a menu
//! is shown, `gameinput::mouse`); `VICTORY_MENU_MOUSE_TEST=<s>:<x>,<y>[:what]/..`
//! (diagnostics) puts it at a place of that screen at those seconds, `what`
//! a click, `back`, `up` or `down` (the wheel). `VICTORY_MENU_MOUSE=0` turns
//! it all off.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering::*};
use std::time::{Duration, Instant};

use super::{Room, retarget};

/// The update of the interface's screens (the manager in RCX), and the two
/// calls of it of the interface's update each frame.
const FRAME: usize = 0xCA_B280;
const FRAME_CALLS: [usize; 2] = [0xCA_B146, 0x22A_FB65];
const FRAME_START: [u8; 8] = [0x8A, 0x05, 0x06, 0xFF, 0xEC, 0x09, 0x0A, 0x05];
type Frame = unsafe extern "system" fn(usize) -> u64;

/// The scenes in the manager; the walk of them, with a callable of the
/// title's (its storage, then the call at `+0x50`, the keeper at `+0x58`
/// and the end at `+0x60`); the keeper and the end the title gives one.
const SCENES: usize = 0x8_CD18;
const WALK_SCENES: usize = 0x4DE_83E0;
const WALK_START: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
const KEEPER: usize = 0x11_67B0;
const NOTHING: usize = 0x4380;
type WalkScenes = unsafe extern "system" fn(usize, *mut Visit) -> u64;

/// A scene's root element; an element's fields.
const ROOT: usize = 0x18;
const PARENT: usize = 0x70;
const SIZE: usize = 0x118;
const PLACE: usize = 0x120;
const ROW_ID: usize = 0x134;
const SHOWN_FLAGS: usize = 0x148;
const SHOWN_A: usize = 0x153;
const SHOWN_B: usize = 0x155;
const KIDS_COUNT: usize = 0x16C;
const KIDS: usize = 0x170;
/// The look's number of an element (the pause rows' backgrounds').
const LOOK: usize = 0x12C;
/// The holder of a list's focus: its class, its path of ids and length.
const HOLDER: usize = 0x631_1FE0;
const PATH: usize = 0x1C0;
const PATH_LEN: usize = 0x1C8;

/// The title's own focus (1.0.2.1): an element's slot of its holder (its
/// table's 23rd, the title's `+0x58C8940`, which gives `element + 0x180`;
/// the title reads the holder there, `+0x2A32210`), and a holder's focusing
/// of one of its elements (its table's 114th, `+0x2A3EF00`: the element,
/// then 0 as the title's own arrows hand it, `+0x2A3EA30`/`+0x2A3EB00`).
const HOLDER_SLOT: usize = 23;
const HOLDER_GIVES: usize = 0x58C_8940;
const HOLDER_GIVES_START: [u8; 8] = [0x48, 0x8D, 0x81, 0x80, 0x01, 0x00, 0x00, 0xC3];
const HOLDER_AT: usize = 0x180;
const FOCUS: usize = 0x2A3_EF00;
const FOCUS_START: [u8; 12] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xF8, 0x00, 0x00, 0x00];
type Focus = unsafe extern "system" fn(usize, usize, u32) -> u64;
/// Whether the title's focus is as known ([`install`]).
static AT_ONCE: AtomicBool = AtomicBool::new(false);

/// The title's search for the element a step leads to (`+0x2A2B090`, the
/// element found first at the place it is given), its first bytes, and its
/// call in the pause menu's step (`+0x23303F0`): ours there ([`pick`]).
const PICK: usize = 0x2A2_B090;
const PICK_START: [u8; 10] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48];
const PICK_CALL: usize = 0x233_0476;
type Pick = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
static PICK_REAL: AtomicUsize = AtomicUsize::new(0);
static PICKS: AtomicBool = AtomicBool::new(false);
static PICKED_TOLD: AtomicU32 = AtomicU32::new(0);

/// The row a step of the pause menu is to go to at once ([`play`] asks,
/// [`pick`] gives it): the list's rows, the one under the pointer, and
/// when it was asked (a step not taken in [`WANT_FOR`] forgets it).
struct Want {
    rows: Vec<usize>,
    to: usize,
    at: Instant,
}
static WANT: Mutex<Option<Want>> = Mutex::new(None);
const WANT_FOR: Duration = Duration::from_millis(400);

/// The most elements between a row and what the title's step finds in it.
const MOST_DOWN: usize = 4;
/// The lines told of a row focused at once, or not to be.
static AT_ONCE_TOLD: AtomicU32 = AtomicU32::new(0);

/// The most elements of one screen looked at, of one holder's.
const MOST: usize = 6000;
const MOST_UNDER: usize = 3000;

/// The menus' keys the mouse presses (virtual keys of the host: the title
/// reads them as the number pad's, see `crate::keyboard`).
const VK_UP: u8 = 0x26;
const VK_DOWN: u8 = 0x28;
const VK_ENTER: u8 = 0x0D;
const VK_BACK: u8 = 0x08;
const VK_LEFT: u8 = 0x25;
const VK_RIGHT: u8 = 0x27;
/// The tabs' keys (the pad's LB and RB to the menus, `crate::keyboard`).
const KEY_Q: u8 = b'Q';
const KEY_E: u8 = b'E';
/// How long a key the mouse presses is held, and let go before the next
/// (a frame of the title's at 30 per second each, and some).
const HOLD: Duration = Duration::from_millis(45);
const GAP: Duration = Duration::from_millis(45);
/// After a step, how long the title has to move its focus before it is
/// looked at again; the most steps toward one row.
const SETTLE: Duration = Duration::from_millis(60);
/// A tab's page is built anew: its step is looked at later (run T1).
const SETTLE_TAB: Duration = Duration::from_millis(500);
const MOST_STEPS: u32 = 40;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Where the pointer is on the screen of 3840 by 2160 (f32's bits), and
/// each move of it counted.
static AT_X: AtomicU32 = AtomicU32::new(0);
static AT_Y: AtomicU32 = AtomicU32::new(0);
static MOVES: AtomicU32 = AtomicU32::new(0);
/// Clicks and backs not yet seen; the wheel's notches (up positive).
static CLICKS: AtomicU32 = AtomicU32::new(0);
static BACKS: AtomicU32 = AtomicU32::new(0);
static WHEEL: AtomicI32 = AtomicI32::new(0);
/// The wheel's part of a notch not yet counted (the window's thread).
static WHEEL_REST: AtomicI32 = AtomicI32::new(0);

/// The keys to press, and the one pressed now and since when; read by the
/// input's poll ([`virtual_key`]).
struct Taps {
    queue: VecDeque<u8>,
    down: Option<(u8, Instant)>,
    free_at: Option<Instant>,
}
static TAPS: Mutex<Taps> = Mutex::new(Taps { queue: VecDeque::new(), down: None, free_at: None });
static TAPPING: AtomicBool = AtomicBool::new(false);

/// The going toward the pointer's row (the interface's thread only).
struct Seek {
    moves: u32,
    click: bool,
    /// The row aimed at (its place) and the steps toward it, the last
    /// focus seen and the last way stepped.
    target: Option<[f32; 2]>,
    steps: u32,
    focus: Option<[f32; 2]>,
    way: u8,
    settle: Option<(Instant, Duration)>,
    told: u32,
    /// Whether the row aimed at was focused at once ([`focus_at_once`]).
    at_once: bool,
}

impl Seek {
    const fn none() -> Seek {
        Seek { moves: 0, click: false, target: None, steps: 0, focus: None, way: 0, settle: None, told: 0, at_once: false }
    }
}

/// When the screens were last looked at for a move of the pointer (a look
/// costs some 7 ms of the interface's thread: one each 50 ms at most while
/// the pointer only moves).
static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
const LOOK_EVERY: Duration = Duration::from_millis(50);

static SEEK: Mutex<Seek> = Mutex::new(Seek::none());

/// The points of the test asked for, the next of them, and when the part
/// was put.
static POINTS: Mutex<Vec<(f32, f32, f32, String)>> = Mutex::new(Vec::new());
static NEXT: AtomicUsize = AtomicUsize::new(0);
static START: Mutex<Option<Instant>> = Mutex::new(None);

/// The callable the manager's walk calls with each scene, as the title's
/// own (`+0x56FB5E0`) is laid out: its storage first (16-aligned, the
/// walk hands it to the call), the call, its keeper and its end. Our storage
/// holds where the scenes go.
#[repr(C, align(16))]
struct Visit {
    scenes: *mut Vec<usize>,
    rest: [usize; 9],
    call: usize,
    keeper: usize,
    end: usize,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the mouse plays the menus (not `VICTORY_MENU_MOUSE=0`).
pub(super) fn wanted() -> bool {
    std::env::var("VICTORY_MENU_MOUSE").map_or(true, |v| v.trim() != "0")
}

fn parse(text: &str) -> Vec<(f32, f32, f32, String)> {
    text.split(['/', ';'])
        .filter_map(|p| {
            let mut parts = p.trim().splitn(3, ':');
            let s = parts.next()?.trim().parse().ok()?;
            let (x, y) = parts.next()?.split_once(',')?;
            let what = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            Some((s, x.trim().parse().ok()?, y.trim().parse().ok()?, what))
        })
        .collect()
}

/// Whether `len` bytes of the image at `rva` are `bytes`.
///
/// # Safety
/// `base` is the title's image, mapped.
unsafe fn same(base: usize, rva: usize, bytes: &[u8]) -> bool {
    // SAFETY: by the caller; the places are inside the image's code.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes }
}

/// Puts the calls in. Whether they are.
///
/// # Safety
/// `base` is the title's image, mapped, none of whose code runs yet.
pub(super) unsafe fn install(base: usize, room: &mut Room) -> bool {
    let points = parse(&std::env::var("VICTORY_MENU_MOUSE_TEST").unwrap_or_default());
    // SAFETY: by the caller.
    let known = unsafe { same(base, FRAME, &FRAME_START) && same(base, WALK_SCENES, &WALK_START) };
    // SAFETY: by the caller; each call is checked first.
    let put = known
        && FRAME_CALLS
            .iter()
            .all(|&at| unsafe { retarget(base + at, base + FRAME, frame as Frame as usize, room) });
    // SAFETY: by the caller.
    let at_once = put && unsafe { same(base, HOLDER_GIVES, &HOLDER_GIVES_START) && same(base, FOCUS, &FOCUS_START) };
    AT_ONCE.store(at_once, Relaxed);
    // SAFETY: by the caller; the call is checked first, and the title's own
    // search is known before its call is ours.
    let picks = put
        && unsafe { same(base, PICK, &PICK_START) }
        && {
            PICK_REAL.store(base + PICK, Release);
            unsafe { retarget(base + PICK_CALL, base + PICK, pick as Pick as usize, room) }
        };
    PICKS.store(picks, Relaxed);
    if put {
        BASE.store(base, Release);
    }
    tracing::info!(known, put, at_once, picks, ?points, "the menus' mouse: in (VICTORY_MENU_MOUSE)");
    *lock(&POINTS) = points;
    *lock(&START) = Some(Instant::now());
    put
}

/// Whether the window's pointer is the menus' now: one of the title's menus
/// is shown (the map's mouse is `mapmouse`'s, asked first).
pub(crate) fn wants_cursor() -> bool {
    BASE.load(Relaxed) != 0 && crate::keyboard::mode() == crate::keyboard::Mode::On && crate::keyboard::menu_shown()
}

/// The window's mouse messages while [`wants_cursor`] (its thread).
pub(crate) fn on_message(hwnd: windows_sys::Win32::Foundation::HWND, message: u32, wparam: usize, lparam: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    let at = || {
        let (x, y) = ((lparam & 0xffff) as i16 as i32, ((lparam >> 16) & 0xffff) as i16 as i32);
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        // SAFETY: a plain query on a live window.
        if unsafe { wm::GetClientRect(hwnd, &mut rect) } == 0 {
            return None;
        }
        screen_point([x as f32, y as f32], [(rect.right - rect.left) as f32, (rect.bottom - rect.top) as f32])
    };
    // A key being chosen (Settings > Mapeamento de teclas): a button of the
    // mouse becomes the row's, and is no click.
    if crate::keyboard::keymap::capturing().is_some() {
        let button = match message {
            wm::WM_LBUTTONDOWN => 0x01,
            wm::WM_RBUTTONDOWN => 0x02,
            wm::WM_MBUTTONDOWN => 0x04,
            wm::WM_XBUTTONDOWN => if (wparam >> 16) & 0xffff == 2 { 0x06 } else { 0x05 },
            _ => 0,
        };
        if button != 0 {
            if crate::keyboard::keymap::pressed_mouse(button) {
                crate::game_menu::keys_layout_changed();
            }
            return;
        }
    }
    match message {
        wm::WM_MOUSEMOVE => {
            if let Some(p) = at() {
                point_at(p);
            }
        }
        wm::WM_LBUTTONDOWN => {
            if let Some(p) = at() {
                point_at(p);
            }
            CLICKS.fetch_add(1, Relaxed);
        }
        wm::WM_RBUTTONDOWN => {
            BACKS.fetch_add(1, Relaxed);
        }
        wm::WM_MOUSEWHEEL => {
            let delta = i32::from((wparam >> 16) as u16 as i16) + WHEEL_REST.swap(0, Relaxed);
            let notches = delta / 120;
            WHEEL_REST.store(delta - notches * 120, Relaxed);
            WHEEL.fetch_add(notches, Relaxed);
        }
        _ => {}
    }
}

/// A point of the window's (pixels, its size) on the screen of 3840 by
/// 2160 the menus are laid out on, which the title fits in it whole and
/// centred.
fn screen_point(p: [f32; 2], window: [f32; 2]) -> Option<[f32; 2]> {
    if window[0] <= 0.0 || window[1] <= 0.0 {
        return None;
    }
    let scale = (window[0] / 3840.0).min(window[1] / 2160.0);
    let left = (window[0] - 3840.0 * scale) * 0.5;
    let top = (window[1] - 2160.0 * scale) * 0.5;
    Some([(p[0] - left) / scale, (p[1] - top) / scale])
}

/// The pointer moved to `p` (a move under 2 of its pixels is none).
fn point_at(p: [f32; 2]) {
    let (x, y) = (f32::from_bits(AT_X.load(Relaxed)), f32::from_bits(AT_Y.load(Relaxed)));
    if (x - p[0]).abs() >= 2.0 || (y - p[1]).abs() >= 2.0 {
        AT_X.store(p[0].to_bits(), Relaxed);
        AT_Y.store(p[1].to_bits(), Relaxed);
        MOVES.fetch_add(1, Release);
    }
}

/// The key the mouse holds down now, if one: the input's poll adds it to the
/// host's (on its own thread, each poll).
pub(crate) fn virtual_key() -> Option<u8> {
    if !TAPPING.load(Relaxed) {
        return None;
    }
    let now = Instant::now();
    let mut taps = lock(&TAPS);
    if let Some((vk, since)) = taps.down {
        if now - since < HOLD {
            return Some(vk);
        }
        taps.down = None;
        taps.free_at = Some(now + GAP);
    }
    if taps.free_at.is_some_and(|t| now < t) {
        return None;
    }
    taps.free_at = None;
    match taps.queue.pop_front() {
        Some(vk) => {
            taps.down = Some((vk, now));
            Some(vk)
        }
        None => {
            TAPPING.store(false, Relaxed);
            None
        }
    }
}

/// Puts keys to press after those waiting.
fn press(keys: &[u8]) {
    if keys.is_empty() {
        return;
    }
    lock(&TAPS).queue.extend(keys);
    TAPPING.store(true, Relaxed);
}

/// The update of the screens, each frame, on the interface's thread: the
/// mouse's part first, then the title's own update.
unsafe extern "system" fn frame(manager: usize) -> u64 {
    let base = BASE.load(Acquire);
    test_point();
    if crate::keyboard::menu_shown() && !crate::mapmouse::is_map_active() {
        // SAFETY: the title's manager, as its update hands it, on its thread.
        unsafe { play(base, manager) };
    } else {
        CLICKS.store(0, Relaxed);
        BACKS.store(0, Relaxed);
        WHEEL.store(0, Relaxed);
        let mut seek = lock(&SEEK);
        *seek = Seek { moves: MOVES.load(Acquire), told: seek.told, ..Seek::none() };
    }
    // SAFETY: the title's own function, as it was called.
    unsafe { std::mem::transmute::<usize, Frame>(base + FRAME)(manager) }
}

/// A point of the test due now, put as the window's pointer would.
fn test_point() {
    let Some(start) = *lock(&START) else { return };
    let points = lock(&POINTS);
    let next = NEXT.load(Relaxed);
    let Some((at, x, y, what)) = points.get(next) else { return };
    if start.elapsed().as_secs_f32() < *at {
        return;
    }
    NEXT.store(next + 1, Relaxed);
    point_at([*x, *y]);
    match what.as_str() {
        "click" => drop(CLICKS.fetch_add(1, Relaxed)),
        "back" => drop(BACKS.fetch_add(1, Relaxed)),
        "up" => drop(WHEEL.fetch_add(1, Relaxed)),
        "down" => drop(WHEEL.fetch_sub(1, Relaxed)),
        "look" => LOOK_ASKED.store(true, Relaxed),
        _ => {}
    }
    tracing::info!(x, y, %what, "the menus' mouse: a test point");
}

/// A list of a menu shown: its rows' boxes, the focused one's place among
/// them, the box the rows are seen in.
#[derive(Debug)]
struct List {
    rows: Vec<[f32; 4]>,
    focused: Option<usize>,
    seen_in: [f32; 4],
    /// Side by side (tabs: a click goes there, the pointer alone does not).
    across: bool,
    /// The rows' elements (for [`look`]).
    elements: Vec<usize>,
    /// The holder of the rows' focus, when the list was found by it.
    holder: Option<usize>,
}

/// The mouse's part of a frame: a back and the wheel press their keys; a
/// move of the pointer (or a click) steps the focus toward the row under it,
/// one key at a time, each looked at once the title moved; a click on the
/// focused row presses Enter.
///
/// # Safety
/// On the interface's thread, from the screens' update, `manager` as the
/// title hands it.
unsafe fn play(base: usize, manager: usize) {
    if BACKS.swap(0, Relaxed) > 0 {
        press(&[VK_BACK]);
    }
    let wheel = WHEEL.swap(0, Relaxed);
    if wheel != 0 {
        let key = if wheel > 0 { VK_UP } else { VK_DOWN };
        press(&vec![key; wheel.unsigned_abs().min(6) as usize]);
    }
    let mut seek = lock(&SEEK);
    if CLICKS.swap(0, Relaxed) > 0 {
        seek.click = true;
    }
    let moves = MOVES.load(Acquire);
    if moves == seek.moves && !seek.click && seek.target.is_none() {
        return;
    }
    if TAPPING.load(Relaxed) || seek.settle.is_some_and(|(t, wait)| t.elapsed() < wait) {
        return;
    }
    {
        let mut looked = lock(&LOOKED);
        if !seek.click && seek.target.is_none() && looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
            return;
        }
        *looked = Some(Instant::now());
    }
    let told = seek.told;
    let say = told < 300;
    let done = |seek: &mut Seek, told: u32| *seek = Seek { moves, told, ..Seek::none() };
    let pointer = [f32::from_bits(AT_X.load(Relaxed)), f32::from_bits(AT_Y.load(Relaxed))];
    let started = Instant::now();
    // SAFETY: by the caller.
    let lists = unsafe { lists(base, manager) };
    let looked = started.elapsed();
    if LOOK_ASKED.swap(false, Relaxed) {
        look(&lists, pointer);
    }
    let under = lists.iter().find_map(|l| {
        let h = l.rows.iter().position(|&r| inside(r, pointer) && inside(l.seen_in, pointer))?;
        Some((l, h))
    });
    let Some((list, hovered)) = under.filter(|(l, _)| !l.across || seek.click) else {
        // Nothing under the pointer: a click there does nothing.
        if say && (seek.click || seek.target.is_some()) {
            tracing::info!(?pointer, lists = lists.len(), ?looked, "the menus' mouse: no row under the pointer");
            return done(&mut *seek, told + 1);
        }
        return done(&mut *seek, told);
    };
    let aim = [list.rows[hovered][0], list.rows[hovered][1]];
    if seek.target != Some(aim) {
        seek.target = Some(aim);
        seek.steps = 0;
        seek.way = 0;
        seek.focus = None;
        seek.at_once = false;
    }
    let Some(focused) = list.focused else {
        if say {
            tracing::info!(?pointer, hovered, "the menus' mouse: a list whose focus is not known");
        }
        return done(&mut *seek, told + 1);
    };
    let focus_at = [list.rows[focused][0], list.rows[focused][1]];
    if focused == hovered {
        if seek.click && !list.across {
            // On a choice's arrows (`< 1/3 >`), the arrow's key; else Enter.
            let key = match arrows(list.elements[hovered]) {
                Some((left, _)) if inside(grown(left, 16.0), pointer) => VK_LEFT,
                Some((_, right)) if inside(grown(right, 16.0), pointer) => VK_RIGHT,
                _ => VK_ENTER,
            };
            press(&[key]);
        }
        if say && (seek.click || seek.steps > 0 || (seek.at_once && AT_ONCE_TOLD.load(Relaxed) < 120)) {
            tracing::info!(hovered, steps = seek.steps, at_once = seek.at_once, click = seek.click, ?looked, "the menus' mouse: the row under the pointer is focused");
            return done(&mut *seek, told + 1);
        }
        return done(&mut *seek, told);
    }
    // The row focused at once by the title's own focus, as a PC's game
    // has it; the arrows below only where that did not take.
    if !seek.at_once {
        seek.at_once = true;
        // SAFETY: by the caller (the interface's thread, as the title's own
        // arrows focus).
        if unsafe { focus_at_once(base, list.elements[hovered], list.holder, hovered, focused) } {
            seek.settle = Some((Instant::now(), if list.across { SETTLE_TAB } else { SETTLE }));
            return;
        }
    }
    let way = match (list.across, list.rows[hovered][1] > list.rows[focused][1], list.rows[hovered][0] > list.rows[focused][0]) {
        (false, true, _) => VK_DOWN,
        (false, false, _) => VK_UP,
        (true, _, true) => KEY_E,
        (true, _, false) => KEY_Q,
    };
    // A step that moved nothing, one back over the way come (a row the
    // focus skips), or too many: the row is not to be reached.
    if seek.focus == Some(focus_at) || (seek.way != 0 && seek.way != way) || seek.steps >= MOST_STEPS {
        if say {
            tracing::info!(hovered, focused, steps = seek.steps, "the menus' mouse: the row under the pointer is not reached");
        }
        return done(&mut *seek, told + 1);
    }
    if say && seek.steps == 0 {
        seek.told += 1;
        tracing::info!(hovered, focused, rows = list.rows.len(), ?looked, "the menus' mouse: stepping toward the row under the pointer");
    }
    // The pause menu's lists: the title's own step, the row it finds the one
    // under the pointer ([`pick`]): one press, and the row is focused.
    if list.holder.is_none() && PICKS.load(Relaxed) {
        *lock(&WANT) = Some(Want { rows: list.elements.clone(), to: list.elements[hovered], at: Instant::now() });
    }
    press(&[way]);
    seek.steps += 1;
    seek.way = way;
    seek.focus = Some(focus_at);
    seek.settle = Some((Instant::now(), if list.across { SETTLE_TAB } else { SETTLE }));
}

/// The holder of an element's focus, as the title reads it (`+0x2A32210`):
/// the element's slot of it when it is the title's plain one (`element +
/// 0x180`), a holder of the known class.
fn holder_of(base: usize, element: usize) -> Option<usize> {
    let table = read::<usize>(element)?;
    if read::<usize>(table + HOLDER_SLOT * 8)? != base + HOLDER_GIVES {
        return None;
    }
    let holder = read::<usize>(element + HOLDER_AT)?;
    (holder != 0 && readable(holder) && word::<usize>(holder).wrapping_sub(base) == HOLDER).then_some(holder)
}

/// The most elements gone up from a row to find its holder.
const MOST_ABOVE: usize = 16;

/// The holder of a row's focus, going up from it: the first above (or the
/// row) whose slot gives one ([`holder_of`]: the title reads a list's, its
/// rows keep none, 11/12 run 2A3B), or that is one.
fn holder_above(base: usize, element: usize) -> Option<usize> {
    let mut at = element;
    for _ in 0..MOST_ABOVE {
        if at == 0 || !readable(at) {
            return None;
        }
        if let Some(holder) = holder_of(base, at) {
            return Some(holder);
        }
        if at != element && word::<usize>(at).wrapping_sub(base) == HOLDER {
            return Some(at);
        }
        at = word::<usize>(at + PARENT);
    }
    None
}

/// Diagnostics: the elements above a row whose holder is not found, each
/// its class, whether its slot is the title's plain one, what it keeps
/// there and that one's class.
fn told_above(base: usize, element: usize) -> String {
    let mut all = Vec::new();
    let mut at = element;
    for d in 0..MOST_ABOVE {
        if at == 0 || !readable(at) {
            break;
        }
        let table = word::<usize>(at);
        let plain = read::<usize>(table + HOLDER_SLOT * 8) == Some(base + HOLDER_GIVES);
        let kept = word::<usize>(at + HOLDER_AT);
        let kept_class = read::<usize>(kept).map_or(0, |c| c.wrapping_sub(base));
        all.push(format!("{d}:{:#x}:{}:{kept:#x}:{kept_class:#x}", table.wrapping_sub(base), u8::from(plain)));
        at = word::<usize>(at + PARENT);
    }
    all.join(" ")
}

/// Focuses `element` (the row `hovered` of a list whose `focused` one is
/// another) at once, by its holder (`known`, the list's, or the one above
/// it), as the title's own arrows do. Whether it was asked of the title
/// (whether it took is seen at the next look).
///
/// # Safety
/// On the interface's thread, from the screens' update.
unsafe fn focus_at_once(base: usize, element: usize, known: Option<usize>, hovered: usize, focused: usize) -> bool {
    let say = AT_ONCE_TOLD.load(Relaxed) < 120;
    if !AT_ONCE.load(Relaxed) {
        return false;
    }
    let holder = known
        .filter(|&h| readable(h) && word::<usize>(h).wrapping_sub(base) == HOLDER)
        .or_else(|| holder_above(base, element));
    let Some(holder) = holder else {
        if say {
            AT_ONCE_TOLD.fetch_add(1, Relaxed);
            tracing::info!(hovered, focused, element = format!("{element:#x}"), above = %told_above(base, element), "the menus' mouse: a row whose focus the title keeps otherwise (the arrows)");
        }
        return false;
    };
    // SAFETY: the title's own focusing, on its thread, of a shown element of
    // the holder's (the holder checked of its class, the element live).
    let took = unsafe { std::mem::transmute::<usize, Focus>(base + FOCUS)(holder, element, 0) } & 0xff;
    if say {
        AT_ONCE_TOLD.fetch_add(1, Relaxed);
        tracing::info!(hovered, focused, took, holder = format!("{holder:#x}"), "the menus' mouse: a row focused at once (the title's own focus)");
    }
    true
}

/// The title's search for the element a step of the pause menu leads to
/// (its call at [`PICK_CALL`]): the title's own, then, when [`play`] asked
/// for it a moment ago, the row under the pointer in place of the one found
/// (as deep in it as the found one is in its row, [`same_place`]).
///
/// # Safety
/// As the title calls its own search: `out` is its place for what it finds,
/// the element first.
unsafe extern "system" fn pick(a: usize, out: usize, c: usize, d: usize) -> usize {
    // SAFETY: the title's own search, with what it was given.
    let r = unsafe { std::mem::transmute::<usize, Pick>(PICK_REAL.load(Acquire))(a, out, c, d) };
    let Some(want) = lock(&WANT).take() else {
        return r;
    };
    if want.at.elapsed() > WANT_FOR {
        return r;
    }
    let found = read::<usize>(out).unwrap_or(0);
    let put = (found != 0)
        .then(|| want.rows.iter().find_map(|&row| same_place(found, row, want.to)))
        .flatten()
        .filter(|&e| e != found && readable(e));
    if let Some(e) = put {
        // SAFETY: the title's own place for what it found (its stack), read
        // just above.
        unsafe { std::ptr::write_unaligned(out as *mut usize, e) };
    }
    if PICKED_TOLD.fetch_add(1, Relaxed) < 120 {
        let rest = read::<[u32; 4]>(out + 8).unwrap_or_default();
        tracing::info!(
            found = format!("{found:#x}"),
            put = format!("{:#x}", put.unwrap_or(0)),
            to = format!("{:#x}", want.to),
            ?rest,
            "the menus' mouse: a pause step's row (the one under the pointer in place of the next)"
        );
    }
    r
}

/// The element at `found`'s place, `from` (one of a list's rows) taken in
/// `to` (another of its rows): `found` being `from` or in it, the one as
/// deep in `to` by the same children; `from` being in `found`, the one as
/// far above `to`.
fn same_place(found: usize, from: usize, to: usize) -> Option<usize> {
    let mut way = Vec::new();
    let mut at = found;
    for _ in 0..=MOST_DOWN {
        if at == from {
            let mut e = to;
            for &i in way.iter().rev() {
                e = *kids_of(e, 0).get(i)?;
            }
            return Some(e);
        }
        let Some(parent) = read::<usize>(at + PARENT).filter(|&p| p != 0) else { break };
        let Some(i) = kids_of(parent, 0).iter().position(|&k| k == at) else { break };
        way.push(i);
        at = parent;
    }
    let (mut at, mut e) = (from, to);
    for _ in 0..MOST_DOWN {
        at = read::<usize>(at + PARENT).filter(|&p| p != 0)?;
        e = read::<usize>(e + PARENT).filter(|&p| p != 0)?;
        if at == found {
            return (e != found).then_some(e);
        }
    }
    None
}

/// The arrows of a row's choice (`< 1/3 >`), left and right: two buttons of
/// 64 by 64 of one holder, side by side (run T1: `+0x6310470` under a
/// `+0x631AD00`, the left at x 864, the right at 944).
fn arrows(row: usize) -> Option<([f32; 4], [f32; 4])> {
    let mut under = vec![(row, 0usize)];
    let mut looked = 0;
    while let Some((e, d)) = under.pop() {
        looked += 1;
        if looked > 200 || d > 6 {
            continue;
        }
        let kids = kids_of(e, d);
        let buttons: Vec<[f32; 4]> = kids.iter().map(|&k| rect(k)).filter(|r| r[2] == 64.0 && r[3] == 64.0).collect();
        if let [a, b] = buttons[..]
            && (a[1] - b[1]).abs() <= 1.0
            && (a[0] - b[0]).abs() >= 32.0
        {
            return Some(if a[0] < b[0] { (a, b) } else { (b, a) });
        }
        under.extend(kids.into_iter().map(|k| (k, d + 1)));
    }
    None
}

/// A box grown by `by` on each side.
fn grown(r: [f32; 4], by: f32) -> [f32; 4] {
    [r[0] - by, r[1] - by, r[2] + 2.0 * by, r[3] + 2.0 * by]
}

/// A look asked for by the test (`look`).
static LOOK_ASKED: AtomicBool = AtomicBool::new(false);

/// Diagnostics: the lists found, and the tree of the row under the pointer
/// (its elements' class, box, id and look).
fn look(lists: &[List], pointer: [f32; 2]) {
    let base = BASE.load(Relaxed);
    for (n, l) in lists.iter().enumerate() {
        tracing::info!(n, rows = l.rows.len(), focused = ?l.focused, across = l.across, seen_in = ?l.seen_in, first = ?l.rows.first(), last = ?l.rows.last(), "the menus' mouse: a list found");
        let Some(h) = l.rows.iter().position(|&r| inside(r, pointer)) else { continue };
        let mut all = Vec::new();
        let mut under = vec![(l.elements[h], 0usize)];
        while let Some((e, d)) = under.pop() {
            if all.len() >= 60 || !readable(e) {
                continue;
            }
            all.push(format!(
                "{d}:{:#x}:{:?}:{:#x}:{:#x}",
                word::<usize>(e).wrapping_sub(base),
                rect(e),
                word::<u32>(e + ROW_ID),
                word::<u32>(e + LOOK)
            ));
            under.extend(kids_of(e, d).into_iter().map(|k| (k, d + 1)));
        }
        tracing::info!(n, row = h, tree = %all.join(" "), "the menus' mouse: the row under the pointer, its tree");
    }
}

/// Called by the manager's walk with each scene: kept.
unsafe extern "system" fn visited(storage: *mut Visit, scene: usize) -> u64 {
    // SAFETY: our own callable, whose storage holds our list, for this walk.
    unsafe { (*(*storage).scenes).push(scene) };
    0
}

/// The lists of the menus shown: the holders' (the Settings') first, then
/// the pause menu's.
///
/// # Safety
/// As [`play`].
unsafe fn lists(base: usize, manager: usize) -> Vec<List> {
    let mut scenes: Vec<usize> = Vec::new();
    let mut visit = Visit {
        scenes: &mut scenes,
        rest: [0; 9],
        call: visited as unsafe extern "system" fn(*mut Visit, usize) -> u64 as usize,
        keeper: base + KEEPER,
        end: base + NOTHING,
    };
    // SAFETY: the title's walk of its scenes, with a callable laid out as its
    // own, on the thread that updates them.
    unsafe { std::mem::transmute::<usize, WalkScenes>(base + WALK_SCENES)(manager + SCENES, &mut visit) };
    let mut held = Vec::new();
    let mut pause = Vec::new();
    for &scene in &scenes {
        let mut stack = vec![(scene + ROOT, 0usize)];
        let mut seen = 0;
        while let Some((element, depth)) = stack.pop() {
            seen += 1;
            if seen > MOST || !readable(element) {
                continue;
            }
            let kids = kids_of(element, depth);
            stack.extend(kids.iter().map(|&k| (k, depth + 1)));
            let class = word::<usize>(element).wrapping_sub(base);
            if class == HOLDER {
                if let Some(list) = held_list(element) {
                    held.push(list);
                }
            } else if let Some(list) = pause_list(&kids)
                && shown(element)
            {
                pause.push(list);
            }
        }
    }
    held.extend(pause);
    held
}

/// A holder's list, if it is shown and holds a focus: the focused element's
/// row and its fellows, when they are laid out one under the other.
fn held_list(holder: usize) -> Option<List> {
    let len = word::<u64>(holder + PATH_LEN);
    if len == 0 || len > 48 || !shown(holder) {
        return None;
    }
    let last = read::<u32>(word::<usize>(holder + PATH) + (len as usize - 1) * 4)?;
    let mut under = vec![(holder, 0usize)];
    let mut looked = 0;
    let mut focused = None;
    while let Some((e, d)) = under.pop() {
        looked += 1;
        if looked > MOST_UNDER || !readable(e) {
            continue;
        }
        if e != holder && word::<u32>(e + ROW_ID) == last {
            focused = Some(e);
            break;
        }
        under.extend(kids_of(e, d).into_iter().map(|k| (k, d + 1)));
    }
    let focused = focused?;
    let fellows = kids_of(word::<usize>(focused + PARENT), 0);
    let rows: Vec<[f32; 4]> = fellows.iter().map(|&k| rect(k)).collect();
    let at = fellows.iter().position(|&k| k == focused)?;
    // Rows one under the other, or tabs side by side.
    let [x, y, ..] = rows[at];
    let across = rows.iter().all(|r| (r[1] - y).abs() <= 1.0);
    if rows.len() < 2 || !(across || rows.iter().all(|r| (r[0] - x).abs() <= 1.0)) {
        return None;
    }
    Some(List { rows, focused: Some(at), seen_in: rect(holder), across, elements: fellows, holder: Some(holder) })
}

/// A list like the pause menu's: three rows or more, of 960 by 128, each a
/// background first; the focused row is the one whose background's look
/// is not the others'.
fn pause_list(kids: &[usize]) -> Option<List> {
    if kids.len() < 3 {
        return None;
    }
    let fits = |r: &[f32; 4]| r[2] == 960.0 && r[3] == 128.0;
    let rows: Vec<[f32; 4]> = kids.iter().map(|&k| rect(k)).collect();
    if rows.iter().filter(|r| fits(r)).count() < 3 {
        return None;
    }
    // Only the rows laid out (the list keeps one more, of no size).
    let looks: Vec<Option<u32>> = kids
        .iter()
        .zip(&rows)
        .map(|(&k, r)| {
            let first = kids_of(k, 0).first().copied().filter(|_| fits(r))?;
            readable(first).then(|| word::<u32>(first + LOOK))
        })
        .collect();
    // The focused row: the one look not like the others, or, where the row
    // the focus left keeps a look of its own a while (two odd ones, 11/12
    // run 3F0A), the one with the focused look last seen.
    let odd = odd_one(&looks);
    if let Some(look) = odd.and_then(|i| looks[i]) {
        FOCUS_LOOK.store(look, Relaxed);
    }
    let focused = odd.or_else(|| only_with(&looks, FOCUS_LOOK.load(Relaxed)));
    if focused.is_none() {
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 5 {
            let looks: Vec<String> = looks.iter().map(|l| l.map_or("-".into(), |v| format!("{v:#x}"))).collect();
            tracing::info!(?looks, ?rows, "the menus' mouse: a list like the pause menu's, its looks");
        }
    }
    Some(List { focused, rows, seen_in: [0.0, 0.0, 3840.0, 2160.0], across: false, elements: kids.to_vec(), holder: None })
}

/// The look of a pause-like list's focused row, as last seen the odd one
/// ([`odd_one`]; none yet: 0).
static FOCUS_LOOK: AtomicU32 = AtomicU32::new(0);

/// The place of the one value that is `value` (none where no one or more
/// than one is, or `value` is 0).
fn only_with(values: &[Option<u32>], value: u32) -> Option<usize> {
    let mut with = values.iter().enumerate().filter(|&(_, v)| value != 0 && *v == Some(value)).map(|(i, _)| i);
    let first = with.next()?;
    with.next().is_none().then_some(first)
}

/// The place of the one value not like the others (all of the others
/// alike, at least two of them).
fn odd_one(values: &[Option<u32>]) -> Option<usize> {
    let known: Vec<(usize, u32)> = values.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
    if known.len() < 3 {
        return None;
    }
    let once = |v: u32| known.iter().filter(|&&(_, w)| w == v).count() == 1;
    let odd: Vec<usize> = known.iter().filter(|&&(_, v)| once(v)).map(|&(i, _)| i).collect();
    let mut rest = known.iter().filter(|&&(_, v)| !once(v)).map(|&(_, v)| v);
    let first = rest.next();
    (odd.len() == 1 && first.is_some() && rest.all(|v| Some(v) == first)).then(|| odd[0])
}

/// A field read by the process's own guarded copy: none where nothing is
/// mapped (a hidden element may keep lists that are gone).
fn read<T: Copy>(at: usize) -> Option<T> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let mut got = 0;
    // SAFETY: copies into our own value; the source is checked by the call.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, value.as_mut_ptr().cast(), size_of::<T>(), &mut got) };
    // SAFETY: filled whole when the call says so.
    (ok != 0 && got == size_of::<T>()).then(|| unsafe { value.assume_init() })
}

/// Whether an element's fields can be read (its block, to its children's
/// list and a little past).
fn readable(element: usize) -> bool {
    element != 0 && read::<[u8; 0x180]>(element).is_some()
}

fn word<T: Copy>(at: usize) -> T {
    // SAFETY: fields of the title's live elements, checked `readable`
    // first, read on the interface's thread as the title reads them.
    unsafe { std::ptr::read_unaligned(at as *const T) }
}

/// An element's children (none past 40 deep).
fn kids_of(element: usize, depth: usize) -> Vec<usize> {
    if !readable(element) {
        return Vec::new();
    }
    let count = word::<u32>(element + KIDS_COUNT) as usize;
    let list = word::<usize>(element + KIDS);
    let mut kids = Vec::new();
    if list != 0 && count < 4096 && depth < 40 {
        for i in 0..count {
            if let Some(kid) = read::<usize>(list + i * 8)
                && kid != 0
                && read::<usize>(kid + PARENT) == Some(element)
            {
                kids.push(kid);
            }
        }
    }
    kids
}

/// Whether an element is shown, by its own marks.
fn marked_shown(element: usize) -> bool {
    word::<u32>(element + SHOWN_FLAGS) & 0x400 == 0 && word::<u8>(element + SHOWN_A) == 1 && word::<u8>(element + SHOWN_B) == 1
}

/// Whether an element and all above it are shown.
fn shown(element: usize) -> bool {
    let mut at = element;
    for _ in 0..64 {
        if at == 0 {
            return true;
        }
        if !readable(at) || !marked_shown(at) {
            return false;
        }
        at = word::<usize>(at + PARENT);
    }
    false
}

/// An element's box: x, y, width, height.
fn rect(element: usize) -> [f32; 4] {
    if !readable(element) {
        return [0.0; 4];
    }
    let [w, h]: [f32; 2] = word(element + SIZE);
    let [x, y]: [f32; 2] = word(element + PLACE);
    [x, y, w, h]
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_read() {
        assert_eq!(
            parse("100:400,500/ 104.5:1,2:Click;bad"),
            vec![(100.0, 400.0, 500.0, String::new()), (104.5, 1.0, 2.0, "click".into())]
        );
    }

    #[test]
    fn a_box_holds_its_inside() {
        let r = [96.0, 320.0, 960.0, 131.0];
        assert!(inside(r, [100.0, 330.0]));
        assert!(!inside(r, [100.0, 451.0]));
    }

    #[test]
    fn an_elements_holder_is_read_from_its_slot() {
        let base = 0x1_4000_0000_usize;
        // The holder read from an element whose table's slot gives
        // `slot`, whose field there is the holder (or none), of `class`.
        let read_with = |slot: usize, class: usize, has: bool| {
            let mut table = [0usize; 24];
            table[HOLDER_SLOT] = base + slot;
            let mut holder = [0usize; 0x60];
            holder[0] = base + class;
            let mut element = [0usize; 0x40];
            element[0] = table.as_ptr() as usize;
            element[HOLDER_AT / 8] = if has { holder.as_ptr() as usize } else { 0 };
            let found = holder_of(base, element.as_ptr() as usize);
            found.map(|h| h == holder.as_ptr() as usize)
        };
        assert_eq!(read_with(HOLDER_GIVES, HOLDER, true), Some(true));
        // Another class's slot, another holder's class, or none: no holder.
        assert_eq!(read_with(0x10, HOLDER, true), None);
        assert_eq!(read_with(HOLDER_GIVES, 0x20, true), None);
        assert_eq!(read_with(HOLDER_GIVES, HOLDER, false), None);
    }

    #[test]
    fn a_rows_holder_is_the_one_its_list_keeps() {
        let base = 0x1_4000_0000_usize;
        let mut plain = [0usize; 24];
        plain[HOLDER_SLOT] = base + HOLDER_GIVES;
        let mut other = [0usize; 24];
        other[HOLDER_SLOT] = base + 0x10;
        let mut holder = [0usize; 0x60];
        holder[0] = base + HOLDER;
        // The list keeps the holder; its row keeps none.
        let mut list = [0usize; 0x40];
        list[0] = plain.as_ptr() as usize;
        list[HOLDER_AT / 8] = holder.as_ptr() as usize;
        let mut row = [0usize; 0x40];
        row[0] = other.as_ptr() as usize;
        row[PARENT / 8] = list.as_ptr() as usize;
        assert_eq!(holder_above(base, row.as_ptr() as usize), Some(holder.as_ptr() as usize));
        // Nothing kept above: none (the walk ends at no parent).
        let mut lone = [0usize; 0x40];
        lone[0] = other.as_ptr() as usize;
        assert_eq!(holder_above(base, lone.as_ptr() as usize), None);
    }

    #[test]
    fn the_found_place_is_taken_in_the_row_under_the_pointer() {
        // An element of 0x200 bytes: its parent, children's count and list.
        fn element(parent: usize) -> Box<[usize; 0x40]> {
            let mut e = Box::new([0usize; 0x40]);
            e[PARENT / 8] = parent;
            e
        }
        fn adopt(parent: &mut [usize; 0x40], kids: &[usize]) -> Box<[usize]> {
            let list: Box<[usize]> = kids.into();
            // (the count a u32 at +0x16C: the word's upper half)
            parent[KIDS_COUNT / 8] = kids.len() << 32;
            parent[KIDS / 8] = list.as_ptr() as usize;
            list
        }
        let mut list = element(0);
        let at = |e: &[usize; 0x40]| e.as_ptr() as usize;
        let mut rows = [element(at(&list)), element(at(&list))];
        let _rows = adopt(&mut list, &[at(&rows[0]), at(&rows[1])]);
        let insides: Vec<[Box<[usize; 0x40]>; 2]> =
            rows.iter().map(|r| [element(at(r)), element(at(r))]).collect();
        let _a = adopt(&mut rows[0], &[at(&insides[0][0]), at(&insides[0][1])]);
        let _b = adopt(&mut rows[1], &[at(&insides[1][0]), at(&insides[1][1])]);
        let (r0, r1) = (at(&rows[0]), at(&rows[1]));
        // The row found: the row under the pointer.
        assert_eq!(same_place(r0, r0, r1), Some(r1));
        // Its second child found: the other row's second child.
        assert_eq!(same_place(at(&insides[0][1]), r0, r1), Some(at(&insides[1][1])));
        // A row found that its row's child is in: as far above the other.
        assert_eq!(same_place(r0, at(&insides[0][0]), at(&insides[1][0])), Some(r1));
        // The list itself (above both): nothing of the other's.
        assert_eq!(same_place(at(&list), r0, r1), None);
        // Something else: none.
        let lone = element(0);
        assert_eq!(same_place(at(&lone), r0, r1), None);
    }

    #[test]
    fn the_focused_row_is_known_by_its_look_where_two_are_odd() {
        let (plain, left, lit) = (Some(0xd3fe_fb4b), Some(0x5085_9a29), Some(0x4f96_f920));
        let looks = [left, plain, lit, plain, plain, plain, None];
        assert_eq!(odd_one(&looks), None);
        assert_eq!(only_with(&looks, 0x4f96_f920), Some(2));
        assert_eq!(only_with(&looks, 0), None);
        assert_eq!(only_with(&[lit, plain, lit], 0x4f96_f920), None);
        assert_eq!(only_with(&[plain, plain, plain], 0x4f96_f920), None);
    }

    #[test]
    fn a_box_grows_on_each_side() {
        assert_eq!(grown([864.0, 512.0, 64.0, 64.0], 16.0), [848.0, 496.0, 96.0, 96.0]);
    }

    #[test]
    fn the_odd_one_is_found() {
        let (a, b) = (Some(0xd3fe_fb4b), Some(0x4f96_f920));
        assert_eq!(odd_one(&[a, a, b, a, a]), Some(2));
        assert_eq!(odd_one(&[b, a, a]), Some(0));
        assert_eq!(odd_one(&[a, a, a]), None);
        assert_eq!(odd_one(&[a, b, Some(7), a]), None);
        assert_eq!(odd_one(&[a, b]), None);
        assert_eq!(odd_one(&[None, a, b, a]), Some(2));
    }

    #[test]
    fn the_window_maps_to_the_menus_screen() {
        assert_eq!(screen_point([960.0, 540.0], [1920.0, 1080.0]), Some([1920.0, 1080.0]));
        assert_eq!(screen_point([0.0, 0.0], [1920.0, 1080.0]), Some([0.0, 0.0]));
        // A wider window: bars at the sides.
        assert_eq!(screen_point([280.0, 0.0], [2480.0, 1080.0]), Some([0.0, 0.0]));
        assert_eq!(screen_point([1.0, 1.0], [0.0, 1080.0]), None);
    }
}
