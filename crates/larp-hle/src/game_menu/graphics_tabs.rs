//! Welcome to Vice (16/12): the game's Settings get two Graphics tabs, the
//! simple one ("Gráficos") and the advanced one ("Gráficos avançados"), in
//! sections of ours, with rows of ours for the layer's options that are no
//! fields of the title's (upscaler, frame rate, frame generation, Reflex,
//! gamma, DLSS, screen effects, HDR). The F1 menu no longer has them.
//!
//! Both tabs are built from the title's Graphics members (`super::item`,
//! [`building`] says which of them each tab builds). The title's walk puts
//! its items in its two groups of the page ([`TITLE_GROUPS`]); after the walk
//! ([`walk`], from `keys_tab`'s) those two become the first two sections of
//! ours (their title's hash and their order rewritten), more groups are
//! added for the rest, and each item goes into its section's list in our
//! order. A page keeps its groups in a list at +0x220 (count at +0x21C), 32
//! bytes each: `{capacity, count, items, hash +0x10, order +0x14}`, read from
//! `+0x239E120` and `+0x239FC60`. No item is lost: one not in a section
//! goes into the last one, so the title frees it with the page.
//!
//! Our rows are the title's rows that do something when chosen
//! (`keys_tab::ROW`), as the mechanics' rows: Enter, A, Left or Right on
//! one changes the option by one choice ([`step`], from the keyboard's
//! listener and the pad's poll), written to `settings.ini` and given to the
//! title as F1 did (`crate::settings::option_step`).
//!
//! Grand Theft Auto VI 1.0.2.1 only: every place is checked first, and
//! nothing changes where one differs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::keys_tab::{self, AddRow, Group as AddGroup, Walk};
use super::{joaat, read_words};

/// The advanced tab: id, lowercase name and our hash of its title.
pub(super) const ADVANCED_TAB: (u32, u32, u32) =
    (joaat(b"GraphicsAdvanced"), joaat(b"graphicsadvanced"), joaat(b"wtv_menu_graphics_more"));

/// Which tab is being built: none (the title's Graphics tab as before),
/// the simple one or the advanced one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Building {
    Neither = 0,
    Simple = 1,
    Advanced = 2,
}

static BUILDING: AtomicU8 = AtomicU8::new(0);

/// The tab whose items the title builds now.
pub(super) fn building() -> Building {
    match BUILDING.load(Ordering::Acquire) {
        1 => Building::Simple,
        2 => Building::Advanced,
        _ => Building::Neither,
    }
}

/// The title's two groups of its Graphics members: the advanced part's and
/// the graphics part's (`super::group_title`).
pub(super) const TITLE_GROUPS: [u32; 2] = [0xE195_934B, 0x9A46_CDB1];

/// The members each tab builds, by the place of their value in the block,
/// for the title's two groups' calls (`super::reorder`): the simple tab's
/// five in the first, the rest in the advanced tab. Left out of both: the
/// queues, ray tracing and the unknown level (`super::LEFT_OUT`).
pub(super) const SIMPLE_A: [usize; 5] = [0x4AC, 0x4D4, 0x4A4, 0x5B0, 0x5B4];
pub(super) const ADVANCED_A: [usize; 43] = [
    // Shadows.
    0x4A0, 0x4B8, 0x5AC, 0x50C, 0x5A8, 0x59C, 0x5A0, 0x5A4, 0x5A9, 0x5C0, 0x614,
    // Light.
    0x4B4, 0x494, 0x4A8, 0x5E0, 0x4F4, 0x4C8,
    // Distance and detail.
    0x524, 0x518, 0x5D4, 0x5D0, 0x5C8, 0x5BC, 0x4D0, 0x5CC, 0x584,
    // Effects (anti-aliasing and motion blur first).
    0x4CC, 0x56C, 0x4C0, 0x578, 0x4D8, 0x5E4, 0x5E8, 0x4C4, 0x4BC, 0x500, 0x4FC, 0x508,
    // Characters.
    0x4B0, 0x520, 0x514, 0x57C, 0x580,
];
pub(super) const ADVANCED_B: [usize; 16] = [
    // Water.
    0x4DC, 0x5EC, 0x5F8, 0x5FC, 0x5F0, 0x5F4, 0x600, 0x604, 0x608, 0x60C,
    // Seldom changed.
    0x594, 0x510, 0x51C, 0x564, 0x568, 0x618,
];


