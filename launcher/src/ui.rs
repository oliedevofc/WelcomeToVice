//! How the window looks, in the manner of a console's full screen: tabs changed with LB and RB, cards, a white ring
//! around what is chosen, the art of the player's own copy behind (read from it at run time; nothing of the title is
//! in the launcher). The colors are the title's own pause menu (photos of 03/12), with green for the main button and
//! what is done. Every paint makes the list of what can be clicked or chosen ([`Hit`]): the controller, the keyboard
//! and the mouse move one same choice.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Instant, SystemTime};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::{Canvas, Image, Layer, argb};
use crate::pad::{Dir, Power};
use crate::settings::{SCREEN, Setting, plain_title};
use crate::steps::{COMMIT, Kind, MIN_BUILD, Part, Step, Wipe, lock, took};
use crate::{Act, App, Place, pc, update};

/// The tabs, in their order; the pages after them open from cards and the menu.
pub const TABS: usize = 11;
pub const HOME: usize = 0;
pub const NEEDS: usize = 1;
pub const PREPARE: usize = 2;
pub const DISPLAY: usize = 3;
pub const IMAGE: usize = 4;
pub const CONTROLS: usize = 5;
pub const TROPHIES: usize = 6;
pub const SETTINGS: usize = 7;
pub const FOLDERS: usize = 8;
pub const LOG: usize = 9;
pub const MODS: usize = 10;
pub const UPDATES: usize = 11;
pub const CREDITS: usize = 12;
/// A mod's own page (opened from Mods, under its tab).
pub const MOD_PAGE: usize = 13;
pub const PAGES: usize = 14;
const NAMES: [&str; PAGES] = [
    "Início",
    "Para jogar",
    "Preparar",
    "Tela",
    "Imagem",
    "Controles",
    "Conquistas",
    "Ajustes",
    "Pastas",
    "Registro",
    "Mods",
    "Atualizações",
    "Créditos",
    "Mod",
];

/// Everything is laid out in a screen this many units tall and scaled to the window, as a console's screen is.
pub const UNITS: f32 = 1080.0;
const LEFT: f32 = 96.0;
const RIGHT: f32 = 64.0;
const ROW: f32 = 58.0;
const TROPHY: f32 = 104.0;
const TROPHY_STEP: f32 = 116.0;
const LOG_LINE: f32 = 25.0;
const MOD_TOP: f32 = 256.0;
const MOD_BOTTOM: f32 = 990.0;
const MOD: f32 = 104.0;
const MOD_STEP: f32 = 116.0;
const FOCUS_MS: f32 = 150.0;
const SLIDE_MS: f32 = 220.0;

pub const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | g << 8 | b << 16
}
// The title's own pause menu (photos of 03/12): its panel #20202c, its text #f1f1f0, its yellow #ecca64.
pub const BACK: COLORREF = rgb(0x20, 0x20, 0x2c);
const CARD: COLORREF = rgb(0x2a, 0x2b, 0x38);
pub const CARD_LIT: COLORREF = rgb(0x38, 0x3a, 0x4a);
pub const TEXT: COLORREF = rgb(0xf1, 0xf1, 0xf0);
const DIM: COLORREF = rgb(0x97, 0x97, 0xa1);
const FAINT: COLORREF = rgb(0x69, 0x6c, 0x7c);
const GOOD: COLORREF = rgb(0x96, 0xc2, 0x97);
const WARN: COLORREF = rgb(0xec, 0xca, 0x64);
const BAD: COLORREF = rgb(0xde, 0x73, 0x66);
const WHITE: COLORREF = rgb(0xff, 0xff, 0xff);
// The green he chose on 03/12 (the preview's "verde"), and its lighter shade for words.
const GREEN: COLORREF = rgb(0x10, 0x7c, 0x10);
const GREEN_LIT: COLORREF = rgb(0x1a, 0x93, 0x1a);
const MINT: COLORREF = rgb(0x6c, 0xc4, 0x5c);

#[derive(Clone)]
pub struct Hit {
    pub rect: RECT,
    pub act: Act,
    /// Where a text field over it begins.
    pub edit_from: i32,
    /// Whether the controller and the keyboard can choose it (tabs and arrows are for the mouse).
    pub focus: bool,
}

/// The faces: the variable Segoe of Windows 11, or the Segoe of Windows 10.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum F {
    Big,
    Title,
    Semi,
    Text,
    Cap,
    Icon,
    Mono,
}

pub struct Fonts {
    scale: f32,
    faces: Vec<(F, Vec<u16>, i32)>,
    made: RefCell<HashMap<(F, u32), HFONT>>,
}

fn families() -> HashSet<String> {
    unsafe extern "system" fn each(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, all: LPARAM) -> i32 {
        // SAFETY: Windows gives a font for each family; `all` is the set below, alive through the call.
        unsafe {
            let all = &mut *(all as *mut HashSet<String>);
            let name = &(*font).lfFaceName;
            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            all.insert(String::from_utf16_lossy(&name[..end]));
        }
        1
    }
    let mut all = HashSet::new();
    // SAFETY: the screen's context is asked and given back; the set lives through the call.
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let mut want: LOGFONTW = std::mem::zeroed();
        want.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesExW(dc, &want, Some(each), &raw mut all as LPARAM, 0);
        ReleaseDC(std::ptr::null_mut(), dc);
    }
    all
}

impl Fonts {
    pub fn new(scale: f32) -> Fonts {
        let have = families();
        let pick = |f: F, want: &str, weight: i32, or: &str, or_weight: i32| {
            if have.contains(want) { (f, pc::wide(want), weight) } else { (f, pc::wide(or), or_weight) }
        };
        Fonts {
            scale,
            faces: vec![
                pick(F::Big, "Segoe UI Variable Display", 700, "Segoe UI", 700),
                pick(F::Title, "Segoe UI Variable Display Semib", 600, "Segoe UI Semibold", 600),
                pick(F::Semi, "Segoe UI Variable Text Semibold", 600, "Segoe UI Semibold", 600),
                pick(F::Text, "Segoe UI Variable Text", 400, "Segoe UI", 400),
                pick(F::Cap, "Segoe UI Variable Small Semibol", 600, "Segoe UI Semibold", 600),
                pick(F::Icon, "Segoe Fluent Icons", 400, "Segoe MDL2 Assets", 400),
                (F::Mono, pc::wide("Consolas"), 400),
            ],
            made: RefCell::new(HashMap::new()),
        }
    }
    /// The window's size changed: the fonts are made again, at the new size, as they are asked for.
    pub fn set_scale(&mut self, scale: f32) {
        if (scale - self.scale).abs() > 0.0005 {
            self.forget();
            self.scale = scale;
        }
    }
    fn forget(&self) {
        for (_, font) in self.made.borrow_mut().drain() {
            // SAFETY: made here; no context holds it between paints.
            unsafe { DeleteObject(font) };
        }
    }
    /// The face at `size` units.
    pub fn get(&self, f: F, size: f32) -> HFONT {
        let key = (f, (size * 10.0) as u32);
        if let Some(font) = self.made.borrow().get(&key) {
            return *font;
        }
        let (_, face, weight) = self.faces.iter().find(|x| x.0 == f).unwrap_or(&self.faces[3]);
        // SAFETY: the face's name ends in zero.
        let font = unsafe {
            CreateFontW(
                -(size * self.scale).round().max(1.0) as i32,
                0,
                0,
                0,
                *weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                0,
                face.as_ptr(),
            )
        };
        self.made.borrow_mut().insert(key, font);
        font
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        self.forget();
    }
}

/// The title bar in the window's dark (when it is a window).
pub fn dark_title(hwnd: HWND) {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: HWND, what: u32, value: *const core::ffi::c_void, size: u32) -> i32;
    }
    let on = 1i32;
    let color = BACK;
    // SAFETY: both values are four bytes; a Windows without the attribute refuses it.
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, (&raw const on).cast(), 4);
        DwmSetWindowAttribute(hwnd, 35, (&raw const color).cast(), 4);
    }
}

/// What the player's copy shows of itself (its name and pictures), read when its folder is chosen.
#[derive(Default)]
pub struct Look {
    game: PathBuf,
    read: bool,
    pub title: String,
    splash: Option<Image>,
    soft: Option<Image>,
    logo: Option<Image>,
    /// The two backgrounds at the window's size: the main page's, and the others' (softened).
    back: Option<(Layer, Layer)>,
    buffer: Option<Layer>,
}

/// A text file in UTF-8 or UTF-16 (with its mark).
fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some(text.trim_start_matches('\u{feff}').to_owned())
}

/// An attribute's value in the copy's configuration (`name="value"`).
fn attribute(text: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let at = text.find(&key)? + key.len();
    let rest = &text[at..];
    let value = &rest[..rest.find('"')?];
    Some(value.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

impl Look {
    /// Reads the name and the pictures again if the copy's folder changed.
    pub fn read(&mut self, game: &Path) {
        if self.read && self.game == game {
            return;
        }
        self.read = true;
        self.game = game.to_path_buf();
        self.back = None;
        self.splash = None;
        self.soft = None;
        self.logo = None;
        self.title = "Grand Theft Auto VI".into();
        if game.as_os_str().is_empty() {
            return;
        }
        let text = read_text(&game.join("MicrosoftGame.Config")).unwrap_or_default();
        if let Some(name) = attribute(&text, "DefaultDisplayName").filter(|n| !n.trim().is_empty() && n.len() < 80) {
            self.title = name.trim().to_owned();
        }
        // (Only a name of a file in the folder itself.)
        let picture = |attr: &str, or: &str| {
            let name = attribute(&text, attr).unwrap_or_else(|| or.to_owned());
            let plain = !name.is_empty() && !name.contains(['\\', '/', ':']) && !name.starts_with('.');
            if plain { Image::load(&game.join(name)) } else { None }
        };
        self.splash = picture("SplashScreenImage", "xbs_splash.png");
        self.soft = self.splash.as_ref().and_then(Image::soft);
        self.logo = picture("Square480x480Logo", "xbs_logo_480.png");
    }
}

/// One achievement as the engine keeps it: its number, how far (percent) and when it was unlocked.
#[derive(Clone, Debug, PartialEq)]
pub struct Trophy {
    pub id: String,
    pub percent: u32,
    pub when: String,
}

/// The achievements the engine kept on this PC (`<saves>\<title>\xbox\conquistas.txt`), and the names the player gave
/// them (`nomes.txt`, beside it).
#[derive(Default)]
pub struct Trophies {
    pub dir: PathBuf,
    stamp: Option<(Option<SystemTime>, Option<SystemTime>)>,
    pub list: Vec<Trophy>,
    pub names: BTreeMap<String, String>,
}

fn changed_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn parse_trophies(text: &str) -> Vec<Trophy> {
    let mut all: Vec<Trophy> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split('\t');
            let id = parts.next()?.trim().to_owned();
            let percent = parts.next().and_then(|p| p.trim().parse::<u32>().ok()).unwrap_or(0).min(100);
            let when = parts.next().unwrap_or("").trim().to_owned();
            (!id.is_empty()).then_some(Trophy { id, percent, when })
        })
        .collect();
    // (Unlocked first, the newest first; then the nearest to done.)
    all.sort_by(|a, b| (b.percent >= 100).cmp(&(a.percent >= 100)).then(b.when.cmp(&a.when)).then(b.percent.cmp(&a.percent)));
    all
}

pub fn parse_names(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(id, name)| (id.trim().to_owned(), name.trim().to_owned()))
        .filter(|(id, name)| !id.is_empty() && !id.starts_with('#') && !name.is_empty())
        .collect()
}

impl Trophies {
    /// Reads them again if the files changed; says whether anything did.
    pub fn read(&mut self, saves: &Path) -> bool {
        // (The title's folder with the newest file: there is one title.)
        let dir = std::fs::read_dir(saves)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join("xbox"))
            .filter(|d| d.join("conquistas.txt").is_file())
            .max_by_key(|d| changed_at(&d.join("conquistas.txt")))
            .unwrap_or_default();
        let stamp = Some((changed_at(&dir.join("conquistas.txt")), changed_at(&dir.join("nomes.txt"))));
        if dir == self.dir && stamp == self.stamp {
            return false;
        }
        self.list = parse_trophies(&read_text(&dir.join("conquistas.txt")).unwrap_or_default());
        self.names = parse_names(&read_text(&dir.join("nomes.txt")).unwrap_or_default());
        self.dir = dir;
        self.stamp = stamp;
        true
    }
    pub fn unlocked(&self) -> usize {
        self.list.iter().filter(|t| t.percent >= 100).count()
    }
    pub fn name(&self, id: &str) -> String {
        self.names.get(id).cloned().unwrap_or_else(|| format!("Conquista nº {id}"))
    }
    /// Gives one a name (empty: back to its number), in `nomes.txt`.
    pub fn set_name(&mut self, id: &str, name: &str) -> std::io::Result<()> {
        if self.dir.as_os_str().is_empty() {
            return Err(std::io::Error::other("ainda não há conquistas"));
        }
        let file = self.dir.join("nomes.txt");
        let old = read_text(&file).unwrap_or_default();
        let mut text: String = old
            .lines()
            .filter(|l| l.split_once('=').is_none_or(|(n, _)| n.trim() != id))
            .map(|l| format!("{l}\r\n"))
            .collect();
        let name = name.replace(['\r', '\n', '='], " ");
        if !name.trim().is_empty() {
            text += &format!("{id}={}\r\n", name.trim());
        }
        std::fs::write(&file, text)?;
        self.stamp = None;
        Ok(())
    }
    /// Those the filter shows: all, unlocked, or under way.
    pub fn shown(&self, filter: u8) -> Vec<&Trophy> {
        self.list
            .iter()
            .filter(|t| match filter {
                1 => t.percent >= 100,
                2 => t.percent < 100,
                _ => true,
            })
            .collect()
    }
}

/// What only the window keeps: the copy's look, the achievements, the menu, the animations.
#[derive(Default)]
pub struct View {
    pub look: Look,
    pub trophies: Trophies,
    pub filter: u8,
    pub menu: bool,
    menu_back: Option<Act>,
    /// The mod whose page is open, the question over it (installing: true) and what was chosen before it.
    pub mod_id: String,
    pub mod_ask: Option<bool>,
    ask_back: Option<Act>,
    home_back: Option<Act>,
    focus_at: Option<Instant>,
    slide_at: Option<Instant>,
    /// Whether the last command came from the controller (its glyphs are shown, else the keyboard's keys).
    pub pad: bool,
    most: [f32; PAGES],
    pub minute: u16,
    pub mouse: (i32, i32),
    /// The last games, oldest first (the diary on Início).
    pub diary: Vec<crate::diario::Entry>,
}

impl View {
    /// As at the start: the diary read.
    pub fn with_diary() -> View {
        View { diary: crate::diario::load(), ..View::default() }
    }
}

#[derive(Clone, Copy)]
struct Box2 {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const fn bx(x: f32, y: f32, w: f32, h: f32) -> Box2 {
    Box2 { x, y, w, h }
}

struct Pen<'a> {
    dc: HDC,
    g: &'a Canvas,
    s: f32,
    /// How far down the page's content is drawn (the page coming in).
    dy: f32,
    fonts: &'a Fonts,
    focus: Option<&'a Act>,
    hover: Option<&'a Act>,
    /// How far the ring around what is chosen has grown (0 to 1).
    grow: f32,
    hits: Vec<Hit>,
    /// What rows may be clicked in.
    clip: Option<RECT>,
    pad: bool,
    /// The pad last pressed is a PlayStation pad: its glyphs are its buttons' shapes.
    ps: bool,
    most: f32,
}

/// A PlayStation pad's face buttons, as the glyphs draw them.
const CROSS: &str = "\u{2715}";
const CIRCLE: &str = "\u{25CB}";
const SQUARE: &str = "\u{25A1}";
const TRIANGLE: &str = "\u{25B3}";

