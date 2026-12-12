//! The prompts' icons of the keyboard played natively (`VICTORY_KEYS_NATIVE=1`):
//! the title's mark of an input (`~INPUT_JUMP~`, `~INPUTGROUP_MOVE~`) shows
//! the caps of the keys the layout gives it now ([`keymap`]), while the
//! keyboard is what was last used; the pad's pictures once a pad is
//! ([`crate::keyboard::keys_shown`]). The caps are icons of ours added to
//! the title's icon movie (`larp_game::prompts::key_icon`), so a key chosen
//! in Settings shows at once.
//!
//! The title reads a mark with one function (`+0x5B6C900`, `(reader, &text,
//! &result) -> bool`), called from the two places that draw a text's icons
//! and measure them. Its result holds up to six icon numbers (`u32`), their
//! count after them and the mark's kind (5 an input's). Both calls come to
//! us: the title reads the mark, then the numbers are ours where the
//! keyboard is shown.
//!
//! Our own mark, `~INPUT_WTVKEY_<virtual key>~`, is read as the jump's and
//! shows that key's cap always (the keys' rows of Settings).
//!
//! A screen already open shows the change at once: each frame the title
//! clears a flag of its own (`+0xAB7B151`, by `+0x2232C80`) that, set, has
//! its screens read their marks again (the event `0xEA7AC5D6`, as on a
//! change of the console's own). The clearing is ours: it sets the flag on
//! the frames after the device used last or a key of the layout changes.
//!
//! Grand Theft Auto VI 1.0.2.1 only: the calls are checked first.

use std::sync::atomic::{AtomicU32, Ordering};

use larp_core::pad::PadControl;

use super::{BASE, Room, retarget};
use crate::keyboard::keymap::{self, Part, ROWS};

/// The title's reading of a mark and the calls of it.
const TAG_READ: usize = 0x5B6_C900;
const TAG_CALLS: [usize; 2] = [0x1BE_3E06, 0x1BE_4755];
type TagRead = unsafe extern "system" fn(usize, *const u8, *mut u8) -> u8;

/// In the result: the icon numbers, their count and the mark's kind.
const COUNT: usize = 0x18;
const KIND: usize = 0x1C;
const MOST: usize = 6;
const INPUT_KIND: u32 = 5;

/// Our mark of one key, and the title's input it is read as.
const OWN_MARK: &[u8] = b"INPUT_WTVKEY_";
const READ_AS: &[u8] = b"INPUT_JUMP";

/// Marks given keys (logged, the first few).
static GIVEN: AtomicU32 = AtomicU32::new(0);

/// The title's clearing of its flag of icons changed, its call and the
/// flag; the clearing's code (`mov byte [flag], 0; ret`).
const CLEAR: usize = 0x223_2C80;
const CLEAR_CALL: usize = 0x223_3002;
const CHANGED: usize = 0xAB7_B151;
const CLEAR_CODE: [u8; 2] = [0xC6, 0x05];
/// The frames the flag is set on after a change.
const FRAMES: u32 = 2;

/// The icons' generation seen last ([`crate::keyboard::icons_generation`]),
/// and the frames left to set the flag on.
static SEEN: AtomicU32 = AtomicU32::new(0);
static LEFT: AtomicU32 = AtomicU32::new(0);
/// Times the flag was set (logged, the first few).
static SET: AtomicU32 = AtomicU32::new(0);

/// Puts the calls in. Whether they are.
///
/// # Safety
/// `base` is the title's image, mapped, none of whose code runs yet.
pub(super) unsafe fn install(base: usize, room: &mut Room) -> bool {
    // SAFETY: by the caller; each call is checked first.
    let both = TAG_CALLS.iter().all(|&at| unsafe { retarget(base + at, base + TAG_READ, tag_read as TagRead as usize, room) });
    // SAFETY: as above; the clearing is checked to be the store we know.
    let live = both && unsafe { clears_the_flag(base) && retarget(base + CLEAR_CALL, base + CLEAR, clear as Clear as usize, room) };
    SEEN.store(crate::keyboard::icons_generation(), Ordering::Relaxed);
    tracing::info!(both, live, "the prompts' icons: the keyboard's keys (VICTORY_KEYS_NATIVE)");
    both
}

type Clear = unsafe extern "system" fn();