/// The members the title's group `g` of its Graphics members (0: the
/// advanced part's, 1: the graphics part's, `super::GROUPS`) builds for the
/// tab being built, if it is one of ours.
pub(super) fn shown_in(g: usize) -> Option<&'static [usize]> {
    match (building(), g) {
        (Building::Simple, 0) => Some(&SIMPLE_A),
        (Building::Simple, _) => Some(&[]),
        (Building::Advanced, 0) => Some(&ADVANCED_A),
        (Building::Advanced, _) => Some(&ADVANCED_B),
        (Building::Neither, _) => None,
    }
}
/// A place in a section: an item of the title's (the place of its value in
/// the block) or a row of ours (its line in [`LINES`]).
#[derive(Clone, Copy, Debug)]
enum Entry {
    Title(usize),
    Ours(usize),
}
use Entry::{Ours, Title};

/// A section of a tab: its title and what it shows, in order.
struct Section {
    title: &'static str,
    entries: &'static [Entry],
}

/// A row of ours: the layer's option, its name and what it does.
struct Line {
    key: &'static str,
    name: &'static str,
    about: &'static str,
}

/// The row that writes the options again ([`step`]), last on both tabs.
const SAVE: usize = 18;

const LINES: [Line; 19] = [
    Line { key: "upscaler", name: "Upscaler", about: "Quem aumenta a imagem: DLSS (NVIDIA), FSR (AMD), XeSS (Intel) ou desligado (resolução cheia)." },
    Line { key: "frame_rate", name: "Limite de FPS", about: "O máximo de quadros por segundo que o jogo desenha." },
    Line { key: "frame_generation", name: "Geração de quadros", about: "Quadros a mais criados entre os do jogo (DLSS ou FSR): mais fluido, um pouco mais de atraso." },
    Line { key: "reflex", name: "NVIDIA Reflex", about: "Diminui o atraso entre o controle e a tela (placas NVIDIA)." },
    Line { key: "gamma", name: "Brilho", about: "O brilho geral da imagem." },
    Line { key: "upscaler_sharpener", name: "Afiador do DLSS", about: "Como a nitidez é aplicada depois do DLSS: RCAS ou CAS." },
    Line { key: "ray_reconstruction", name: "Ray Reconstruction", about: "Limpeza da imagem do DLSS para luz e reflexos (placas NVIDIA RTX)." },
    Line { key: "frame_warp", name: "Reflex 2 Frame Warp", about: "Ajusta o último quadro ao movimento da câmera para diminuir o atraso (NVIDIA)." },
    Line { key: "depth_of_field", name: "Profundidade de campo", about: "O desfoque do que está longe ou perto demais do foco da câmera." },
    Line { key: "vignette", name: "Vinheta", about: "O escurecimento dos cantos da tela." },
    Line { key: "aim_vignette", name: "Vinheta ao mirar e correr", about: "O escurecimento dos cantos ao mirar e em alta velocidade." },
    Line { key: "dark_edges", name: "Bordas escuras", about: "As bordas escuras da tela." },
    Line { key: "heat_haze", name: "Ondas de calor", about: "A distorção do ar quente sobre o asfalto e o fogo." },
    Line { key: "hdr", name: "HDR10", about: "Imagem em HDR, para telas que mostram HDR10." },
    Line { key: "hdr_peak_brightness", name: "Brilho máximo do HDR", about: "O brilho máximo da sua tela, em nits." },
    Line { key: "hdr_black_level", name: "Nível de preto do HDR", about: "O quanto o preto é escuro no HDR." },
    Line { key: "hdr_brightness", name: "Brilho do HDR", about: "O brilho geral da imagem em HDR." },
    Line { key: "hdr_paper_white", name: "Brilho do HUD no HDR", about: "O brilho do mapa, dos menus e dos textos em HDR." },
    Line {
        key: "",
        name: "Salvar configurações",
        about: "Grava agora no settings.ini as opções do Welcome to Vice destas abas (Upscaler, FPS, DLSS, HDR, efeitos de tela). Cada troca já é gravada na hora: este botão confirma.",
    },
];