/// An Xbox pad's glyph as the pad last pressed has it (`ps`: a PlayStation pad's shapes and names).
fn button(ps: bool, g: &'static str) -> &'static str {
    if !ps {
        return g;
    }
    match g {
        "A" => CROSS,
        "B" => CIRCLE,
        "X" => SQUARE,
        "Y" => TRIANGLE,
        "LB" => "L1",
        "RB" => "R1",
        "LB RB" => "L1 R1",
        "LT RT" => "L2 R2",
        other => other,
    }
}

/// A glyph drawn in a ring (a face button or the menu's), not a key's cap.
fn round_glyph(g: &str) -> bool {
    matches!(g, "A" | "B" | "X" | "Y" | "≡" | CROSS | CIRCLE | SQUARE | TRIANGLE)
}

impl Pen<'_> {
    /// A PlayStation pad's face button's shape (`g`), `r` from its middle at `(cx, cy)`.
    fn shape(&self, cx: f32, cy: f32, r: f32, g: &str, color: COLORREF) {
        let (x, y, _, _) = self.px(bx(cx, cy, 0.0, 0.0));
        let (r, line, c) = (r * self.s, 1.8 * self.s, argb(color, 255));
        match g {
            CROSS => {
                let a = r * 0.75;
                self.g.lines(&[(x - a, y - a), (x + a, y + a)], false, c, line);
                self.g.lines(&[(x - a, y + a), (x + a, y - a)], false, c, line);
            }
            CIRCLE => self.g.ellipse_line((x - r * 0.85, y - r * 0.85, r * 1.7, r * 1.7), c, line),
            SQUARE => {
                let h = r * 0.72;
                self.g.lines(&[(x - h, y - h), (x + h, y - h), (x + h, y + h), (x - h, y + h)], true, c, line);
            }
            _ => self.g.lines(&[(x, y - r * 0.82), (x + r * 0.88, y + r * 0.62), (x - r * 0.88, y + r * 0.62)], true, c, line),
        }
    }
    fn px(&self, b: Box2) -> (f32, f32, f32, f32) {
        (b.x * self.s, (b.y + self.dy) * self.s, b.w * self.s, b.h * self.s)
    }
    fn rect(&self, b: Box2) -> RECT {
        let (x, y, w, h) = self.px(b);
        RECT { left: x.round() as i32, top: y.round() as i32, right: (x + w).round() as i32, bottom: (y + h).round() as i32 }
    }
    fn font(&self, f: F, size: f32) -> HFONT {
        self.fonts.get(f, size)
    }
    fn fill(&self, b: Box2, color: COLORREF, alpha: u8) {
        self.g.rect(self.px(b), argb(color, alpha));
    }
    fn glass(&self, b: Box2, r: f32, color: COLORREF, alpha: u8) {
        self.g.round(self.px(b), r * self.s, argb(color, alpha));
    }
    fn outline(&self, b: Box2, r: f32, color: COLORREF, alpha: u8, width: f32) {
        self.g.round_line(self.px(b), r * self.s, argb(color, alpha), width * self.s);
    }
    fn dot(&self, cx: f32, cy: f32, r: f32, color: COLORREF) {
        self.g.ellipse(self.px(bx(cx - r, cy - r, r * 2.0, r * 2.0)), argb(color, 255));
    }
    /// The white ring around what is chosen; it grows out of the item when the choice moves.
    fn ring(&self, b: Box2, r: f32) {
        let o = 1.5 + 4.5 * self.grow;
        let alpha = (110.0 + 145.0 * self.grow) as u8;
        self.outline(bx(b.x - o, b.y - o, b.w + o * 2.0, b.h + o * 2.0), r + o * 0.7, WHITE, alpha, 3.0);
    }
    fn text_flags(&self, b: Box2, text: &str, font: HFONT, color: COLORREF, flags: DRAW_TEXT_FORMAT) {
        let text = crate::lang::tr(text);
        let mut r = self.rect(b);
        let mut t: Vec<u16> = text.encode_utf16().collect();
        // (No text: an empty vector has no address to give, and Windows reads there all the same.)
        if t.is_empty() || r.left >= r.right || r.top >= r.bottom {
            return;
        }
        let len = t.len() as i32;
        t.extend([0; 8]);
        self.g.flush();
        // SAFETY: the text's length is given, with room after it; the font lives as long as the window.
        unsafe {
            SelectObject(self.dc, font);
            SetTextColor(self.dc, color);
            DrawTextW(self.dc, t.as_mut_ptr(), len, &mut r, flags | DT_NOPREFIX);
        }
    }
    fn text(&self, b: Box2, text: &str, font: HFONT, color: COLORREF) {
        self.text_flags(b, text, font, color, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }
    fn right(&self, b: Box2, text: &str, font: HFONT, color: COLORREF) {
        self.text_flags(b, text, font, color, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_RIGHT);
    }
    fn center(&self, b: Box2, text: &str, font: HFONT, color: COLORREF) {
        self.text_flags(b, text, font, color, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_CENTER);
    }
    fn wrap(&self, b: Box2, text: &str, font: HFONT, color: COLORREF) {
        self.text_flags(b, text, font, color, DT_WORDBREAK | DT_END_ELLIPSIS | DT_EDITCONTROL);
    }
    /// Letters spaced out (the small captions in capitals).
    fn spaced(&self, b: Box2, text: &str, size: f32, color: COLORREF) {
        // SAFETY: the spacing is put back after.
        unsafe { SetTextCharacterExtra(self.dc, (2.0 * self.s).round() as i32) };
        self.text(b, text, self.font(F::Cap, size), color);
        // SAFETY: as above.
        unsafe { SetTextCharacterExtra(self.dc, 0) };
    }
    /// A glyph of Windows' icon face, in the middle of `b`.
    fn icon(&self, b: Box2, code: u32, size: f32, color: COLORREF) {
        let c = char::from_u32(code).unwrap_or(' ').to_string();
        self.center(b, &c, self.font(F::Icon, size), color);
    }
    /// How tall `text` comes out wrapped at `w`.
    fn height(&self, w: f32, text: &str, font: HFONT) -> f32 {
        let text = crate::lang::tr(text);
        let mut t: Vec<u16> = text.encode_utf16().collect();
        let mut r = self.rect(bx(0.0, -self.dy, w, 1.0));
        if t.is_empty() || r.right <= r.left {
            return 0.0;
        }
        let len = t.len() as i32;
        t.extend([0; 8]);
        // SAFETY: the text's length is given, with room after it; only the rectangle is written.
        unsafe {
            SelectObject(self.dc, font);
            DrawTextW(self.dc, t.as_mut_ptr(), len, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
        }
        (r.bottom - r.top) as f32 / self.s
    }
    /// Lines one under another, as many as fit, and only the last one shown cut short.
    fn lines_fit(&self, b: Box2, lines: &[String], font: HFONT, color: COLORREF) {
        let one = self.height(b.w, "X", font);
        let mut shown = String::new();
        for line in lines.iter().map(|l| crate::lang::tr(l).into_owned()) {
            if !shown.is_empty() && self.height(b.w, &shown, font) + one > b.h + 0.5 {
                break;
            }
            shown = if shown.is_empty() { line } else { format!("{shown}\r\n{line}") };
            if self.height(b.w, &shown, font) > b.h + 0.5 {
                break;
            }
        }
        self.wrap(b, &shown, font, color);
    }
    fn width(&self, text: &str, font: HFONT) -> f32 {
        let text = crate::lang::tr(text);
        let t: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        // SAFETY: the text's length is given.
        unsafe {
            SelectObject(self.dc, font);
            GetTextExtentPoint32W(self.dc, t.as_ptr(), t.len() as i32, &mut size);
        }
        size.cx as f32 / self.s
    }
    fn on(&mut self, b: Box2, act: Act, focus: bool) {
        let mut rect = self.rect(b);
        if let Some(c) = self.clip {
            rect.top = rect.top.max(c.top);
            rect.bottom = rect.bottom.min(c.bottom);
            if rect.top >= rect.bottom {
                return;
            }
        }
        self.hits.push(Hit { rect, act, edit_from: rect.left, focus });
    }
    fn chosen(&self, act: &Act) -> bool {
        self.focus == Some(act)
    }
    fn under(&self, act: &Act) -> bool {
        self.hover == Some(act)
    }
    /// Only what is inside `b` is drawn (and clicked), or everything again.
    fn clip_to(&mut self, b: Option<Box2>) {
        let rect = b.map(|b| self.rect(b));
        self.clip = rect;
        // SAFETY: the region is copied by the context, then freed; GDI+ gets the same rectangle.
        unsafe {
            match rect {
                Some(r) => {
                    let region = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                    SelectClipRgn(self.dc, region);
                    DeleteObject(region);
                }
                None => {
                    SelectClipRgn(self.dc, std::ptr::null_mut());
                }
            }
        }
        self.g.clip(rect.map(|r| (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)));
    }

    /// A picture in `b`, inside what the list shows (`cover`: filling it).
    fn picture(&self, image: &Image, b: Box2, r: f32, cover: bool) {
        let within = self.clip.map(|c| (c.left as f32, c.top as f32, (c.right - c.left) as f32, (c.bottom - c.top) as f32));
        self.g.picture(image, self.px(b), r * self.s, cover, within);
    }

    /// A button: the loud one green, the others see-through. What cannot be used now cannot be chosen either.
    fn button(&mut self, b: Box2, label: &str, icon: Option<u32>, act: Act, loud: bool, able: bool) {
        let lit = able && (self.chosen(&act) || self.under(&act));
        let (fill, alpha, ink) = match (able, loud) {
            (false, _) => (CARD, 200, FAINT),
            (true, true) => (if lit { GREEN_LIT } else { GREEN }, 255, WHITE),
            (true, false) => (WHITE, if lit { 64 } else { 30 }, TEXT),
        };
        self.glass(b, 6.0, fill, alpha);
        let size = if b.h >= 60.0 { 24.0 } else if b.h >= 44.0 { 19.0 } else { 17.0 };
        let font = self.font(F::Semi, size);
        let icon_w = if icon.is_some() { size + 14.0 } else { 0.0 };
        let tw = (self.width(label, font) + icon_w).min(b.w - 16.0);
        let x = b.x + (b.w - tw) / 2.0;
        if let Some(code) = icon {
            self.icon(bx(x, b.y, size + 2.0, b.h), code, size, ink);
        }
        self.text(bx(x + icon_w, b.y, tw - icon_w + 4.0, b.h), label, font, ink);
        if able {
            self.on(b, act.clone(), true);
            if self.chosen(&act) {
                self.ring(b, 6.0);
            }
        }
    }
    /// A glyph of the controller (A, B, X, Y, ≡, a PlayStation pad's shapes) or a key, as the hints show it; its
    /// width.
    fn glyph(&self, x: f32, cy: f32, g: &str) -> f32 {
        if round_glyph(g) {
            self.g.ellipse_line(self.px(bx(x + 1.0, cy - 14.0, 28.0, 28.0)), argb(TEXT, 255), 2.0 * self.s);
            if g == "≡" {
                self.icon(bx(x, cy - 15.0, 30.0, 30.0), 0xE700, 12.0, TEXT);
            } else if [CROSS, CIRCLE, SQUARE, TRIANGLE].contains(&g) {
                self.shape(x + 15.0, cy, 7.0, g, TEXT);
            } else {
                self.center(bx(x, cy - 14.0, 30.0, 29.0), g, self.font(F::Cap, 15.0), TEXT);
            }
            return 30.0;
        }
        let font = self.font(F::Cap, 13.0);
        let w = self.width(g, font) + 16.0;
        self.outline(bx(x, cy - 13.0, w, 26.0), 7.0, TEXT, 255, 2.0);
        self.center(bx(x, cy - 13.0, w, 26.0), g, font, TEXT);
        w
    }

    /// A low card of the main page: its icon at the left, its name and how it stands beside it.
    fn small_tile(&mut self, b: Box2, icon: u32, title: &str, (status, color): (&str, COLORREF), act: Act) {
        let picked = self.chosen(&act);
        let lit = picked || self.under(&act);
        self.glass(b, 8.0, if lit { CARD_LIT } else { CARD }, 235);
        self.icon(bx(b.x + 12.0, b.y, 40.0, b.h), icon, 26.0, TEXT);
        self.text(bx(b.x + 58.0, b.y + 12.0, b.w - 66.0, 30.0), title, self.font(F::Semi, 18.0), TEXT);
        self.dot(b.x + 63.0, b.y + 57.0, 3.5, color);
        let shown = if color == DIM || color == FAINT { DIM } else { color };
        self.text(bx(b.x + 72.0, b.y + 44.0, b.w - 80.0, 26.0), status, self.font(F::Text, 14.0), shown);
        self.on(b, act, true);
        if picked {
            self.ring(b, 8.0);
        }
    }
    /// A line of a list in a card: its icon, name, how it stands, maybe a word of help and what A does.
    fn line(&mut self, b: Box2, l: &Line, act: Act) {
        let picked = self.chosen(&act);
        self.glass(b, 8.0, if picked { CARD_LIT } else { CARD }, if picked { 255 } else { 235 });
        let cy = b.y + b.h / 2.0;
        self.icon(bx(b.x + 18.0, cy - 22.0, 52.0, 44.0), l.icon, 26.0, TEXT);
        let action_w = l.action.as_ref().map_or(0.0, |(label, _, _)| self.width(label, self.font(F::Semi, 18.0)) + 76.0);
        let tw = b.w - 84.0 - action_w - 16.0;
        let tall = !l.help.is_empty() && b.h >= 90.0;
        // (With the help: three lines, the last one clear of the card's edge.)
        let top = if tall { b.y + 6.0 } else { b.y + b.h / 2.0 - 34.0 };
        let gap = if tall { 30.0 } else { 34.0 };
        self.text(bx(b.x + 84.0, top, tw, 32.0), l.name, self.font(F::Semi, 21.0), TEXT);
        self.dot(b.x + 89.0, top + gap + 14.0, 4.0, l.color);
        self.text(bx(b.x + 100.0, top + gap, tw - 16.0, 28.0), &l.word, self.font(F::Text, 17.0), l.color);
        if tall {
            self.text(bx(b.x + 84.0, top + 57.0, tw, 24.0), &l.help, self.font(F::Text, 15.0), FAINT);
        }
        if let Some((label, _, able)) = &l.action {
            let (label, able) = (*label, *able);
            let font = self.font(F::Semi, 18.0);
            let w = self.width(label, font) + 56.0;
            let pill = bx(b.x + b.w - 20.0 - w, cy - 20.0, w, 40.0);
            if picked && able {
                self.glass(pill, 6.0, GREEN, 255);
                self.g.ellipse_line(self.px(bx(pill.x + 11.0, cy - 11.0, 22.0, 22.0)), argb(WHITE, 255), 2.0 * self.s);
                if self.pad && self.ps {
                    self.shape(pill.x + 22.0, cy, 5.5, CROSS, WHITE);
                } else {
                    self.center(bx(pill.x + 10.0, cy - 11.0, 24.0, 23.0), if self.pad { "A" } else { "↵" }, self.font(F::Cap, 12.0), WHITE);
                }
                self.text(bx(pill.x + 40.0, pill.y, w - 44.0, 40.0), label, font, WHITE);
            } else {
                self.right(bx(pill.x, pill.y, w - 4.0, 40.0), label, font, if able { DIM } else { FAINT });
            }
        }
        self.on(b, act.clone(), true);
        if picked {
            self.ring(b, 8.0);
        }
    }

    /// One setting: its name, its value between arrows. The green mark: changed by the player.
    fn setting(&mut self, a: &App, b: Box2, s: &Setting) {
        let act = Act::Use(s.name.clone());
        let (value, changed) = a.value(&s.name);
        let picked = self.chosen(&act);
        self.glass(b, 8.0, if picked { CARD_LIT } else { CARD }, if picked { 255 } else { 170 });
        if changed {
            self.glass(bx(b.x + 6.0, b.y + 12.0, 4.0, b.h - 24.0), 2.0, MINT, 255);
        }
        let half = (b.w * 0.56).floor();
        self.text(bx(b.x + 24.0, b.y, half - 30.0, b.h), &s.title, self.font(F::Text, 19.0), TEXT);
        let word = image_word(&s.name, &value);
        let shown = match (value.as_str(), s.choices.len()) {
            _ if SCREEN.contains(&s.name.as_str()) => screen_word(a, &s.name, &value),
            _ if s.name == crate::settings::PRESET => preset_word(a, &value),
            _ if word.is_some() => word.clone().unwrap_or_default(),
            ("0", 2) if s.choices == ["0", "1"] => "desligado".to_owned(),
            ("1", 2) if s.choices == ["0", "1"] => "ligado".to_owned(),
            ("", _) => "padrão".to_owned(),
            _ => value.clone(),
        };
        let right = bx(b.x + half, b.y, b.w - half, b.h);
        let middle = bx(right.x + 44.0, b.y, right.w - 88.0, b.h);
        self.on(b, act.clone(), true);
        if let Some(h) = self.hits.last_mut() {
            h.edit_from = (middle.x * self.s) as i32;
        }
        let dim = shown == "desligado" || shown == "desativado" || value.is_empty();
        self.center(middle, &shown, self.font(F::Semi, 18.0), if dim { DIM } else { TEXT });
        if a.choices(&s.name).len() > 1 {
            for (x, code, by) in [(right.x + 4.0, 0xE76B, -1), (right.x + right.w - 42.0, 0xE76C, 1)] {
                let arrow = bx(x, b.y, 38.0, b.h);
                let turn = Act::Turn(s.name.clone(), by);
                let ink = if self.under(&turn) || picked { TEXT } else { FAINT };
                self.icon(arrow, code, 15.0, ink);
                self.on(arrow, turn, false);
            }
        }
        if picked {
            self.ring(b, 8.0);
        }
    }

    /// A page's title and what it is for.
    fn heading(&self, title: &str, sub: &str, w: f32) {
        self.text(bx(LEFT, 118.0, w - LEFT - RIGHT, 56.0), title, self.font(F::Title, 40.0), TEXT);
        self.text(bx(LEFT, 174.0, w - LEFT - RIGHT, 32.0), sub, self.font(F::Text, 19.0), DIM);
    }
}

/// One line of a list (see [`Pen::line`]).
struct Line<'s> {
    icon: u32,
    name: &'s str,
    word: String,
    color: COLORREF,
    help: String,
    /// What A does: its word, the act, whether now.
    action: Option<(&'s str, Act, bool)>,
}

impl Line<'_> {
    /// What choosing the line does: its action when it can be done now, else nothing but being chosen.
    fn act(&self) -> Act {
        match &self.action {
            Some((_, act, true)) => act.clone(),
            _ => Act::Info(self.name.to_owned()),
        }
    }
}

fn window_size(a: &App) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: the window is this thread's.
    unsafe { GetClientRect(a.hwnd, &mut r) };
    (r.right.max(1), r.bottom.max(1))
}

/// The window's width and height in units.
fn size(a: &App) -> (f32, f32) {
    let (w, h) = window_size(a);
    (w as f32 * UNITS / h as f32, UNITS)
}

/// A screen setting's value as the page Tela shows it ("" being what the screen has now, or the engine's own).
fn screen_word(a: &App, name: &str, value: &str) -> String {
    let (w, h, hz) = a.modes.now;
    match (name, value) {
        ("VICTORY_WINDOW_MODE", "") => "Do motor".to_owned(),
        ("VICTORY_RESOLUTION", "") => format!("atual · {w}×{h}"),
        ("VICTORY_REFRESH", "") => format!("atual · {hz} Hz"),
        _ => crate::settings::shown(name, value).unwrap_or_else(|| value.to_owned()),
    }
}

/// The settings page: groups and settings, with those the player set that the file does not know (but the screen's,
/// which have their own page).
fn rows(a: &App) -> Vec<Option<Setting>> {
    // First the engine's own options (what its F1 menu had; the Mod Menu first), but those of the game's own Graphics
    // tab; then the project's settings.
    let mut all: Vec<Setting> = a
        .options
        .rows
        .iter()
        .filter(|r| !r.image)
        .map(|r| Setting {
            name: r.name.clone(),
            title: r.label.clone(),
            group: r.group.clone(),
            help: r.help.clone(),
            choices: r.values.clone(),
            value: r.values.first().cloned().unwrap_or_default(),
        })
        .collect();
    // Of the project's settings, only what the engine of this version reads: the names in the project's own file,
    // which comes with the engine (a config.cmd of the player's, or the changes, may still have the older engines'
    // keys), and any of LARP's.
    let used = |n: &str| a.project.iter().any(|p| p == n) || n.starts_with("LARP_");
    all.extend(a.base.iter().filter(|s| used(&s.name)).cloned());
    for (n, v) in &a.over {
        if used(n) && !all.iter().any(|s| s.name == *n) && !SCREEN.contains(&n.as_str()) {
            all.push(Setting {
                name: n.clone(),
                title: format!("{} ({n})", plain_title(n)),
                group: "Acrescentados por você".into(),
                help: String::new(),
                choices: if v == "0" || v == "1" { vec!["0".into(), "1".into()] } else { Vec::new() },
                value: String::new(),
            });
        }
    }
    let mut out = Vec::new();
    let mut group = String::new();
    for s in all {
        if s.group != group {
            group.clone_from(&s.group);
            // (A group's heading: a row of its own, named by the setting after it.)
            out.push(None);
        }
        out.push(Some(s));
    }
    out
}

/// Where the settings list is, and how tall.
const LIST_TOP: f32 = 236.0;
const LIST_BOTTOM: f32 = 872.0;
/// Where the achievements list is.
const TROPHY_TOP: f32 = 256.0;
const TROPHY_BOTTOM: f32 = 990.0;
const LOG_TOP: f32 = 246.0;
const LOG_BOTTOM: f32 = 990.0;

pub fn most_scroll(a: &App) -> f32 {
    match a.page {
        SETTINGS => (rows(a).len() as f32 * ROW + 10.0 - (LIST_BOTTOM - LIST_TOP)).max(0.0),
        TROPHIES => (a.view.trophies.shown(a.view.filter).len() as f32 * TROPHY_STEP - (TROPHY_BOTTOM - TROPHY_TOP)).max(0.0),
        MODS => (mod_count(a) as f32 * MOD_STEP - (MOD_BOTTOM - MOD_TOP)).max(0.0),
        LOG => (lock(&a.shared.log).len() as f32 * LOG_LINE - (LOG_BOTTOM - LOG_TOP - 40.0)).max(0.0),
        CREDITS | MOD_PAGE => a.view.most[a.page],
        _ => 0.0,
    }
}

/// The page up or down (the log is scrolled from its end).
pub fn scroll(a: &mut App, by: f32) {
    let page = a.page;
    let by = if page == LOG { -by } else { by };
    let most = most_scroll(a);
    let now = a.scroll[page];
    a.scroll[page] = (now + by).clamp(0.0, most);
    if a.scroll[page] != now {
        a.redraw();
    }
}

