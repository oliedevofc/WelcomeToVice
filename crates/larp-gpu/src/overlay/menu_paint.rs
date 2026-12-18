//! Welcome to Vice (17/12): the panel in the middle of the screen (the F1
//! menu, and the boxes of the title's Settings) painted with Windows' own
//! fonts (`super::pilula::canvas`, with accents) in the colours of the
//! title's pause menu: a slate panel, straight edges, the chosen row on a
//! light band, the values in yellow. The rows keep the grid's places and
//! sizes (`super::raster`'s), so the mouse finds the slider where it was.
//! `WTV_F1_PAINT=0` draws the grid as before.

use std::sync::OnceLock;

use super::pilula::canvas::{Align, Canvas};
use super::{Band, CELL_W, Look, Panel, Picture, Row, Tone, row_height, size, top};

// The title's pause menu's colours.
const SLATE: [u8; 3] = [0x20, 0x20, 0x2c];
const DEEP: [u8; 3] = [0x17, 0x17, 0x20];
const LINE: [u8; 3] = [0x3a, 0x3b, 0x4c];
const WHITE: [u8; 3] = [0xf1, 0xf1, 0xf0];
const MIST: [u8; 3] = [0xa6, 0xa8, 0xba];
const YELLOW: [u8; 3] = [0xec, 0xca, 0x64];
const GREEN: [u8; 3] = [0x78, 0xce, 0x8c];
const AMBER: [u8; 3] = [0xec, 0xa8, 0x48];
/// The chosen row's band, and its texts.
const LIGHT: [u8; 3] = [0xe6, 0xe6, 0xe8];
const ON_LIGHT: [u8; 3] = [0x20, 0x20, 0x2c];
const TRACK_ON_LIGHT: [u8; 3] = [0xb4, 0xb5, 0xc0];

/// Whether the painter draws `panel`: not with `WTV_F1_PAINT=0`, and only
/// panels of the menu's bands (the performance panel's graphs stay the grid's).
pub(super) fn paints(panel: &Panel) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("WTV_F1_PAINT").map_or(true, |v| v.trim() != "0"))
        && panel
            .rows
            .iter()
            .all(|r| matches!(r.band, Band::Plain | Band::Title | Band::Selected | Band::Slider { .. } | Band::Rule))
}

fn colour(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Heading | Tone::Text => WHITE,
        Tone::Dim => MIST,
        Tone::Value => YELLOW,
        Tone::Fixed | Tone::Later => AMBER,
        Tone::Now => GREEN,
        Tone::Rgb(c) => c,
    }
}

/// A text's size (reference pixels) and weight (600: Bahnschrift, narrow).
fn face(band: &Band, tone: Tone, first: bool) -> (f32, i32) {
    match (band, tone) {
        (Band::Title, Tone::Heading) if first => (19.0, 600),
        (Band::Title, _) => (15.0, 600),
        (_, Tone::Heading) => (14.0, 600),
        (_, Tone::Value) => (15.0, 600),
        (_, Tone::Dim) => (12.5, 400),
        _ => (13.0, 400),
    }
}