const SIMPLE: [Section; 3] = [
    Section { title: "Qualidade", entries: &[Title(0x4AC), Title(0x4D4)] },
    Section { title: "Upscaler e nitidez", entries: &[Ours(0), Title(0x4A4), Title(0x5B0), Title(0x5B4)] },
    Section { title: "Desempenho e brilho", entries: &[Ours(1), Ours(2), Ours(3), Ours(4), Ours(SAVE)] },
];

const ADVANCED: [Section; 9] = [
    Section {
        title: "Sombras",
        entries: &[
            Title(0x4A0), Title(0x4B8), Title(0x5AC), Title(0x50C), Title(0x5A8), Title(0x59C), Title(0x5A0), Title(0x5A4),
            Title(0x5A9), Title(0x5C0), Title(0x614),
        ],
    },
    Section { title: "Luz e reflexos", entries: &[Title(0x4B4), Title(0x494), Title(0x4A8), Title(0x5E0), Title(0x4F4), Title(0x4C8)] },
    Section {
        title: "Distância e detalhe",
        entries: &[Title(0x524), Title(0x518), Title(0x5D4), Title(0x5D0), Title(0x5C8), Title(0x5BC), Title(0x4D0), Title(0x5CC), Title(0x584)],
    },
    Section {
        title: "Efeitos",
        entries: &[
            Title(0x4CC), Title(0x56C), Title(0x4C0), Title(0x578), Title(0x4D8), Title(0x5E4), Title(0x5E8), Title(0x4C4), Title(0x4BC),
            Title(0x500), Title(0x4FC), Title(0x508),
        ],
    },
    Section { title: "Efeitos de tela", entries: &[Ours(8), Ours(9), Ours(10), Ours(11), Ours(12)] },
    Section { title: "Personagens", entries: &[Title(0x4B0), Title(0x520), Title(0x514), Title(0x57C), Title(0x580)] },
    Section {
        title: "Água",
        entries: &[Title(0x4DC), Title(0x5EC), Title(0x5F8), Title(0x5FC), Title(0x5F0), Title(0x5F4), Title(0x600), Title(0x604), Title(0x608), Title(0x60C)],
    },
    Section { title: "DLSS e HDR", entries: &[Ours(5), Ours(6), Ours(7), Ours(13), Ours(14), Ours(15), Ours(16), Ours(17)] },
    Section { title: "Avançado", entries: &[Title(0x594), Title(0x510), Title(0x51C), Title(0x564), Title(0x568), Title(0x618), Ours(SAVE)] },
];

fn sections(tab: Building) -> &'static [Section] {
    match tab {
        Building::Simple => &SIMPLE,
        Building::Advanced => &ADVANCED,
        Building::Neither => &[],
    }
}

/// Our hash of a section's title (the tab, then its place).
const fn section_hash(tab: Building, i: usize) -> u32 {
    0x5746_0000 | (tab as u32) << 8 | i as u32
}

/// A section's order among the page's groups: the higher, the sooner (the
/// mouse's group, 100, shows over the mechanics', 90).
const fn section_order(i: usize) -> u32 {
    200 - i as u32
}

/// Our hashes of a row's name and description: the line in the low byte,
/// the count of changes ([`VERSION`]) in the next, so that a value changed
/// is a text the title has not seen.
const fn name_hash(i: usize, v: u32) -> u32 {
    0x5747_0000 | (v & 0xFF) << 8 | (i as u32 & 0xFF)
}
const fn about_hash(i: usize, v: u32) -> u32 {
    0x5748_0000 | (v & 0xFF) << 8 | (i as u32 & 0xFF)
}

/// Changes of our rows' values so far.
static VERSION: AtomicU32 = AtomicU32::new(0);
/// The count of changes the rows' texts show.
static SHOWN: AtomicU32 = AtomicU32::new(0);
/// Our rows' items (the item and its line), of both tabs' pages.
static ROWS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
/// The title's items built for the tab being built: the item and the place
/// of its value.
static BUILT: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
/// The lines whose last change takes effect at the next start (a bit each).
static LATER: AtomicU32 = AtomicU32::new(0);
/// The save row's word: 0 none yet, 1 written, 2 not written.
static SAVED: AtomicU8 = AtomicU8::new(0);
/// A row just changed, and when: until the focus is back on it (the keys of
/// [`nudge`]), the keys still go to it.
static NUDGED: Mutex<Option<(usize, Instant)>> = Mutex::new(None);
/// How long the keys still go to a row just changed.
const NUDGE_FOR: Duration = Duration::from_millis(700);