pub fn hit(a: &App, x: i32, y: i32) -> Option<&Hit> {
    a.hits.iter().rev().find(|h| x >= h.rect.left && x < h.rect.right && y >= h.rect.top && y < h.rect.bottom)
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn progress(at: Option<Instant>, ms: f32) -> f32 {
    at.map_or(1.0, |t| (t.elapsed().as_secs_f32() * 1000.0 / ms).min(1.0))
}

/// Whether something still moves (the timer that draws it goes on).
pub fn moving(a: &App) -> bool {
    progress(a.view.focus_at, FOCUS_MS) < 1.0 || progress(a.view.slide_at, SLIDE_MS) < 1.0
}

fn animate(a: &App) {
    // SAFETY: the window is this thread's.
    unsafe { SetTimer(a.hwnd, crate::ANIM, 15, None) };
}

/// Chooses `act` (the ring grows around it).
pub fn set_focus(a: &mut App, act: Option<Act>) {
    if a.focus != act {
        a.focus = act;
        a.view.focus_at = Some(Instant::now());
        animate(a);
    }
    a.redraw();
}

/// Another page (it slides in); the main page gets back what was chosen on it.
pub fn open(a: &mut App, n: usize) {
    if a.page == n {
        return;
    }
    if a.page == HOME {
        a.view.home_back = a.focus.clone();
    }
    a.view.mod_ask = None;
    a.page = n;
    a.focus = if n == HOME { a.view.home_back.clone() } else { None };
    a.hover = None;
    a.view.slide_at = Some(Instant::now());
    a.view.focus_at = Some(Instant::now());
    animate(a);
    a.redraw();
}

/// The tab before or after (from a page that is not a tab: from the main page).
pub fn tab(a: &mut App, by: i32) {
    let now = if a.page < TABS { a.page } else if a.page == MOD_PAGE { MODS } else { HOME };
    open(a, (now as i32 + by).rem_euclid(TABS as i32) as usize);
}

/// The menu (≡), over everything; it gives back the choice it took.
pub fn menu(a: &mut App, on: bool) {
    if a.view.menu == on {
        return;
    }
    if on {
        a.view.menu_back = a.focus.take();
    } else {
        a.focus = a.view.menu_back.take();
    }
    a.view.menu = on;
    a.hover = None;
    a.view.focus_at = Some(Instant::now());
    animate(a);
    a.redraw();
}

/// B: the menu closes, or back to the main page.
pub fn back(a: &mut App) {
    if a.view.menu {
        menu(a, false);
    } else if a.view.mod_ask.is_some() {
        mod_ask(a, None);
    } else if a.page == MOD_PAGE {
        // (The list as it was, at the mod just seen.)
        let at = mod_open(a).map(|(at, ..)| Act::Mod(at));
        open(a, MODS);
        set_focus(a, at);
    } else if a.page != HOME {
        open(a, HOME);
    }
}

/// Up or down a list by one, scrolling it; false at its ends (and out of any list).
fn list_step(a: &mut App, d: Dir) -> bool {
    let by = if d == Dir::Up { -1 } else { 1 };
    let (names, step, top, bottom): (Vec<(f32, Act)>, f32, f32, f32) = match (a.page, &a.focus) {
        (SETTINGS, Some(Act::Use(_))) => (
            rows(a).iter().enumerate().filter_map(|(n, s)| Some((n as f32 * ROW, Act::Use(s.as_ref()?.name.clone())))).collect(),
            ROW,
            LIST_TOP,
            LIST_BOTTOM,
        ),
        (TROPHIES, Some(Act::Trophy(_))) => (
            a.view.trophies.shown(a.view.filter).iter().enumerate().map(|(n, t)| (n as f32 * TROPHY_STEP, Act::Trophy(t.id.clone()))).collect(),
            TROPHY_STEP,
            TROPHY_TOP,
            TROPHY_BOTTOM,
        ),
        (MODS, Some(Act::Mod(_))) => ((0..mod_count(a)).map(|n| (n as f32 * MOD_STEP, Act::Mod(n as u16))).collect(), MOD_STEP, MOD_TOP, MOD_BOTTOM),
        _ => return false,
    };
    let Some(at) = names.iter().position(|(_, act)| Some(act) == a.focus.as_ref()) else { return false };
    let next = at as i32 + by;
    if next < 0 || next >= names.len() as i32 {
        return false;
    }
    let (y, act) = names[next as usize].clone();
    let view = bottom - top;
    let most = most_scroll(a);
    let s = &mut a.scroll[a.page];
    if y < *s + step * 0.5 {
        *s = (y - step * 0.5).max(0.0);
    } else if y + step * 1.5 > *s + view {
        *s = (y + step * 1.5 - view).min(most);
    }
    *s = s.clamp(0.0, most);
    set_focus(a, Some(act));
    true
}

/// The nearest thing that can be chosen in that direction: ahead of the one chosen, the least off its line.
fn nearest(a: &App, d: Dir) -> Option<Act> {
    let now = a.focus.as_ref().and_then(|f| a.hits.iter().find(|h| h.focus && h.act == *f))?;
    let r = now.rect;
    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let gap = |a0: i32, a1: i32, b0: i32, b1: i32| (b0 - a1).max(a0 - b1).max(0);
    let mut best: Option<(i64, &Hit)> = None;
    for h in a.hits.iter().filter(|h| h.focus && h.act != now.act) {
        let c = h.rect;
        let (hx, hy) = ((c.left + c.right) / 2, (c.top + c.bottom) / 2);
        let (ahead, along, across, off) = match d {
            Dir::Right => (hx > cx && c.left > r.left, c.left - r.right, gap(r.top, r.bottom, c.top, c.bottom), (hy - cy).abs()),
            Dir::Left => (hx < cx && c.right < r.right, r.left - c.right, gap(r.top, r.bottom, c.top, c.bottom), (hy - cy).abs()),
            Dir::Down => (hy > cy && c.top > r.top, c.top - r.bottom, gap(r.left, r.right, c.left, c.right), (hx - cx).abs()),
            Dir::Up => (hy < cy && c.bottom < r.bottom, r.top - c.bottom, gap(r.left, r.right, c.left, c.right), (hx - cx).abs()),
        };
        if !ahead {
            continue;
        }
        let score = i64::from(along.max(0)) * 10 + i64::from(across) * 30 + i64::from(off);
        if best.is_none_or(|(s, _)| score < s) {
            best = Some((score, h));
        }
    }
    best.map(|(_, h)| h.act.clone())
}

/// The arrows, the stick or the directional: the choice moves (in a list by one); with nothing that way, the page
/// scrolls.
pub fn go(a: &mut App, d: Dir) {
    a.hover = None;
    if a.focus.is_none() {
        let first = a.hits.iter().find(|h| h.focus).map(|h| h.act.clone());
        return set_focus(a, first);
    }
    if matches!(d, Dir::Up | Dir::Down) && list_step(a, d) {
        return;
    }
    match nearest(a, d) {
        Some(act) => set_focus(a, Some(act)),
        None if matches!(d, Dir::Up | Dir::Down) && !a.view.menu && a.view.mod_ask.is_none() => scroll(a, if d == Dir::Up { -150.0 } else { 150.0 }),
        None => {}
    }
}

/// After a paint: a choice that is no longer on the page goes to the first thing that can be chosen.
fn fix_focus(a: &mut App) {
    if a.focus.as_ref().is_some_and(|f| a.hits.iter().any(|h| h.focus && h.act == *f)) {
        return;
    }
    let first = a.hits.iter().find(|h| h.focus).map(|h| h.act.clone());
    if first != a.focus {
        a.focus = first;
        a.redraw();
    }
}

/// The two backgrounds at the window's size, from the copy's art (made once for each size).
fn backgrounds(a: &mut App, like: HDC, w: i32, h: i32) {
    if a.view.look.back.as_ref().is_some_and(|(b, _)| b.w == w && b.h == h) {
        return;
    }
    let s = h as f32 / UNITS;
    let (fw, fh) = (w as f32, h as f32);
    let all = (0.0, 0.0, fw, fh);
    let look = &a.view.look;
    let home = Layer::new(like, w, h);
    home.draw(like, |_, g| {
        g.rect(all, argb(BACK, 255));
        if let Some(art) = &look.splash {
            let (iw, ih) = art.size();
            let aw = fh * iw as f32 / ih as f32;
            let x0 = (fw - aw * 0.62).max(fw * 0.40).round();
            g.image(art, (x0, 0.0, aw, fh), 0.0);
            // (The art comes in slowly from the left, so that the title, the chips and the buttons stay on the plain
            // color: a band of it, then two fades. Whole pixels, so that no seam shows between them.)
            let (a1, a2) = ((x0 + 60.0 * s).round(), (x0 + 300.0 * s).round());
            g.rect((x0 - 1.0, 0.0, a1 - x0 + 1.0, fh), argb(BACK, 255));
            g.fade((a1, 0.0, a2 - a1, fh), argb(BACK, 255), argb(BACK, 150), false);
            g.fade((a2, 0.0, (420.0 * s).round(), fh), argb(BACK, 150), argb(BACK, 0), false);
            // (The bar at the top: the tabs, the clock and the window's buttons over a dark band.)
            let (t1, t2) = ((104.0 * s).round(), (250.0 * s).round());
            g.rect((0.0, 0.0, fw, t1), argb(BACK, 235));
            g.fade((0.0, t1, fw, t2 - t1), argb(BACK, 235), argb(BACK, 0), true);
            g.fade((0.0, 560.0 * s, fw, 300.0 * s), argb(BACK, 0), argb(BACK, 245), true);
            g.rect((0.0, 860.0 * s, fw, fh - 860.0 * s), argb(BACK, 245));
        } else {
            g.fade(all, argb(BACK, 255), argb(rgb(0x2c, 0x2e, 0x3e), 255), false);
        }
    });
    let plain = Layer::new(like, w, h);
    plain.draw(like, |_, g| {
        g.rect(all, argb(BACK, 255));
        if let Some(soft) = &look.soft {
            g.cover(soft, all);
            g.rect(all, argb(BACK, 222));
            g.fade((0.0, 0.0, fw, 150.0 * s), argb(BACK, 120), argb(BACK, 0), true);
        }
    });
    a.view.look.back = Some((home, plain));
}

pub fn paint(a: &mut App, to: HDC) {
    let (cw, ch) = window_size(a);
    let scale = ch as f32 / UNITS;
    a.scale = scale;
    a.fonts.set_scale(scale);
    // SAFETY: the screen's context is asked and given back; the memory context is made, used and freed here.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        backgrounds(a, screen, cw, ch);
        if !a.view.look.buffer.as_ref().is_some_and(|b| b.w == cw && b.h == ch) {
            a.view.look.buffer = Some(Layer::new(screen, cw, ch));
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        let Some(buffer) = a.view.look.buffer.as_ref().map(|b| b.map) else { return };
        let dc = CreateCompatibleDC(to);
        let old = SelectObject(dc, buffer);
        SetBkMode(dc, TRANSPARENT as i32);
        let font = SelectObject(dc, a.fonts.get(F::Text, 17.0));
        let plain = a.page != HOME || !a.ready.project;
        if let Some((home, other)) = &a.view.look.back {
            (if plain { other } else { home }).put(dc);
        }
        let (hits, most) = {
            let g = Canvas::on(dc);
            let (focus, hover) = (a.focus.clone(), a.hover.clone());
            let mut p = Pen {
                dc,
                g: &g,
                s: scale,
                dy: 0.0,
                fonts: &a.fonts,
                focus: focus.as_ref(),
                hover: hover.as_ref(),
                grow: ease(progress(a.view.focus_at, FOCUS_MS)),
                hits: Vec::new(),
                clip: None,
                pad: a.view.pad,
                ps: a.pads.playstation,
                most: 0.0,
            };
            all(a, &mut p);
            (std::mem::take(&mut p.hits), p.most)
        };
        BitBlt(to, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
        SelectObject(dc, font);
        SelectObject(dc, old);
        DeleteDC(dc);
        a.hits = hits;
        if matches!(a.page, CREDITS | MOD_PAGE) {
            a.view.most[a.page] = most;
        }
    }
    fix_focus(a);
}

fn all(a: &App, p: &mut Pen) {
    let (w, h) = size(a);
    chrome(a, p, w);
    p.dy = 26.0 * (1.0 - ease(progress(a.view.slide_at, SLIDE_MS)));
    match a.page {
        HOME => home(a, p, w),
        NEEDS => needs(a, p, w),
        PREPARE => prepare(a, p, w),
        DISPLAY => display(a, p, w),
        IMAGE => image(a, p, w),
        CONTROLS => controls(a, p, w),
        TROPHIES => trophies(a, p, w),
        MODS => mods_page(a, p, w),
        MOD_PAGE => mod_page(a, p, w),
        SETTINGS => settings(a, p, w),
        FOLDERS => folders(a, p, w),
        LOG => log(a, p, w),
        UPDATES => updates(a, p, w),
        _ => credits(a, p, w),
    }
    p.dy = 0.0;
    bar(a, p, w, h);
    if let Some(install) = a.view.mod_ask {
        mod_panel(a, p, w, h, install);
    }
    if a.view.menu {
        menu_panel(a, p, w, h);
    }
}

/// The name the engine shows (`VICTORY_GAMERTAG`; "Player" by default, as the engine's).
fn gamertag(a: &App) -> String {
    let tag = a.value("VICTORY_GAMERTAG").0;
    if tag.trim().is_empty() { "Player".to_owned() } else { tag.trim().to_owned() }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", crate::lang::tr(if n == 1 { one } else { many }))
}

/// The top: who plays, the tabs (LB and RB) and the time; full screen, the window's own buttons.
fn chrome(a: &App, p: &mut Pen, w: f32) {
    let tag = gamertag(a);
    let unlocked = a.view.trophies.unlocked();
    p.dot(88.0, 64.0, 24.0, GREEN);
    let initial: String = tag.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    p.center(bx(64.0, 40.0, 48.0, 48.0), &initial, p.font(F::Title, 24.0), WHITE);
    p.text(bx(126.0, 36.0, 250.0, 30.0), &tag, p.font(F::Semi, 21.0), TEXT);
    p.icon(bx(124.0, 62.0, 20.0, 22.0), 0xE734, 13.0, MINT);
    p.text(bx(147.0, 61.0, 230.0, 24.0), &plural(unlocked, "conquista", "conquistas"), p.font(F::Text, 16.0), DIM);
    p.on(bx(56.0, 32.0, 320.0, 64.0), Act::Page(TROPHIES), false);

    // The tabs, as big as they fit between the name and the time.
    let full = a.full();
    let right_w = if full { 330.0 } else { 190.0 };
    let (lo, hi) = (390.0, w - right_w);
    let mut fit = (19.0, 34.0, 8.0);
    for try_fit in [(19.0, 34.0, 8.0), (18.0, 24.0, 4.0), (16.0, 18.0, 2.0)] {
        fit = try_fit;
        let font = p.font(F::Semi, try_fit.0);
        let total: f32 = NAMES[..TABS].iter().map(|n| p.width(n, font) + try_fit.1).sum::<f32>() + try_fit.2 * (TABS - 1) as f32;
        if total + 170.0 <= hi - lo {
            break;
        }
    }
    let (size, padding, gap) = fit;
    let font = p.font(F::Semi, size);
    let widths: Vec<f32> = NAMES[..TABS].iter().map(|n| p.width(n, font) + padding).collect();
    let total = widths.iter().sum::<f32>() + gap * (TABS - 1) as f32;
    let x0 = ((lo + hi) / 2.0 - total / 2.0).max(lo + 80.0);
    p.glass(bx(x0 - 82.0, 38.0, total + 164.0, 52.0), 26.0, BACK, 215);
    let mut x = x0;
    let here = if a.page < TABS { a.page } else if a.page == MOD_PAGE { MODS } else { usize::MAX };
    for (n, name) in NAMES[..TABS].iter().enumerate() {
        let b = bx(x, 44.0, widths[n], 40.0);
        let act = Act::Page(n);
        if n == here {
            p.glass(b, 20.0, TEXT, 255);
            p.center(b, name, font, BACK);
        } else {
            if p.under(&act) {
                p.glass(b, 20.0, WHITE, 30);
            }
            p.center(b, name, font, if p.under(&act) { TEXT } else { DIM });
        }
        p.on(b, act, false);
        x += widths[n] + gap;
    }
    let ps = a.pads.playstation;
    let (lb, rb) = if a.view.pad { (button(ps, "LB"), button(ps, "RB")) } else { ("Q", "E") };
    for (label, cx) in [(lb, x0 - 44.0), (rb, x0 + total + 44.0)] {
        let cap = p.font(F::Cap, 13.0);
        let kw = (p.width(label, cap) + 18.0).max(40.0);
        p.outline(bx(cx - kw / 2.0, 52.0, kw, 24.0), 7.0, DIM, 255, 2.0);
        p.center(bx(cx - kw / 2.0, 52.0, kw, 24.0), label, cap, DIM);
    }

    // The window's own buttons (full screen has no title bar), the time, the controller.
    let mut x = w - RIGHT;
    if full {
        for (code, act) in [(0xE8BB, Act::Quit), (0xE73F, Act::Window), (0xE921, Act::Minimize)] {
            let b = bx(x - 40.0, 44.0, 40.0, 40.0);
            if p.under(&act) {
                p.glass(b, 6.0, if act == Act::Quit { BAD } else { WHITE }, if act == Act::Quit { 200 } else { 40 });
            }
            p.icon(b, code, 14.0, if p.under(&act) { TEXT } else { DIM });
            p.on(b, act, false);
            x -= 46.0;
        }
        x -= 14.0;
    }
    let now = pc::hour_minute();
    p.right(bx(x - 90.0, 44.0, 90.0, 40.0), &format!("{:02}:{:02}", now.0, now.1), p.font(F::Semi, 22.0), TEXT);
    x -= 104.0;
    if a.pads.any() {
        p.icon(bx(x - 36.0, 44.0, 36.0, 40.0), 0xE7FC, 22.0, DIM);
        p.on(bx(x - 36.0, 44.0, 36.0, 40.0), Act::Page(CONTROLS), false);
    }
}

/// The bottom: what runs (or the last thing said), and what the buttons do here.
fn bar(a: &App, p: &mut Pen, w: f32, h: f32) {
    let cy = h - 44.0;
    let mut x = w - RIGHT;
    for (g, label, act) in hints(a).into_iter().rev() {
        let font = p.font(F::Text, 17.0);
        let lw = p.width(label, font);
        x -= lw;
        p.text(bx(x, cy - 16.0, lw + 4.0, 32.0), label, font, TEXT);
        x -= 10.0;
        let gw = if round_glyph(g) { 30.0 } else { p.width(g, p.font(F::Cap, 13.0)) + 16.0 };
        x -= gw;
        p.glyph(x, cy, g);
        if let Some(act) = act {
            p.on(bx(x - 6.0, cy - 20.0, gw + lw + 22.0, 40.0), act, false);
        }
        x -= 30.0;
    }
    let room = x - LEFT + 32.0;
    let task = lock(&a.shared.task).clone();
    let Some((name, since, stoppable)) = task else {
        let last = lock(&a.shared.log).iter().rev().find(|l| !l.1.is_empty()).cloned();
        let (text, color) = match last {
            Some((Kind::Bad, t)) => (t, BAD),
            Some((Kind::Warn, t)) => (t, WARN),
            Some((Kind::Good, t)) => (t, GOOD),
            Some((_, t)) => (t, DIM),
            None => ("A arte vem da sua cópia do jogo, lida na hora. Nada do jogo está no launcher.".into(), FAINT),
        };
        p.text(bx(LEFT - 32.0, cy - 16.0, room, 32.0), text.trim(), p.font(F::Text, 15.0), color);
        return;
    };
    let mut x = LEFT - 32.0;
    if stoppable {
        p.button(bx(x, cy - 19.0, 96.0, 38.0), "Parar", None, Act::Stop, false, true);
        x += 112.0;
    }
    let title = format!("{}  {}", name, took(since));
    let tf = p.font(F::Semi, 17.0);
    let tw = p.width(&title, tf).min(room * 0.4);
    p.text(bx(x, cy - 16.0, tw + 4.0, 32.0), &title, tf, TEXT);
    x += tw + 18.0;
    let progress = *lock(&a.shared.progress);
    if let Some((done, all)) = progress {
        let line = bx(x, cy - 3.0, 200.0_f32.min(room * 0.25), 6.0);
        p.glass(line, 3.0, WHITE, 40);
        p.glass(bx(line.x, line.y, (line.w * (done as f32 / all.max(1) as f32).min(1.0)).max(6.0), 6.0), 3.0, MINT, 255);
        x += line.w + 16.0;
    }
    let last = lock(&a.shared.log).iter().rev().find(|l| !l.1.is_empty()).map(|l| l.1.clone()).unwrap_or_default();
    // (So many are bytes of a download, not pipelines.)
    let text = match progress {
        Some((done, all)) if all > 1 << 24 => format!("{} de {} MB", done >> 20, all >> 20),
        _ => last,
    };
    p.text(bx(x, cy - 16.0, (LEFT - 32.0 + room - x).max(0.0), 32.0), text.trim(), p.font(F::Text, 15.0), DIM);
}

/// What the buttons do where the choice is: the controller's glyphs, or the keyboard's keys.
fn hints(a: &App) -> Vec<(&'static str, &'static str, Option<Act>)> {
    let (pad, ps) = (a.view.pad, a.pads.playstation);
    let k = |glyph: &'static str, key: &'static str| if pad { button(ps, glyph) } else { key };
    if a.edit.is_some() {
        return vec![("Enter", "Guardar", None), ("Esc", "Cancelar", None)];
    }
    if a.view.menu {
        return vec![(k("A", "Enter"), "Escolher", None), (k("B", "Esc"), "Fechar", Some(Act::Back))];
    }
    let mut out = Vec::new();
    match &a.focus {
        Some(Act::Use(name)) => {
            if a.choices(name).len() > 1 {
                out.push((k("◄ ►", "← →"), "Mudar", None));
            }
            out.push((k("X", "Del"), "Padrão", None));
            out.push((k("Y", "F2"), "Escrever", None));
        }
        Some(Act::Trophy(_)) => out.push((k("A", "Enter"), "Dar nome", None)),
        Some(Act::Mod(_)) => out.push((k("A", "Enter"), "Ver mod", None)),
        Some(Act::Info(_)) | None => {}
        Some(_) => out.push((k("A", "Enter"), "Selecionar", None)),
    }
    if a.page != HOME {
        out.push((k("B", "Esc"), "Voltar", Some(Act::Back)));
    }
    out.push((k("LB RB", "Q E"), "Abas", None));
    out.push((k("≡", "F1"), "Menu", Some(Act::Menu)));
    out
}

/// The menu (≡): the window, the credits, the logs, stopping, leaving.
fn menu_panel(a: &App, p: &mut Pen, w: f32, h: f32) {
    p.hits.clear();
    p.fill(bx(0.0, 0.0, w, h), BACK, 200);
    let stoppable = lock(&a.shared.task).as_ref().is_some_and(|t| t.2);
    let mut items: Vec<(u32, &str, Act)> = vec![
        if a.full() { (0xE73F, "Abrir em janela", Act::Window) } else { (0xE740, "Abrir em tela cheia", Act::Window) },
        (0xE716, "Créditos e licença", Act::Page(CREDITS)),
        (0xE895, "Atualizações", Act::Page(UPDATES)),
        (0xE8B7, "Pasta dos logs", Act::Logs),
    ];
    if stoppable {
        items.push((0xE71A, "Parar o que está rodando", Act::Stop));
    }
    items.push((0xE7E8, "Sair do launcher", Act::Quit));
    let (mw, mh) = (580.0, 118.0 + items.len() as f32 * 70.0);
    let (x, y) = ((w - mw) / 2.0, (h - mh) / 2.0);
    p.glass(bx(x + 6.0, y + 14.0, mw, mh), 14.0, rgb(0, 0, 0), 110);
    p.glass(bx(x, y, mw, mh), 12.0, CARD, 255);
    p.text(bx(x + 32.0, y + 22.0, mw - 64.0, 50.0), "Menu", p.font(F::Title, 30.0), TEXT);
    for (n, (icon, label, act)) in items.into_iter().enumerate() {
        let b = bx(x + 20.0, y + 88.0 + n as f32 * 70.0, mw - 40.0, 60.0);
        let picked = p.chosen(&act);
        if picked {
            p.glass(b, 8.0, CARD_LIT, 255);
        }
        p.icon(bx(b.x + 10.0, b.y, 48.0, b.h), icon, 20.0, if act == Act::Quit { BAD } else { TEXT });
        p.text(bx(b.x + 66.0, b.y, b.w - 80.0, b.h), label, p.font(F::Semi, 20.0), TEXT);
        p.on(b, act, true);
        if picked {
            p.ring(b, 8.0);
        }
    }
}

/// The newest version on GitHub against the one here: what to say, its color, whether to offer it.
fn latest_word(a: &App, news: &crate::steps::News) -> (String, COLORREF, bool) {
    match &news.releases {
        None => ("procurando...".into(), DIM, false),
        Some(Err(e)) => (format!("sem resposta ({e})"), WARN, false),
        Some(Ok(all)) => match update::latest(all) {
            None => ("nenhuma versão publicada ainda".into(), DIM, false),
            Some(r) if a.git => (format!("{} (atualize esta pasta pelo git)", r.tag), DIM, false),
            Some(r) if !a.version.is_empty() && !update::newer(&r.tag, &a.version) => (format!("{}: em dia", r.tag), GOOD, false),
            Some(r) => (format!("{} de {}: nova", r.tag, r.date), WARN, true),
        },
    }
}

/// The engine's version, as its package says (a folder of the code: the one built there).
fn engine_version(a: &App) -> String {
    crate::settings::engine_note(&a.root).get("versao").cloned().unwrap_or_else(|| "o compilado nesta pasta".to_owned())
}

fn pipelines_word(a: &App) -> (&'static str, COLORREF) {
    match (a.ready.known, a.ready.warm) {
        (false, _) => ("depois da primeira partida", DIM),
        (_, true) => ("prontas", GOOD),
        _ => ("a preparar", WARN),
    }
}

/// Why Jogar cannot be used now (empty: it can).
fn play_note(a: &App) -> &'static str {
    let r = a.ready;
    if !r.project {
        "Não achei a pasta do WelcomeToVice: escolha em Pastas."
    } else if !r.settings {
        if a.kept.base.is_empty() { "Faltam os ajustes do projeto: use Atualizações." } else { "O arquivo de ajustes escolhido em Pastas está vazio." }
    } else if !r.configured {
        "Comece por Para jogar: diga onde está a sua cópia do jogo."
    } else if !r.built {
        "Falta o motor: use Atualizações."
    } else if !r.known {
        "A primeira partida é lenta e anota as pipelines. Jogue alguns minutos e feche."
    } else {
        ""
    }
}

/// The main page: the copy's name and art, Jogar, and a card for each part.
fn home(a: &App, p: &mut Pen, w: f32) {
    if !a.ready.project {
        return installer(a, p, w);
    }
    let free = !a.shared.busy.load(SeqCst);
    let r = a.ready;
    let version = if a.version.is_empty() { "WELCOMETOVICE".to_owned() } else { format!("WELCOMETOVICE  ·  {}", a.version) };
    p.spaced(bx(LEFT, 206.0, 900.0, 28.0), &version, 16.0, MINT);
    p.text(bx(LEFT - 4.0, 228.0, (w - LEFT * 2.0).min(1300.0), 100.0), &a.view.look.title, p.font(F::Big, 70.0), TEXT);
    let dlss_on = a.ctx.all.get("VICTORY_DLSS").is_some_and(|v| v == "1");
    let mut chips = vec![if r.built { ("Motor pronto", GOOD) } else { ("Falta o motor", BAD) }];
    let (pw, pcolor) = pipelines_word(a);
    if r.known {
        chips.push((if pcolor == GOOD { "Pipelines prontas" } else { "Pipelines a preparar" }, pcolor));
    } else {
        chips.push((pw, pcolor));
    }
    if a.card.rtx() {
        chips.push(match (a.ctx.sdk.is_some(), dlss_on) {
            (false, _) => ("DLSS não instalado", DIM),
            (_, true) => ("DLSS ligado", GOOD),
            _ => ("DLSS desligado", DIM),
        });
    }
    let mut x = LEFT + 2.0;
    for (label, color) in chips {
        let font = p.font(F::Text, 20.0);
        p.dot(x + 5.0, 347.0, 5.0, color);
        let tw = p.width(label, font);
        p.text(bx(x + 18.0, 330.0, tw + 6.0, 34.0), label, font, DIM);
        x += 18.0 + tw + 30.0;
    }
    let can_play = free && r.settings && r.configured && r.built;
    p.button(bx(LEFT, 382.0, 280.0, 64.0), "Jogar", Some(0xE768), Act::Run(Step::Play), true, can_play);
    p.button(bx(LEFT + 296.0, 382.0, 270.0, 64.0), "Preparar tudo", Some(0xE9F5), Act::Run(Step::All), false, free && r.project && r.settings);
    let news = lock(&a.shared.news).clone();
    let (latest, latest_color, can_update) = latest_word(a, &news);
    if can_update && !a.git {
        p.button(bx(LEFT + 582.0, 382.0, 230.0, 64.0), "Atualizar", Some(0xE896), Act::Run(Step::Update), false, free);
    }
    // One line: what to know before playing, else what runs now.
    let note = play_note(a);
    if !note.is_empty() {
        p.text(bx(LEFT, 456.0, w - LEFT - RIGHT, 30.0), note, p.font(F::Text, 17.0), WARN);
    } else {
        let log = lock(&a.shared.log);
        if let Some((kind, text)) = log.iter().rev().find(|l| !l.1.is_empty()) {
            p.text(bx(LEFT, 456.0, w - LEFT - RIGHT, 30.0), &text.replace('\t', "  "), p.font(F::Text, 16.0), log_color(*kind));
        }
    }

    diary(a, p, bx(LEFT, 502.0, w - LEFT - RIGHT, 350.0));

    let (need, need_color) = needs_word(a);
    let (prep, prep_color) = if !r.known {
        ("Depois da 1ª partida", DIM)
    } else if !r.warm {
        ("Pipelines a preparar", WARN)
    } else {
        ("Tudo preparado", GOOD)
    };
    let pads = a.pads.count();
    let pads_word = if pads == 0 { ("Nenhum controle".to_owned(), DIM) } else { (plural(pads, "conectado", "conectados"), GOOD) };
    let trophies = &a.view.trophies;
    let trophies_word = if trophies.list.is_empty() {
        ("Nenhuma ainda".to_owned(), DIM)
    } else {
        (format!("{} de {}", trophies.unlocked(), trophies.list.len()), DIM)
    };
    // (Up to date: the version here, which may be ahead of the newest one published.)
    let updates_word = if can_update {
        ("Versão nova".to_owned(), WARN)
    } else if latest_color == GOOD && !a.version.is_empty() {
        ("Em dia".to_owned(), GOOD)
    } else {
        (latest.clone(), DIM)
    };
    let cards: [(u32, &str, (String, COLORREF), usize); 7] = [
        (0xE9D5, "Para jogar", (need.to_owned(), need_color), NEEDS),
        (0xE9F5, "Preparar", (prep.to_owned(), prep_color), PREPARE),
        (0xE7F4, "Tela", (screen_summary(a), DIM), DISPLAY),
        (0xE7FC, "Controles", pads_word, CONTROLS),
        (0xE734, "Conquistas", trophies_word, TROPHIES),
        (0xE895, "Atualizações", updates_word, UPDATES),
        (0xE716, "Créditos", ("GPL-3.0".to_owned(), DIM), CREDITS),
    ];
    let gap = 14.0;
    let cw = (w - LEFT - RIGHT - gap * 6.0) / 7.0;
    for (n, (icon, title, (word, color), page)) in cards.into_iter().enumerate() {
        p.small_tile(bx(LEFT + n as f32 * (cw + gap), 874.0, cw, 82.0), icon, title, (&word, color), Act::Page(page));
    }
}

/// A figure as written here: a comma, `decimals` after it.
fn figure(v: f64, decimals: usize) -> String {
    crate::lang::figure(v, decimals)
}

/// The performance diary: the last games as bars (the mean rate), the 1 % low on them and the hitches under
/// them; beside it, the last game and what changed since the one before.
fn diary(a: &App, p: &mut Pen, b: Box2) {
    let games = &a.view.diary;
    p.text(bx(b.x, b.y, 600.0, 34.0), "Diário de desempenho", p.font(F::Semi, 24.0), TEXT);
    let card = bx(b.x, b.y + 44.0, b.w, b.h - 44.0);
    // (Over the art at the right: all but opaque, to be read.)
    p.glass(card, 8.0, BACK, 250);
    p.glass(card, 8.0, CARD, 200);
    if games.is_empty() {
        p.icon(bx(card.x + 36.0, card.y + 60.0, 64.0, 64.0), 0xE9D9, 44.0, FAINT);
        p.text(bx(card.x + 120.0, card.y + 62.0, card.w - 160.0, 34.0), "Nenhuma partida no diário ainda", p.font(F::Semi, 22.0), TEXT);
        p.wrap(
            bx(card.x + 120.0, card.y + 100.0, (card.w - 160.0).min(900.0), 120.0),
            "Jogue pelo botão Jogar: cada partida vira uma barra aqui, com o FPS médio, o 1% (os piores quadros) e os engasgos. \
             Ao lado aparece o que mudou de uma partida para a outra (motor, driver, ajustes).",
            p.font(F::Text, 17.0),
            DIM,
        );
        return;
    }
    let side = (card.w * 0.36).clamp(420.0, 560.0);
    chart(p, bx(card.x + 24.0, card.y + 18.0, card.w - side - 48.0, card.h - 34.0), games);
    p.fill(bx(card.x + card.w - side, card.y + 20.0, 1.0, card.h - 40.0), WHITE, 30);
    last_game(a, p, bx(card.x + card.w - side + 28.0, card.y + 18.0, side - 52.0, card.h - 34.0), games);
}

fn chart(p: &mut Pen, b: Box2, games: &[crate::diario::Entry]) {
    // The legend.
    let font = p.font(F::Text, 14.0);
    let mut x = b.x + 44.0;
    for (word, color, mark) in [("FPS médio", GOOD, 0), ("1% (piores quadros)", TEXT, 1), ("engasgos por minuto", WARN, 2)] {
        match mark {
            0 => p.fill(bx(x, b.y + 7.0, 12.0, 12.0), color, 230),
            1 => p.dot(x + 6.0, b.y + 13.0, 5.0, color),
            _ => p.icon(bx(x - 2.0, b.y, 16.0, 26.0), 0xE7BA, 13.0, color),
        }
        let tw = p.width(word, font);
        p.text(bx(x + 18.0, b.y, tw + 6.0, 26.0), word, font, DIM);
        x += 18.0 + tw + 26.0;
    }
    let top_fps = games.iter().map(|g| g.fps.max(g.low1)).fold(30.0, f64::max);
    let top = ((top_fps * 1.15) / 10.0).ceil() * 10.0;
    let plot = bx(b.x + 44.0, b.y + 40.0, b.w - 44.0, b.h - 40.0 - 58.0);
    // The lines of 0, the middle and the top.
    for (n, v) in [0.0, top / 2.0, top].into_iter().enumerate() {
        let y = plot.y + plot.h - (v / top) as f32 * plot.h;
        p.fill(bx(plot.x, y, plot.w, 1.0), WHITE, if n == 0 { 60 } else { 22 });
        p.right(bx(b.x - 4.0, y - 12.0, 40.0, 24.0), &figure(v, 0), p.font(F::Text, 13.0), FAINT);
    }
    // (Few games: wide slots, from the left; up to the diary's count, each its own.)
    let n = games.len().max(7);
    let slot = plot.w / n as f32;
    let bar_w = (slot * 0.56).min(46.0);
    let mut lows = Vec::new();
    let last = games.len() - 1;
    for (i, g) in games.iter().enumerate() {
        let cx = plot.x + i as f32 * slot + slot / 2.0;
        let h = (g.fps / top) as f32 * plot.h;
        let (color, alpha) = if i == last { (MINT, 255) } else { (GOOD, 170) };
        p.fill(bx(cx - bar_w / 2.0, plot.y + plot.h - h, bar_w, h), color, alpha);
        p.center(bx(cx - slot / 2.0, plot.y + plot.h - h - 24.0, slot, 22.0), &figure(g.fps, 0), p.font(F::Semi, 15.0), if i == last { TEXT } else { DIM });
        if !g.marks.is_empty() {
            // The places marked in that game (the caderno, F1).
            let word = g.marks.len().to_string();
            let font = p.font(F::Semi, 13.0);
            let tw = p.width(&word, font) + 18.0;
            p.icon(bx(cx - tw / 2.0, plot.y + plot.h - h - 46.0, 16.0, 20.0), 0xE718, 12.0, WARN);
            p.text(bx(cx - tw / 2.0 + 17.0, plot.y + plot.h - h - 46.0, tw, 20.0), &word, font, WARN);
        }
        lows.push((cx, plot.y + plot.h - (g.low1 / top) as f32 * plot.h));
        p.center(bx(cx - slot / 2.0, plot.y + plot.h + 6.0, slot, 22.0), &g.day(), p.font(F::Text, 13.0), if i == last { TEXT } else { FAINT });
        // The hitches a minute: green under one in five minutes, amber under one a minute, red from there.
        let per = g.per_minute();
        let color = if per < 0.2 { GOOD } else if per < 1.0 { WARN } else { BAD };
        p.center(bx(cx - slot / 2.0, plot.y + plot.h + 30.0, slot, 22.0), &figure(per, 1), p.font(F::Semi, 14.0), color);
    }
    let line: Vec<(f32, f32)> = lows.iter().map(|&(x, y)| (x * p.s, (y + p.dy) * p.s)).collect();
    p.g.lines(&line, false, argb(TEXT, 200), 2.0 * p.s);
    for (x, y) in lows {
        p.dot(x, y, 4.5, TEXT);
    }
}

fn last_game(a: &App, p: &mut Pen, b: Box2, games: &[crate::diario::Entry]) {
    let Some(g) = games.last() else { return };
    p.spaced(bx(b.x, b.y, b.w, 24.0), &format!("ÚLTIMA PARTIDA  ·  {}  ·  {}", g.when(), g.length()), 13.0, MINT);
    let big = p.font(F::Big, 54.0);
    let fw = p.width(&figure(g.fps, 0), big);
    p.text(bx(b.x - 2.0, b.y + 26.0, fw + 8.0, 66.0), &figure(g.fps, 0), big, TEXT);
    p.text(bx(b.x + fw + 10.0, b.y + 50.0, 80.0, 30.0), "FPS", p.font(F::Semi, 18.0), DIM);
    let col = b.x + fw + 90.0;
    let small = p.font(F::Text, 16.0);
    p.text(bx(col, b.y + 34.0, b.w - (col - b.x), 24.0), &format!("1%  {} FPS", figure(g.low1, 0)), small, TEXT);
    let per = g.per_minute();
    let hitches = if g.hitches <= 0.0 {
        ("Nenhum engasgo".to_owned(), GOOD)
    } else {
        (format!("{} engasgos ({}/min) · maior {} ms", figure(g.hitches, 0), figure(per, 1), figure(g.longest_ms, 0)), if per >= 1.0 { WARN } else { DIM })
    };
    p.text(bx(col, b.y + 60.0, b.w - (col - b.x), 24.0), &hitches.0, small, hitches.1);
    let mut y = b.y + 104.0;
    if !g.marks.is_empty() {
        let worst = g.marks.iter().map(|m| m.1).filter(|f| *f > 0.0).fold(f64::INFINITY, f64::min);
        let word = match g.marks.len() {
            1 => "1 lugar marcado no caderno (F1)".to_owned(),
            n => format!("{n} lugares marcados no caderno (F1)"),
        };
        let word = if worst.is_finite() { format!("{word}  ·  o pior a {} FPS", figure(worst, 0)) } else { word };
        p.icon(bx(b.x - 2.0, y, 18.0, 24.0), 0xE718, 13.0, WARN);
        p.text(bx(b.x + 20.0, y, b.w - 20.0, 24.0), &word, small, WARN);
        y += 30.0;
    }
    if games.len() >= 2 {
        let before = &games[games.len() - 2];
        let d = g.fps - before.fps;
        let (word, color) = if d.abs() < 1.0 {
            ("Igual à partida anterior".to_owned(), DIM)
        } else if d > 0.0 {
            (format!("+{} FPS que a anterior", figure(d, 0)), GOOD)
        } else {
            (format!("−{} FPS que a anterior", figure(-d, 0)), BAD)
        };
        p.text(bx(b.x, y, b.w, 26.0), &word, p.font(F::Semi, 17.0), color);
        y += 38.0;
        p.spaced(bx(b.x, y, b.w, 22.0), "O QUE MUDOU", 13.0, FAINT);
        y += 26.0;
        let title = |k: &str| a.base.iter().find(|s| s.name == k).map_or_else(|| k.trim_start_matches("VICTORY_").to_owned(), |s| s.title.clone());
        let changed = crate::diario::changes(before, g, title);
        let room = (((b.y + b.h) - y) / 24.0).floor().max(1.0) as usize;
        if changed.is_empty() {
            let word = if before.context.is_empty() || g.context.is_empty() { "Sem anotação (partida aberta fora do launcher)" } else { "Nada mudou: a diferença é do lugar jogado" };
            p.text(bx(b.x, y, b.w, 24.0), word, small, DIM);
        } else {
            let shown = if changed.len() > room { room - 1 } else { changed.len() };
            for c in &changed[..shown] {
                p.dot(b.x + 4.0, y + 12.0, 3.0, DIM);
                p.text(bx(b.x + 16.0, y, b.w - 16.0, 24.0), c, small, TEXT);
                y += 24.0;
            }
            if shown < changed.len() {
                p.text(bx(b.x + 16.0, y, b.w - 16.0, 24.0), &format!("e mais {}", changed.len() - shown), small, FAINT);
            }
        }
    } else {
        p.wrap(bx(b.x, y, b.w, 80.0), "Primeira partida do diário. Da próxima em diante aparece aqui o que mudou de uma para a outra.", small, DIM);
    }
}

/// The first thing missing to play, or that all is there.
fn needs_word(a: &App) -> (&'static str, COLORREF) {
    let r = a.ready;
    if !r.configured {
        ("Falta escolher a cópia", BAD)
    } else if !r.built {
        ("Falta o motor", BAD)
    } else if !r.settings {
        ("Faltam os ajustes", BAD)
    } else if !r.larp {
        ("Faltam os shaders", WARN)
    } else if *lock(&a.shared.dx12) == Some(None) {
        ("Sem DirectX 12", BAD)
    } else if pc::windows_build() < MIN_BUILD {
        ("Windows antigo demais", BAD)
    } else if pc::memory().1 < COMMIT {
        ("Pouca memória", WARN)
    } else {
        ("Tudo pronto", GOOD)
    }
}

/// How the game shows, in a few words: the mode and the size.
fn screen_summary(a: &App) -> String {
    let value = a.value("VICTORY_WINDOW_MODE").0;
    let mode = crate::settings::shown("VICTORY_WINDOW_MODE", &value).unwrap_or_else(|| "Modo do motor".to_owned());
    // (The size chosen only where the engine uses it; elsewhere the desktop's.)
    let res = crate::settings::screen_used("VICTORY_RESOLUTION", &value).then(|| a.value("VICTORY_RESOLUTION").0);
    let res = res.as_deref().and_then(|r| r.split_once('x'));
    let res = res.map_or_else(|| format!("{}×{}", a.modes.now.0, a.modes.now.1), |(w, h)| format!("{w}×{h}"));
    format!("{mode} · {res}")
}

/// The main page out of any project, when Windows' wizard could not open: where to install, and the button.
fn installer(a: &App, p: &mut Pen, w: f32) {
    let free = !a.shared.busy.load(SeqCst);
    let news = lock(&a.shared.news).clone();
    p.heading("Instalar neste PC", "O WelcomeToVice ainda não está neste PC.", w);
    let tw = (w - LEFT - RIGHT).min(1400.0);
    p.wrap(
        bx(LEFT, 230.0, tw, 90.0),
        "O instalador baixa do GitHub a versão mais nova: o motor pronto e os ajustes do projeto, conferidos pelo SHA-256 \
         (nada do jogo, e nada para compilar). Põe este launcher junto, cria atalhos na Área de Trabalho e no Menu Iniciar \
         e aparece em Aplicativos do Windows, de onde se desinstala. A cópia do jogo continua sendo a sua.",
        p.font(F::Text, 18.0),
        TEXT,
    );
    let to = a.install_to();
    let room = match pc::free_gb(&to) {
        Some(f) if f < 1.0 => format!("Só {f:.1} GB livres nesse disco: o WelcomeToVice precisa de 1 GB."),
        Some(f) => format!("{f:.0} GB livres nesse disco (o WelcomeToVice ocupa uns 30 MB)."),
        None => String::new(),
    };
    let why = update::cannot_install(&to);
    let room = why.clone().unwrap_or(room);
    let folder = Line {
        icon: 0xE8B7,
        name: "Pasta",
        word: to.display().to_string(),
        color: TEXT,
        help: room,
        action: Some(("Escolher", Act::Pick(Place::Install), free)),
    };
    p.line(bx(LEFT, 340.0, tw, 100.0), &folder, folder.act());
    let (text, color, ready) = match &news.releases {
        None => ("procurando a mais nova...".to_owned(), DIM, false),
        Some(Err(e)) => (format!("sem resposta do GitHub ({e})"), BAD, false),
        Some(Ok(all)) => match update::latest(all) {
            Some(r) => (format!("{} de {}", r.tag, r.date), GOOD, true),
            None => ("nenhuma publicada ainda".to_owned(), WARN, false),
        },
    };
    let version = Line { icon: 0xE896, name: "Versão", word: text, color, help: String::new(), action: None };
    p.line(bx(LEFT, 452.0, tw, 88.0), &version, version.act());
    p.button(bx(LEFT, 572.0, 260.0, 68.0), "Instalar", Some(0xE896), Act::Run(Step::Setup), true, free && ready && why.is_none());
    p.button(bx(LEFT + 276.0, 572.0, 280.0, 68.0), "Já tenho a pasta", Some(0xE8B7), Act::Pick(Place::Root), false, free);
    if !ready && !news.looking {
        p.button(bx(LEFT + 572.0, 572.0, 200.0, 68.0), "Procurar", Some(0xE72C), Act::Look, false, true);
    }
    log_tail(a, p, bx(LEFT, 680.0, tw, 300.0));
}

/// The last lines of what runs (or ran).
fn log_tail(a: &App, p: &mut Pen, b: Box2) {
    let log = lock(&a.shared.log);
    let lines: Vec<&(Kind, String)> = log.iter().filter(|l| !l.1.is_empty()).collect();
    let fit = (b.h / LOG_LINE).floor().max(0.0) as usize;
    for (n, (kind, text)) in lines[lines.len().saturating_sub(fit)..].iter().enumerate() {
        let color = log_color(*kind);
        p.text(bx(b.x, b.y + n as f32 * LOG_LINE, b.w, LOG_LINE), &text.replace('\t', "    "), p.font(F::Mono, 16.0), color);
    }
}

fn log_color(kind: Kind) -> COLORREF {
    match kind {
        Kind::Good => GOOD,
        Kind::Warn => WARN,
        Kind::Bad => BAD,
        Kind::Dim => FAINT,
        Kind::Head => DIM,
        Kind::Plain => TEXT,
    }
}

/// What the title needs to open (all of it) and what it can use (any of it), each with how it stands here.
fn needs(a: &App, p: &mut Pen, w: f32) {
    p.heading("Para jogar", "O que o jogo precisa (todos) e o que ele pode usar (opcionais).", w);
    let free = !a.shared.busy.load(SeqCst);
    let r = a.ready;
    let build = pc::windows_build();
    let (windows, windows_color) = if build >= MIN_BUILD {
        (format!("Windows {} · build {build}", if build >= 22000 { 11 } else { 10 }), GOOD)
    } else {
        (format!("build {build}: antigo demais"), BAD)
    };
    let (dx12, dx12_color) = match *lock(&a.shared.dx12) {
        None => ("verificando...".to_owned(), DIM),
        Some(Some(l @ ("12_2" | "12_1"))) => (format!("nível {l}"), GOOD),
        Some(Some(l)) => (format!("só nível {l}: pode não abrir"), WARN),
        Some(None) => ("sem DirectX 12: o jogo não abre".to_owned(), BAD),
    };
    let family = a.card.family();
    let card = if family.is_empty() { a.card.name.clone() } else { format!("{} · {family}", a.card.name) };
    let have = if a.card.nvidia { update::nvidia_version(&a.card.driver).unwrap_or_else(|| a.card.driver.clone()) } else { a.card.driver.clone() };
    let newest = match &lock(&a.shared.news).driver {
        Some(Ok(d)) if update::newer_driver(&d.version, &have) => Some(d.clone()),
        _ => None,
    };
    let driver = match (&newest, a.card.nvidia) {
        (Some(d), _) => Line {
            icon: 0xE896,
            name: "Driver da placa",
            word: format!("{have}; há um novo ({})", d.version),
            color: WARN,
            help: format!("Recomendado, não obrigatório. O {} saiu em {}. Depois de trocar, prepare as pipelines.", d.version, d.date),
            action: Some(("Baixar", Act::Web(d.page.clone()), true)),
        },
        (None, true) => Line {
            icon: 0xE896,
            name: "Driver da placa",
            word: format!("{have}: em dia"),
            color: GOOD,
            help: "Recomendado, não obrigatório. Depois de trocar, prepare as pipelines.".into(),
            action: None,
        },
        (None, false) => Line {
            icon: 0xE896,
            name: "Driver da placa",
            word: have.clone(),
            color: TEXT,
            help: "Recomendado, não obrigatório: veja no site do fabricante se há um mais novo.".into(),
            action: Some(("Site", Act::Web(a.card.driver_site().into()), true)),
        },
    };
    let copy = Line {
        icon: 0xE8B7,
        name: "Sua cópia do jogo",
        word: if r.configured { "escolhida".into() } else { "falta escolher".into() },
        color: if r.configured { GOOD } else { BAD },
        help: if r.configured { a.ctx.game.display().to_string() } else { "A pasta tirada do seu console (nada do jogo vem daqui).".into() },
        action: Some(("Escolher", Act::Pick(Place::Game), free)),
    };
    let engine = match (r.built, r.settings) {
        (true, true) if !r.larp => {
            let want = a.ctx.larp_shaders();
            Line {
                icon: 0xE9F5,
                name: "Motor e ajustes",
                word: format!("faltam os shaders de troca · {}", engine_version(a)),
                color: WARN,
                help: match &want {
                    Some(w) => format!(
                        "Vêm do GitHub do próprio {} ({} MB), conferidos pelo SHA-256. Jogar e Preparar também baixam.",
                        w.origin(),
                        (w.size + (1 << 19)) >> 20
                    ),
                    None => "Faltam na pasta motor: sem eles o jogo não abre. Use Atualizar.".into(),
                },
                action: Some(match want {
                    Some(_) => ("Baixar", Act::Run(Step::Install(Part::Shaders)), free),
                    None => ("Baixar", Act::Run(Step::Update), free && !a.git),
                }),
            }
        }
        (true, true) => Line {
            icon: 0xE9F5,
            name: "Motor e ajustes",
            word: format!("prontos · {}", engine_version(a)),
            color: GOOD,
            help: "Vêm prontos com o WelcomeToVice: nada a compilar.".into(),
            action: None,
        },
        (built, _) => Line {
            icon: 0xE9F5,
            name: "Motor e ajustes",
            word: if built { "faltam os ajustes".into() } else { "falta o motor".into() },
            color: BAD,
            help: "Vêm prontos com o WelcomeToVice: nada a compilar.".into(),
            action: Some(("Baixar", Act::Run(Step::Update), free && !a.git)),
        },
    };
    let (ram, commit) = pc::memory();
    let memory = Line {
        icon: 0xE9D9,
        name: "Memória",
        word: format!("{ram:.0} GB de RAM, {commit:.0} GB com a paginação{}", if commit < COMMIT { ": pouca" } else { "" }),
        color: if commit < COMMIT { WARN } else { GOOD },
        help: format!("O jogo reserva até 40 GB; o bom é {COMMIT:.0} GB ou mais, com o arquivo de paginação."),
        action: Some(("Abrir", Act::Open("SystemPropertiesPerformance.exe"), true)),
    };
    let (room, room_color) = match pc::free_gb(&a.ctx.cache) {
        Some(f) if f < 30.0 => (format!("só {f:.0} GB livres"), WARN),
        Some(f) => (format!("{f:.0} GB livres"), GOOD),
        None => ("não sei".into(), DIM),
    };
    let cache = Line {
        icon: 0xEDA2,
        name: "Espaço para o cache",
        word: room,
        color: room_color,
        help: format!("Shaders e pipelines, 30 GB ou mais: {}", a.ctx.cache.display()),
        action: Some(("Escolher", Act::Pick(Place::Cache), free)),
    };
    let must = [
        Line { icon: 0xE7F8, name: "Windows 10 ou 11, 64 bits", word: windows, color: windows_color, help: "O 10 a partir da versão 2004.".into(), action: None },
        Line { icon: 0xE7F4, name: "Placa com DirectX 12", word: format!("{card} · {dx12}"), color: dx12_color, help: String::new(), action: None },
        copy,
        engine,
        memory,
        cache,
    ];
    let dlss = match (a.card.rtx(), a.ctx.sdk.is_some()) {
        (false, _) => Line {
            icon: 0xEC4A,
            name: "DLSS",
            word: "só para placas NVIDIA RTX".into(),
            color: DIM,
            help: "NVIDIA Streamline 2.14.16, do GitHub da própria NVIDIA.".into(),
            action: None,
        },
        (_, true) => Line {
            icon: 0xEC4A,
            name: "DLSS",
            word: format!("instalado · DLSS {}", if a.dlss.is_empty() { "?" } else { &a.dlss }),
            color: GOOD,
            help: "NVIDIA Streamline 2.14.16. Liga e desliga em Ajustes.".into(),
            action: None,
        },
        _ => Line {
            icon: 0xEC4A,
            name: "DLSS",
            word: "não instalado".into(),
            color: WARN,
            help: "NVIDIA Streamline 2.14.16, 263 MB, do GitHub da própria NVIDIA.".into(),
            action: Some(("Instalar", Act::Run(Step::Install(Part::Dlss)), free)),
        },
    };
    let fsr = fsr_line(a, free);
    let mfg = mfg_line(a, free);
    let (pw, pcolor) = pipelines_word(a);
    let pipelines = Line {
        icon: 0xE81C,
        name: "Pipelines preparadas",
        word: pw.to_owned(),
        color: pcolor,
        help: "Menos engasgos nos lugares por onde você já passou.".into(),
        action: Some(("Preparar", Act::Page(PREPARE), true)),
    };
    let rtss = Line {
        icon: 0xE7BA,
        name: "RivaTuner e overlays",
        word: if a.rtss { "aberto agora: não feche com o jogo aberto".into() } else { "fechado".into() },
        color: if a.rtss { WARN } else { DIM },
        help: "Fechar o RivaTuner com o jogo aberto derruba o jogo.".into(),
        action: None,
    };
    // (The driver: recommended, not needed. DLSS and the MFG Unlocker only on NVIDIA's cards, AMD's FSR only on
    // the others: the user, 06/12.)
    let optional: Vec<Line> = if a.card.nvidia {
        vec![driver, heap_line(a, free), dlss, mfg, pipelines, rtss, steam_line(a, free)]
    } else {
        vec![driver, fsr, pipelines, rtss, steam_line(a, free)]
    };
    let col = ((w - LEFT - RIGHT - 56.0) / 2.0).floor();
    let mut help = None;
    for (x, title, lines) in [(LEFT, "OBRIGATÓRIOS: TODOS", &must[..]), (LEFT + col + 56.0, "RECOMENDADOS E OPCIONAIS", &optional[..])] {
        p.spaced(bx(x, 226.0, col, 26.0), title, 15.0, MINT);
        let mut y = 262.0;
        for l in lines {
            let act = l.act();
            if p.chosen(&act) {
                help = Some(l.help.clone());
            }
            p.line(bx(x, y, col, 88.0), l, act);
            y += 100.0;
        }
    }
    // What the chosen one is, under the optional ones.
    let x = LEFT + col + 56.0;
    let y = 262.0 + optional.len() as f32 * 100.0 + 12.0;
    if let Some(help) = help.filter(|h| !h.is_empty()) {
        p.wrap(bx(x + 4.0, y, col - 8.0, 80.0), &help, p.font(F::Text, 18.0), TEXT);
    }
    p.wrap(
        bx(x + 4.0, y + 96.0, col - 8.0, 60.0),
        "Nada é instalado sem você confirmar. Nada do jogo é baixado: a cópia é a sua.",
        p.font(F::Text, 16.0),
        FAINT,
    );
}

/// NVIDIA's shader heap for `GTAVI.exe` (the user, 07/12): set from here, as Administrator; Jogar and Preparar
/// tudo ask for it too when it is not at [`steps::HEAP_MB`].
fn heap_line(a: &App, free: bool) -> Line<'static> {
    use crate::steps::HEAP_MB;
    let help = format!(
        "O driver da NVIDIA guarda o código das pipelines numa memória de 512 MiB. O jogo pede {HEAP_MB} MiB: com menos, ele pode cair com \"Device Lost\". Ajustar pede administrador (o Windows pergunta)."
    );
    let set = Some(("Ajustar", Act::Run(Step::Install(Part::Heap)), free));
    match *lock(&a.shared.heap) {
        Some(mb) if mb >= HEAP_MB => {
            Line { icon: 0xE9D9, name: "Memória de shaders", word: format!("{mb} MiB · pronta"), color: GOOD, help, action: None }
        }
        Some(mb) => Line { icon: 0xE9D9, name: "Memória de shaders", word: format!("{mb} MiB · o jogo pede {HEAP_MB}"), color: WARN, help, action: set },
        None => Line { icon: 0xE9D9, name: "Memória de shaders", word: "não lida ainda".into(), color: DIM, help, action: set },
    }
}