/// Whether the title's clearing is `mov byte [flag], 0; ret`.
///
/// # Safety
/// `base` is the title's image, mapped.
unsafe fn clears_the_flag(base: usize) -> bool {
    // SAFETY: by the caller: the clearing's eight bytes.
    let code: [u8; 8] = unsafe { std::ptr::read_unaligned((base + CLEAR) as *const _) };
    let rel = i32::from_le_bytes([code[2], code[3], code[4], code[5]]);
    let known = code[..2] == CLEAR_CODE && code[6] == 0 && code[7] == 0xC3 && (CLEAR as i64 + 7 + i64::from(rel)) as usize == CHANGED;
    if !known {
        tracing::warn!(code = format_args!("{code:02x?}"), "the prompts' icons: not the clearing we know, screens open change later");
    }
    known
}

/// In place of the title's clearing of its flag of icons changed, each
/// frame: set where the icons changed of late, else cleared as it was.
unsafe extern "system" fn clear() {
    let base = BASE.load(Ordering::Acquire);
    let now = crate::keyboard::icons_generation();
    if SEEN.swap(now, Ordering::Relaxed) != now {
        LEFT.store(FRAMES, Ordering::Relaxed);
    }
    let set = LEFT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok() || super::ui_tree::relayout_now();
    if set && SET.fetch_add(1, Ordering::Relaxed) < 40 {
        tracing::info!("the prompts' icons: the screens read their icons again");
    }
    // SAFETY: the title's flag, a byte of its data (checked at install).
    unsafe { ((base + CHANGED) as *mut u8).write_volatile(u8::from(set)) };
}

/// The mark's name: after a `~`, up to the next `~`, `|` or the end.
///
/// # Safety
/// `text` is null or a string ending in 0.
unsafe fn name_of<'a>(text: *const u8) -> &'a [u8] {
    if text.is_null() {
        return &[];
    }
    // SAFETY: by the caller.
    let start = unsafe { if *text == b'~' { text.add(1) } else { text } };
    let mut len = 0;
    // SAFETY: by the caller: read up to the end.
    while len < 96 && !matches!(unsafe { *start.add(len) }, 0 | b'~' | b'|') {
        len += 1;
    }
    // SAFETY: the bytes just read.
    unsafe { std::slice::from_raw_parts(start, len) }
}

/// In place of the title's reading of a mark (see the module).
unsafe extern "system" fn tag_read(reader: usize, text: *const u8, result: *mut u8) -> u8 {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the title's own function (checked where it is called).
    let own: TagRead = unsafe { std::mem::transmute(base + TAG_READ) };
    // SAFETY: the title's text of a mark, ending in 0.
    let name = unsafe { name_of(text) };
    if let Some(key) = name.strip_prefix(OWN_MARK).and_then(parse_key) {
        // Read as the jump's mark (the rest of the text as it was), then
        // the key's cap.
        // SAFETY: as above.
        let rest = unsafe { std::ffi::CStr::from_ptr(text.add(usize::from(*text == b'~') + name.len()).cast()) };
        let mut read_as = Vec::with_capacity(READ_AS.len() + rest.count_bytes() + 2);
        // SAFETY: as above.
        if unsafe { *text } == b'~' {
            read_as.push(b'~');
        }
        read_as.extend_from_slice(READ_AS);
        read_as.extend_from_slice(rest.to_bytes());
        read_as.push(0);
        // SAFETY: the title's function, with our text in its place.
        let read = unsafe { own(reader, read_as.as_ptr(), result) };
        if read != 0
            && let Some(icon) = larp_game::prompts::key_icon(key)
        {
            // SAFETY: the title's result, as it was given.
            unsafe { put(result, &[icon]) };
        }
        return read;
    }
    // SAFETY: as the title called it.
    let read = unsafe { own(reader, text, result) };
    if read == 0 || !crate::keyboard::keys_shown() {
        return read;
    }
    // SAFETY: the title's result, filled.
    let (kind, icons) = unsafe { got(result) };
    if kind != INPUT_KIND {
        return read;
    }
    if let Some(caps) = caps_for(name, &icons) {
        if GIVEN.fetch_add(1, Ordering::Relaxed) < 24 {
            tracing::info!(
                mark = %String::from_utf8_lossy(name),
                pad = ?icons,
                keys = ?caps,
                "the prompts' icons: a mark shows the keyboard's keys"
            );
        }
        // SAFETY: as above.
        unsafe { put(result, &caps) };
    } else if KEPT_PAD.fetch_add(1, Ordering::Relaxed) < 60 {
        // (Which marks keep the pad's picture: their inputs have no key.)
        tracing::info!(
            mark = %String::from_utf8_lossy(name),
            pad = ?icons,
            "the prompts' icons: a mark keeps the pad's picture"
        );
    }
    read
}

/// Marks left with the pad's picture, counted (the first few told).
static KEPT_PAD: AtomicU32 = AtomicU32::new(0);