/// An item built for the tab being built (`super::item`).
pub(super) fn built(item: usize, off: usize) {
    if building() != Building::Neither && item != 0 {
        BUILT.lock().unwrap_or_else(|e| e.into_inner()).push((item, off));
    }
}

/// Our texts: the advanced tab's title, the sections' and the rows'.
pub(super) fn text(hash: u32) -> Option<String> {
    if hash == ADVANCED_TAB.2 {
        return Some("Gráficos avançados".to_owned());
    }
    match hash & 0xFFFF_0000 {
        0x5746_0000 => {
            let tab = match (hash >> 8) & 0xFF {
                1 => Building::Simple,
                2 => Building::Advanced,
                _ => return None,
            };
            sections(tab).get((hash & 0xFF) as usize).map(|s| s.title.to_owned())
        }
        0x5747_0000 | 0x5748_0000 => {
            let i = (hash & 0xFF) as usize;
            let line = LINES.get(i)?;
            let name = hash & 0xFFFF_0000 == 0x5747_0000;
            if i == SAVE {
                let word = match SAVED.load(Ordering::Acquire) {
                    1 => ": salvo",
                    2 => ": não foi possível salvar",
                    _ => "",
                };
                return Some(if name { format!("{}{word}", line.name) } else { format!("{}~n~~n~Enter ou A: salvar.", line.about) });
            }
            let value = value_of(line.key);
            let later = if LATER.load(Ordering::Acquire) & 1 << i != 0 { "~n~Vale ao abrir o jogo de novo." } else { "" };
            Some(if name {
                format!("{}: {value}", line.name)
            } else {
                format!("{}~n~~n~Agora: ~b~{value}~b~.{later}~n~Setas ou A: trocar.", line.about)
            })
        }
        _ => None,
    }
}

/// An option's choice as a row shows it, in Portuguese.
fn value_of(key: &str) -> String {
    crate::settings::option_text(key).map_or_else(|| "—".to_owned(), |(text, _)| shown(key, &text))
}

/// The layer's text of a choice in Portuguese.
fn shown(key: &str, text: &str) -> String {
    let word = |w: &str| -> String {
        match w {
            "default" => "Padrão".to_owned(),
            "off" => "Desligado".to_owned(),
            "on" => "Ligado".to_owned(),
            "boost" => "Ligado + Boost".to_owned(),
            "dlss" => "DLSS".to_owned(),
            "fsr" => "FSR".to_owned(),
            "xess" => "XeSS".to_owned(),
            "rcas" => "RCAS".to_owned(),
            "cas" => "CAS".to_owned(),
            "auto" => "Automático".to_owned(),
            "fixed" => "fixado".to_owned(),
            other => other.to_owned(),
        }
    };
    // "default (dlss)": the word and what is in the brackets, each its own.
    let mut out = String::new();
    for (i, part) in text.split('(').enumerate() {
        if i > 0 {
            out.push('(');
        }
        let (inner, rest) = part.split_once(')').map_or((part, None), |(a, b)| (a, Some(b)));
        out += &word(inner.trim_end());
        if inner.ends_with(' ') {
            out.push(' ');
        }
        if let Some(rest) = rest {
            out.push(')');
            out += rest;
        }
    }
    if key == "frame_rate" && out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out += " FPS";
    }
    out
}

/// Whether `tab` is one of ours: the simple tab is the title's Graphics tab.
pub(super) fn kind_of(tab: u32) -> Option<Building> {
    if tab == super::GRAPHICS {
        Some(Building::Simple)
    } else if tab == ADVANCED_TAB.0 {
        Some(Building::Advanced)
    } else {
        None
    }
}

/// A page's list of groups: their count and where they are.
const PAGE_GROUP_COUNT: usize = 0x21C;
const PAGE_GROUPS: usize = 0x220;
const GROUP_LEN: usize = 0x20;
const GROUP_COUNT: usize = 4;
const GROUP_ITEMS: usize = 8;
const GROUP_HASH: usize = 0x10;
const GROUP_ORDER: usize = 0x14;
/// The title's growth of a list (`{capacity, count, items}`) to a capacity:
/// `(list, capacity)`, as `+0x239E03B` calls it.
const GROW: usize = 0x22B_E480;
type Grow = unsafe extern "system" fn(usize, u32);