/// Welcome to Vice in the Steam library (a game that is not Steam's): with its overlay and the time played.
fn steam_line(a: &App, free: bool) -> Line<'static> {
    let help = "Põe o WelcomeToVice na sua biblioteca da Steam como jogo não-Steam: ele abre o jogo direto, com o overlay, o tempo de jogo e o controle da Steam. Feche a Steam antes de adicionar.".to_owned();
    match a.ready.steam {
        None => Line { icon: 0xE7FC, name: "Steam", word: "não instalada".into(), color: DIM, help, action: None },
        Some(true) => Line { icon: 0xE7FC, name: "Steam", word: "na biblioteca".into(), color: GOOD, help, action: None },
        Some(false) => Line {
            icon: 0xE7FC,
            name: "Steam",
            word: "fora da biblioteca".into(),
            color: DIM,
            help,
            action: Some(("Adicionar", Act::Run(Step::Install(Part::Steam)), free)),
        },
    }
}

/// AMD's FSR for the PC: beside the engine, installed from the page Para jogar (cards that are not NVIDIA's).
fn fsr_line(a: &App, free: bool) -> Line<'static> {
    let motor = a.root.join("motor");
    let there = ["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_upscaler_dx12.dll"].iter().all(|f| motor.join(f).is_file());
    let help = if a.card.rdna4() {
        "O FidelityFX de PC (FSR 3.1) da AMD, que o driver sobe para FSR 4 nesta placa. 55 MB, do GitHub da AMD."
    } else {
        "O FidelityFX de PC (FSR 3.1) da AMD: aumenta a imagem. 55 MB, do GitHub da AMD."
    };
    if there {
        Line { icon: 0xE91B, name: "FSR (AMD)", word: "instalado · FidelityFX SDK 2.4.0".into(), color: GOOD, help: help.into(), action: None }
    } else {
        Line {
            icon: 0xE91B,
            name: "FSR (AMD)",
            word: "não instalado".into(),
            color: WARN,
            help: help.into(),
            action: Some(("Instalar", Act::Run(Step::Install(Part::Fsr)), free)),
        }
    }
}