/// `panel` painted as `look` places it: the grid's size, in pixels.
pub(super) fn picture(panel: &Panel, look: Look) -> Picture {
    let (w, h) = size(panel, &look);
    let k = look.scale;
    let px = |v: u32| v as f32 * k;
    let (width, height) = (look.px(w).max(1), look.px(h).max(1));
    let mut c = Canvas::new(width, height);
    c.k = k;
    c.rect(0.0, 0.0, width as f32, height as f32, SLATE, 1.0);
    let mut y = top(panel, &look);
    for row in &panel.rows {
        let rh = row_height(&row.band, &look);
        let (y0, y1) = (px(y), px(y + rh));
        let selected = matches!(row.band, Band::Selected | Band::Slider { selected: true, .. });
        match row.band {
            Band::Title => {
                // From the panel's top edge: the title band is the panel's head.
                c.rect(0.0, 0.0, width as f32, y1, DEEP, 1.0);
                c.rect(0.0, y1 - px(1).max(1.0), width as f32, y1, LINE, 1.0);
            }
            Band::Rule => {
                let mid = px(y + rh / 2);
                c.rect(px(look.margin), mid, px(w - look.margin), mid + px(1).max(1.0), LINE, 1.0);
            }
            _ if selected => {
                let (left, right) = (px(look.margin / 2), px(w - look.margin / 2));
                c.rect(left, y0, right, y1, LIGHT, 1.0);
                c.rect(left, y0, left + px(4).max(2.0), y1, YELLOW, 1.0);
            }
            _ => {}
        }
        if let Band::Slider { start, end, mark, .. } = row.band {
            let edge = |col: u16| px(look.margin + u32::from(col) * CELL_W);
            let (left, right) = (edge(start), edge(end));
            let mid = px(y) + px(rh) / 2.0;
            let half = px(2).max(1.0);
            c.rect(left, mid - half, right, mid + half, if selected { TRACK_ON_LIGHT } else { LINE }, 1.0);
            let x = left + (right - left) * f32::from(mark) / f32::from(u16::MAX);
            c.rect(left, mid - half, x, mid + half, if selected { ON_LIGHT } else { YELLOW }, 1.0);
            c.rect(x - px(3), mid - px(8), x + px(3), mid + px(8), if selected { ON_LIGHT } else { WHITE }, 1.0);
        }
        for (n, span) in row.spans.iter().enumerate() {
            if span.text.trim().is_empty() {
                continue;
            }
            let (size, weight) = face(&row.band, span.tone, n == 0);
            let x = px(look.margin + u32::from(span.column) * CELL_W);
            // A text's cell top from the row's middle (Bahnschrift has more room above its letters).
            let ty = y0 + px(rh) / 2.0 - size * k * if weight >= 600 { 0.86 } else { 0.62 };
            let tint = if selected { ON_LIGHT } else { colour(span.tone) };
            let drawn = c.text(x, ty, size * k, weight, tint, 1.0, Align::Left, &span.text);
            if row.band == Band::Title && span.tone == Tone::Value && n > 0 {
                // The page shown: a yellow line under its name.
                c.rect(x, y1 - px(3), x + drawn, y1, YELLOW, 1.0);
            }
        }
        y += rh;
    }
    // A straight yellow line along the top, as the pause menu's panel.
    c.rect(0.0, 0.0, width as f32, px(2).max(1.0), YELLOW, 1.0);
    let pixels = c.px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
    Picture { width, height, pixels }
}

// ---------------------------------------------------------------------------
// Welcome to Vice (17/12, pedido dele "deixe igual o caderno"): the F1 painted
// as the caderno de bordo was (10/12): a slate panel at the right of the
// screen, an amber bar along its left side, a big title, the sections in
// amber capitals, the name at the left and the value at the right of each
// row, the row chosen on a light band, and at its foot the help and the keys.

const BAND: [u8; 3] = [0xdc, 0xdc, 0xde];
const DARK: [u8; 3] = [0x20, 0x20, 0x2c];
const SOFT: [u8; 3] = [178, 180, 196];
const FAINT: [u8; 3] = [120, 123, 140];

// Measures at 1080 lines, as the caderno's.
const PANEL_W: f32 = 500.0;
const SIDE: f32 = 44.0;
const PAD: f32 = 28.0;
const HEAD_H: f32 = 132.0;
const SECTION_H: f32 = 40.0;
const ITEM_H: f32 = 38.0;
const SLIDER_H: f32 = 60.0;
const LINE_H: f32 = 21.0;
const HINT_H: f32 = 19.0;
/// From the panel's right side, the slider's track ends and the reset begins.
const TRACK_END: f32 = 96.0;
const RESET_W: f32 = 84.0;

/// Whether `panel` is the F1 (its title has its pages, and three rules
/// part its head, its rows, its help and its keys): painted as the caderno.
pub(super) fn caderno(panel: &Panel) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("WTV_F1_PAINT").map_or(true, |v| v.trim() != "0"))
        && panel.rows.first().is_some_and(|r| r.band == Band::Title && r.spans.len() > 1)
        && panel.rows.iter().filter(|r| r.band == Band::Rule).count() == 3
        && panel
            .rows
            .iter()
            .all(|r| matches!(r.band, Band::Plain | Band::Title | Band::Selected | Band::Slider { .. } | Band::Rule))
}

/// The output's pixels for a reference unit.
fn unit(height: u32) -> f32 {
    height as f32 / 1080.0
}

