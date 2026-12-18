//! The title's Settings get two tabs (`VICTORY_GAME_MENU_KEYS`), laid out
//! the way PC games of the kind do: "Teclado / Mouse" with the mouse's
//! settings, and "Mapeamento: a pé" / "Mapeamento: veículos" with the keys by where they are used
//! (on foot, in a vehicle, on a bicycle, in the air, on water).
//!
//! The title fills a page by walking the members of its settings
//! (`+0x231F890`, called from one place in the builder of a page,
//! `+0x239D622`) and building an item of each member marked with the page's
//! tab; then it counts and orders the page's groups. That call comes to us:
//! after the walk, a page of our tab gets its groups (`+0x239E120`) and one
//! row per key (`+0x239E2F0`, the title's own item for a row that does
//! something when chosen, as its Controls page has), so the title counts and
//! orders them with its own.
//!
//! The mouse: the title's four mouse sliders (`mouse_items`) belong to its
//! Controle page through the member that holds them (the walk goes into a
//! member of another tab no further). A page of the mouse's tab is walked a
//! second time as the Controle page, where only the sliders are built
//! ([`leaves_out`]); on the Controle page itself they are left out. Each
//! slider has an object of attributes of its own whose class answers the
//! title's questions by hash: it gets a copy of its class whose answer for
//! the group is ours. Their values are kept by the title as before.
//!
//! Grand Theft Auto VI 1.0.2.1 only: every place is checked first, and
//! nothing changes where one differs.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use super::{BASE, Room, joaat, protect, read_words, retarget, unprotect};
use crate::keyboard::keymap::{self, ROWS};
use crate::keyboard::mechanics;
use larp_gpu::overlay::{self, Band, Panel, Row as Line, Span, Tone};

/// The tabs: id, lowercase name and our hash of the title; the mouse's and
/// the keys'.
pub(super) const TABS: [(u32, u32, u32); 3] = [
    (joaat(b"KeyboardMouse"), joaat(b"keyboardmouse"), joaat(b"wtv_menu_mouse")),
    (joaat(b"KeyBindings"), joaat(b"keybindings"), joaat(b"wtv_menu_keys")),
    (joaat(b"KeyBindingsVehicles"), joaat(b"keybindingsvehicles"), joaat(b"wtv_menu_keys_vehicles")),
];
const MOUSE_TAB: u32 = TABS[0].0;
const TITLES: [&str; 3] = ["Teclado / Mouse", "Mapeamento: a pé", "Mapeamento: veículos"];
/// The keys' tabs and the layout's groups each shows: the title's items of
/// a page come from one pool of fixed size (`ITEM_POOL`; 94 rows on one
/// page emptied it, his run of 08/12), so on foot has a tab, the rest
/// another.
const KEYS_TABS: [(u32, &[usize]); 2] = [(TABS[1].0, &[1]), (TABS[2].0, &[2, 3, 4, 5, 6])];
/// The title's pool of its Settings' items (its global; the item makers
/// `+0x239E120` and `+0x239E2F0` take from it): its free list's head at
/// +0x20, `0x1FFFE` when none is left (they stop the game then).
const ITEM_POOL: usize = 0x752_77B8;
const POOL_FREE: usize = 0x20;
const POOL_EMPTY: u32 = 0x1_FFFE;

/// Whether the title's pool of items has room for one more (we never ask
/// for one it has not).
pub(super) fn pool_has_room(base: usize) -> bool {
    read_words::<usize>(base + ITEM_POOL, 1)
        .and_then(|p| read_words::<u32>(p[0] + POOL_FREE, 1))
        .is_some_and(|h| h[0] != POOL_EMPTY && h[0] & 0x1_FFFF != POOL_EMPTY)
}

/// The one call of the walk over the settings' members in building a page,
/// and the walk: `(settings, &first visitor, &second visitor)`. The first
/// visitor's object holds the tab at +0x10 and the page at +0x18.
const WALK_CALL: usize = 0x239_D622;
pub(super) const WALK: usize = 0x231_F890;
pub(super) const VISITOR_TAB: usize = 0x10;
/// The title's Controle tab, where the mouse sliders are.
const CONTROLE: u32 = 0x8555_6C49;
pub(super) const VISITOR_PAGE: usize = 0x18;
/// A group of a page, found or added: `(page, &{hash, order}) -> group`.
pub(super) const GROUP: usize = 0x239_E120;
/// A row that does something when chosen, added to a group:
/// `(group, flag, action hash, name hash, description hash)`.
pub(super) const ROW: usize = 0x239_E2F0;
/// Both functions start `push rsi; push rdi; push rbx` / `push r15; push r14`.
const GROUP_START: [u8; 3] = [0x56, 0x57, 0x53];
const ROW_START: [u8; 4] = [0x41, 0x57, 0x41, 0x56];