/// The group of `page` whose title's hash is `hash`.
fn find_group(page: usize, hash: u32) -> Option<usize> {
    let count = *read_words::<u32>(page + PAGE_GROUP_COUNT, 1)?.first()? as usize;
    let list = *read_words::<usize>(page + PAGE_GROUPS, 1)?.first()?;
    if count > 64 || list == 0 {
        return None;
    }
    (0..count).map(|i| list + i * GROUP_LEN).find(|&g| read_words::<u32>(g + GROUP_HASH, 1).is_some_and(|h| h[0] == hash))
}

/// The items of `group`.
fn items_of(group: usize) -> Vec<usize> {
    let Some(count) = read_words::<u32>(group + GROUP_COUNT, 1) else { return Vec::new() };
    let Some(list) = read_words::<usize>(group + GROUP_ITEMS, 1) else { return Vec::new() };
    if count[0] > 512 || list[0] == 0 {
        return Vec::new();
    }
    read_words::<usize>(list[0], count[0] as usize).unwrap_or_default()
}

/// `item` put last in `group`'s list, grown by the title's own growth when full.
///
/// # Safety
/// `group` is a group of the page the title is building.
unsafe fn push(base: usize, group: usize, item: usize) -> bool {
    let Some(head) = read_words::<u32>(group, 2) else { return false };
    let (capacity, count) = (head[0], head[1]);
    if count >= capacity {
        // SAFETY: the title's own function, on a list of its own.
        unsafe { std::mem::transmute::<usize, Grow>(base + GROW)(group, capacity + (capacity / 2).max(1)) };
    }
    let Some(head) = read_words::<u32>(group, 2) else { return false };
    let Some(list) = read_words::<usize>(group + GROUP_ITEMS, 1) else { return false };
    if head[1] >= head[0] || list[0] == 0 {
        return false;
    }
    // SAFETY: the list has room for one more (checked), the count follows.
    unsafe {
        ((list[0] + 8 * head[1] as usize) as *mut usize).write(item);
        ((group + GROUP_COUNT) as *mut u32).write(head[1] + 1);
    }
    true
}

/// In place of the title's walk for a page of `tab`: the title's walk over
/// its Graphics members (the advanced tab's page walked as the Graphics
/// tab's), then the page in our sections, with our rows.
///
/// # Safety
/// As the title's walk: `first`'s visitor is the title's, on the stack of
/// its builder of the page.
pub(super) unsafe fn walk(base: usize, settings: usize, first: usize, second: usize, visitor: usize, tab: Building) {
    BUILT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    BUILDING.store(tab as u8, Ordering::Release);
    let at = (visitor + keys_tab::VISITOR_TAB) as *mut u32;
    // SAFETY: the visitor's word, alive during the call; the title's own walk.
    unsafe {
        let was = at.read();
        at.write(super::GRAPHICS);
        std::mem::transmute::<usize, Walk>(base + keys_tab::WALK)(settings, first, second);
        at.write(was);
    }
    BUILDING.store(Building::Neither as u8, Ordering::Release);
    let Some(page) = read_words::<usize>(visitor + keys_tab::VISITOR_PAGE, 1).and_then(|w| w.first().copied()) else { return };
    // SAFETY: the page the title is building.
    let (placed, rows) = unsafe { regroup(base, page, tab) };
    tracing::info!(?tab, placed, rows, page = format_args!("{page:#x}"), "the title's Settings menu: Graphics tab built in our sections");
}

