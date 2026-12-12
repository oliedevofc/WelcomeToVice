//! The title's own mouse items in Settings > Controle
//! (`VICTORY_GAME_MENU_MOUSE`).
//!
//! The console build defines four sliders for the mouse on the page of look
//! and aim sensitivity: look horizontal and vertical, aim horizontal and
//! vertical ("Sensibilidade de visão horizontal (mouse)", ...), each with the
//! requirement "Requer um mouse". The build never asks GameInput for a mouse,
//! so their condition never holds and the page leaves them out: the slider's
//! state (`+0x23A36D0`, method [8] of its class `+0x61CAD60`, kept at
//! item `+0x38`) is 2, hidden. The state comes from the item's condition
//! attribute, four bytes `{a, b, c, d}`: shown while the settings manager's
//! answer for `c` is `d`, enabled while its answer for `a` is `b`. The
//! page's first set is shown for `{0, 0, 5, 0}` and its mouse items for
//! `{0, 0, 5, 1}` (condition 5, 0 on this build: the mouse); the second set
//! has `{0, 0, 29, 1}` and stays hidden.
//!
//! An item built from one of them in the page's first set (its value at
//! `+0x1A0..+0x1AC` of the settings block; the second set, `+0x1E0..`,
//! stays as the title has it) gets a copy of the slider's class whose [8]
//! calls the title's and then makes the item shown and enabled (state 0).
//! The title keeps their values in its own settings, as it does for the
//! other items of the page; at every apply of the settings
//! ([`from_block`]) the four values become multipliers of the layer's mouse
//! look and aim, horizontal and vertical (`mouse::set_title_factors`).
//!
//! `VICTORY_GAME_MENU_MOUSE`: `1` always, `0` never; unset: when the layer's
//! mouse and keyboard are on (`LARP_CONTROLS` not `pad`).
//! `VICTORY_GAME_MENU_STATES=1` (diagnostics): the state of every slider is
//! logged once per item built, with its condition's four bytes and its
//! value, lowest and highest.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use super::{BASE, WORKING, open_settings, read_words};
use crate::modules::gameinput::mouse;

/// The slider's class and its method [8] (the item's state).
const SLIDER_CLASS: usize = 0x61C_AD60;
const SLIDER_STATE: usize = 0x23A_36D0;
const STATE_SLOT: usize = 8;
/// The title's code: methods of the class are in it.
const CODE: std::ops::Range<usize> = 0x1000..0x5F4_0966;
/// A word of the image's data: the hash of the condition attribute that [8]
/// looks up in the item's attributes.
const CONDITION_NAME: usize = 0x98C_BBA0;
/// The settings manager, whose method `+0xF8` answers a condition, and the
/// title's function that gives the context it is asked in.
const MANAGER: usize = 0xAAD_3CE0;
const CONTEXT: usize = 0x1F6_AAC0;
/// The four mouse items: the hash of the title's text that names each one
/// and the place of its value (an `i32`) in the settings block, first set.
/// Look horizontal, look vertical, aim horizontal, aim vertical.
pub(super) const MOUSE: [(u32, usize); 4] =
    [(0x1CEB_2258, 0x1A0), (0xA3E8_0DA6, 0x1A4), (0x28D0_6033, 0x1A8), (0x7CE2_D397, 0x1AC)];
/// The value the title gives them at first (its sliders go from 0 to 20),
/// which changes nothing: the motion is multiplied by `value / NEUTRAL`.
const NEUTRAL: i32 = 5;
/// The multiplier at 0 (not none: the camera still turns).
const SLOWEST: f32 = 0.1;

type State = unsafe extern "system" fn(usize) -> u8;
type Find = unsafe extern "system" fn(usize, u32) -> usize;
type Context = unsafe extern "system" fn() -> usize;
type Condition = unsafe extern "system" fn(usize, u8, usize) -> u8;

/// Our copy of the slider's class (its first method's place), once made.
static CLASS_COPY: AtomicUsize = AtomicUsize::new(0);
/// Items made shown, by place.
static FORCED: Mutex<Option<HashSet<usize>>> = Mutex::new(None);
/// Items whose state was logged (`VICTORY_GAME_MENU_STATES`).
static LOGGED: Mutex<Option<HashSet<usize>>> = Mutex::new(None);
/// The four values last taken from the settings.
static LAST: Mutex<Option<[i32; 4]>> = Mutex::new(None);