/// The mouse sliders' objects of attributes, their classes and the classes'
/// answers (method [1]: `(this, hash) -> &value or 0`): look horizontal and
/// vertical, aim horizontal and vertical, first set. Each member's record
/// (whose first word is its object) is checked too.
const MOUSE_RECORDS: [usize; 4] = [0x6C3_3A61, 0x6C3_3A8D, 0x6C3_3AB9, 0x6C3_3AE5];
const MOUSE_OBJECTS: [usize; 4] = [0x6C3_3918, 0x6C3_3920, 0x6C3_3928, 0x6C3_3930];
const MOUSE_CLASSES: [usize; 4] = [0x655_5A60, 0x655_5A80, 0x655_5AA0, 0x655_5AC0];
const MOUSE_ANSWERS: [usize; 4] = [0x3E3_C790, 0x3E3_C700, 0x3E3_C670, 0x3E3_C5E0];
/// A word of the image's data: the hash of the attribute "group" (as the
/// walk's visitor asks it).
const GROUP_ATTRIBUTE: usize = 0x98D_5374;

/// The groups: the mouse's (on its tab), then the layout's
/// (`keymap::GROUPS`, by number from 1). Our hash of each one's title, and
/// its order: the title shows a page's groups by order, highest first.
const MOUSE_GROUP_HASH: u32 = joaat(b"wtv_keys_group_mouse");
const fn group_hash(g: usize) -> u32 {
    0x574A_0000 | g as u32
}
const fn group_order(g: usize) -> u32 {
    100 - g as u32
}

/// The group of the keyboard's mechanics, on the mouse's tab under the
/// sliders, its rows' items (the item and its option) and the count of
/// changes their texts show; whether our box with an option's new value is
/// shown (the title shows the row's new text once the choice moves).
const OPTIONS_GROUP_HASH: u32 = joaat(b"wtv_keys_group_mechanics");
static OPTION_ITEMS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
static OPTIONS_SHOWN: AtomicU32 = AtomicU32::new(0);
static OPTION_BOX: AtomicBool = AtomicBool::new(false);
const fn option_name_hash(i: usize, v: u32) -> u32 {
    0x574D_0000 | (v & 0xFF) << 8 | (i as u32 & 0xFF)
}
const fn option_about_hash(i: usize, v: u32) -> u32 {
    0x574E_0000 | (v & 0xFF) << 8 | (i as u32 & 0xFF)
}

/// The answer of ours: the mouse's group (`{hash, order}`).
static MOUSE_GROUP: [u32; 2] = [MOUSE_GROUP_HASH, 100];
/// The classes' own answers, by slider.
static ANSWERS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// The sliders answer with our group.
static MOUSE_MOVED: AtomicBool = AtomicBool::new(false);
/// A page of the mouse's tab is being walked as the Controle page.
static MOUSE_WALK: AtomicBool = AtomicBool::new(false);

/// Our hashes of a row's name and description: the row in the low byte, the
/// layout's count of changes (`keymap::version`) in the next, so that a
/// key chosen is a text the title has not seen.
const fn name_hash(i: usize, v: u32) -> u32 {
    0x574B_0000 | (v & 0xFF) << 8 | (i as u32 & 0xFF)
}
const fn about_hash(i: usize, v: u32) -> u32 {
    0x574C_0000 | (v & 0xFF) << 8 | (i as u32 & 0xFF)
}

/// The key's name, as a player reads it.
pub(super) fn key_name(vk: u8) -> String {
    match vk {
        0 => "—".to_owned(),
        0x01 => "Botão esquerdo do mouse".to_owned(),
        0x02 => "Botão direito do mouse".to_owned(),
        0x04 => "Botão do meio do mouse".to_owned(),
        0x05 => "Botão lateral 4 do mouse".to_owned(),
        0x06 => "Botão lateral 5 do mouse".to_owned(),
        b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
        keymap::SPACE => "Espaço".to_owned(),
        keymap::SHIFT => "Shift esquerdo".to_owned(),
        0x10 => "Shift".to_owned(),
        0x11 => "Ctrl".to_owned(),
        0x12 => "Alt".to_owned(),
        0xA1 => "Shift direito".to_owned(),
        0xA2 => "Ctrl esquerdo".to_owned(),
        0xA3 => "Ctrl direito".to_owned(),
        0xA4 => "Alt esquerdo".to_owned(),
        0xA5 => "Alt direito".to_owned(),
        0x09 => "Tab".to_owned(),
        0x14 => "Caps Lock".to_owned(),
        0x21 => "Page Up".to_owned(),
        0x22 => "Page Down".to_owned(),
        0x23 => "End".to_owned(),
        0x24 => "Home".to_owned(),
        0x2D => "Insert".to_owned(),
        0x2E => "Delete".to_owned(),
        keymap::COMMA => ",".to_owned(),
        keymap::PERIOD => ".".to_owned(),
        0xBD => "-".to_owned(),
        0xBB => "=".to_owned(),
        0xC0 => "'".to_owned(),
        0xC1 => "/".to_owned(),
        0xBA => "Ç".to_owned(),
        0xBF => ";".to_owned(),
        0xDB => "´".to_owned(),
        0xDD => "[".to_owned(),
        0xDC => "]".to_owned(),
        0xDE => "~".to_owned(),
        0xE2 => "\\".to_owned(),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x6A => "Num *".to_owned(),
        0x6B => "Num +".to_owned(),
        0x6D => "Num -".to_owned(),
        0x6E => "Num ,".to_owned(),
        0x6F => "Num /".to_owned(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        _ => format!("Tecla {vk:#04x}"),
    }
}

/// Whether the tab is put in: `VICTORY_GAME_MENU_KEYS` `1` always, `0`
/// never; unset, when the keyboard is played natively.
pub(super) fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| match std::env::var("VICTORY_GAME_MENU_KEYS").ok().as_deref().map(str::trim) {
        Some("1") => true,
        Some("0") => false,
        _ => crate::keyboard::mode() == crate::keyboard::Mode::On,
    })
}

