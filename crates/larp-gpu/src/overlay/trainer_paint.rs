//! Welcome to Vice (17/12, pedido dele: "um menu igual do Menyoo", "bonito"):
//! the F7 menu, painted at the left of the screen in the title's own colours
//! (the slate of its pause menu, white, its amber), as the F1 and the
//! caderno are. Its order is the Menyoo's (joeplenty/menyoo-dx12, MIT): a
//! head with the page's name, a list whose rows open pages (›), switch
//! (a switch), choose (‹ value ›) or slide, sections between them, the row
//! chosen on a light band, and at its foot what the row does, the keys and
//! where the cursor is. Under it, a darker strip with where the player is
//! and the title's clock. What it shows and what a press does are
//! `larp_hle::trainer`'s; this only paints a [`Page`].

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::pilula::canvas::{Align, Canvas};
use super::{Look, Picture};

/// A row of the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A heading over the rows under it.
    Section(String),
    /// A row that can be chosen: its name, what it does, and whether it
    /// does nothing yet (shown faint, with "em breve").
    Item { name: String, kind: Kind, soon: bool },
}

/// What a row does, and so what is beside its name.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Opens a page (›).
    Menu,
    /// Does something once (nothing beside it).
    Action,
    /// On or off (a switch).
    Toggle(bool),
    /// One of a list (‹ value ›).
    Choice(String),
    /// A value along a track (0 to 1), and its text.
    Slider { text: String, at: f32 },
    /// A figure to read (not changed here).
    Value(String),
}

/// A page of the menu, as shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// The page's name, big in the head.
    pub title: String,
    /// Where it is: "MENU › MUNDO".
    pub path: String,
    pub lines: Vec<Line>,
    /// The row chosen: an index into `lines` (an `Item`'s).
    pub chosen: usize,
    /// What the row chosen does.
    pub about: String,
    /// A word after a press ("Feito", "Não deu: …"), and whether it is good.
    pub status: Option<(String, bool)>,
    /// The keys.
    pub keys: String,
    /// The box under the menu: its rows (name, value).
    pub hud: Vec<(String, String)>,
}

/// The page shown, with a number that grows at each show.
static PAGE: Mutex<Option<Page>> = Mutex::new(None);
/// Whether the panel in the middle place is the F7 menu's (drawn at the left).
static SHOWING: AtomicBool = AtomicBool::new(false);

/// Shows `page` from the next present on, in place of any menu shown.
pub fn show(page: Page) {
    *PAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
    SHOWING.store(true, Ordering::Release);
    // (The middle place's panel is only a mark: its picture is this page's.)
    super::show(super::Panel { columns: 0, rows: Vec::new() });
}

/// Shows the menu no more.
pub fn hide() {
    if SHOWING.swap(false, Ordering::AcqRel) {
        super::hide();
    }
}

/// Whether the F7 menu shows.
pub fn shown() -> bool {
    SHOWING.load(Ordering::Acquire)
}

/// Whether `panel` is the F7 menu's mark.
pub(super) fn is_mark(panel: &super::Panel) -> bool {
    panel.columns == 0 && panel.rows.is_empty() && SHOWING.load(Ordering::Acquire)
}

const SLATE: [u8; 3] = [0x20, 0x20, 0x2c];
const DEEP: [u8; 3] = [0x17, 0x17, 0x20];
const LINE: [u8; 3] = [0x3a, 0x3b, 0x4c];
const WHITE: [u8; 3] = [0xf1, 0xf1, 0xf0];
const SOFT: [u8; 3] = [178, 180, 196];
const FAINT: [u8; 3] = [120, 123, 140];
const AMBER: [u8; 3] = [0xec, 0xca, 0x64];
const GREEN: [u8; 3] = [0x78, 0xce, 0x8c];
const RED: [u8; 3] = [0xe0, 0x7a, 0x6a];
const BAND: [u8; 3] = [0xdc, 0xdc, 0xde];
const DARK: [u8; 3] = [0x20, 0x20, 0x2c];
const OFF_ON_BAND: [u8; 3] = [0xa8, 0xa9, 0xb4];

// Measures at 1080 lines.
const PANEL_W: f32 = 460.0;
const SIDE: f32 = 44.0;
const PAD: f32 = 26.0;
const HEAD_H: f32 = 112.0;
const SECTION_H: f32 = 34.0;
const ROW_H: f32 = 40.0;
/// The most rows shown before they scroll.
const ROWS_MOST: f32 = 13.0 * ROW_H;
const LINE_H: f32 = 20.0;
const GAP: f32 = 0.0;
const HUD_ROW: f32 = 24.0;

fn height_of(l: &Line) -> f32 {
    match l {
        Line::Section(_) => SECTION_H,
        Line::Item { .. } => ROW_H,
    }
}