/// The page's items in `tab`'s sections, and our rows: how many of the
/// title's items were placed, and how many rows.
///
/// # Safety
/// `page` is the page the title is building.
unsafe fn regroup(base: usize, page: usize, tab: Building) -> (usize, usize) {
    let sections = sections(tab);
    let built: HashMap<usize, usize> = BUILT.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect();
    let (Some(a), Some(b)) = (find_group(page, TITLE_GROUPS[0]), find_group(page, TITLE_GROUPS[1])) else {
        tracing::warn!(?tab, "the title's Settings menu: the Graphics groups are not where we know them (left as the title made them)");
        return (0, 0);
    };
    // The title's items, by the place of their value; those of no place known go last.
    let mut by_place: HashMap<usize, usize> = HashMap::new();
    let mut unknown = Vec::new();
    for item in items_of(a).into_iter().chain(items_of(b)) {
        match built.get(&item) {
            Some(&off) => {
                by_place.insert(off, item);
            }
            None => unknown.push(item),
        }
    }
    // The sections past the first two, as groups of the page (the list may move).
    for (i, _) in sections.iter().enumerate().skip(2) {
        let key = [section_hash(tab, i), section_order(i)];
        // SAFETY: the title's own function, on the page it is building.
        unsafe { std::mem::transmute::<usize, AddGroup>(base + keys_tab::GROUP)(page, &key) };
    }
    // The title's two groups become the first two, emptied.
    for (i, title) in TITLE_GROUPS.iter().enumerate() {
        let Some(g) = find_group(page, *title) else { return (0, 0) };
        // SAFETY: a group of the page, its words of hash, order and count.
        unsafe {
            ((g + GROUP_HASH) as *mut u32).write(section_hash(tab, i));
            ((g + GROUP_ORDER) as *mut u32).write(section_order(i));
            ((g + GROUP_COUNT) as *mut u32).write(0);
        }
    }
    let v = VERSION.load(Ordering::Acquire);
    let mut rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    rows.retain(|&(item, line)| alive(item, line) && !sections.iter().any(|s| s.entries.iter().any(|e| matches!(e, Ours(l) if *l == line))));
    let (mut placed, mut made) = (0, 0);
    let mut last = 0;
    for (i, s) in sections.iter().enumerate() {
        let Some(g) = find_group(page, section_hash(tab, i)) else { continue };
        last = g;
        for e in s.entries {
            match *e {
                Title(off) => {
                    if let Some(item) = by_place.remove(&off) {
                        // SAFETY: a group of the page.
                        placed += usize::from(unsafe { push(base, g, item) });
                    }
                }
                Ours(line) => {
                    if !keys_tab::pool_has_room(base) {
                        continue;
                    }
                    // SAFETY: the title's own function, on a group of that page.
                    unsafe { std::mem::transmute::<usize, AddRow>(base + keys_tab::ROW)(g, 0, 0, name_hash(line, v), about_hash(line, v)) };
                    let item = keys_tab::last_item(g);
                    if item != 0 && read_words::<usize>(item, 1).as_deref() == Some(&[base + keys_tab::ROW_CLASS]) {
                        let class = keys_tab::row_class(base);
                        if class != 0 {
                            // SAFETY: the item just made, its first word (its class), ours a copy of it.
                            unsafe { (item as *mut usize).write(class) };
                            rows.push((item, line));
                            made += 1;
                        }
                    }
                }
            }
        }
    }
    // None lost: what has no section goes in the last.
    let rest: Vec<usize> = by_place.into_values().chain(unknown).collect();
    if !rest.is_empty() {
        tracing::warn!(items = rest.len(), "the title's Settings menu: Graphics items of no section of ours (put last)");
    }
    for item in rest {
        if last != 0 {
            // SAFETY: a group of the page.
            placed += usize::from(unsafe { push(base, last, item) });
        }
    }
    SHOWN.store(v, Ordering::Release);
    (placed, made)
}

/// Whether `item` is still a row of ours for `line`.
fn alive(item: usize, line: usize) -> bool {
    let class = keys_tab::row_class_made();
    class != 0
        && read_words::<usize>(item, 1).as_deref() == Some(&[class])
        && read_words::<u32>(item + keys_tab::ITEM_NAME, 1).is_some_and(|w| w[0] & 0xFFFF_00FF == 0x5747_0000 | line as u32)
}

/// Our rows get new hashes of their texts when a value changed, so the
/// title asks for them again.
pub(super) fn follow() {
    let v = VERSION.load(Ordering::Acquire);
    if SHOWN.swap(v, Ordering::AcqRel) == v {
        return;
    }
    let rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    for &(item, line) in rows.iter() {
        if alive(item, line) {
            // SAFETY: a live item of ours (checked), its two words of texts.
            unsafe {
                ((item + keys_tab::ITEM_NAME) as *mut u32).write_volatile(name_hash(line, v));
                ((item + keys_tab::ITEM_ABOUT) as *mut u32).write_volatile(about_hash(line, v));
            }
        }
    }
}