/// Our texts of the tabs, by hash: their titles, the groups' and the rows'.
pub(super) fn text(hash: u32) -> Option<String> {
    if let Some(t) = TABS.iter().position(|t| t.2 == hash) {
        return Some(TITLES[t].to_owned());
    }
    if hash == MOUSE_GROUP_HASH {
        return Some("Mouse".to_owned());
    }
    if hash & 0xFFFF_0000 == 0x574A_0000 {
        return keymap::GROUPS.get(((hash & 0xFFFF) as usize).checked_sub(1)?).map(|&g| g.to_owned());
    }
    if hash == OPTIONS_GROUP_HASH {
        return Some("Mecânicas e mouse".to_owned());
    }
    if matches!(hash & 0xFFFF_0000, 0x574D_0000 | 0x574E_0000) {
        let i = (hash & 0xFF) as usize;
        let option = mechanics::OPTIONS.get(i)?;
        let value = mechanics::value_name(i);
        return Some(if hash & 0xFFFF_0000 == 0x574D_0000 {
            format!("{}: {value}", option.name)
        } else {
            format!("{}~n~~n~Agora: ~b~{value}~b~.~n~Enter ou clique: trocar.", option.about)
        });
    }
    let i = (hash & 0xFF) as usize;
    let row = ROWS.get(i)?;
    let waiting = keymap::capturing() == Some(i);
    match hash & 0xFFFF_0000 {
        0x574B_0000 if waiting => Some(format!("{}: ~y~pressione uma tecla~s~", row.name)),
        0x574B_0000 if tags() => Some(format!("{}: ~INPUT_{}~ {}", row.name, row.uses[0].0, key_name(keymap::key(i)))),
        0x574B_0000 => Some(format!("{}: {}", row.name, cap(i).unwrap_or_else(|| key_name(keymap::key(i))))),
        0x574C_0000 if waiting => Some(format!("Pressione a tecla nova para ~b~{}~b~.~n~~n~Esc cancela.", row.name)),
        0x574C_0000 if tags() => Some(format!(
            "{}~n~~n~Marcas: ~INPUT_{}~ | ~INPUTGROUP_LOOK~ | ~INPUTGROUP_MOVE~ | ~INPUT_JUMP~ | ~INPUT_SPRINT~",
            row.about, row.uses[0].0
        )),
        0x574C_0000 => {
            let shown = cap(i).map_or_else(String::new, |cap| cap + " ");
            Some(format!("{}~n~~n~Tecla: {shown}~b~{}~b~.~n~Enter: escolher outra.", row.about, key_name(keymap::key(i))))
        }
        _ => None,
    }
}

/// The cap of row `i`'s key now, as our mark (`~INPUT_WTVKEY_<key>~`,
/// `super::key_icons`), where the icon movie has one for it.
fn cap(i: usize) -> Option<String> {
    let vk = keymap::key(i);
    super::key_icons::key_icon_vodka(vk).map(|_| format!("~INPUT_WTVKEY_{vk}~"))
}

/// The rows' items of the page last built (the item and its row), and the
/// layout's count of changes their texts show.
static ITEMS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
/// The keys' page last built.
static PAGE: AtomicUsize = AtomicUsize::new(0);
/// Whether our box asking for a key is shown (see [`layout_changed`]).
static ASKING: AtomicBool = AtomicBool::new(false);
static SHOWN: AtomicU32 = AtomicU32::new(0);
/// The item the title last asked about as the one chosen (its focus), and
/// when (milliseconds from [`clock`]).
static FOCUS: AtomicUsize = AtomicUsize::new(0);
static FOCUS_AT: AtomicU64 = AtomicU64::new(0);
/// Focus changes logged (`VICTORY_GAME_MENU_KEYS_WATCH`), at most so many.
static FOCUS_LOGGED: AtomicUsize = AtomicUsize::new(0);
static FOCUS_ASKED: AtomicU64 = AtomicU64::new(0);
/// The row's item class (its first word) and its method [1], which gives
/// the item's parts by hash (`(this, &hash) -> part or 0`): for
/// [`QR_PART`] its link with a code to scan, which the title shows in a box
/// beside the page (the Conta tab's rows). Ours is a copy of the class
/// without that part (`row_part`), built once.
pub(super) const ROW_CLASS: usize = 0x61C_B8F0;
const ROW_PARTS: usize = 0x239_FBC0;
const ROW_PARTS_BASE: usize = 0x239_EF20;
const QR_PART: u32 = 0x01F1_1DB1;
static ROW_CLASS_COPY: AtomicUsize = AtomicUsize::new(0);
/// The item's hashes of its name and description.
pub(super) const ITEM_NAME: usize = 0x1C;
pub(super) const ITEM_ABOUT: usize = 0x20;
/// Where the title keeps its Settings menu while it is open (`+0x23A5490`
/// puts it there, `+0x23A59A0`, leaving, puts 0).
const SETTINGS_OPEN: usize = 0x78A_EF40;