/// The MFG Unlocker: downloaded into the launcher's `mods` from here, turned on in the page Imagem (NVIDIA's RTX).
fn mfg_line(a: &App, free: bool) -> Line<'static> {
    let help = "Mod de terceiros (MIT) que libera a geração de vários quadros nas RTX antes da série 50. Use por sua conta.";
    let have = a.state_dir.join("mods").join(crate::settings::MFG_FILE).is_file();
    let on = a.value(crate::settings::MFG).0 == "1";
    match (a.card.rtx(), have) {
        (false, _) => Line { icon: 0xE9E9, name: "MFG Unlocker", word: "só para placas NVIDIA RTX".into(), color: DIM, help: help.into(), action: None },
        (true, true) => Line {
            icon: 0xE9E9,
            name: "MFG Unlocker",
            word: if on { "baixado · ligado".into() } else { "baixado · liga em Imagem".into() },
            color: if on { GOOD } else { DIM },
            help: help.into(),
            action: Some(("Imagem", Act::Page(IMAGE), true)),
        },
        (true, false) => Line {
            icon: 0xE9E9,
            name: "MFG Unlocker",
            word: "não baixado".into(),
            color: DIM,
            help: help.into(),
            action: Some(("Baixar", Act::Run(Step::Install(Part::Mfg)), free)),
        },
    }
}