/// The look the caderno is painted with for an output, if it fits.
pub(super) fn caderno_look(width: u32, height: u32) -> Option<Look> {
    let k = unit(height);
    ((PANEL_W + 2.0 * SIDE) * k <= width as f32 && height >= 360).then_some(Look { scale: k, margin: SIDE as u32, row: ITEM_H as u32, border: false })
}

/// Where the caderno's picture goes on the output: its left and top.
/// `inset` is the gap at the right (and `record_prepared`'s for the panel).
pub(super) fn caderno_inset(k: f32) -> u32 {
    (SIDE * k).round() as u32
}

pub(super) fn caderno_top(inset: u32) -> u32 {
    inset * 16 / 11
}

fn caderno_width(k: f32) -> u32 {
    (PANEL_W * k).round().max(1.0) as u32
}

struct Parts<'a> {
    title: Option<&'a Row>,
    about: Option<&'a Row>,
    items: Vec<&'a Row>,
    notes: Vec<&'a Row>,
    hints: Option<&'a Row>,
}

fn filled(r: &Row) -> bool {
    r.spans.iter().any(|s| !s.text.trim().is_empty())
}

/// The F1's rows by the part they are in.
fn parts(panel: &Panel) -> Parts<'_> {
    let mut p = Parts { title: None, about: None, items: Vec::new(), notes: Vec::new(), hints: None };
    let mut rules = 0;
    for r in &panel.rows {
        match r.band {
            Band::Rule => rules += 1,
            Band::Title => p.title = Some(r),
            _ => match rules {
                0 => p.about = p.about.or(Some(r)),
                1 if filled(r) || matches!(r.band, Band::Slider { .. }) => p.items.push(r),
                2 if filled(r) => p.notes.push(r),
                3.. if filled(r) => p.hints = Some(r),
                _ => {}
            },
        }
    }
    p
}

fn item_h(r: &Row) -> f32 {
    if matches!(r.band, Band::Slider { .. }) { SLIDER_H } else { ITEM_H }
}

fn chosen(r: &Row) -> bool {
    matches!(r.band, Band::Selected | Band::Slider { selected: true, .. })
}

fn tint(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Heading | Tone::Text => WHITE,
        Tone::Dim => SOFT,
        Tone::Value => WHITE,
        Tone::Fixed | Tone::Later => AMBER,
        Tone::Now => GREEN,
        Tone::Rgb(c) => c,
    }
}

/// `text` broken into lines `width` pixels wide at most; `most` lines, the
/// last ended with "…" when there was more.
fn wrap(c: &mut Canvas, text: &str, size: f32, weight: i32, width: f32, most: usize) -> Vec<String> {
    wrap_words(c, text.split_whitespace(), " ", size, weight, width, most)
}