fn clock() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// The row whose item is chosen on the keys' tab, with Settings open (the
/// title asks the chosen item each time the choice moves).
pub(crate) fn focused_row() -> Option<usize> {
    let base = BASE.load(Ordering::Acquire);
    if read_words::<usize>(base + SETTINGS_OPEN, 1).is_none_or(|w| w[0] == 0) {
        return None;
    }
    let item = FOCUS.load(Ordering::Acquire);
    let items = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let &(_, row) = items.iter().find(|&&(it, _)| it == item)?;
    alive(base, item, row).then_some(row)
}

/// The option whose item is chosen on the mouse's tab, with Settings open.
pub(crate) fn focused_option() -> Option<usize> {
    let base = BASE.load(Ordering::Acquire);
    if read_words::<usize>(base + SETTINGS_OPEN, 1).is_none_or(|w| w[0] == 0) {
        return None;
    }
    let item = FOCUS.load(Ordering::Acquire);
    let items = OPTION_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let &(_, option) = items.iter().find(|&&(it, _)| it == item)?;
    option_alive(item, option).then_some(option)
}

/// An option took its next value: its row's texts follow, and a box shows
/// the value until the choice moves.
pub(crate) fn options_changed(option: usize) {
    follow_options();
    let Some(o) = mechanics::OPTIONS.get(option) else { return };
    let line = |text: String, tone| Line { band: Band::Plain, spans: vec![Span { column: 1, text, tone }] };
    overlay::show(
        Panel {
            columns: 30,
            rows: vec![
                Line { band: Band::Title, spans: vec![Span { column: 1, text: o.name.to_owned(), tone: Tone::Heading }] },
                line(mechanics::value_name(option).to_owned(), Tone::Value),
            ],
        }
        // (VODKA: the panel keeps its width)
    );
    OPTION_BOX.store(true, Ordering::Release);
}

/// The item chosen now, with Settings open.
pub(super) fn focused_item() -> Option<usize> {
    let base = BASE.load(Ordering::Acquire);
    if read_words::<usize>(base + SETTINGS_OPEN, 1).is_none_or(|w| w[0] == 0) {
        return None;
    }
    Some(FOCUS.load(Ordering::Acquire)).filter(|&item| item != 0)
}

/// Our copy of the row's class, once made (0 before).
pub(super) fn row_class_made() -> usize {
    ROW_CLASS_COPY.load(Ordering::Acquire)
}

/// A box with an option's new value (and a note under it), shown until the
/// choice moves. (The panel's font has no accents: they are left out.)
pub(super) fn value_box(name: &str, value: String, note: Option<&str>) {
    let line = |text: &str, tone| Line { band: Band::Plain, spans: vec![Span { column: 1, text: plain(text), tone }] };
    let mut rows = vec![
        Line { band: Band::Title, spans: vec![Span { column: 1, text: plain(name), tone: Tone::Heading }] },
        line(&value, Tone::Value),
    ];
    if let Some(note) = note {
        rows.push(line(note, Tone::Dim));
    }
    overlay::show(Panel { columns: 30, rows });
    OPTION_BOX.store(true, Ordering::Release);
}

/// `text` without accents.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'Á' | 'À' | 'Â' | 'Ã' => 'A',
            'é' | 'ê' => 'e',
            'É' | 'Ê' => 'E',
            'í' => 'i',
            'Í' => 'I',
            'ó' | 'ô' | 'õ' => 'o',
            'Ó' | 'Ô' | 'Õ' => 'O',
            'ú' => 'u',
            'Ú' => 'U',
            'ç' => 'c',
            'Ç' => 'C',
            '—' => '-',
            c => c,
        })
        .collect()
}

fn option_alive(item: usize, option: usize) -> bool {
    let class = ROW_CLASS_COPY.load(Ordering::Acquire);
    class != 0
        && read_words::<usize>(item, 1).as_deref() == Some(&[class])
        && read_words::<u32>(item + ITEM_NAME, 1).is_some_and(|w| w[0] & 0xFFFF_00FF == 0x574D_0000 | option as u32)
}

/// The options' items get new hashes of their texts when a value changed.
fn follow_options() {
    let v = mechanics::version();
    if OPTIONS_SHOWN.swap(v, Ordering::AcqRel) == v {
        return;
    }
    let items = OPTION_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    for &(item, option) in items.iter() {
        if option_alive(item, option) {
            // SAFETY: a live item of ours (checked), its two words of texts.
            unsafe {
                ((item + ITEM_NAME) as *mut u32).write_volatile(option_name_hash(option, v));
                ((item + ITEM_ABOUT) as *mut u32).write_volatile(option_about_hash(option, v));
            }
        }
    }
}