/// The line of our row chosen now, with Settings open (or of the row just
/// changed, while the focus goes away and back to it).
pub(crate) fn focused() -> Option<usize> {
    if let Some((line, at)) = *NUDGED.lock().unwrap_or_else(|e| e.into_inner())
        && at.elapsed() < NUDGE_FOR
        && keys_tab::focused_item().is_some()
    {
        return Some(line);
    }
    let item = keys_tab::focused_item()?;
    let rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    let &(_, line) = rows.iter().find(|&&(it, _)| it == item)?;
    alive(item, line).then_some(line)
}

/// A key on one of our rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Press {
    /// Left: the choice before.
    Back,
    /// Right: the next choice.
    Next,
    /// Enter or A: the next choice, or on the save row, save.
    Enter,
}

/// Our row's option one choice on or back, written and given to the title;
/// its texts follow, shown at once: the title makes the chosen row's texts
/// again only when the focus comes to it, so the focus goes to the next row
/// and back ([`nudge`]). On the save row, Enter writes every option again.
pub(crate) fn step(line: usize, press: Press) {
    let Some(l) = LINES.get(line) else { return };
    if line == SAVE {
        if press == Press::Enter {
            let ok = crate::settings::save_all();
            SAVED.store(if ok { 1 } else { 2 }, Ordering::Release);
            VERSION.fetch_add(1, Ordering::AcqRel);
            follow();
            nudge(line, true);
        }
        return;
    }
    if crate::settings::fixed(l.key) {
        keys_tab::value_box(l.name, "Fixado por uma variável: não muda aqui.".to_owned(), None);
        return;
    }
    let Some((_, later)) = crate::settings::option_step(l.key, press != Press::Back) else { return };
    if later {
        LATER.fetch_or(1 << line, Ordering::AcqRel);
    } else {
        LATER.fetch_and(!(1 << line), Ordering::AcqRel);
    }
    SAVED.store(0, Ordering::Release);
    VERSION.fetch_add(1, Ordering::AcqRel);
    follow();
    nudge(line, false);
}