/// Whether the four items are shown and their values used.
pub(crate) fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| match std::env::var("VICTORY_GAME_MENU_MOUSE").ok().as_deref().map(str::trim) {
        Some("1") => true,
        Some("0") => false,
        _ => mouse::controls_mode() != mouse::ControlsMode::Pad,
    })
}

fn states() -> bool {
    static STATES: OnceLock<bool> = OnceLock::new();
    *STATES.get_or_init(|| super::on("VICTORY_GAME_MENU_STATES"))
}

/// The multiplier of the mouse's motion for a value of the title's slider.
pub(super) fn factor(value: i32) -> f32 {
    match value {
        0 => SLOWEST,
        1..=40 => value as f32 / NEUTRAL as f32,
        _ => 1.0,
    }
}

/// The copy of the slider's class with our [8], made the first time: the
/// word in front of the class (its locator) and its methods, as many as
/// follow it in the title's code. None if [8] is not the state we know.
fn class_copy(base: usize) -> Option<usize> {
    let have = CLASS_COPY.load(Ordering::Acquire);
    if have != 0 {
        return Some(have);
    }
    let class = base + SLIDER_CLASS;
    let code = base + CODE.start..base + CODE.end;
    let mut words = read_words::<usize>(class - 8, 1)?;
    for i in 0..64 {
        let w = *read_words::<usize>(class + 8 * i, 1)?.first()?;
        if !code.contains(&w) {
            break;
        }
        words.push(w);
    }
    if words.get(1 + STATE_SLOT) != Some(&(base + SLIDER_STATE)) {
        tracing::warn!("the title's Settings menu: the slider's class is not as we know it (the mouse items stay out)");
        return None;
    }
    words[1 + STATE_SLOT] = state as State as usize;
    let at = Box::leak(words.into_boxed_slice()).as_ptr() as usize + 8;
    CLASS_COPY.store(at, Ordering::Release);
    Some(at)
}

/// After the title built an item at `made` whose value is at `value`: one
/// of the four mouse items of the first set gets our copy of its class
/// (any slider, with `VICTORY_GAME_MENU_STATES`).
pub(super) fn built(base: usize, made: usize, value: usize) {
    let show = wanted();
    if made == 0 || !(show || states()) {
        return;
    }
    // The title builds items in memory it used for others: forget those.
    for set in [&FORCED, &LOGGED] {
        if let Some(s) = set.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            s.remove(&made);
        }
    }
    if read_words::<usize>(made, 1).as_deref() != Some(&[base + SLIDER_CLASS]) {
        return;
    }
    let Some(name) = read_words::<u32>(made + 0x1C, 1).map(|w| w[0]) else { return };
    let menu = open_settings().menu;
    let place = value.checked_sub(menu + WORKING);
    let ours = show && menu != 0 && MOUSE.iter().any(|&(n, at)| n == name && place == Some(at));
    if !ours && !states() {
        return;
    }
    let Some(copy) = class_copy(base) else { return };
    if ours {
        FORCED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(made);
    }
    // SAFETY: the item the title has just made, a slider (its first word is
    // the class, checked above); our copy has the same methods but [8].
    unsafe { (made as *mut usize).write_volatile(copy) };
}

/// In place of the slider's [8]: the title's state, and shown and enabled
/// (0) for the mouse items.
unsafe extern "system" fn state(item: usize) -> u8 {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the title's own method of this class, with its item.
    let shown = unsafe { std::mem::transmute::<usize, State>(base + SLIDER_STATE)(item) };
    let forced = FORCED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&item));
    if states() && LOGGED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(item) {
        log_state(base, item, forced);
    }
    if forced {
        // SAFETY: the item's state, a byte the method has just written.
        unsafe { ((item + 0x38) as *mut u8).write_volatile(0) };
        return 1;
    }
    shown
}