/// The layout changed (a capture begun or left, a key chosen): the rows'
/// texts follow it, and while a key is being chosen a box in the middle of
/// the screen asks for it (the title shows a row's new text only once the
/// choice moves: it does not make the chosen row's prompts up again when
/// asked to, `+0x230` of the page and `+0x1B8C` of the menu, A5-A7).
pub(crate) fn layout_changed() {
    follow_layout(BASE.load(Ordering::Acquire));
    match keymap::capturing() {
        Some(row) => {
            let name = ROWS[row].name;
            let line = |text: String, tone| Line { band: Band::Plain, spans: vec![Span { column: 1, text, tone }] };
            overlay::show(
                Panel {
                    columns: 30,
                    rows: vec![
                        Line { band: Band::Title, spans: vec![Span { column: 1, text: "Mapeamento de teclas".to_owned(), tone: Tone::Heading }] },
                        line(format!("Pressione a tecla nova para {name}."), Tone::Text),
                        line(format!("Agora: {}", key_name(keymap::key(row))), Tone::Value),
                        line("Esc cancela.".to_owned(), Tone::Dim),
                    ],
                }
                // (VODKA: the panel keeps its width)
            );
            ASKING.store(true, Ordering::Release);
        }
        None => {
            if ASKING.swap(false, Ordering::AcqRel) {
                overlay::hide();
            }
        }
    }
}

/// Whether `item` is still the row's item: of the row's class and with one
/// of the row's names.
fn alive(_base: usize, item: usize, row: usize) -> bool {
    let class = ROW_CLASS_COPY.load(Ordering::Acquire);
    class != 0
        && read_words::<usize>(item, 1).as_deref() == Some(&[class])
        && read_words::<u32>(item + ITEM_NAME, 1).is_some_and(|w| w[0] & 0xFFFF_00FF == 0x574B_0000 | row as u32)
}

/// Puts the tab's parts in: the call of the walk comes to us, and the mouse
/// sliders answer with our group. Whether the rows are in place.
///
/// # Safety
/// `base` is the title's image, mapped, none of whose code runs yet.
pub(super) unsafe fn install(base: usize, room: &mut Room, keys: bool) -> bool {
    // SAFETY: by the caller: everything read lies in the mapped image.
    let same = |rva: usize, bytes: &[u8]| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes };
    if !same(GROUP, &GROUP_START) || !same(ROW, &ROW_START) {
        tracing::warn!("the title's Settings menu: the functions of groups and rows are not those we know (no keyboard tab)");
        return false;
    }
    // SAFETY: by the caller; the call is checked first.
    let rows = unsafe { retarget(base + WALK_CALL, base + WALK, walk as Walk as usize, room) };
    // SAFETY: as above.
    let mouse = rows && keys && super::mouse_items_wanted() && unsafe { mouse_moves(base) };
    MOUSE_MOVED.store(mouse, Ordering::Release);
    // SAFETY: as above; the instruction is checked first.
    let focus = rows && unsafe { relea(base + FOCUS_LEA, base + FOCUS_ASK, focus_asked as FocusAsk as usize, room) };
    let _ = clock();
    tracing::info!(rows, mouse, focus, "the title's Settings menu: keyboard tab (VICTORY_GAME_MENU_KEYS)");
    rows
}

/// The title asks a page's chosen item what it offers (`+0x239B600`, `(asked,
/// item, ..)`), handed as a function to a walk (`lea rcx, [rip + ..]` at
/// `+0x239B4DB`) each time the page's prompts are made up.
const FOCUS_LEA: usize = 0x239_B4DB;
const FOCUS_ASK: usize = 0x239_B600;
type FocusAsk = unsafe extern "system" fn(usize, usize, usize) -> usize;

/// In place of the title's question to the chosen item: the item noted (see
/// [`focused_row`]), then the title's own; the rows' texts follow the
/// layout's changes.
unsafe extern "system" fn focus_asked(asked: usize, item: usize, third: usize) -> usize {
    let base = BASE.load(Ordering::Acquire);
    let was = FOCUS.swap(item, Ordering::AcqRel);
    FOCUS_AT.store(clock(), Ordering::Release);
    let n = FOCUS_ASKED.fetch_add(1, Ordering::Relaxed);
    if watch() && (was != item || n % 600 == 0) && FOCUS_LOGGED.fetch_add(1, Ordering::Relaxed) < 200 {
        let row = ITEMS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|p| p.0 == item).map(|p| p.1);
        tracing::info!(item = format_args!("{item:#x}"), ?row, asked = n + 1, "the title's Settings menu: chosen item");
    }
    follow_layout(base);
    follow_options();
    super::graphics_tabs::follow();
    if was != item && OPTION_BOX.swap(false, Ordering::AcqRel) {
        overlay::hide();
    }
    // SAFETY: the title's own function, with what the title passed.
    unsafe { std::mem::transmute::<usize, FocusAsk>(base + FOCUS_ASK)(asked, item, third) }
}