/// The focus to the next row and back (to the row before and back for the
/// last row), so the title shows `line`'s new texts; the keys go to `line`
/// meanwhile.
fn nudge(line: usize, last: bool) {
    *NUDGED.lock().unwrap_or_else(|e| e.into_inner()) = Some((line, Instant::now()));
    super::menu_mouse::tap_away_and_back(last);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Each of the title's Graphics members is in one tab and one section at
    /// most, each line of ours in one section, and both tabs have two
    /// sections at least (the title's two groups become them).
    #[test]
    fn the_sections_hold_each_member_once() {
        let left: HashSet<usize> = [0x4F0, 0x4F8, 0x588, 0x58C, 0x590, 0x591].into();
        let mut members = HashSet::new();
        for &off in SIMPLE_A.iter().chain(&ADVANCED_A).chain(&ADVANCED_B) {
            assert!(members.insert(off), "{off:#x} twice");
            assert!(super::super::MEMBERS.iter().any(|m| m.0 == off), "{off:#x}");
            assert!(!left.contains(&off), "{off:#x} is left out");
        }
        assert_eq!(members.len() + left.len(), super::super::MEMBERS.len());
        assert!(ADVANCED_A.len() <= super::super::ADVANCED_SLOTS.len() && ADVANCED_B.len() <= super::super::GRAPHICS_SLOTS.len());
        for (tab, built) in [(Building::Simple, &SIMPLE_A[..]), (Building::Advanced, &[&ADVANCED_A[..], &ADVANCED_B[..]].concat()[..])] {
            let s = sections(tab);
            assert!(s.len() >= 2);
            let titles: Vec<usize> = s.iter().flat_map(|s| s.entries).filter_map(|e| if let Title(o) = e { Some(*o) } else { None }).collect();
            let mut a = titles.clone();
            a.sort_unstable();
            let mut b = built.to_vec();
            b.sort_unstable();
            assert_eq!(a, b, "{tab:?}");
        }
        let lines: Vec<usize> = SIMPLE.iter().chain(&ADVANCED).flat_map(|s| s.entries).filter_map(|e| if let Ours(l) = e { Some(*l) } else { None }).collect();
        let mut sorted = lines.clone();
        sorted.sort_unstable();
        // (The save row is last on both tabs.)
        assert_eq!(sorted.iter().filter(|&&l| l == SAVE).count(), 2);
        sorted.dedup();
        assert_eq!(sorted, (0..LINES.len()).collect::<Vec<_>>());
        for tab in [Building::Simple, Building::Advanced] {
            assert!(matches!(sections(tab).last().and_then(|s| s.entries.last()), Some(Ours(SAVE))), "{tab:?}");
        }
    }

    #[test]
    fn our_lines_are_the_layers_options_and_no_title_field_on_the_tabs() {
        for line in LINES.iter().filter(|l| !l.key.is_empty()) {
            let def = larp_game::settings::SETTINGS.iter().find(|d| d.key == line.key).unwrap_or_else(|| panic!("{}", line.key));
            if let larp_game::settings::Target::Field { at, .. } = def.target {
                assert!(!super::super::MEMBERS.iter().any(|m| m.0 == at), "{} is a member of the tab", line.key);
            }
            assert!(!line.about.contains('~'));
        }
    }

    #[test]
    fn texts_by_hash() {
        assert_eq!(text(ADVANCED_TAB.2).as_deref(), Some("Gráficos avançados"));
        assert_eq!(text(section_hash(Building::Simple, 0)).as_deref(), Some("Qualidade"));
        assert_eq!(text(section_hash(Building::Advanced, 8)).as_deref(), Some("Avançado"));
        assert_eq!(text(section_hash(Building::Advanced, 9)), None);
        assert!(text(name_hash(1, 3)).unwrap().starts_with("Limite de FPS: "));
        assert!(text(about_hash(17, 0)).unwrap().contains("Agora: ~b~"));
        assert_eq!(text(name_hash(LINES.len(), 0)), None);
        assert_eq!(text(name_hash(SAVE, 0)).as_deref(), Some("Salvar configurações"));
        assert!(text(about_hash(SAVE, 0)).unwrap().ends_with("Enter ou A: salvar."));
        assert!(LINES[SAVE].key.is_empty() && LINES[..SAVE].iter().all(|l| !l.key.is_empty()));
        // (Ours never meet the title's or the other tabs' hashes.)
        for h in [section_hash(Building::Advanced, 0), name_hash(0, 0), about_hash(0, 0)] {
            assert!(!matches!(h >> 16, 0x574A..=0x574E | 0x5754 | 0x5755));
        }
    }

    #[test]
    fn choices_in_portuguese() {
        assert_eq!(shown("upscaler", "default (dlss)"), "Padrão (DLSS)");
        assert_eq!(shown("reflex", "boost"), "Ligado + Boost");
        assert_eq!(shown("frame_rate", "30"), "30 FPS");
        assert_eq!(shown("frame_rate", "default"), "Padrão");
        assert_eq!(shown("vignette", "off (fixed)"), "Desligado (fixado)");
        assert_eq!(shown("frame_generation", "2x"), "2x");
    }

    /// A page's groups as the title lays them out: found by hash, read and
    /// added to.
    #[test]
    fn groups_are_found_and_read() {
        let items = [0x11usize, 0x22, 0x33];
        let mut groups = [0u32; 16];
        let list = items.as_ptr() as usize;
        groups[8 + 1] = 3;
        groups[8 + 2] = list as u32;
        groups[8 + 3] = (list >> 32) as u32;
        groups[8 + 4] = TITLE_GROUPS[1];
        groups[4] = TITLE_GROUPS[0];
        let mut page = vec![0u8; 0x230];
        page[PAGE_GROUP_COUNT..PAGE_GROUP_COUNT + 4].copy_from_slice(&2u32.to_le_bytes());
        page[PAGE_GROUPS..PAGE_GROUPS + 8].copy_from_slice(&(groups.as_ptr() as usize).to_le_bytes());
        let p = page.as_ptr() as usize;
        let g = groups.as_ptr() as usize;
        assert_eq!(find_group(p, TITLE_GROUPS[0]), Some(g));
        assert_eq!(find_group(p, TITLE_GROUPS[1]), Some(g + GROUP_LEN));
        assert_eq!(find_group(p, 0x1234), None);
        assert_eq!(items_of(g + GROUP_LEN), items);
        assert!(items_of(g).is_empty());
    }
}