/// A virtual key written in decimal (`32`) or hexadecimal (`0x20`).
fn parse_key(text: &[u8]) -> Option<u8> {
    let text = std::str::from_utf8(text).ok()?;
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u8::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// The result's kind and icon numbers.
///
/// # Safety
/// `result` is the title's result of a mark.
unsafe fn got(result: *const u8) -> (u32, Vec<u32>) {
    // SAFETY: by the caller: the result's words.
    unsafe {
        let kind = result.add(KIND).cast::<u32>().read_unaligned();
        let count = result.add(COUNT).cast::<i32>().read_unaligned().clamp(0, MOST as i32) as usize;
        let icons = (0..count).map(|i| result.add(4 * i).cast::<u32>().read_unaligned()).collect();
        (kind, icons)
    }
}

/// Puts `icons` (at most [`MOST`]) in the result.
///
/// # Safety
/// As [`got`].
unsafe fn put(result: *mut u8, icons: &[u32]) {
    let icons = &icons[..icons.len().min(MOST)];
    // SAFETY: by the caller: the result's words.
    unsafe {
        for (i, &icon) in icons.iter().enumerate() {
            result.add(4 * i).cast::<u32>().write_unaligned(icon);
        }
        result.add(COUNT).cast::<i32>().write_unaligned(icons.len() as i32);
    }
}

/// The caps a mark shows for the keyboard: its input's keys in the layout
/// (an input's first part before its second; a group's inputs, `MOVE` for
/// `MOVE_UD` and `MOVE_LR`, the same way: W A S D), else its pad icons'
/// keys of the stand-in pad. None where a key has no cap, there are more
/// than [`MOST`], or the icons are the right stick's (the mouse's look).
fn caps_for(name: &[u8], pad: &[u32]) -> Option<Vec<u32>> {
    let name = std::str::from_utf8(name).ok()?;
    let keys = if let Some(group) = name.strip_prefix("INPUTGROUP_") {
        match group {
            // 11/12: the lock picks' sticks (inputs of other names, no rows):
            // the left one walking's keys, the right one, or the only one,
            // the mouse's stick (`keyboard::mouse_stick`).
            "LOCKPICK_LSTICK_ALL" => group_keys("MOVE", keymap::key),
            "LOCKPICK_RSTICK_ALL" | "LOCKPICK_SINGLE_STICK_ALL" => vec![crate::keyboard::STICK_LEFT],
            _ => group_keys(group, keymap::key),
        }
    } else if let Some(hash) = name.strip_prefix("INPUTHC_0x").and_then(|h| u32::from_str_radix(h, 16).ok()) {
        named_by(hash).map_or_else(Vec::new, |input| input_keys(input, keymap::key))
    } else if let Some(input) = name.strip_prefix("INPUT_") {
        // A number is an icon's own (the pad's picture in Settings).
        if input.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        input_keys(input, keymap::key)
    } else {
        Vec::new()
    };
    // An input with no row of its own may follow one (the pad's Y and X on
    // foot, `keyboard::follower_keys`).
    let keys = if keys.is_empty() {
        let number = match name.strip_prefix("INPUTHC_0x") {
            Some(hash) => u32::from_str_radix(hash, 16).ok(),
            None => name.strip_prefix("INPUT_").map(crate::keyboard::input_number),
        };
        number
            .and_then(crate::keyboard::follower_keys)
            .or_else(|| number.and_then(crate::keyboard::given_keys))
            .unwrap_or_default()
    } else {
        keys
    };
    let keys = if keys.is_empty() { pad_keys(pad, &crate::keyboard::stand_in_key)? } else { keys };
    if keys.is_empty() || keys.len() > MOST {
        return None;
    }
    keys.into_iter().map(larp_game::prompts::key_icon).collect()
}

/// The input of the layout's rows whose number (`joaat` of `INPUT_` and its
/// name) is `hash`: the title's mark of an input by hash (`INPUTHC_0x..`).
fn named_by(hash: u32) -> Option<&'static str> {
    ROWS.iter()
        .flat_map(|row| row.uses.iter().map(|&(name, _)| name))
        .find(|name| crate::keyboard::input_number(name) == hash)
}

/// Pushes `vk` once.
fn push_once(keys: &mut Vec<u8>, vk: u8) {
    if vk != 0 && !keys.contains(&vk) {
        keys.push(vk);
    }
}

/// The keys of the rows that drive `input`, its first part's first.
fn input_keys(input: &str, key: impl Fn(usize) -> u8) -> Vec<u8> {
    let mut keys = Vec::new();
    for part in [Part::First, Part::Second] {
        for (i, row) in ROWS.iter().enumerate() {
            if row.uses.iter().any(|&(name, p)| name == input && p == part) {
                push_once(&mut keys, key(i));
            }
        }
    }
    keys
}