/// The look the menu is painted with for an output, if it fits.
pub(super) fn look(width: u32, height: u32) -> Option<Look> {
    let k = height as f32 / 1080.0;
    ((PANEL_W + 2.0 * SIDE) * k <= width as f32 && height >= 360).then_some(Look { scale: k, margin: SIDE as u32, row: ROW_H as u32, border: false })
}

/// The gap at the left (and the top's, a little more), in pixels.
pub(super) fn inset(k: f32) -> u32 {
    (SIDE * k).round() as u32
}

/// The first line shown, for the row chosen to be in view.
fn first_shown(p: &Page) -> usize {
    let chosen = p.chosen.min(p.lines.len().saturating_sub(1));
    let mut first = 0;
    while first < chosen && p.lines[first..=chosen].iter().map(height_of).sum::<f32>() > ROWS_MOST {
        first += 1;
    }
    // (A heading just over the first row comes into view with it.)
    if first > 0 && matches!(p.lines.get(first - 1), Some(Line::Section(_))) && first == chosen {
        first -= 1;
    }
    first
}

/// `text` broken into lines `width` pixels wide at most; `most` lines.
fn wrap(c: &mut Canvas, text: &str, size: f32, weight: i32, width: f32, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && c.measure(size, weight, &tried) > width {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = tried;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    lines
}

/// The page shown, painted for `look` (at most `max_h` pixels high); `None`
/// without a page.
pub(super) fn picture(look: Look, max_h: u32) -> Option<Picture> {
    let page = PAGE.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    Some(paint(&page, look.scale, max_h))
}

fn paint(p: &Page, k: f32, max_h: u32) -> Picture {
    let px = |v: f32| v * k;
    let width = (PANEL_W * k).round().max(1.0) as u32;
    let (left, right) = (PAD + 6.0, PANEL_W - PAD);
    let mut m = Canvas::new(0, 0);
    m.k = k;
    let about = wrap(&mut m, &p.about, px(14.0), 400, px(right - left), 3);
    let keys = wrap(&mut m, &p.keys, px(12.5), 400, px(right - left - 50.0), 2);
    // The rows shown.
    let first = first_shown(p);
    let (mut rows_h, mut last) = (0.0, first);
    for l in &p.lines[first.min(p.lines.len())..] {
        if rows_h + height_of(l) > ROWS_MOST {
            break;
        }
        rows_h += height_of(l);
        last += 1;
    }
    let foot_h = 14.0 + about.len().max(1) as f32 * LINE_H + if p.status.is_some() { LINE_H } else { 0.0 } + 10.0 + keys.len().max(1) as f32 * 18.0 + 14.0;
    let panel_h = HEAD_H + 6.0 + rows_h + foot_h;
    let hud_h = if p.hud.is_empty() { 0.0 } else { GAP + 16.0 + p.hud.len() as f32 * HUD_ROW };
    let height = (px(panel_h + hud_h).round() as u32).clamp(1, max_h.max(1));
    let mut c = Canvas::new(width, height);
    c.k = k;
    let (w, h) = (width as f32, height as f32);
    let write_right = |c: &mut Canvas, x: f32, y: f32, size: f32, weight: i32, color: [u8; 3], text: &str| {
        let tw = c.measure(px(size), weight, text);
        c.text(px(x) - tw, px(y), px(size), weight, color, 1.0, Align::Left, text);
        tw
    };
    // The panel, its amber side and the line along its top.
    c.rect(0.0, 0.0, w, px(panel_h), SLATE, 1.0);
    c.rect(0.0, 0.0, w, px(HEAD_H), DEEP, 1.0);
    c.rect(0.0, 0.0, w, px(3.0), AMBER, 1.0);
    c.rect(0.0, 0.0, px(5.0), px(panel_h), AMBER, 1.0);
    // The head: where it is, the page's name.
    c.text(px(left), px(20.0), px(12.0), 600, AMBER, 1.0, Align::Left, &p.path.to_uppercase());
    c.text(px(left), px(42.0), px(34.0), 700, WHITE, 1.0, Align::Left, &p.title);
    c.rect(0.0, px(HEAD_H - 1.0), w, px(HEAD_H), LINE, 1.0);
    // The rows.
    let mut y = HEAD_H + 6.0;
    for (i, l) in p.lines.iter().enumerate().take(last).skip(first) {
        match l {
            Line::Section(t) => {
                let t = t.to_uppercase();
                let tw = c.text(px(left), px(y + 12.0), px(12.0), 600, AMBER, 1.0, Align::Left, &t);
                c.rect(px(left) + tw + px(10.0), px(y + 20.0), px(right), px(y + 21.0), LINE, 1.0);
            }
            Line::Item { name, kind, soon } => {
                let on = i == p.chosen;
                if on {
                    c.rect(px(12.0), px(y + 2.0), px(PANEL_W - 12.0), px(y + ROW_H - 2.0), BAND, 1.0);
                    c.rect(px(12.0), px(y + 2.0), px(16.0), px(y + ROW_H - 2.0), AMBER, 1.0);
                }
                let ink = if on { DARK } else if *soon { FAINT } else { WHITE };
                c.text(px(left), px(y + 9.0), px(17.0), 400, ink, 1.0, Align::Left, name);
                let side = if on { DARK } else { SOFT };
                if *soon {
                    write_right(&mut c, right, y + 12.0, 12.0, 400, if on { DARK } else { FAINT }, "em breve");
                } else {
                    match kind {
                        Kind::Menu => {
                            write_right(&mut c, right, y + 4.0, 22.0, 600, if on { DARK } else { AMBER }, "›");
                        }
                        Kind::Action => {}
                        Kind::Value(v) => {
                            write_right(&mut c, right, y + 10.0, 15.0, 600, side, v);
                        }
                        Kind::Choice(v) => {
                            let ink = if on { DARK } else { WHITE };
                            let rw = write_right(&mut c, right, y + 7.0, 17.0, 600, if on { DARK } else { AMBER }, "›") / k;
                            let vw = write_right(&mut c, right - rw - 8.0, y + 10.0, 15.0, 600, ink, v) / k;
                            write_right(&mut c, right - rw - vw - 16.0, y + 7.0, 17.0, 600, if on { DARK } else { AMBER }, "‹");
                        }
                        Kind::Toggle(state) => {
                            // A straight switch: its track, and the knob at the side it is on.
                            let (x1, x0) = (px(right), px(right - 38.0));
                            let (y0, y1) = (px(y + 11.0), px(y + 29.0));
                            let track = match (*state, on) {
                                (true, _) => GREEN,
                                (false, true) => OFF_ON_BAND,
                                (false, false) => LINE,
                            };
                            c.rect(x0, y0, x1, y1, track, 1.0);
                            let knob = px(14.0);
                            let kx = if *state { x1 - px(2.0) - knob } else { x0 + px(2.0) };
                            c.rect(kx, y0 + px(2.0), kx + knob, y1 - px(2.0), if *state { DARK } else { WHITE }, 1.0);
                        }
                        Kind::Slider { text, at } => {
                            let vw = write_right(&mut c, right, y + 10.0, 15.0, 600, side, text) / k;
                            let (t0, t1) = (px(right - vw - 14.0 - 130.0), px(right - vw - 14.0));
                            let mid = px(y + ROW_H / 2.0);
                            let half = px(2.0).max(1.0);
                            c.rect(t0, mid - half, t1, mid + half, if on { OFF_ON_BAND } else { LINE }, 1.0);
                            let x = t0 + (t1 - t0) * at.clamp(0.0, 1.0);
                            c.rect(t0, mid - half, x, mid + half, if on { DARK } else { AMBER }, 1.0);
                            c.rect(x - px(3.0), mid - px(8.0), x + px(3.0), mid + px(8.0), if on { DARK } else { WHITE }, 1.0);
                        }
                    }
                }
            }
        }
        y += height_of(l);
    }
    // The foot: what the row does, a word after a press, the keys and where the cursor is.
    c.rect(px(left), px(y + 6.0), px(right), px(y + 7.0), LINE, 1.0);
    y += 14.0;
    for line in &about {
        c.text(px(left), px(y), px(14.0), 400, SOFT, 1.0, Align::Left, line);
        y += LINE_H;
    }
    if about.is_empty() {
        y += LINE_H;
    }
    if let Some((word, good)) = &p.status {
        c.text(px(left), px(y), px(14.0), 600, if *good { GREEN } else { RED }, 1.0, Align::Left, word);
        y += LINE_H;
    }
    y += 10.0;
    let items: Vec<usize> = p.lines.iter().enumerate().filter(|(_, l)| matches!(l, Line::Item { .. })).map(|(i, _)| i).collect();
    if let Some(n) = items.iter().position(|&i| i == p.chosen) {
        write_right(&mut c, right, y, 12.5, 600, SOFT, &format!("{} / {}", n + 1, items.len()));
    }
    for line in &keys {
        c.text(px(left), px(y), px(12.5), 400, FAINT, 1.0, Align::Left, line);
        y += 18.0;
    }
    // The box under it: where the player is, and the clock.
    if !p.hud.is_empty() {
        let top = panel_h + GAP;
        c.rect(0.0, px(top), w, h, DEEP, 1.0);
        c.rect(0.0, px(top), w, px(top + 1.0), LINE, 1.0);
        c.rect(0.0, px(top), px(5.0), h, AMBER, 1.0);
        let mut y = top + 8.0;
        for (name, value) in &p.hud {
            c.text(px(left), px(y), px(13.0), 400, SOFT, 1.0, Align::Left, name);
            write_right(&mut c, right, y - 1.0, 15.0, 600, WHITE, value);
            y += HUD_ROW;
        }
    }
    let pixels = c.px.chunks_exact(4).map(|q| [q[0], q[1], q[2]]).collect();
    Picture { width, height, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, kind: Kind) -> Line {
        Line::Item { name: name.to_owned(), kind, soon: false }
    }

    fn main_page() -> Page {
        let menu = |n: &str| item(n, Kind::Menu);
        Page {
            title: "WelcomeToVice".into(),
            path: "Menu".into(),
            lines: vec![
                menu("Jogador"),
                menu("Veículo"),
                menu("Armas"),
                menu("Teleporte"),
                menu("Mundo"),
                menu("Cidade"),
                Line::Section("Menu".into()),
                menu("Configurações"),
            ],
            chosen: 4,
            about: "Hora do dia, relógio e clima.".into(),
            status: None,
            keys: "Setas: mover · Enter: abrir · Backspace: voltar · F7: fechar".into(),
            hud: vec![("Posição".into(), "-1404 · -386 · 3".into()), ("Hora no jogo".into(), "18:45".into())],
        }
    }

    fn world_page() -> Page {
        Page {
            title: "Mundo".into(),
            path: "Menu › Mundo".into(),
            lines: vec![
                Line::Section("Relógio".into()),
                item("Hora", Kind::Slider { text: "18:45".into(), at: 0.78 }),
                item("Parar o relógio", Kind::Toggle(true)),
                item("Pôr do sol agora", Kind::Action),
                Line::Section("Clima".into()),
                item("Clima", Kind::Choice("Chuva".into())),
                item("Segurar o clima", Kind::Toggle(false)),
                item("Furacão", Kind::Action),
                Line::Section("Mais".into()),
                Line::Item { name: "Gravidade".into(), kind: Kind::Action, soon: true },
            ],
            chosen: 5,
            about: "Escolhe o clima: Sol, Névoa, Nublado, Garoa, Chuva, Trovoada ou Furacão. Com \"Segurar o clima\" ele não muda sozinho.".into(),
            status: Some(("Clima: Chuva".into(), true)),
            keys: "Setas: mover e trocar · Enter: ligar · Backspace: voltar · F7: fechar".into(),
            hud: vec![("Posição".into(), "-1404 · -386 · 3".into()), ("Hora no jogo".into(), "18:45".into())],
        }
    }

    #[test]
    fn the_menu_is_painted_at_the_left_in_the_titles_colours() {
        let look = look(1920, 1080).expect("fits");
        for page in [main_page(), world_page()] {
            let p = paint(&page, look.scale, 1000);
            assert_eq!(p.width, 460);
            assert!(p.height > 300 && p.height <= 1000);
            assert!(p.pixels.contains(&SLATE) && p.pixels.contains(&BAND) && p.pixels.contains(&AMBER));
        }
        if let Some(dir) = std::env::var_os("WTV_F7_SHOT") {
            for (name, page) in [("f7-menu", main_page()), ("f7-mundo", world_page())] {
                let p = paint(&page, 1.0, 1000);
                shot(&std::path::Path::new(&dir).join(format!("{name}.bmp")), &p);
            }
        }
    }

    #[test]
    fn the_row_chosen_is_in_view() {
        let mut page = world_page();
        page.lines = (0..40).map(|n| item(&format!("Linha {n}"), Kind::Action)).collect();
        for chosen in [0, 12, 13, 39] {
            page.chosen = chosen;
            let first = first_shown(&page);
            let used: f32 = page.lines[first..=chosen].iter().map(height_of).sum();
            assert!(first <= chosen && used <= ROWS_MOST, "{chosen}: {first} {used}");
        }
    }

    fn shot(path: &std::path::Path, p: &Picture) {
        let row = (p.width * 3).div_ceil(4) * 4;
        let mut out = Vec::new();
        out.extend(b"BM");
        out.extend((54 + row * p.height).to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(p.width.to_le_bytes());
        out.extend(p.height.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(24u16.to_le_bytes());
        out.extend([0u8; 24]);
        for y in (0..p.height).rev() {
            let start = out.len();
            for x in 0..p.width {
                let [r, g, b] = p.pixels[(y * p.width + x) as usize];
                out.extend([b, g, r]);
            }
            out.resize(start + row as usize, 0);
        }
        std::fs::write(path, out).unwrap();
    }
}