/// A step: its icon, name, what it does, how it stands, whether it can be done now.
type Offer = (u32, &'static str, &'static str, Step, (&'static str, COLORREF), bool);

fn prepare(a: &App, p: &mut Pen, w: f32) {
    let r = a.ready;
    let about = "Pipelines prontas antes de jogar: menos engasgos e uma abertura curta. Dá para parar e continuar.";
    p.heading("Preparar", about, w);
    let free = !a.shared.busy.load(SeqCst) && a.ready.project;
    // The title itself makes them, with the bar here, and closes.
    let steps: Vec<Offer> = vec![
        (0xE9F5, "Tudo, na ordem", "Verifica o PC e prepara as pipelines das suas partidas.", Step::All, ("", DIM), true),
        (0xE9D9, "Verificar o PC", "Windows, placa e DirectX 12, motor, DLSS, memória e disco.", Step::Check, ("", DIM), true),
        (
            0xE81C,
            "Preparar as pipelines",
            "As das suas partidas, com a barra aqui. O jogo prepara escondido, sem janela, e fecha. De novo a cada driver ou motor novo.",
            Step::Preload,
            pipelines_word(a),
            r.built && r.known,
        ),
    ];
    let lw = (w - LEFT - RIGHT).min(1500.0);
    let mut y = 232.0;
    for (icon, name, help, step, (word, color), able) in steps {
        let l = Line {
            icon,
            name,
            word: if word.is_empty() { "quando quiser".into() } else { word.into() },
            color: if word.is_empty() { DIM } else { color },
            help: help.into(),
            action: Some(("Fazer", Act::Run(step), free && able)),
        };
        p.line(bx(LEFT, y, lw, 94.0), &l, l.act());
        y += 104.0;
    }
    let on = a.ctx.auto_warm;
    let (name, help) =
        ("Antes de jogar", "Com driver ou motor novo, o Jogar prepara as pipelines com a barra aqui antes de abrir o jogo.");
    let l = Line {
        icon: 0xE823,
        name,
        word: if on { "ligado".into() } else { "desligado".into() },
        color: if on { GOOD } else { DIM },
        help: help.into(),
        action: Some(("Mudar", Act::AutoWarm, true)),
    };
    p.line(bx(LEFT, y, lw, 94.0), &l, l.act());
}

/// The screen: how the title shows (the page writes; the engine does), and the launcher's own window.
fn display(a: &App, p: &mut Pen, w: f32) {
    p.heading("Tela", "Como o jogo aparece. Vale na próxima vez que abrir o jogo.", w);
    let lw = (w * 0.56).floor().min(1100.0);
    // (Only what the engine uses in the mode chosen: no size borderless. The engine of 1.0 has no exclusive full
    // screen and takes no refresh rate.)
    let mode = a.value("VICTORY_WINDOW_MODE").0;
    let rows: Vec<(&str, &str, &str)> = [
        (
            "VICTORY_WINDOW_MODE",
            "Modo",
            "Tela cheia em janela: sem borda, na resolução da área de trabalho; troca de janela rápido. Janela: com borda, \
             do tamanho da resolução. Do motor: o que o menu do jogo escolher.",
        ),
        (
            "VICTORY_RESOLUTION",
            "Resolução",
            "As que o Windows lista para esta tela: o tamanho da janela (fixo; não muda com o mouse).",
        ),
    ]
    .into_iter()
    .filter(|r| crate::settings::screen_used(r.0, &mode))
    .collect();
    p.spaced(bx(LEFT, 226.0, lw, 26.0), "O JOGO", 15.0, MINT);
    let mut y = 262.0;
    for &(name, title, help) in &rows {
        let s = Setting { name: name.into(), title: title.into(), group: String::new(), help: help.into(), choices: a.choices(name), value: String::new() };
        p.setting(a, bx(LEFT, y, lw, ROW), &s);
        y += ROW + 10.0;
    }
    if rows.len() < 2 {
        p.text(bx(LEFT + 4.0, y + 2.0, lw, 30.0), "A resolução só vale na janela.", p.font(F::Text, 16.0), FAINT);
        y += 32.0;
    }
    p.spaced(bx(LEFT, y + 18.0, lw, 26.0), "ESTE LAUNCHER", 15.0, MINT);
    y += 54.0;
    let act = Act::Window;
    let picked = p.chosen(&act);
    let b = bx(LEFT, y, lw, ROW);
    p.glass(b, 8.0, if picked { CARD_LIT } else { CARD }, if picked { 255 } else { 170 });
    p.text(bx(b.x + 24.0, y, lw * 0.56 - 30.0, ROW), "Janela do launcher", p.font(F::Text, 19.0), TEXT);
    let half = (lw * 0.56).floor();
    p.center(bx(b.x + half + 44.0, y, lw - half - 88.0, ROW), if a.full() { "Tela cheia" } else { "Janela" }, p.font(F::Semi, 18.0), TEXT);
    for (x, code) in [(b.x + half + 4.0, 0xE76B), (b.x + lw - 42.0, 0xE76C)] {
        p.icon(bx(x, y, 38.0, ROW), code, 15.0, if picked { TEXT } else { FAINT });
    }
    p.on(b, act.clone(), true);
    if picked {
        p.ring(b, 8.0);
    }
    y += ROW + 30.0;
    // What the chosen one is.
    let shown = match (p.hover, p.focus) {
        (Some(Act::Use(n) | Act::Turn(n, _)), _) | (_, Some(Act::Use(n))) => {
            rows.iter().find(|r| *n == r.0).map(|r| r.2)
        }
        (_, Some(Act::Window)) => Some("O launcher em tela cheia, como o de um console, ou numa janela comum. F11 troca."),
        _ => None,
    };
    let help = shown.unwrap_or("Escolha uma linha: ◄ ► mudam o valor; X (ou Delete) volta ao padrão.");
    p.wrap(bx(LEFT + 4.0, y, lw - 8.0, 84.0), help, p.font(F::Text, 18.0), if shown.is_some() { TEXT } else { DIM });
    // This screen, at the right.
    let x = LEFT + lw + 56.0;
    let rw = w - x - RIGHT;
    if rw > 260.0 {
        let (sw, sh, hz) = a.modes.now;
        p.spaced(bx(x, 226.0, rw, 26.0), "ESTA TELA", 15.0, MINT);
        p.glass(bx(x, 262.0, rw, 200.0), 8.0, CARD, 170);
        p.icon(bx(x + 20.0, 282.0, 60.0, 60.0), 0xE7F4, 40.0, TEXT);
        p.text(bx(x + 96.0, 284.0, rw - 116.0, 36.0), &format!("{sw} × {sh}"), p.font(F::Title, 28.0), TEXT);
        p.text(bx(x + 96.0, 322.0, rw - 116.0, 28.0), &format!("{hz} Hz · {} resoluções", a.modes.all.len()), p.font(F::Text, 18.0), DIM);
        let applies = crate::settings::engine_note(&a.root).get("tela").is_some_and(|v| v == "1");
        let (note, color) = if applies {
            ("O motor desta versão aplica estes ajustes.", GOOD)
        } else {
            ("O motor desta versão ainda não aplica estes ajustes: eles ficam gravados e valem quando ele aplicar.", WARN)
        };
        p.wrap(bx(x + 24.0, 372.0, rw - 48.0, 80.0), note, p.font(F::Text, 16.0), color);
    }
}

/// The page Imagem: since the engine of 1.0 (12/12), where the picture is chosen (the title's own Settings), and
/// the MFG Unlocker, which the launcher puts beside the engine. (Until 1.0: the Xbox-style preset, the upscaler, the
/// frame generation and the title's Graphics tab, the user, 06/12: keys the engine of 1.0 does not read.)
fn image(a: &App, p: &mut Pen, w: f32) {
    use crate::settings as s;
    p.heading("Imagem", "A imagem se escolhe no próprio jogo. Aqui fica o MFG Unlocker.", w);
    let lw = (w * 0.56).floor().min(1100.0);
    let nvidia = a.card.nvidia;
    // (The engine of 1.0, LARP's core, keeps the picture's options in the title's own Settings and saves them there:
    // a key from here would fix them in its menu.)
    p.spaced(bx(LEFT, 226.0, lw, 26.0), "NO JOGO", 15.0, MINT);
    p.glass(bx(LEFT, 262.0, lw, 104.0), 8.0, CARD, 170);
    p.wrap(
        bx(LEFT + 24.0, 278.0, lw - 48.0, 80.0),
        "O motor 1.0 põe a imagem nas Configurações do próprio jogo: o upscaler (DLSS, FSR ou o do jogo) e a resolução \
         interna, o modelo do DLSS, a geração de quadros e a predefinição. O que você escolher lá fica salvo para as \
         próximas partidas.",
        p.font(F::Text, 18.0),
        TEXT,
    );
    let rows: Vec<(&str, &str, &str)> = if nvidia {
        vec![(
            s::MFG,
            "MFG Unlocker",
            "Mod de terceiros (licença MIT) que libera a geração de vários quadros nas RTX antes da série 50. Ligado, o \
             launcher o põe ao lado do motor e diz ao motor onde ele está. Baixe-o antes na página Para jogar \
             (github.com/dashdogy/MFG-Unlocker). Use por sua conta.",
        )]
    } else {
        Vec::new()
    };
    let mut y = 394.0;
    if !rows.is_empty() {
        p.spaced(bx(LEFT, y, lw, 26.0), "NESTE LAUNCHER", 15.0, MINT);
        y += 36.0;
    }
    for &(name, title, help) in &rows {
        let row = Setting { name: name.into(), title: title.into(), group: String::new(), help: help.into(), choices: a.choices(name), value: String::new() };
        p.setting(a, bx(LEFT, y, lw, ROW), &row);
        y += ROW + 10.0;
    }
    y += 20.0;
    let shown = match (p.hover, p.focus) {
        (Some(Act::Use(n) | Act::Turn(n, _)), _) | (_, Some(Act::Use(n))) => rows.iter().find(|r| *n == r.0).map(|r| r.2),
        _ => None,
    };
    if !rows.is_empty() {
        let help = shown.unwrap_or("Escolha uma linha: ◄ ► mudam o valor; X (ou Delete) volta ao padrão.");
        p.wrap(bx(LEFT + 4.0, y, lw - 8.0, 110.0), help, p.font(F::Text, 18.0), if shown.is_some() { TEXT } else { DIM });
    }
    // The card, at the right: which upscaler it has.
    let x = LEFT + lw + 56.0;
    let rw = w - x - RIGHT;
    if rw > 260.0 {
        p.spaced(bx(x, 226.0, rw, 26.0), "ESTA PLACA", 15.0, MINT);
        p.glass(bx(x, 262.0, rw, 200.0), 8.0, CARD, 170);
        p.icon(bx(x + 20.0, 282.0, 60.0, 60.0), 0xE7F4, 40.0, TEXT);
        p.wrap(bx(x + 96.0, 284.0, rw - 116.0, 64.0), &a.card.name, p.font(F::Semi, 20.0), TEXT);
        let note = if nvidia {
            "NVIDIA: o DLSS aumenta a imagem e pode gerar quadros. Escolha no menu do jogo."
        } else {
            "Não é NVIDIA: o FSR da AMD aumenta a imagem. Escolha no menu do jogo."
        };
        p.wrap(bx(x + 24.0, 372.0, rw - 48.0, 80.0), note, p.font(F::Text, 16.0), DIM);
    }
}

/// How the page Imagem's rows show their values (None: as the others).
fn image_word(name: &str, value: &str) -> Option<String> {
    use crate::settings as s;
    match name {
        s::UPSCALE => s::UPSCALES.iter().find(|u| u.0 == value).map(|u| u.1.to_owned()),
        s::DLSS_MODEL if value.is_empty() => Some("Padrão".to_owned()),
        s::DLSS_MODEL => Some(format!("Modelo {value}")),
        s::FRAMEGEN_X => s::FRAMEGEN_XS.iter().find(|x| x.0 == value).map(|x| x.1.to_owned()),
        _ => None,
    }
}

/// The preset's level as the page Imagem shows it: its name, and whether a row or the F1 menu changed one of its
/// settings.
fn preset_word(a: &App, value: &str) -> String {
    use crate::settings as s;
    let p = s::preset(value);
    let upscale = s::upscale_of(&a.value("VICTORY_UPSCALER").0, &a.value("VICTORY_FFX_SCALE").0);
    let same = p.sets.iter().all(|(name, v)| a.value(name).0 == *v) && upscale == p.upscale;
    if same { p.name.to_owned() } else { format!("{} · mudada", p.name) }
}

/// The controllers Windows sees now, and what each button does in the launcher.
fn controls(a: &App, p: &mut Pen, w: f32) {
    p.heading("Controles", "O launcher responde ao controle só quando está na frente; no jogo, quem lê os controles é o motor.", w);
    let col = ((w - LEFT - RIGHT - 56.0) / 2.0).floor();
    p.spaced(bx(LEFT, 226.0, col, 26.0), "CONECTADOS", 15.0, MINT);
    let names = ["Controle 1", "Controle 2", "Controle 3", "Controle 4"];
    for (n, name) in names.into_iter().enumerate() {
        let sony = a.pads.sony_in(n);
        let mirror = a.pads.mirror[n].and_then(|r| a.pads.sony.get(r).copied());
        let (word, color) = match (a.pads.on[n], a.pads.power[n]) {
            (false, _) if sony.is_some() => {
                let (kind, bluetooth) = sony.unwrap_or((crate::pad::Kind::DualSense, false));
                (format!("{} · {}", kind.name(), if bluetooth { "Bluetooth" } else { "com fio" }), GOOD)
            }
            (false, _) => ("não conectado".to_owned(), FAINT),
            (true, _) if mirror.is_some() => {
                let kind = mirror.map_or("PlayStation", |(k, _)| k.name());
                (format!("{kind} · pelo DS4Windows ou Steam"), GOOD)
            }
            (true, Some(Power::Wired)) => ("conectado · com fio".to_owned(), GOOD),
            (true, Some(Power::Level(l))) => {
                let level = ["vazia", "baixa", "média", "cheia"][usize::from(l.min(3))];
                (format!("conectado · bateria {level}"), if l <= 1 { WARN } else { GOOD })
            }
            (true, _) => ("conectado".to_owned(), GOOD),
        };
        let l = Line { icon: 0xE7FC, name, word, color, help: String::new(), action: None };
        p.line(bx(LEFT, 262.0 + n as f32 * 100.0, col, 88.0), &l, l.act());
    }
    p.wrap(
        bx(LEFT + 4.0, 668.0, col - 8.0, 90.0),
        "Aqui aparecem os controles do Xbox (e os compatíveis com XInput) e os de PlayStation (DualShock 4 e DualSense, \
         com fio ou Bluetooth). Os botões mostrados são os do último controle usado. O teclado e o mouse funcionam no \
         launcher o tempo todo.",
        p.font(F::Text, 16.0),
        FAINT,
    );
    let x = LEFT + col + 56.0;
    p.spaced(bx(x, 226.0, col, 26.0), "NESTE LAUNCHER", 15.0, MINT);
    let map: [(&str, &str, &str); 9] = [
        ("A", "Enter ou Espaço", "Escolher"),
        ("B", "Esc ou Backspace", "Voltar"),
        ("LB RB", "Q e E, ou Tab", "Trocar de aba"),
        ("Direcional", "Setas ou WASD", "Mover a escolha"),
        ("X", "Delete", "Ajuste ao padrão"),
        ("Y", "F2", "Escrever um valor"),
        ("LT RT", "Page Up e Page Down", "Rolar a página"),
        ("≡", "F1", "Menu"),
        ("", "F11", "Tela cheia ou janela"),
    ];
    p.glass(bx(x, 262.0, col, map.len() as f32 * 52.0 + 20.0), 8.0, CARD, 170);
    for (n, (glyph, key, what)) in map.into_iter().enumerate() {
        let y = 272.0 + n as f32 * 52.0;
        if !glyph.is_empty() {
            p.glyph(x + 24.0, y + 26.0, button(a.pads.playstation, glyph));
        }
        p.text(bx(x + 150.0, y, col * 0.36, 52.0), key, p.font(F::Semi, 17.0), TEXT);
        p.text(bx(x + 150.0 + col * 0.38, y, col * 0.62 - 170.0, 52.0), what, p.font(F::Text, 17.0), DIM);
    }
}

/// The achievements the engine kept on this PC, with the copy's square picture.
fn trophies(a: &App, p: &mut Pen, w: f32) {
    let t = &a.view.trophies;
    let unlocked = t.unlocked();
    if let Some(logo) = &a.view.look.logo {
        let (x, y, s) = (LEFT * p.s, (126.0 + p.dy) * p.s, 330.0 * p.s);
        p.g.image(logo, (x, y, s, s), 10.0 * p.s);
    } else {
        p.glass(bx(LEFT, 126.0, 330.0, 330.0), 10.0, CARD, 200);
        p.icon(bx(LEFT, 126.0, 330.0, 330.0), 0xE734, 96.0, FAINT);
    }
    p.text(bx(LEFT, 476.0, 380.0, 44.0), &a.view.look.title, p.font(F::Title, 30.0), TEXT);
    p.spaced(bx(LEFT, 534.0, 380.0, 26.0), "CONQUISTAS", 15.0, MINT);
    let big = p.font(F::Big, 64.0);
    let count = unlocked.to_string();
    p.text(bx(LEFT - 2.0, 556.0, 200.0, 84.0), &count, big, TEXT);
    let cw = p.width(&count, big);
    p.text(bx(LEFT + cw + 12.0, 586.0, 260.0, 40.0), if unlocked == 1 { "desbloqueada" } else { "desbloqueadas" }, p.font(F::Text, 22.0), DIM);
    p.text(bx(LEFT, 642.0, 380.0, 30.0), &format!("{} em andamento", t.list.len() - unlocked), p.font(F::Text, 20.0), DIM);
    p.wrap(
        bx(LEFT, 696.0, 360.0, 130.0),
        "Guardadas só neste PC, do que o jogo manda. Sem conta e sem internet. Dê um nome a cada uma escolhendo-a.",
        p.font(F::Text, 16.0),
        FAINT,
    );

    let x0 = 520.0;
    let lw = w - x0 - RIGHT;
    p.text(bx(x0, 118.0, lw, 56.0), "Conquistas", p.font(F::Title, 40.0), TEXT);
    let mut x = x0;
    for (n, label) in [
        format!("Todas ({})", t.list.len()),
        format!("Desbloqueadas ({unlocked})"),
        format!("Em andamento ({})", t.list.len() - unlocked),
    ]
    .iter()
    .enumerate()
    {
        let font = p.font(F::Semi, 17.0);
        let fw = p.width(label, font) + 34.0;
        let b = bx(x, 186.0, fw, 38.0);
        let act = Act::Filter(n as u8);
        let on = a.view.filter == n as u8;
        if on {
            p.glass(b, 19.0, TEXT, 255);
        } else {
            p.outline(b, 19.0, FAINT, 255, 2.0);
        }
        p.center(b, label, font, if on { BACK } else { DIM });
        p.on(b, act.clone(), true);
        if p.chosen(&act) {
            p.ring(b, 19.0);
        }
        x += fw + 10.0;
    }
    let shown = t.shown(a.view.filter);
    if shown.is_empty() {
        let text = if t.list.is_empty() {
            format!(
                "Nenhuma conquista ainda. Elas chegam enquanto você joga e ficam guardadas só neste PC{}.",
                if t.dir.as_os_str().is_empty() { String::new() } else { format!(", em {}", t.dir.display()) }
            )
        } else {
            "Nenhuma neste filtro.".to_owned()
        };
        p.wrap(bx(x0, TROPHY_TOP + 10.0, lw, 80.0), &text, p.font(F::Text, 19.0), DIM);
        return;
    }
    p.clip_to(Some(bx(x0 - 12.0, TROPHY_TOP - 8.0, lw + 24.0, TROPHY_BOTTOM - TROPHY_TOP + 8.0)));
    let mut y = TROPHY_TOP - a.scroll[TROPHIES].min(most_scroll(a));
    for trophy in shown {
        if y > TROPHY_TOP - TROPHY_STEP && y < TROPHY_BOTTOM {
            trophy_row(a, p, bx(x0, y, lw, TROPHY), trophy);
        }
        y += TROPHY_STEP;
    }
    p.clip_to(None);
}

fn trophy_row(a: &App, p: &mut Pen, b: Box2, t: &Trophy) {
    let act = Act::Trophy(t.id.clone());
    let picked = p.chosen(&act);
    p.glass(b, 8.0, if picked { CARD_LIT } else { CARD }, if picked { 255 } else { 235 });
    let done = t.percent >= 100;
    let icon = bx(b.x + 16.0, b.y + 16.0, 72.0, 72.0);
    p.glass(icon, 6.0, if done { GREEN } else { CARD_LIT }, 255);
    p.icon(icon, if done { 0xE735 } else { 0xE72E }, 30.0, if done { WHITE } else { DIM });
    let bar_w = (b.w * 0.26).clamp(160.0, 380.0);
    let tw = b.w - 112.0 - bar_w - 120.0;
    p.on(b, act.clone(), true);
    if let Some(h) = p.hits.last_mut() {
        h.edit_from = ((b.x + 106.0) * p.s) as i32;
    }
    // (Its name being written: the field is in the middle; nothing of the row behind it.)
    if matches!(&a.edit, Some((_, crate::Editing::Name(id))) if *id == t.id) {
        let small = p.font(F::Text, 15.0);
        p.text(bx(b.x + 112.0, b.y + 8.0, b.w - 140.0, 26.0), "Nome desta conquista: Enter grava, Esc volta.", small, DIM);
        let plain = format!("Vazio volta a \u{201c}Conquista nº {}\u{201d}.", t.id);
        p.text(bx(b.x + 112.0, b.y + 72.0, b.w - 140.0, 26.0), &plain, small, FAINT);
        p.ring(b, 8.0);
        return;
    }
    p.text(bx(b.x + 112.0, b.y + 18.0, tw, 34.0), &a.view.trophies.name(&t.id), p.font(F::Semi, 22.0), TEXT);
    let sub = match (done, when_word(&t.when)) {
        (true, Some(w)) => format!("Desbloqueada em {w}"),
        (true, None) => "Desbloqueada".to_owned(),
        (false, _) => "Em andamento".to_owned(),
    };
    p.text(bx(b.x + 112.0, b.y + 54.0, tw, 30.0), &sub, p.font(F::Text, 17.0), DIM);
    let bx0 = b.x + b.w - bar_w - 100.0;
    p.glass(bx(bx0, b.y + 48.0, bar_w, 8.0), 4.0, WHITE, 40);
    if t.percent > 0 {
        p.glass(bx(bx0, b.y + 48.0, (bar_w * t.percent as f32 / 100.0).max(8.0), 8.0), 4.0, if done { MINT } else { GREEN_LIT }, 255);
    }
    p.right(bx(b.x + b.w - 90.0, b.y + 36.0, 66.0, 32.0), &format!("{}%", t.percent), p.font(F::Semi, 19.0), if done { TEXT } else { DIM });
    if picked {
        p.ring(b, 8.0);
    }
}

/// How many mods the tab lists.
fn mod_count(a: &App) -> usize {
    lock(&a.shared.mods).list.as_ref().and_then(|l| l.as_ref().ok()).map_or(0, Vec::len)
}

/// The mod whose page is open, its place in the list, and the version installed.
pub fn mod_open(a: &App) -> Option<(u16, crate::mods::Mod, Option<String>)> {
    let c = lock(&a.shared.mods);
    let list = c.list.as_ref()?.as_ref().ok()?;
    let at = list.iter().position(|m| m.id == a.view.mod_id)?;
    Some((at as u16, list[at].clone(), c.installed.get(&list[at].id).cloned()))
}

/// The page of the mod at `at` of the list.
pub fn open_mod(a: &mut App, at: u16) {
    let id = {
        let c = lock(&a.shared.mods);
        c.list.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.get(usize::from(at))).map(|m| m.id.clone())
    };
    if let Some(id) = id {
        a.view.mod_id = id;
        a.scroll[MOD_PAGE] = 0.0;
        open(a, MOD_PAGE);
    }
}

/// The question over a mod's page: installing it (`Some(true)`), removing it (`Some(false)`), or none.
pub fn mod_ask(a: &mut App, what: Option<bool>) {
    if a.view.mod_ask == what {
        return;
    }
    if what.is_some() {
        a.view.ask_back = a.focus.take();
    } else {
        a.focus = a.view.ask_back.take();
    }
    a.view.mod_ask = what;
    a.hover = None;
    a.view.focus_at = Some(Instant::now());
    animate(a);
    a.redraw();
}

/// A mod's logo in its box: as it is, or, when it is a banner in a wide box, filling it.
fn mod_logo(a: &App, p: &Pen, b: Box2, id: &str, icon: f32) {
    p.glass(b, 8.0, CARD_LIT, 255);
    let logos = lock(&a.shared.logos);
    match logos.get(id) {
        Some(Some(logo)) => {
            let (w, h) = logo.size();
            let wide = w as f32 / h.max(1) as f32 > 1.35;
            p.picture(logo, b, 8.0, wide && b.w > b.h * 1.35);
        }
        Some(None) => p.icon(b, 0xE74C, icon, DIM),
        None => p.icon(b, 0xE74C, icon, FAINT),
    }
}

/// The Mods tab: PortWatch's catalogue, each mod with its logo; choosing one opens its page.
fn mods_page(a: &App, p: &mut Pen, w: f32) {
    let c = lock(&a.shared.mods).clone();
    p.glass(bx(LEFT, 126.0, 330.0, 330.0), 10.0, CARD, 200);
    p.icon(bx(LEFT, 126.0, 330.0, 330.0), 0xE74C, 96.0, FAINT);
    p.spaced(bx(LEFT, 476.0, 380.0, 26.0), "MODS DO PORTWATCH", 15.0, MINT);
    let big = p.font(F::Big, 64.0);
    let count = c.installed.len().to_string();
    p.text(bx(LEFT - 2.0, 498.0, 200.0, 84.0), &count, big, TEXT);
    let cw = p.width(&count, big);
    p.text(bx(LEFT + cw + 12.0, 528.0, 260.0, 40.0), if c.installed.len() == 1 { "instalado" } else { "instalados" }, p.font(F::Text, 22.0), DIM);
    p.wrap(
        bx(LEFT, 590.0, 360.0, 230.0),
        "Os mods que funcionam no VODKA e trazem uma DLL pronta. Ficam em motor\\mods e carregam quando o jogo abre. São feitos por outras pessoas: escolha um para ver a página dele. O risco de instalar é de quem joga.",
        p.font(F::Text, 16.0),
        FAINT,
    );
    let look = Act::ModsLook;
    let b = bx(LEFT, 840.0, 230.0, 44.0);
    p.glass(b, 22.0, if p.under(&look) || p.chosen(&look) { CARD_LIT } else { CARD }, 255);
    p.center(b, if c.looking { "Procurando…" } else { "Procurar de novo" }, p.font(F::Semi, 17.0), TEXT);

    let x0 = 520.0;
    let lw = w - x0 - RIGHT;
    p.text(bx(x0, 118.0, lw, 56.0), "Mods", p.font(F::Title, 40.0), TEXT);
    let page = Act::Web(crate::mods::PAGE.to_owned());
    p.text(bx(x0, 186.0, lw, 30.0), "Catálogo: portwatch-vi.xyz/mods", p.font(F::Text, 17.0), if p.under(&page) { TEXT } else { DIM });
    p.on(bx(x0, 186.0, 320.0, 30.0), page, false);
    match &c.list {
        Some(Ok(list)) if !list.is_empty() => {
            p.clip_to(Some(bx(x0 - 12.0, MOD_TOP - 8.0, lw + 24.0, MOD_BOTTOM - MOD_TOP + 8.0)));
            let mut y = MOD_TOP - a.scroll[MODS].min(most_scroll(a));
            for (n, m) in list.iter().enumerate() {
                if y > MOD_TOP - MOD_STEP && y < MOD_BOTTOM {
                    mod_row(a, p, bx(x0, y, lw, MOD), n, m, c.installed.get(&m.id));
                }
                y += MOD_STEP;
            }
            p.clip_to(None);
        }
        other => {
            let text = match other {
                _ if c.looking && c.seen.1 > 0 => format!("Olhando as releases dos mods no GitHub: {} de {}…", c.seen.0, c.seen.1),
                _ if c.looking => "Buscando o catálogo do PortWatch…".to_owned(),
                Some(Err(e)) => format!("Não deu para buscar os mods: {e}."),
                Some(Ok(_)) => "Nenhum mod do catálogo se instala com um clique agora.".to_owned(),
                None => "Abrindo o catálogo…".to_owned(),
            };
            p.wrap(bx(x0, MOD_TOP + 10.0, lw, 80.0), &text, p.font(F::Text, 19.0), DIM);
        }
    }
    // (After the list, and not while it is first looked for: the first mod is what is chosen when the tab opens.)
    p.on(b, look.clone(), c.list.is_some());
    if p.chosen(&look) {
        p.ring(b, 22.0);
    }
}

fn mod_row(a: &App, p: &mut Pen, b: Box2, n: usize, m: &crate::mods::Mod, have: Option<&String>) {
    let act = Act::Mod(n as u16);
    let picked = p.chosen(&act);
    p.glass(b, 8.0, if picked { CARD_LIT } else { CARD }, if picked { 255 } else { 235 });
    mod_logo(a, p, bx(b.x + 16.0, b.y + 14.0, 136.0, 76.0), &m.id, 30.0);
    let (word, color) = match have {
        Some(v) if *v == m.version => ("Instalado", GREEN),
        Some(_) => ("Atualizar", WARN),
        None => ("Ver mod", if picked { CARD } else { CARD_LIT }),
    };
    let button_w = 150.0;
    let x = b.x + 176.0;
    let tw = b.w - 176.0 - button_w - 40.0;
    p.on(b, act.clone(), true);
    p.text(bx(x, b.y + 12.0, tw, 32.0), &m.name, p.font(F::Semi, 22.0), TEXT);
    let line = match have {
        Some(v) if *v != m.version => format!("{} · {} (instalada: {v})", m.author, m.version),
        _ => format!("{} · {}", m.author, m.version),
    };
    p.text(bx(x, b.y + 44.0, tw, 26.0), &line, p.font(F::Text, 16.0), DIM);
    p.text(bx(x, b.y + 70.0, tw, 24.0), &m.summary, p.font(F::Text, 15.0), FAINT);
    let bb = bx(b.x + b.w - button_w - 20.0, b.y + 30.0, button_w, 44.0);
    p.glass(bb, 22.0, color, 255);
    p.center(bb, word, p.font(F::Semi, 17.0), WHITE);
    if picked {
        p.ring(b, 8.0);
    }
}

/// What the catalogue's long text has that is not for reading here: pictures, HTML; its bullets as ours.
fn mod_text(body: &str) -> Vec<(bool, String)> {
    let mut text = String::new();
    for l in body.lines().map(str::trim) {
        let skip = l.starts_with('<') || l.starts_with("![") || l.starts_with("[![") || l.starts_with("```") || l.starts_with("---");
        if skip {
            text.push('\n');
            continue;
        }
        match l.strip_prefix("* ").or_else(|| l.strip_prefix("• ")) {
            Some(item) => text += &format!("- {item}"),
            None => text += l,
        }
        text.push('\n');
    }
    plain_markdown(&text)
}

/// A mod's own page: its logo, its author, what it does, its pictures, the files it puts in place, and installing,
/// updating or removing it.
fn mod_page(a: &App, p: &mut Pen, w: f32) {
    let Some((_, m, have)) = mod_open(a) else {
        p.heading("Mods", "Esse mod não está mais na lista: procure de novo.", w);
        return;
    };
    let blocked = lock(&a.shared.mods).blocked.contains(&m.id);
    let busy = a.shared.busy.load(SeqCst);

    mod_logo(a, p, bx(LEFT, 126.0, 330.0, 330.0), &m.id, 96.0);
    p.spaced(bx(LEFT, 474.0, 360.0, 26.0), &crate::lang::tr(m.kind()).to_uppercase(), 15.0, MINT);
    let mut y = 504.0;
    let mut facts = vec![format!("Autor: {}", m.author), format!("Versão: {}", m.version)];
    if let Some(v) = have.as_ref().filter(|v| **v != m.version) {
        facts.push(format!("Instalada: {v}"));
    }
    if !m.licence.is_empty() {
        facts.push(format!("Licença: {}", m.licence));
    }
    for fact in &facts {
        p.text(bx(LEFT, y, 360.0, 28.0), fact, p.font(F::Text, 17.0), TEXT);
        y += 30.0;
    }
    y += 18.0;
    let newer = have.as_ref().is_some_and(|v| *v != m.version);
    if have.is_none() || newer {
        p.button(bx(LEFT, y, 330.0, 60.0), if newer { "Atualizar" } else { "Instalar" }, Some(0xE896), Act::ModDo(true), true, !busy);
        y += 72.0;
    }
    if have.is_some() {
        p.button(bx(LEFT, y, 330.0, 60.0), "Remover", Some(0xE74D), Act::ModDo(false), false, !busy);
        y += 72.0;
    }
    p.button(bx(LEFT, y, 330.0, 48.0), "Página no GitHub", Some(0xE774), Act::Web(m.page()), false, true);

    let x0 = 520.0;
    let lw = (w - x0 - RIGHT).min(1500.0);
    p.text(bx(x0, 118.0, lw, 56.0), &m.name, p.font(F::Title, 40.0), TEXT);
    let summary = p.font(F::Text, 19.0);
    let sh = p.height(lw, &m.summary, summary).min(56.0);
    p.wrap(bx(x0, 180.0, lw, sh + 2.0), &m.summary, summary, DIM);
    let (top, bottom) = (196.0 + sh, 990.0);
    p.clip_to(Some(bx(x0 - 8.0, top, lw + 16.0, bottom - top)));
    let start = top + 4.0 - a.scroll[MOD_PAGE];
    let mut y = start;

    // What an antivirus said of it, if one did: here, or where it was tried before.
    let mut notes: Vec<String> = Vec::new();
    if let Some(name) = m.accused() {
        notes.push(format!("O Microsoft Defender já acusou um arquivo deste mod ({name}). Pode ser falso positivo ou vírus de verdade: o launcher não tem como saber."));
    }
    if blocked {
        notes.push("Neste PC, o antivírus do Windows apagou um arquivo deste mod quando ele foi instalado. Ele pode apagar de novo.".to_owned());
    }
    for note in &notes {
        let font = p.font(F::Text, 17.0);
        let h = p.height(lw - 84.0, note, font) + 28.0;
        p.glass(bx(x0, y, lw, h), 8.0, CARD, 255);
        p.glass(bx(x0, y, 5.0, h), 2.0, WARN, 255);
        p.icon(bx(x0 + 20.0, y, 36.0, h), 0xE7BA, 22.0, WARN);
        p.wrap(bx(x0 + 68.0, y + 13.0, lw - 84.0, h - 20.0), note, font, TEXT);
        y += h + 14.0;
    }

    // The pictures that came: the first big, up to four beside it.
    {
        let shots = lock(&a.shared.shots);
        let there: Vec<&Image> = m.shots.iter().filter_map(|u| shots.get(u)?.as_ref()).collect();
        if let Some((first, rest)) = there.split_first() {
            let gap = 12.0;
            let columns = if rest.is_empty() { 0.0 } else if rest.len() <= 2 { 1.0 } else { 2.0 };
            // (All 16:9: a small one is half as tall as the big one, less the gap.)
            let big_h = ((lw - gap * columns + columns * gap * 8.0 / 9.0) / (16.0 / 9.0 * (1.0 + columns / 2.0))).min(390.0);
            let big_w = big_h * 16.0 / 9.0;
            let small_h = (big_h - gap) / 2.0;
            let small_w = small_h * 16.0 / 9.0;
            p.picture(first, bx(x0, y, big_w, big_h), 8.0, true);
            for (n, shot) in rest.iter().take(4).enumerate() {
                let (col, row) = ((n / 2) as f32, (n % 2) as f32);
                p.picture(shot, bx(x0 + big_w + gap + col * (small_w + gap), y + row * (small_h + gap), small_w, small_h), 8.0, true);
            }
            y += big_h + 22.0;
        } else if m.shots.iter().any(|u| !shots.contains_key(u)) {
            p.text(bx(x0, y, lw, 30.0), "Buscando as imagens…", p.font(F::Text, 16.0), FAINT);
            y += 42.0;
        }
    }

    let mut lines = mod_text(&m.body);
    lines.push((true, "O que é instalado".to_owned()));
    for f in &m.files {
        lines.push((false, format!("•  {}", f.name)));
    }
    let checked = if m.files.iter().all(|f| !f.sha256.is_empty()) {
        "Vem direto do GitHub do autor, e o launcher confere pelo SHA-256 que é o mesmo arquivo. Isso não diz o que o arquivo faz."
    } else {
        "Vem direto do GitHub do autor. O GitHub não deu o SHA-256 de algum arquivo: esse não dá para conferir."
    };
    lines.push((false, checked.to_owned()));
    for (head, line) in &lines {
        let font = if *head { p.font(F::Semi, 21.0) } else { p.font(F::Text, 17.0) };
        let h = p.height(lw, line, font) + if *head { 16.0 } else { 10.0 };
        if y + h > top - 40.0 && y < bottom {
            p.wrap(bx(x0, y + if *head { 10.0 } else { 0.0 }, lw, h), line, font, if *head { MINT } else { TEXT });
        }
        y += h;
    }
    p.clip_to(None);
    p.most = (y - start - (bottom - top) + 24.0).max(0.0);
}

/// The question over a mod's page: what installing it may bring, said plainly, or whether to remove it.
fn mod_panel(a: &App, p: &mut Pen, w: f32, h: f32, install: bool) {
    p.hits.clear();
    p.fill(bx(0.0, 0.0, w, h), BACK, 200);
    let Some((_, m, _)) = mod_open(a) else { return };
    let mut text: Vec<(String, COLORREF)> = Vec::new();
    if install {
        text.push(("Este mod pode ter vírus, ou o antivírus pode só dar um falso positivo: mods mexem na memória do jogo, e isso parece vírus para alguns antivírus.".into(), TEXT));
        text.push(("O launcher não tem como saber qual é o caso. Ele só confere que o arquivo é o que o autor publicou no GitHub.".into(), TEXT));
        if let Some(name) = m.accused() {
            text.push((format!("O Microsoft Defender já acusou um arquivo deste mod: {name}."), WARN));
        }
        if lock(&a.shared.mods).blocked.contains(&m.id) {
            text.push(("O antivírus deste PC já apagou um arquivo deste mod.".into(), WARN));
        }
        text.push(("Se o antivírus apagar o arquivo, a instalação para: o launcher não desliga o antivírus.".into(), DIM));
        text.push(("O risco é por sua conta.".into(), TEXT));
    } else {
        text.push((format!("O launcher tira da pasta de mods só o que {} colocou.", m.name), TEXT));
    }
    let (mw, inner) = (860.0, 860.0 - 80.0);
    let font = p.font(F::Text, 19.0);
    let heights: Vec<f32> = text.iter().map(|(t, _)| p.height(inner, t, font) + 14.0).collect();
    let mh = 112.0 + heights.iter().sum::<f32>() + 108.0;
    let (x, y) = ((w - mw) / 2.0, (h - mh) / 2.0);
    p.glass(bx(x + 6.0, y + 14.0, mw, mh), 14.0, rgb(0, 0, 0), 110);
    p.glass(bx(x, y, mw, mh), 12.0, CARD, 255);
    let (icon, color) = if install { (0xE7BA, WARN) } else { (0xE74D, TEXT) };
    p.icon(bx(x + 32.0, y + 28.0, 48.0, 52.0), icon, 30.0, color);
    let title = if install { format!("Instalar {}?", m.name) } else { format!("Remover {}?", m.name) };
    p.text(bx(x + 92.0, y + 28.0, mw - 130.0, 52.0), &title, p.font(F::Title, 30.0), TEXT);
    let mut ty = y + 100.0;
    for ((t, ink), th) in text.iter().zip(&heights) {
        p.wrap(bx(x + 40.0, ty, inner, *th), t, font, *ink);
        ty += th;
    }
    // (Cancelling is first: it is what is chosen when the question comes.)
    let by = y + mh - 88.0;
    let half = (inner - 20.0) / 2.0;
    p.button(bx(x + 40.0, by, half, 56.0), "Cancelar", None, Act::Back, false, true);
    let word = if install { "Entendi o risco, instalar" } else { "Remover" };
    p.button(bx(x + 60.0 + half, by, half, 56.0), word, None, Act::ModYes, false, true);
}

/// "2026-12-03 03:12" as people read it.
fn when_word(when: &str) -> Option<String> {
    let (date, time) = when.split_once(' ')?;
    let mut d = date.split('-');
    let (y, m, day) = (d.next()?, d.next()?, d.next()?);
    let time = time.get(..5).unwrap_or(time);
    Some(if crate::lang::pt() { format!("{day}/{m}/{y}, às {time}") } else { format!("{day}/{m}/{y}, {time}") })
}

fn settings(a: &App, p: &mut Pen, w: f32) {
    p.heading("Ajustes", "Os do motor (o antigo menu F1) e os do projeto. Vale na próxima vez que abrir o jogo.", w);
    let lw = w - LEFT - RIGHT;
    let all = rows(a);
    let view = LIST_BOTTOM - LIST_TOP;
    p.clip_to(Some(bx(LEFT - 12.0, LIST_TOP - 8.0, lw + 24.0, view + 8.0)));
    let mut y = LIST_TOP - a.scroll[SETTINGS].min(most_scroll(a));
    for (n, r) in all.iter().enumerate() {
        if y > LIST_TOP - ROW * 2.0 && y < LIST_BOTTOM {
            match r {
                Some(s) => p.setting(a, bx(LEFT, y + 4.0, lw - 18.0, ROW - 8.0), s),
                None => {
                    let name = all.get(n + 1).and_then(|s| s.as_ref()).map(|s| s.group.to_uppercase()).unwrap_or_default();
                    p.spaced(bx(LEFT + 4.0, y + 18.0, lw, ROW - 18.0), &name, 15.0, MINT);
                }
            }
        }
        y += ROW;
    }
    p.clip_to(None);
    if all.is_empty() {
        p.text(bx(LEFT, LIST_TOP, lw, 30.0), &format!("Nenhum ajuste em {}.", a.base_file().display()), p.font(F::Text, 18.0), WARN);
    }
    if a.options.rows.is_empty() && !a.options.why.is_empty() {
        // (Why the engine's options are not there, under the heading.)
        p.text(bx(LEFT, 204.0, lw, 26.0), &a.options.why, p.font(F::Text, 16.0), WARN);
    }
    let whole = all.len() as f32 * ROW + 10.0;
    if whole > view {
        let x = LEFT + lw - 6.0;
        p.glass(bx(x, LIST_TOP, 6.0, view), 3.0, WHITE, 30);
        let part = (view / whole * view).max(30.0);
        let at = a.scroll[SETTINGS] / most_scroll(a).max(1.0) * (view - part);
        p.glass(bx(x, LIST_TOP + at, 6.0, part), 3.0, DIM, 255);
    }
    // What the chosen one does, and the two buttons.
    let y = LIST_BOTTOM + 16.0;
    let name = match (p.hover, p.focus) {
        (Some(Act::Use(n) | Act::Turn(n, _)), _) | (_, Some(Act::Use(n))) => Some(n.clone()),
        _ => None,
    };
    let right = 370.0;
    if let Some(s) = name.and_then(|n| all.iter().flatten().find(|s| s.name == n)) {
        let default = if s.value.is_empty() { "vazio" } else { &s.value };
        let head = match a.options.row(&s.name) {
            Some(r) if !r.fixed.is_empty() => format!("opção do motor   quem decide: {}", r.fixed),
            Some(_) => format!("opção do motor   padrão: {default}"),
            None => format!("{}   padrão: {default}", s.name),
        };
        p.text(bx(LEFT, y, lw - right, 26.0), &head, p.font(F::Mono, 15.0), DIM);
        p.wrap(bx(LEFT, y + 28.0, lw - right, 60.0), &s.help, p.font(F::Text, 16.0), TEXT);
    } else {
        p.wrap(bx(LEFT, y + 4.0, lw - right, 80.0), "Escolha uma linha para ver o que ela faz.", p.font(F::Text, 16.0), DIM);
    }
    let bx0 = LEFT + lw - right + 20.0;
    p.button(bx(bx0, y + 14.0, 160.0, 48.0), "Acrescentar", None, Act::Add, false, true);
    if let Some(h) = p.hits.last_mut() {
        // (The field is wider than the button.)
        h.edit_from -= (300.0 * p.s) as i32;
    }
    p.button(bx(bx0 + 170.0, y + 14.0, 180.0, 48.0), "Tudo ao padrão", None, Act::ResetAll, false, !a.over.is_empty());
}

fn folders(a: &App, p: &mut Pen, w: f32) {
    p.heading("Pastas", "Onde fica cada coisa. A cópia do jogo, o cache e os saves ficam fora da pasta do projeto.", w);
    let free = !a.shared.busy.load(SeqCst);
    let lines: [(u32, &str, &str, Place, bool); 7] = [
        (0xE8F1, "Projeto", "A pasta do WelcomeToVice: launcher, motor e ajustes.", Place::Root, false),
        (0xE7FC, "Jogo", "A SUA cópia, tirada do seu console.", Place::Game, false),
        (0xEDA2, "Cache", "Shaders e pipelines. Disco rápido, 30 GB ou mais.", Place::Cache, false),
        (0xE74E, "Saves", "Saves, configurações do jogo, conquistas e crashes.log.", Place::Data, false),
        (0xEC4A, "Streamline", "Para o DLSS: a pasta bin\\x64 do SDK. A página Para jogar preenche.", Place::Streamline, !a.kept.streamline.is_empty()),
        (0xE713, "Ajustes", "O arquivo de ajustes: o do projeto, ou um config.cmd seu.", Place::Base, !a.kept.base.is_empty()),
        (0xE70F, "Mudanças", "O que você muda aqui e o que o menu F1 do jogo salva.", Place::Changes, !a.kept.changes.is_empty()),
    ];
    let lw = w - LEFT - RIGHT;
    let mut y = 230.0;
    for (icon, name, help, place, clear) in lines {
        let path = a.place(place);
        let shown = if path.as_os_str().is_empty() { "a escolher".to_owned() } else { path.display().to_string() };
        let missing = path.as_os_str().is_empty() && place != Place::Streamline;
        let b = bx(LEFT, y, lw, 92.0);
        p.glass(b, 8.0, CARD, 200);
        p.icon(bx(b.x + 18.0, y + 24.0, 52.0, 44.0), icon, 26.0, TEXT);
        let exe = place == Place::Game && !a.ctx.game.as_os_str().is_empty();
        let wipes = place == Place::Cache;
        let buttons = if exe { 420.0 } else if clear { 300.0 } else if wipes { 170.0 + 3.0 * 190.0 } else { 170.0 };
        let tw = lw - 84.0 - buttons;
        p.text(bx(b.x + 84.0, y + 8.0, 220.0, 34.0), name, p.font(F::Semi, 21.0), TEXT);
        let path_flags = DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS;
        p.text_flags(bx(b.x + 84.0, y + 38.0, tw, 26.0), &shown, p.font(F::Text, 17.0), if missing { WARN } else { TEXT }, path_flags);
        p.text(bx(b.x + 84.0, y + 62.0, tw, 24.0), help, p.font(F::Text, 15.0), FAINT);
        let x = b.x + lw - 20.0 - 140.0;
        p.button(bx(x, y + 24.0, 140.0, 44.0), "Escolher", None, Act::Pick(place), false, free);
        if clear {
            p.button(bx(x - 130.0, y + 24.0, 120.0, 44.0), if place == Place::Streamline { "Tirar" } else { "Padrão" }, None, Act::Clear(place), false, free);
        } else if wipes {
            // (Deleting asks first, and says how much.)
            let mut bx_x = x;
            for (word, what) in [("Apagar tudo", Wipe::All), ("Apagar shaders", Wipe::Shaders), ("Apagar pipelines", Wipe::Pipelines)] {
                bx_x -= 190.0;
                p.button(bx(bx_x, y + 24.0, 180.0, 44.0), word, None, Act::Run(Step::Wipe(what)), false, free);
            }
        } else if exe {
            let name = a.ctx.exe.file_name().map_or("Executável".into(), |n| n.to_string_lossy().into_owned());
            let wide = (p.width(&name, p.font(F::Semi, 17.0)) + 30.0).clamp(120.0, 250.0);
            p.button(bx(x - wide - 10.0, y + 24.0, wide, 44.0), &name, None, Act::Exe, false, free);
        }
        y += 102.0;
    }
}

fn log(a: &App, p: &mut Pen, w: f32) {
    p.heading("Registro", "O que o launcher fez nesta vez, linha a linha.", w);
    p.button(bx(w - RIGHT - 220.0, 130.0, 220.0, 48.0), "Pasta dos logs", Some(0xE8B7), Act::Logs, false, true);
    let lw = w - LEFT - RIGHT;
    let panel = bx(LEFT, LOG_TOP, lw, LOG_BOTTOM - LOG_TOP);
    p.glass(panel, 8.0, rgb(0x16, 0x16, 0x1f), 220);
    let log = lock(&a.shared.log);
    if log.is_empty() {
        p.text(bx(LEFT + 24.0, LOG_TOP + 20.0, lw - 48.0, 30.0), "Nada rodou ainda nesta vez.", p.font(F::Text, 18.0), DIM);
    }
    // (Scrolled from its end: new lines come in below.)
    let fit = ((panel.h - 40.0) / LOG_LINE).floor() as usize;
    let back = (a.scroll[LOG] / LOG_LINE) as usize;
    let end = log.len().saturating_sub(back.min(log.len().saturating_sub(fit)));
    let from = end.saturating_sub(fit);
    for (n, (kind, text)) in log[from..end].iter().enumerate() {
        let (font, color) = match kind {
            Kind::Head => (p.font(F::Semi, 17.0), TEXT),
            k => (p.font(F::Mono, 16.0), log_color(*k)),
        };
        let text = if *kind == Kind::Head { text.to_uppercase() } else { text.replace('\t', "    ") };
        p.text(bx(LEFT + 24.0, LOG_TOP + 20.0 + n as f32 * LOG_LINE, lw - 48.0, LOG_LINE), &text, font, color);
    }
}

/// The versions (here and on GitHub), this PC's driver, the engine and the DLSS, what is new and what was done.
fn updates(a: &App, p: &mut Pen, w: f32) {
    p.heading("Atualizações", "A versão desta pasta e a mais nova do GitHub, com o que mudou em cada uma.", w);
    let free = !a.shared.busy.load(SeqCst);
    let news = lock(&a.shared.news).clone();
    let col = ((w - LEFT - RIGHT - 56.0) / 2.0).floor();
    p.spaced(bx(LEFT, 226.0, col, 26.0), "VERSÃO", 15.0, MINT);
    let here = if a.git {
        "clone do git".to_owned()
    } else if a.version.is_empty() {
        "não diz (baixada à mão)".to_owned()
    } else {
        a.version.clone()
    };
    let (text, color, can) = latest_word(a, &news);
    p.glass(bx(LEFT, 262.0, col, 112.0), 8.0, CARD, 200);
    for (n, (name, value, c)) in [("Esta pasta", here, TEXT), ("No GitHub", text, color)].into_iter().enumerate() {
        let y = 276.0 + n as f32 * 44.0;
        p.text(bx(LEFT + 24.0, y, 170.0, 40.0), name, p.font(F::Text, 18.0), DIM);
        p.text(bx(LEFT + 194.0, y, col - 218.0, 40.0), &value, p.font(F::Semi, 18.0), c);
    }
    p.button(bx(LEFT, 390.0, 220.0, 52.0), "Atualizar", Some(0xE896), Act::Run(Step::Update), can, free && can && !a.git);
    let look = if news.looking { "Procurando" } else { "Procurar de novo" };
    p.button(bx(LEFT + 232.0, 390.0, 240.0, 52.0), look, Some(0xE72C), Act::Look, false, !news.looking);

    p.spaced(bx(LEFT, 470.0, col, 26.0), "ESTE PC", 15.0, MINT);
    let have = if a.card.nvidia { update::nvidia_version(&a.card.driver).unwrap_or_else(|| a.card.driver.clone()) } else { a.card.driver.clone() };
    let site = |url: &str| Some(("Site", Act::Web(url.into()), true));
    let (value, color, action) = if !a.card.nvidia {
        (format!("{}, {have}", a.card.name), TEXT, site(a.card.driver_site()))
    } else {
        match &news.driver {
            None => (format!("{have}: procurando o mais novo na NVIDIA..."), DIM, None),
            Some(Ok(d)) if update::newer_driver(&d.version, &have) => {
                (format!("{have}; novo: {} de {}", d.version, d.date), WARN, Some(("Baixar", Act::Web(d.page.clone()), true)))
            }
            Some(Ok(d)) => (format!("{have}: em dia (o mais novo é {})", d.version), GOOD, None),
            Some(Err(e)) => (format!("{have}: não consegui ver ({e})"), DIM, site("https://www.nvidia.com/drivers")),
        }
    };
    let driver = Line { icon: 0xE896, name: "Driver da placa", word: value, color, help: String::new(), action };
    p.line(bx(LEFT, 506.0, col, 88.0), &driver, driver.act());
    let engine = if a.ready.built {
        Line { icon: 0xE9F5, name: "Motor", word: format!("pronto · {}", engine_version(a)), color: GOOD, help: String::new(), action: None }
    } else {
        Line {
            icon: 0xE9F5,
            name: "Motor",
            word: "falta: ele vem de novo com Atualizar".into(),
            color: WARN,
            help: String::new(),
            action: Some(("Atualizar", Act::Run(Step::Update), free && !a.git)),
        }
    };
    p.line(bx(LEFT, 606.0, col, 88.0), &engine, engine.act());
    let dlss = match (a.card.rtx(), &a.ctx.sdk) {
        (false, _) => Line { icon: 0xEC4A, name: "DLSS", word: "só para placas NVIDIA RTX".into(), color: DIM, help: String::new(), action: None },
        (_, Some(_)) => Line {
            icon: 0xEC4A,
            name: "DLSS",
            word: format!("Streamline 2.14.16 · DLSS {}", if a.dlss.is_empty() { "?" } else { &a.dlss }),
            color: GOOD,
            help: String::new(),
            action: None,
        },
        _ => Line {
            icon: 0xEC4A,
            name: "DLSS",
            word: "não instalado".into(),
            color: WARN,
            help: String::new(),
            action: Some(("Instalar", Act::Run(Step::Install(Part::Dlss)), free)),
        },
    };
    // (On a card that is not NVIDIA's, AMD's FSR in its place.)
    let upscaler = if a.card.nvidia { dlss } else { fsr_line(a, free) };
    p.line(bx(LEFT, 706.0, col, 88.0), &upscaler, upscaler.act());

    // What is new, and what was done here.
    let x = LEFT + col + 56.0;
    p.spaced(bx(x, 226.0, col, 26.0), "NOVIDADES", 15.0, MINT);
    p.button(bx(x + col - 140.0, 214.0, 140.0, 42.0), "Todas", Some(0xE774), Act::Web(format!("https://github.com/{}/releases", update::REPO)), false, true);
    let panel = bx(x, 262.0, col, 560.0);
    p.glass(panel, 8.0, CARD, 200);
    let mut y = panel.y + 18.0;
    let bottom = panel.y + panel.h - 12.0;
    let iw = col - 48.0;
    match &news.releases {
        Some(Ok(all)) if !all.is_empty() => {
            for r in all {
                if y + 70.0 > bottom {
                    break;
                }
                p.text(bx(x + 24.0, y, iw - 120.0, 30.0), &format!("{}  ·  {}", r.tag, r.date), p.font(F::Semi, 19.0), TEXT);
                if r.tag == a.version {
                    p.right(bx(x + 24.0, y, iw, 30.0), "instalada", p.font(F::Text, 16.0), GOOD);
                }
                y += 32.0;
                if r.name != r.tag {
                    p.text(bx(x + 24.0, y, iw, 26.0), &r.name, p.font(F::Text, 17.0), TEXT);
                    y += 27.0;
                }
                let notes = plain_notes(&r.body, 4);
                if !notes.is_empty() {
                    let h = (bottom - y).min(72.0);
                    p.lines_fit(bx(x + 24.0, y, iw, h), &notes, p.font(F::Text, 15.0), DIM);
                    y += h;
                }
                y += 16.0;
            }
        }
        Some(Ok(_)) => p.text(bx(x + 24.0, y, iw, 28.0), "Nenhuma versão publicada ainda.", p.font(F::Text, 17.0), DIM),
        Some(Err(_)) => p.text(bx(x + 24.0, y, iw, 28.0), "Sem resposta do GitHub agora.", p.font(F::Text, 17.0), DIM),
        None => p.text(bx(x + 24.0, y, iw, 28.0), "Procurando...", p.font(F::Text, 17.0), DIM),
    }
    let y = panel.y + panel.h + 22.0;
    p.spaced(bx(x, y, col, 26.0), "FEITO AQUI", 15.0, MINT);
    if a.history.is_empty() {
        p.text(bx(x, y + 30.0, col, 26.0), "Nenhuma instalação ou atualização ainda.", p.font(F::Text, 16.0), FAINT);
    }
    for (n, line) in a.history.iter().rev().take(4).enumerate() {
        p.text(bx(x, y + 30.0 + n as f32 * 24.0, col, 24.0), line, p.font(F::Text, 15.0), DIM);
    }
}

/// What a version says of itself, in a few plain lines.
fn plain_notes(body: &str, most: usize) -> Vec<String> {
    body.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.starts_with("![") && !l.starts_with('<') && !l.contains("SHA-256"))
        .map(|l| l.trim_start_matches(['*', '-', '>', ' ']).replace("**", "").replace('`', ""))
        .filter(|l| !l.is_empty())
        .take(most)
        .collect()
}