/// `VICTORY_GAME_MENU_KEYS_TAGS=1` (diagnostics): the rows' texts carry the
/// title's marks of inputs (`~INPUT_JUMP~`, `~INPUTGROUP_LOOK~`), to see what
/// the title draws for them.
fn tags() -> bool {
    static TAGS: OnceLock<bool> = OnceLock::new();
    *TAGS.get_or_init(|| super::on("VICTORY_GAME_MENU_KEYS_TAGS"))
}

/// `VICTORY_GAME_MENU_KEYS_WATCH=1` (diagnostics): the chosen item logged.
fn watch() -> bool {
    static WATCH: OnceLock<bool> = OnceLock::new();
    *WATCH.get_or_init(|| super::on("VICTORY_GAME_MENU_KEYS_WATCH"))
}

/// The rows' items get new hashes of their texts when the layout changed (a
/// key chosen, a capture begun or left), so the title asks for them again.
fn follow_layout(base: usize) {
    let v = keymap::version();
    if SHOWN.swap(v, Ordering::AcqRel) == v {
        return;
    }
    let items = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    for &(item, row) in items.iter() {
        if alive(base, item, row) {
            // SAFETY: a live item of ours (checked), its two words of texts.
            unsafe {
                ((item + ITEM_NAME) as *mut u32).write_volatile(name_hash(row, v));
                ((item + ITEM_ABOUT) as *mut u32).write_volatile(about_hash(row, v));
            }
        }
    }
}

/// The `lea rcx, [rip + rel32]` at `at` loads `to`, through a jump in `room`,
/// instead of `was`: whether it does.
///
/// # Safety
/// As [`retarget`].
unsafe fn relea(at: usize, was: usize, to: usize, room: &mut Room) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: by the caller.
    let code: [u8; 7] = unsafe { std::ptr::read_unaligned(at as *const _) };
    let rel = i32::from_le_bytes([code[3], code[4], code[5], code[6]]);
    if code[..3] != [0x48, 0x8D, 0x0D] || (at as i64 + 7 + i64::from(rel)) as usize != was {
        tracing::warn!(at = format_args!("{at:#x}"), code = format_args!("{code:02x?}"), "the title's Settings menu: not the instruction we know");
        return false;
    }
    let Some(stub) = room.jump(to) else { return false };
    let Ok(new) = i32::try_from(stub as i64 - (at as i64 + 7)) else { return false };
    // SAFETY: the instruction's four bytes of address, made writable and put back; no thread runs them yet.
    unsafe {
        let Some(old) = unprotect(at, 7, true) else { return false };
        std::ptr::write_unaligned((at + 3) as *mut i32, new);
        protect(at, 7, old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 7);
    }
    true
}

pub(super) type Walk = unsafe extern "system" fn(usize, usize, usize);
pub(super) type Group = unsafe extern "system" fn(usize, *const [u32; 2]) -> usize;
pub(super) type AddRow = unsafe extern "system" fn(usize, u8, u32, u32, u32);
type Answer = unsafe extern "system" fn(usize, u32) -> usize;

/// In place of the walk over the settings' members in building a page: the
/// title's walk, then, on a page of our tab, our groups and rows.
unsafe extern "system" fn walk(settings: usize, first: usize, second: usize) {
    let base = BASE.load(Ordering::Acquire);
    let visitor = read_words::<usize>(first, 1).and_then(|w| w.first().copied());
    let tab = visitor.and_then(|v| read_words::<u32>(v + VISITOR_TAB, 1)).and_then(|w| w.first().copied());
    // Welcome to Vice (16/12): the two Graphics tabs are built in our sections.
    if let (Some(visitor), Some(kind)) = (visitor, tab.and_then(super::graphics_tabs::kind_of))
        && super::graphics_tabs_on()
    {
        // SAFETY: as the title's walk, with what the title passed.
        unsafe { super::graphics_tabs::walk(base, settings, first, second, visitor, kind) };
        return;
    }
    // SAFETY: the title's own function, with what the title passed.
    unsafe { std::mem::transmute::<usize, Walk>(base + WALK)(settings, first, second) };
    let (Some(visitor), Some(tab)) = (visitor, tab) else { return };
    if tab == MOUSE_TAB {
        if MOUSE_MOVED.load(Ordering::Acquire) {
            // The same page walked as the Controle page: only the sliders are
            // built ([`leaves_out`]). The tab is put back after.
            let at = (visitor + VISITOR_TAB) as *mut u32;
            MOUSE_WALK.store(true, Ordering::Release);
            // SAFETY: the visitor's word, on the stack of the title's builder of
            // the page, alive during the call; the title's own walk.
            unsafe {
                at.write(CONTROLE);
                std::mem::transmute::<usize, Walk>(base + WALK)(settings, first, second);
                at.write(MOUSE_TAB);
            }
            MOUSE_WALK.store(false, Ordering::Release);
        }
        // The mechanics' rows, with the sliders or without them.
        let options = read_words::<usize>(visitor + VISITOR_PAGE, 1)
            .and_then(|w| w.first().copied())
            // SAFETY: the page the title is building.
            .map_or(0, |page| unsafe { options_built(base, page) });
        tracing::info!(options, "the title's Settings menu: mouse tab built");
        return;
    }
    let Some(&(_, groups)) = KEYS_TABS.iter().find(|t| t.0 == tab) else {
        return;
    };
    let Some(page) = read_words::<usize>(visitor + VISITOR_PAGE, 1).and_then(|w| w.first().copied()) else { return };
    let v = keymap::version();
    let mut items = ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    // This tab's rows are made again; the other tab's stay known.
    items.retain(|&(_, i)| !groups.contains(&ROWS[i].group));
    let mut full = false;
    for &g in groups {
        if !pool_has_room(base) {
            full = true;
            break;
        }
        let key = [group_hash(g), group_order(g)];
        // SAFETY: the title's own function, on the page it is building.
        let group = unsafe { std::mem::transmute::<usize, Group>(base + GROUP)(page, &key) };
        if group == 0 {
            continue;
        }
        for (i, _) in ROWS.iter().enumerate().filter(|(_, r)| r.group == g) {
            if !pool_has_room(base) {
                full = true;
                break;
            }
            // SAFETY: as above, on a group of that page. (No action: the
            // title would show a box of its own for it.)
            unsafe { std::mem::transmute::<usize, AddRow>(base + ROW)(group, 0, 0, name_hash(i, v), about_hash(i, v)) };
            // The item just put is the group's last.
            let item = read_words::<u32>(group + 4, 1)
                .and_then(|n| n[0].checked_sub(1))
                .and_then(|last| read_words::<usize>(group + 8, 1).map(|d| d[0] + 8 * last as usize))
                .and_then(|at| read_words::<usize>(at, 1))
                .map_or(0, |w| w[0]);
            if item != 0 && read_words::<usize>(item, 1).as_deref() == Some(&[base + ROW_CLASS]) {
                let class = row_class(base);
                if class != 0 {
                    // SAFETY: the item just made, its first word (its class), ours a copy of it.
                    unsafe { (item as *mut usize).write(class) };
                    items.push((item, i));
                }
            }
        }
    }
    SHOWN.store(v, Ordering::Release);
    PAGE.store(page, Ordering::Release);
    let made = items.iter().filter(|&&(_, i)| groups.contains(&ROWS[i].group)).count();
    if full {
        tracing::warn!(rows = made, "the title's Settings menu: its pool of items is full, the rest of the keys left out");
    }
    tracing::info!(page = format_args!("{page:#x}"), rows = made, "the title's Settings menu: keyboard tab built");
}