/// [`wrap`] of `words` put together with `sep` (a line breaks only between them).
fn wrap_words<'a>(c: &mut Canvas, words: impl Iterator<Item = &'a str>, sep: &str, size: f32, weight: i32, width: f32, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in words {
        let tried = if line.is_empty() { word.to_owned() } else { format!("{line}{sep}{word}") };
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
            while !last.is_empty() && c.measure(size, weight, &format!("{last}…")) > width {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

/// The help at the foot: the lines of one tone joined and broken again for
/// the caderno's width.
fn foot_lines(c: &mut Canvas, notes: &[&Row], k: f32, width: f32) -> Vec<(String, Tone)> {
    let mut paragraphs: Vec<(String, Tone)> = Vec::new();
    for r in notes {
        let Some(s) = r.spans.iter().find(|s| !s.text.trim().is_empty()) else { continue };
        match paragraphs.last_mut() {
            Some((text, tone)) if *tone == s.tone => {
                text.push(' ');
                text.push_str(s.text.trim());
            }
            _ => paragraphs.push((s.text.trim().to_owned(), s.tone)),
        }
    }
    let mut lines = Vec::new();
    for (text, tone) in paragraphs {
        let most = if tone == Tone::Text { 4 } else { 2 };
        lines.extend(wrap(c, &text, 15.0 * k, 400, width, most).into_iter().map(|l| (l, tone)));
    }
    lines.truncate(8);
    lines
}

/// The F1 painted as the caderno, `look.scale` pixels a reference unit, at
/// most `max_h` pixels high.
pub(super) fn caderno_picture(panel: &Panel, look: Look, max_h: u32) -> Picture {
    let k = look.scale;
    let px = |v: f32| v * k;
    let p = parts(panel);
    let width = caderno_width(k);
    let (left, right) = (PAD, PANEL_W - PAD);
    let mut measuring = Canvas::new(0, 0);
    measuring.k = k;
    let feet = foot_lines(&mut measuring, &p.notes, k, px(right - left));
    let hint = p.hints.and_then(|r| r.spans.first()).map(|s| s.text.trim().to_owned()).unwrap_or_default();
    // (The keys come in groups three spaces apart: a dot between them, a line never inside one.)
    let groups = hint.split("   ").map(str::trim).filter(|g| !g.is_empty());
    let hints = wrap_words(&mut measuring, groups, "  ·  ", 13.0 * k, 400, px(right - left), 2);
    let items_h: f32 = p.items.iter().map(|r| item_h(r)).sum();
    let foot_h = 16.0 + feet.len() as f32 * LINE_H + 12.0 + hints.len() as f32 * HINT_H + 18.0;
    let height = (px(HEAD_H + SECTION_H + items_h + foot_h).round() as u32).clamp(1, max_h.max(1));
    let mut c = Canvas::new(width, height);
    c.k = k;
    let (w, h) = (width as f32, height as f32);
    c.rect(0.0, 0.0, w, h, SLATE, 1.0);
    c.rect(0.0, 0.0, px(5.0), h, AMBER, 1.0);
    let write_right = |c: &mut Canvas, y: f32, size: f32, weight: i32, color: [u8; 3], text: &str| {
        let tw = c.measure(px(size), weight, text);
        c.text(px(right) - tw, px(y), px(size), weight, color, 1.0, Align::Left, text);
        tw
    };
    // The head: the title, the pages (the one shown white and underlined), what the page is.
    let mut page = String::new();
    if let Some(title) = p.title {
        if let Some(name) = title.spans.first() {
            c.text(px(left), px(20.0), px(24.0), 700, WHITE, 1.0, Align::Left, &name.text);
        }
        let mut x = px(left);
        for s in title.spans.iter().skip(1) {
            let shown = s.tone == Tone::Value;
            let drawn = c.text(x, px(58.0), px(15.0), 600, if shown { WHITE } else { SOFT }, 1.0, Align::Left, &s.text);
            if shown {
                c.rect(x, px(82.0), x + drawn, px(84.0), AMBER, 1.0);
                page = s.text.clone();
            }
            x += drawn + px(22.0);
        }
    }
    let mut counter = String::new();
    if let Some(about) = p.about {
        if let Some(s) = about.spans.first() {
            let lines = wrap(&mut c, s.text.trim(), px(13.0), 400, px(right - left), 2);
            for (n, line) in lines.iter().enumerate() {
                c.text(px(left), px(92.0 + 17.0 * n as f32), px(13.0), 400, SOFT, 1.0, Align::Left, line);
            }
        }
        counter = about.spans.get(1).map(|s| s.text.clone()).unwrap_or_default();
    }
    c.rect(px(left), px(HEAD_H - 4.0), px(right), px(HEAD_H - 3.0), SOFT, 0.3);
    // The section: the page's name in amber capitals, and where the cursor is.
    let mut y = HEAD_H;
    c.text(px(left), px(y + 16.0), px(13.0), 600, AMBER, 1.0, Align::Left, &page.to_uppercase());
    if !counter.is_empty() {
        write_right(&mut c, y + 16.0, 13.0, 400, FAINT, &counter);
    }
    y += SECTION_H;
    // The rows.
    for r in &p.items {
        let rh = item_h(r);
        let on = chosen(r);
        if on {
            c.rect(px(left - 12.0), px(y + 2.0), px(right + 12.0), px(y + rh - 2.0), BAND, 1.0);
        }
        let name = r.spans.first().map(|s| s.text.as_str()).unwrap_or("");
        c.text(px(left), px(y + 8.0), px(17.0), 400, if on { DARK } else { WHITE }, 1.0, Align::Left, name);
        let value = r.spans.get(1).filter(|s| !s.text.trim().is_empty());
        if let Some(v) = value {
            let color = if on { DARK } else if v.tone == Tone::Value { WHITE } else { tint(v.tone) };
            write_right(&mut c, y + 9.0, 15.0, 600, color, v.text.trim());
        }
        if let Band::Slider { mark, .. } = r.band {
            let (t0, t1) = (px(left), px(right - TRACK_END));
            let mid = px(y + 44.0);
            let half = px(2.0).max(1.0);
            c.rect(t0, mid - half, t1, mid + half, if on { [0xa8, 0xa9, 0xb4] } else { [0x3a, 0x3b, 0x4c] }, 1.0);
            let x = t0 + (t1 - t0) * f32::from(mark) / f32::from(u16::MAX);
            c.rect(t0, mid - half, x, mid + half, if on { DARK } else { AMBER }, 1.0);
            c.rect(x - px(3.0), mid - px(8.0), x + px(3.0), mid + px(8.0), if on { DARK } else { WHITE }, 1.0);
            if let Some(reset) = r.spans.get(2) {
                let color = if on { DARK } else { tint(reset.tone) };
                write_right(&mut c, y + 36.0, 13.0, 400, color, reset.text.trim());
            }
        }
        y += rh;
    }
    // The foot: the help, and the keys.
    c.rect(px(left), px(y + 6.0), px(right), px(y + 7.0), SOFT, 0.3);
    y += 16.0;
    for (line, tone) in &feet {
        let color = if *tone == Tone::Text { SOFT } else { tint(*tone) };
        c.text(px(left), px(y), px(15.0), 400, color, 1.0, Align::Left, line);
        y += LINE_H;
    }
    y += 12.0;
    for line in &hints {
        c.text(px(left), px(y), px(13.0), 400, FAINT, 1.0, Align::Left, line);
        y += HINT_H;
    }
    let pixels = c.px.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
    Picture { width, height, pixels }
}

/// The caderno's slider as a column of the grid the menu thinks in, for the
/// pointer (normalized to the output): the track maps onto the slider's
/// columns, the reset onto its own; `None` off the slider's row (unless dragging).
pub(super) fn caderno_slider_column(panel: &Panel, (width, height): (u32, u32), [x, y]: [f32; 2], dragging: bool) -> Option<f32> {
    let k = unit(height);
    let inset = caderno_inset(k);
    let x0 = width.saturating_sub(caderno_width(k) + inset) as f32;
    let y0 = caderno_top(inset) as f32;
    let lx = (x * width as f32 - x0) / k;
    let ly = (y * height as f32 - y0) / k;
    let p = parts(panel);
    let mut at = HEAD_H + SECTION_H;
    for r in &p.items {
        let bottom = at + item_h(r);
        if let Band::Slider { start, end, .. } = r.band {
            if dragging || (at..bottom).contains(&ly) {
                let right = PANEL_W - PAD;
                if !dragging && (right - RESET_W..=right + 8.0).contains(&lx) {
                    return r.spans.get(2).map(|s| f32::from(s.column) + 1.0);
                }
                let (t0, t1) = (PAD, right - TRACK_END);
                let (start, end) = (f32::from(start), f32::from(end));
                let column = start + (lx - t0) / (t1 - t0) * (end - start);
                // Beside the track but short of the reset: nothing to press.
                return Some(if !dragging && column > end + 0.5 { end + 0.5 } else { column });
            }
        }
        at = bottom;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::{Row, Span};

    #[test]
    fn the_menu_is_painted_at_the_grids_size_on_slate() {
        let span = |column, text: &str, tone| Span { column, text: text.to_owned(), tone };
        let panel = Panel {
            columns: 76,
            rows: vec![
                Row { band: Band::Title, spans: vec![span(1, "Configurações", Tone::Heading), span(50, "Jogo", Tone::Value), span(60, "Pílula", Tone::Dim)] },
                Row { band: Band::Plain, spans: vec![span(1, "Câmera e trânsito", Tone::Dim)] },
                Row { band: Band::Rule, spans: Vec::new() },
                Row { band: Band::Selected, spans: vec![span(2, "Pessoas na rua", Tone::Heading), span(34, "100%", Tone::Value)] },
                Row { band: Band::Slider { selected: false, start: 20, end: 40, mark: 30000 }, spans: vec![span(2, "Campo de visão", Tone::Text)] },
            ],
        };
        assert!(paints(&panel));
        let look = Look::menu(1);
        let p = picture(&panel, look);
        let (w, h) = size(&panel, &look);
        assert_eq!((p.width, p.height), (w, h));
        assert_eq!(p.pixels.len(), (w * h) as usize);
        assert!(p.pixels.contains(&SLATE) && p.pixels.contains(&LIGHT) && p.pixels.contains(&YELLOW));
        if let Some(path) = std::env::var_os("WTV_F1_SHOT") {
            shot(&path, &sample());
        }
        let graph = Panel { columns: 10, rows: vec![Row { band: Band::Bars(vec![(10, Tone::Value)]), spans: Vec::new() }] };
        assert!(!paints(&graph));
    }

    /// The game's page as the F1 shows it, for a picture (`WTV_F1_SHOT`).
    fn sample() -> Panel {
        let span = |column, text: &str, tone| Span { column, text: text.to_owned(), tone };
        let plain = |spans| Row { band: Band::Plain, spans };
        Panel {
            columns: 76,
            rows: vec![
                Row {
                    band: Band::Title,
                    spans: vec![
                        span(1, "Configurações", Tone::Heading),
                        span(41, "Jogo", Tone::Value),
                        span(48, "Controles", Tone::Dim),
                        span(60, "Teclas", Tone::Dim),
                        span(69, "Pílula", Tone::Dim),
                    ],
                },
                plain(vec![span(1, "Câmera, pessoas e trânsito da cidade. Imagem: Configurações do jogo > Gráficos.", Tone::Dim), span(66, "2/4", Tone::Dim)]),
                Row { band: Band::Rule, spans: Vec::new() },
                plain(vec![span(2, "Visão em primeira pessoa", Tone::Text), span(34, "desligado", Tone::Value), span(60, "na hora", Tone::Now)]),
                Row {
                    band: Band::Slider { selected: true, start: 34, end: 56, mark: 30000 },
                    spans: vec![span(2, "Campo de visão (primeira pessoa)", Tone::Heading), span(21, "75°", Tone::Value), span(60, "[Padrão]", Tone::Text), span(70, "na hora", Tone::Now)],
                },
                plain(vec![span(2, "Pessoas na rua", Tone::Text), span(34, "100%", Tone::Value), span(60, "na hora", Tone::Now)]),
                plain(vec![span(2, "Carros na rua", Tone::Text), span(34, "padrão", Tone::Value), span(60, "na hora", Tone::Now)]),
                plain(Vec::new()),
                plain(Vec::new()),
                Row { band: Band::Rule, spans: Vec::new() },
                plain(vec![span(1, "O campo de visão horizontal em 16:9. O zoom continua funcionando.", Tone::Text)]),
                plain(Vec::new()),
                plain(vec![span(1, "Vale na hora.", Tone::Now)]),
                Row { band: Band::Rule, spans: Vec::new() },
                plain(vec![span(1, "Setas: mover e trocar de página   A/Enter trocar   B/Esc fechar   F1 esconder", Tone::Dim)]),
            ],
        }
    }

    /// `panel` painted into a BMP at `path`.
    #[test]
    fn the_f1_is_painted_as_the_caderno_at_the_right() {
        let panel = sample();
        assert!(caderno(&panel));
        let look = caderno_look(1920, 1080).expect("fits at 1080");
        let p = caderno_picture(&panel, look, 1000);
        assert_eq!(p.width, 500);
        assert!(p.height > 300 && p.height <= 1000, "{}", p.height);
        assert!(p.pixels.contains(&SLATE) && p.pixels.contains(&BAND) && p.pixels.contains(&AMBER));
        // At 1080 the panel's left is 1920 - 500 - 44 and its top 64; the
        // slider is the second row (its middle 240 down), its track 28..376.
        let at = |lx: f32, ly: f32| caderno_slider_column(&panel, (1920, 1080), [(1376.0 + lx) / 1920.0, (64.0 + ly) / 1080.0], false);
        assert!((at(202.0, 240.0).expect("on the track") - 45.0).abs() < 0.01);
        assert_eq!(at(440.0, 240.0), Some(61.0));
        assert_eq!(at(202.0, 100.0), None);
        let span = |column, text: &str, tone| Span { column, text: text.to_owned(), tone };
        let boxed = Panel { columns: 30, rows: vec![Row { band: Band::Title, spans: vec![span(1, "Texturas", Tone::Heading)] }] };
        assert!(!caderno(&boxed));
        assert!(caderno_look(560, 1080).is_none());
    }

    fn shot(path: &std::ffi::OsStr, panel: &Panel) {
        let look = caderno_look(1920, 1080).expect("fits");
        let p = caderno_picture(panel, look, 1000);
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