/// Logs an item's state, its condition (the attribute [8] looks up: four
/// bytes, and the manager's answers for the first and the third), and its
/// value, lowest and highest.
fn log_state(base: usize, item: usize, forced: bool) {
    let name = read_words::<u32>(item + 0x1C, 1).map_or(0, |w| w[0]);
    let state = read_words::<u8>(item + 0x38, 1).map_or(0xFF, |w| w[0]);
    let range = read_words::<i32>(item + 0x68, 3).unwrap_or_default();
    let condition = condition(base, item);
    tracing::info!(
        name = format_args!("{name:08x}"),
        state,
        forced,
        ?condition,
        value_lowest_highest = ?range,
        "the title's Settings menu: slider state"
    );
}

/// The item's condition, as [8] finds it: its four bytes and the manager's
/// answers for the first and the third byte. None for an item without one.
fn condition(base: usize, item: usize) -> Option<([u8; 4], u8, u8)> {
    let first = *read_words::<usize>(item + 0x40, 1)?.first()?;
    let attributes = if first != 0 {
        let at = *read_words::<usize>(first + 8, 1)?.first()?;
        *read_words::<usize>(at, 1)?.first()?
    } else {
        let second = *read_words::<usize>(item + 0x48, 1)?.first()?;
        if second == 0 {
            return None;
        }
        *read_words::<usize>(second + 0x10, 1)?.first()?
    };
    if attributes == 0 {
        return None;
    }
    let class = *read_words::<usize>(attributes, 1)?.first()?;
    let find = *read_words::<usize>(class + 8, 1)?.first()?;
    let hash = *read_words::<u32>(base + CONDITION_NAME, 1)?.first()?;
    if !(base + CODE.start..base + CODE.end).contains(&find) {
        return None;
    }
    // SAFETY: the title's lookup of the item's attributes, as [8] calls it.
    let found = unsafe { std::mem::transmute::<usize, Find>(find)(attributes, hash) };
    let bytes: [u8; 4] = read_words::<u8>(found, 4)?.try_into().ok()?;
    let manager = *read_words::<usize>(base + MANAGER, 1)?.first()?;
    let answer = *read_words::<usize>(*read_words::<usize>(manager, 1)?.first()? + 0xF8, 1)?.first()?;
    // SAFETY: the title's functions, as [8] calls them, on the menu's thread.
    let (enabled, shown) = unsafe {
        let context = std::mem::transmute::<usize, Context>(base + CONTEXT)();
        let ask = std::mem::transmute::<usize, Condition>(answer);
        (ask(manager, bytes[0], context), ask(manager, bytes[2], context))
    };
    Some((bytes, enabled, shown))
}

/// At every apply of the title's settings: the four mouse items' values
/// become the layer's mouse look and aim (only when they are shown).
///
/// # Safety
/// `block` is the title's settings block (`larp_game::settings::BLOCK_SIZE`
/// bytes), not written by another thread meanwhile.
pub(crate) unsafe fn from_block(block: *const u8) {
    if !wanted() || block.is_null() {
        return;
    }
    // SAFETY: inside the block (the caller's), unaligned reads.
    let values: [i32; 4] = MOUSE.map(|(_, at)| unsafe { block.add(at).cast::<i32>().read_unaligned() });
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last == Some(values) {
        return;
    }
    *last = Some(values);
    let factors = values.map(factor);
    tracing::info!(
        look = format_args!("{} {}", values[0], values[1]),
        aim = format_args!("{} {}", values[2], values[3]),
        factors = ?factors,
        "the title's mouse items (Settings > Controle): the mouse's look and aim"
    );
    mouse::set_title_factors(factors);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_value_changes_nothing_and_the_motion_follows_the_number() {
        assert_eq!(factor(NEUTRAL), 1.0);
        assert_eq!(factor(10), 2.0);
        assert_eq!(factor(20), 4.0);
        assert_eq!(factor(1), 0.2);
        assert_eq!(factor(0), SLOWEST);
        assert!(factor(6) > factor(5) && factor(4) < factor(5));
        assert_eq!(factor(-1), 1.0);
    }

    #[test]
    fn the_four_places_are_the_first_set() {
        let places: Vec<usize> = MOUSE.iter().map(|m| m.1).collect();
        assert_eq!(places, [0x1A0, 0x1A4, 0x1A8, 0x1AC]);
        assert!(places.iter().all(|&p| p + 4 <= larp_game::settings::BLOCK_SIZE));
    }
}