/// Markdown made plain for reading: headings, paragraphs and items; links keep their words.
pub fn plain_markdown(md: &str) -> Vec<(bool, String)> {
    let unlink = |l: &str| {
        let mut out = String::new();
        let mut rest = l;
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find("](").map(|c| c + open) else { break };
            let Some(end) = rest[close..].find(')').map(|e| e + close) else { break };
            out += &rest[..open];
            out += &rest[open + 1..close];
            rest = &rest[end + 1..];
        }
        out += rest;
        out.replace("**", "").replace('`', "")
    };
    let lines: Vec<&str> = md.lines().map(str::trim).collect();
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, out: &mut Vec<(bool, String)>| {
        if !para.is_empty() {
            out.push((false, std::mem::take(para)));
        }
    };
    for (n, &l) in lines.iter().enumerate() {
        let next = lines.get(n + 1).copied().unwrap_or("");
        if l.is_empty() || l == "<details>" || l == "</details>" || l.starts_with("|---") || l.starts_with("| ---") {
            flush(&mut para, &mut out);
            continue;
        }
        if let Some(h) = l.strip_prefix('#') {
            flush(&mut para, &mut out);
            out.push((true, unlink(h.trim_start_matches('#').trim())));
        } else if let Some(s) = l.strip_prefix("<summary>") {
            flush(&mut para, &mut out);
            out.push((true, unlink(s.trim_end_matches("</summary>"))));
        } else if l.starts_with("**") && l.ends_with("**") && l.len() > 4 {
            flush(&mut para, &mut out);
            out.push((true, unlink(l)));
        } else if l.starts_with('|') {
            flush(&mut para, &mut out);
            // (A table's header is the row before its line of dashes.)
            if next.starts_with("|---") || next.starts_with("| ---") {
                continue;
            }
            let cells: Vec<String> = l.trim_matches('|').split('|').map(|c| unlink(c.trim())).filter(|c| !c.is_empty()).collect();
            out.push((false, format!("•  {}", cells.join(" — "))));
        } else if let Some(item) = l.strip_prefix("- ") {
            flush(&mut para, &mut out);
            para = format!("•  {}", unlink(item));
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para += &unlink(l);
        }
    }
    flush(&mut para, &mut out);
    out
}