/// The keyboard's mechanics' group and rows on the mouse's `page`: how
/// many rows.
///
/// # Safety
/// `page` is the page the title is building.
unsafe fn options_built(base: usize, page: usize) -> usize {
    let v = mechanics::version();
    if !pool_has_room(base) {
        return 0;
    }
    let key = [OPTIONS_GROUP_HASH, 90];
    // SAFETY: the title's own function, on the page it is building.
    let group = unsafe { std::mem::transmute::<usize, Group>(base + GROUP)(page, &key) };
    let mut items = OPTION_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    items.clear();
    if group == 0 {
        return 0;
    }
    for i in 0..mechanics::OPTIONS.len() {
        if !pool_has_room(base) {
            break;
        }
        // SAFETY: as above, on a group of that page.
        unsafe { std::mem::transmute::<usize, AddRow>(base + ROW)(group, 0, 0, option_name_hash(i, v), option_about_hash(i, v)) };
        let item = last_item(group);
        if item != 0 && read_words::<usize>(item, 1).as_deref() == Some(&[base + ROW_CLASS]) {
            let class = row_class(base);
            if class != 0 {
                // SAFETY: the item just made, its first word (its class), ours a copy of it.
                unsafe { (item as *mut usize).write(class) };
                items.push((item, i));
            }
        }
    }
    OPTIONS_SHOWN.store(v, Ordering::Release);
    items.len()
}

/// The item put last in `group` (0 if unreadable).
pub(super) fn last_item(group: usize) -> usize {
    read_words::<u32>(group + 4, 1)
        .and_then(|n| n[0].checked_sub(1))
        .and_then(|last| read_words::<usize>(group + 8, 1).map(|d| d[0] + 8 * last as usize))
        .and_then(|at| read_words::<usize>(at, 1))
        .map_or(0, |w| w[0])
}

/// Our copy of the row's class (its first method's place), made once: the
/// word before it and its 12 methods, [1] ours. 0 if the class is not as
/// we know it.
pub(super) fn row_class(base: usize) -> usize {
    let have = ROW_CLASS_COPY.load(Ordering::Acquire);
    if have != 0 {
        return have;
    }
    let Some(mut words) = read_words::<usize>(base + ROW_CLASS - 8, 25) else { return 0 };
    if words[2] != base + ROW_PARTS {
        tracing::warn!("the title's Settings menu: the row's class is not as we know it");
        return 0;
    }
    words[2] = row_part as RowPart as usize;
    let at = Box::leak(words.into_boxed_slice()).as_ptr() as usize + 8;
    ROW_CLASS_COPY.store(at, Ordering::Release);
    at
}

type RowPart = unsafe extern "system" fn(usize, *const u32) -> usize;