/// The keys of the inputs whose names start with `group` and `_`, the
/// first parts' before the second parts'.
fn group_keys(group: &str, key: impl Fn(usize) -> u8) -> Vec<u8> {
    let mut inputs: Vec<&str> = Vec::new();
    for row in &ROWS {
        for &(name, _) in row.uses {
            // A group's inputs are its axes and their halves (LOOK_LR, not LOOK_BEHIND).
            let axis = |rest: &str| matches!(rest, "_UD" | "_LR") || (rest.starts_with('_') && rest.ends_with("_ONLY"));
            if name.strip_prefix(group).is_some_and(axis) && !inputs.contains(&name) {
                inputs.push(name);
            }
        }
    }
    let mut keys = Vec::new();
    for part in [Part::First, Part::Second] {
        for input in &inputs {
            for (i, row) in ROWS.iter().enumerate() {
                if row.uses.iter().any(|&(name, p)| name == *input && p == part) {
                    push_once(&mut keys, key(i));
                }
            }
        }
    }
    keys
}

/// The stand-in pad's keys of the controls `pad`'s icons picture; None
/// where an icon is not a pad's, is the right stick's (the mouse), or its
/// control has no key (`key`).
fn pad_keys(pad: &[u32], key: &dyn Fn(PadControl) -> Option<u8>) -> Option<Vec<u8>> {
    use PadControl as C;
    let mut keys = Vec::new();
    for &icon in pad {
        for &control in larp_game::prompts::icon_controls(icon)? {
            if matches!(control, C::RightStickUp | C::RightStickDown | C::RightStickLeft | C::RightStickRight) {
                return None;
            }
            push_once(&mut keys, key(control)?);
        }
    }
    Some(keys)
}

#[cfg(test)]
mod tests {
    use super::{group_keys, input_keys, name_of, pad_keys, parse_key};
    use larp_core::pad::{PadControl, fallback_key};

    fn first_keys(i: usize) -> u8 {
        super::ROWS[i].key
    }

    #[test]
    fn a_mark_is_named_up_to_its_end() {
        // SAFETY: strings ending in 0.
        unsafe {
            assert_eq!(name_of(b"~INPUT_JUMP~ more\0".as_ptr()), b"INPUT_JUMP");
            assert_eq!(name_of(b"INPUTGROUP_MOVE|x\0".as_ptr()), b"INPUTGROUP_MOVE");
            assert_eq!(name_of(b"INPUT_ENTER\0".as_ptr()), b"INPUT_ENTER");
            assert_eq!(name_of(std::ptr::null()), b"");
        }
    }

    #[test]
    fn our_mark_names_a_key() {
        assert_eq!(parse_key(b"32"), Some(0x20));
        assert_eq!(parse_key(b"0xA0"), Some(0xA0));
        assert_eq!(parse_key(b"300"), None);
        assert_eq!(parse_key(b""), None);
    }

    #[test]
    fn an_input_shows_its_rows_keys_first_part_first() {
        assert_eq!(input_keys("JUMP", first_keys), vec![b' ']);
        assert_eq!(input_keys("MOVE_UD", first_keys), vec![b'W', b'S']);
        assert_eq!(input_keys("VEH_EXIT", first_keys), vec![b'F']);
        assert_eq!(input_keys("ATTACK", first_keys), vec![0x01], "the mouse's left button");
        assert_eq!(input_keys("VEH_AIM", first_keys), vec![0x02], "the right, in a vehicle too");
        assert!(input_keys("FRONTEND_ACCEPT", first_keys).is_empty());
    }

    #[test]
    fn an_input_is_found_by_its_hash() {
        assert_eq!(super::named_by(crate::keyboard::input_number("VEH_EXIT")), Some("VEH_EXIT"));
        assert_eq!(super::named_by(0x7c01_62c0), None);
    }

    #[test]
    fn a_group_shows_w_a_s_d() {
        assert_eq!(group_keys("MOVE", first_keys), vec![b'W', b'A', b'S', b'D']);
        assert!(group_keys("LOOK", first_keys).is_empty());
    }

    #[test]
    fn the_pads_icons_become_the_stand_in_keys_but_the_look_stays() {
        let key = |c: PadControl| Some(fallback_key(c)).filter(|&k| k != b'E');
        assert_eq!(pad_keys(&[37], &key), Some(vec![b'C']));
        assert_eq!(pad_keys(&[36], &key), None);
        assert_eq!(pad_keys(&[30, 31], &key), Some(vec![0x0D, 0x08]));
        assert_eq!(pad_keys(&[26], &key), None);
        assert_eq!(pad_keys(&[2], &key), None);
    }
}