/// The credits (the project's `CREDITOS.md`, or the README's section), the license and the project's page.
fn credits(a: &App, p: &mut Pen, w: f32) {
    p.heading("Créditos", "O WelcomeToVice é trabalho de outras pessoas com o nosso por cima.", w);
    p.button(bx(w - RIGHT - 480.0, 130.0, 230.0, 48.0), "Licença GPL-3.0", Some(0xE8A5), Act::Show(a.root.join("LICENSE")), false, a.root.join("LICENSE").is_file());
    p.button(bx(w - RIGHT - 240.0, 130.0, 240.0, 48.0), "Página do projeto", Some(0xE774), Act::Web(format!("https://github.com/{}", update::REPO)), false, true);
    // (In English CREDITS.md, else the Portuguese one.)
    let text = (!crate::lang::pt()).then(|| read_text(&a.root.join("CREDITS.md"))).flatten()
        .or_else(|| read_text(&a.root.join("CREDITOS.md")))
        .or_else(|| {
            let readme = read_text(&a.root.join("README.md"))?;
            let from = readme.find("## Créditos")?;
            let rest = &readme[from..];
            let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 3);
            Some(rest[..end].to_owned())
        })
        .unwrap_or_else(|| "O motor é o VIctory, com as mudanças do projeto (licença GPL-3.0, em LICENSE).".to_owned());
    let lines = plain_markdown(&text);
    let lw = (w - LEFT - RIGHT).min(1400.0);
    let (top, bottom) = (236.0, 990.0);
    p.clip_to(Some(bx(LEFT - 8.0, top, lw + 16.0, bottom - top)));
    let start = top - a.scroll[CREDITS];
    let mut y = start;
    for (head, line) in &lines {
        let font = if *head { p.font(F::Semi, 21.0) } else { p.font(F::Text, 17.0) };
        let h = p.height(lw, line, font) + if *head { 16.0 } else { 10.0 };
        if y + h > top - 40.0 && y < bottom {
            let top_gap = if *head { 10.0 } else { 0.0 };
            p.wrap(bx(LEFT, y + top_gap, lw, h), line, font, if *head { MINT } else { TEXT });
        }
        y += h;
    }
    p.clip_to(None);
    p.most = (y - start - (bottom - top) + 20.0).max(0.0);
}