/// In place of the row's [1]: no link to scan; the rest as the title's
/// base item gives it.
unsafe extern "system" fn row_part(this: usize, hash: *const u32) -> usize {
    // SAFETY: the title passes the hash it asks for.
    let wanted = unsafe { hash.read() };
    if wanted == QR_PART {
        return 0;
    }
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the base item's own [1], as the row's calls it.
    unsafe { std::mem::transmute::<usize, RowPart>(base + ROW_PARTS_BASE)(this, hash) }
}

/// Whether the item of the member at `entry` (`[entry + 8]`: its record)
/// stays out: a mouse slider out of the Controle page, and everything else
/// out of the mouse's page.
pub(super) fn leaves_out(base: usize, entry: usize) -> bool {
    if !MOUSE_MOVED.load(Ordering::Acquire) {
        return false;
    }
    let record = entry.checked_add(8).and_then(|at| read_words::<usize>(at, 1)).and_then(|w| w.first().copied());
    let slider = record.is_some_and(|r| MOUSE_RECORDS.iter().any(|&m| base + m == r));
    slider != MOUSE_WALK.load(Ordering::Acquire)
}

/// In place of a mouse slider's class's answer: our group; the rest the
/// title's.
unsafe extern "system" fn mouse_answer(this: usize, hash: u32) -> usize {
    let base = BASE.load(Ordering::Acquire);
    let Some(i) = MOUSE_OBJECTS.iter().position(|&o| base + o == this) else { return 0 };
    if hash != 0 {
        // SAFETY: a word of the image's data.
        let group = unsafe { ((base + GROUP_ATTRIBUTE) as *const u32).read_volatile() };
        if hash == group {
            return MOUSE_GROUP.as_ptr() as usize;
        }
    }
    // SAFETY: the class's own answer, with what the title passed.
    unsafe { std::mem::transmute::<usize, Answer>(ANSWERS[i].load(Ordering::Acquire))(this, hash) }
}

/// The four mouse sliders answer with our group: each object of attributes
/// gets a copy of its class (the word before it and its three methods)
/// whose answer is [`mouse_answer`]. All four, or none.
///
/// # Safety
/// As [`install`].
unsafe fn mouse_moves(base: usize) -> bool {
    let mut copies = Vec::new();
    for i in 0..4 {
        let (record, object, class, answer) = (base + MOUSE_RECORDS[i], base + MOUSE_OBJECTS[i], base + MOUSE_CLASSES[i], base + MOUSE_ANSWERS[i]);
        if read_words::<usize>(record, 1).as_deref() != Some(&[object])
            || read_words::<usize>(object, 1).as_deref() != Some(&[class])
            || read_words::<usize>(class + 8, 1).as_deref() != Some(&[answer])
        {
            tracing::warn!(i, "the title's Settings menu: a mouse slider's attributes are not where we know them (the mouse stays on Controls)");
            return false;
        }
        let Some(mut words) = read_words::<usize>(class - 8, 4) else { return false };
        words[2] = mouse_answer as Answer as usize;
        copies.push((object, Box::leak(words.into_boxed_slice()).as_ptr() as usize + 8));
        ANSWERS[i].store(answer, Ordering::Release);
    }
    for (object, copy) in copies {
        // SAFETY: the object's first word, in the image's data; its protection is put back.
        unsafe {
            let Some(old) = unprotect(object, 8, false) else { return false };
            (object as *mut usize).write_volatile(copy);
            protect(object, 8, old);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_of_ours_are_apart() {
        let mut all: Vec<u32> = (1..=keymap::GROUPS.len()).map(group_hash).chain([MOUSE_GROUP_HASH]).chain(TABS.iter().map(|t| t.2)).collect();
        for i in 0..ROWS.len() {
            all.extend([name_hash(i, 0), about_hash(i, 0), name_hash(i, 7)]);
        }
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn every_row_and_group_has_a_text() {
        for (i, r) in ROWS.iter().enumerate() {
            assert!(text(name_hash(i, 3)).is_some_and(|t| t.starts_with(r.name)));
            assert!(text(about_hash(i, 3)).is_some_and(|t| t.starts_with(r.about)));
        }
        for g in 1..=keymap::GROUPS.len() {
            assert_eq!(text(group_hash(g)).as_deref(), Some(keymap::GROUPS[g - 1]));
        }
        assert_eq!(text(group_hash(0)), None);
        assert_eq!(text(TABS[1].2).as_deref(), Some("Mapeamento: a pé"));
        assert_eq!(text(TABS[2].2).as_deref(), Some("Mapeamento: veículos"));
        let shown: Vec<usize> = KEYS_TABS.iter().flat_map(|t| t.1.iter().copied()).collect();
        assert!((1..=keymap::GROUPS.len()).all(|g| shown.iter().filter(|&&s| s == g).count() == 1), "each group on one tab");
        assert_eq!(text(0x574B_00FF), None);
        assert!(group_order(1) > group_order(5));
    }

    #[test]
    fn keys_are_named() {
        assert_eq!(key_name(b'W'), "W");
        assert_eq!(key_name(0x20), "Espaço");
        assert_eq!(key_name(0x64), "Num 4");
        assert_eq!(key_name(0x70), "F1");
        assert_eq!(key_name(0xE2), "\\");
    }
}
