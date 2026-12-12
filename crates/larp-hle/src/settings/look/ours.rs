//! Welcome to Vice's F1 menu as it is painted: the panel of our V4 menu
//! (VIctory's `host/menu.rs`) over the left of the game, all straight, in
//! the colours of the title's own pause menu (photos of 3 December 2026):
//! its slate panel, its white text and its yellow, the row picked on a
//! light grey band. "WELCOME TO VICE" at the top, the tabs under it between
//! the keys that turn them, the rows of the tab, then what the row picked
//! is for and the keys. The rows, their values and what changing them does
//! are the menu's (`super::view`); only the picture is ours.

use std::ffi::c_void;

use super::{Canvas, Control, Font, HEAD_FACE, Line, View};

type Rgb = (u8, u8, u8);

const SLATE: Rgb = (0x20, 0x20, 0x2c);
const WHITE: Rgb = (0xf1, 0xf1, 0xf0);
const DARK: Rgb = (0x20, 0x20, 0x2c);
const MIST: Rgb = (178, 180, 196);
const SOFT: Rgb = (214, 216, 226);
const FAINT: Rgb = (120, 123, 140);
const AMBER: Rgb = (0xec, 0xca, 0x64);
/// The band under the row picked.
const BAND: Rgb = (0xdc, 0xdc, 0xde);
/// A strip across the panel: what waits for the next start.
const STRIP: Rgb = (0x2e, 0x2e, 0x3c);

/// The list's letters.
const BODY: &str = "Segoe UI Variable Display";

// Measures at 1080 lines and the text's own size 1.
const PANEL_X: f32 = 44.0;
const PANEL_Y: f32 = 56.0;
const PANEL_W: f32 = 720.0;
const PAD: f32 = 34.0;
const HEAD_H: f32 = 128.0;
const ROW_H: f32 = 44.0;
const SECTION_H: f32 = 40.0;
/// The most the rows take before they scroll, and the least.
const ROWS_MOST: f32 = 600.0;
const ROWS_LEAST: f32 = 3.0 * ROW_H;
const FOOT_GAP: f32 = 16.0;
const STEP: f32 = 25.0;
const STRIP_H: f32 = 44.0;
const KEYS_H: f32 = 58.0;
/// The panel ends this far above the bottom at the most.
const BELOW: f32 = 24.0;
/// Lines of the foot at the most: what the row is for, its notes, the values
/// to choose from.
const FOOT_LINES: usize = 9;
const CHOICES_SHOWN: usize = 8;

#[repr(C)]
#[derive(Default)]
struct TextMetric {
    height: i32,
    ascent: i32,
    descent: i32,
    internal_leading: i32,
    external_leading: i32,
    ave_char_width: i32,
    max_char_width: i32,
    weight: i32,
    overhang: i32,
    digitized_aspect_x: i32,
    digitized_aspect_y: i32,
    first_char: u16,
    last_char: u16,
    default_char: u16,
    break_char: u16,
    italic: u8,
    underlined: u8,
    struck_out: u8,
    pitch_and_family: u8,
    char_set: u8,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetTextMetricsW(hdc: *mut c_void, metric: *mut TextMetric) -> i32;
}

impl Canvas {
    /// `text` at `x`, the middle of its capitals at `mid`, whatever the face
    /// (from the font's own ascent).
    fn at_mid(&mut self, x: f32, mid: f32, text: &str, font: Font, (r, g, b): Rgb) {
        if text.is_empty() {
            return;
        }
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut tm = TextMetric::default();
        // SAFETY: our DC and font; the text and the metric are ours.
        unsafe {
            super::SelectObject(self.dc, f);
            GetTextMetricsW(self.dc, &mut tm);
            super::SetTextColor(self.dc, u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
            let top = mid - tm.ascent as f32 + font.1 as f32 * 0.36;
            super::TextOutW(self.dc, x.round() as i32, top.round() as i32, wide.as_ptr(), wide.len() as i32);
        }
    }

    fn at_mid_right(&mut self, right: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.width(text, font);
        self.at_mid(right - w, mid, text, font, rgb);
    }

    /// A key's cap: its name dark on a white box, its left end at `x`, its
    /// middle at `mid`; how wide it is.
    fn cap(&mut self, x: f32, mid: f32, name: &str, font: Font, k: f32) -> f32 {
        let wide = (self.width(name, font) + 12.0 * k).max(24.0 * k);
        let half = 12.0 * k;
        self.rect(x, mid - half, x + wide, mid + half, WHITE, 1.0, true);
        let inner = self.width(name, font);
        self.at_mid(x + (wide - inner) / 2.0, mid, name, font, DARK);
        wide
    }

    fn cap_width(&mut self, name: &str, font: Font, k: f32) -> f32 {
        (self.width(name, font) + 12.0 * k).max(24.0 * k)
    }
}

/// The text with its first letter a capital ("ativado": "Ativado").
fn first_up(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A line of the foot: its text, its colour, and whether it is the value
/// under the cursor of the list being chosen from.
struct FootLine {
    text: String,
    ink: Rgb,
    band: bool,
}

/// The picture of `v` for an output `w` x `h`: the panel at the left, the
/// rest of the output clear.
pub(super) fn paint(v: &View, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if w < 64 || h < 36 {
        return None;
    }
    let mut c = Canvas::new(w, h, v.chinese)?;
    // Reference pixels to the picture's, and a length that grows with the text.
    let k = h as f32 / 1080.0;
    let kt = k * v.text;
    let s = |x: f32| x * kt;
    let font = |face: &'static str, size: f32| -> Font { (face, (size * kt).round().max(8.0) as u32, 400) };
    let title_f = font(HEAD_FACE, 33.0);
    let tab_f = font(HEAD_FACE, 23.0);
    let cap_f = font(HEAD_FACE, 16.0);
    let head_f = font(HEAD_FACE, 20.0);
    let label_f = font(BODY, 23.0);
    let value_f = font(BODY, 21.0);
    let help_f = font(BODY, 19.0);
    let key_f = font(HEAD_FACE, 19.0);

    let x0 = (PANEL_X * k).round();
    let y0 = (PANEL_Y * k).round();
    let x1 = (x0 + s(PANEL_W)).min(w as f32 - 8.0 * k).round();
    let side = s(PAD);
    let inner = x1 - x0 - 2.0 * side;
    let bottom_most = h as f32 - BELOW * k;

    // The foot first: its lines set the height left for the rows.
    let mut foot: Vec<FootLine> = Vec::new();
    if v.ask_reset {
        foot.push(FootLine { text: v.words.reset_title.clone(), ink: AMBER, band: false });
        for l in c.wrap(&v.words.reset_text, help_f, inner) {
            foot.push(FootLine { text: l, ink: SOFT, band: false });
        }
    } else if let Some(at) = v.choosing.filter(|_| !v.options.is_empty()) {
        let first = at.saturating_sub(CHOICES_SHOWN / 2).min(v.options.len().saturating_sub(CHOICES_SHOWN));
        for (n, (o, current)) in v.options.iter().enumerate().skip(first).take(CHOICES_SHOWN) {
            let ink = if *current { AMBER } else { WHITE };
            foot.push(FootLine { text: first_up(o), ink, band: n == at });
        }
    } else {
        for l in c.wrap(&v.help_text, help_f, inner) {
            foot.push(FootLine { text: l, ink: SOFT, band: false });
        }
        for note in &v.notes {
            // A warning, then after a tab plain help.
            let (warn, plain) = note.split_once('\t').unwrap_or((note.as_str(), ""));
            for (part, ink) in [(warn, AMBER), (plain, SOFT)] {
                for l in c.wrap(part, help_f, inner) {
                    foot.push(FootLine { text: l, ink, band: false });
                }
            }
        }
    }
    foot.truncate(FOOT_LINES);
    let strip = v.foot_note.as_ref().filter(|_| !v.ask_reset);
    let foot_h = s(FOOT_GAP) + foot.len() as f32 * s(STEP) + if strip.is_some() { s(STRIP_H + 10.0) } else { 0.0 } + s(KEYS_H);

    // The rows: each line's top and bottom in the list (from 0), and the part
    // of it shown, scrolled so the row picked (and its heading) is in sight.
    let mut ys: Vec<(f32, f32)> = Vec::with_capacity(v.lines.len());
    let mut y = 0.0;
    for l in &v.lines {
        let tall = if matches!(l, Line::Heading(_)) { s(SECTION_H) } else { s(ROW_H) };
        ys.push((y, y + tall));
        y += tall;
    }
    let content = y;
    let room = (bottom_most - y0 - s(HEAD_H) - foot_h).clamp(s(ROWS_LEAST), s(ROWS_MOST));
    let rows_h = content.min(room);
    let mut scroll: f32 = 0.0;
    if let Some(&(_, end)) = ys.get(v.picked) {
        let first = if v.picked > 0 && matches!(v.lines[v.picked - 1], Line::Heading(_)) { v.picked - 1 } else { v.picked };
        if end > rows_h {
            scroll = end - rows_h;
        }
        if ys[first].0 < scroll {
            scroll = ys[first].0;
        }
    }
    scroll = scroll.clamp(0.0, (content - rows_h).max(0.0));
    let y1 = (y0 + s(HEAD_H) + rows_h + foot_h).min(h as f32).round();

    // The panel.
    {
        let alpha = (255.0 * (1.0 - f32::from(v.see) / 100.0)).round().clamp(40.0, 255.0) as u8;
        let px = c.px();
        for y in y0 as u32..y1 as u32 {
            for x in x0 as u32..x1 as u32 {
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[SLATE.2, SLATE.1, SLATE.0, alpha]);
            }
        }
    }

    // The name.
    let name_mid = y0 + s(44.0);
    c.at_mid(x0 + side, name_mid, "WELCOME TO ", title_f, WHITE);
    let wide = c.width("WELCOME TO ", title_f);
    c.at_mid(x0 + side + wide, name_mid, "VICE", title_f, AMBER);
    // What the F1 menu is now: the launcher's "Mod Menu".
    c.at_mid_right(x1 - side, name_mid, "MOD MENU", tab_f, MIST);

    // The tabs between their keys; the tab shown white with dark letters. A
    // row of tabs wider than the room slides to keep the tab shown in sight,
    // and what does not fit wholly is left out.
    let tab_mid = y0 + s(92.0);
    let (key_l, key_r) = if v.pad { ("LB", "RB") } else { ("Q", "E") };
    let left_cap = c.cap(x0 + side, tab_mid, key_l, cap_f, kt);
    let right_w = c.cap_width(key_r, cap_f, kt);
    c.cap(x1 - side - right_w, tab_mid, key_r, cap_f, kt);
    let (room0, room1) = (x0 + side + left_cap + s(12.0), x1 - side - right_w - s(12.0));
    let gap = s(10.0);
    let widths: Vec<f32> = v.tabs.iter().map(|n| c.width(n, tab_f) + s(18.0)).collect();
    let mut starts = Vec::with_capacity(widths.len());
    let mut along = 0.0;
    for wd in &widths {
        starts.push(along);
        along += wd + gap;
    }
    let all = along - gap;
    let fits = room1 - room0;
    let shown_end = starts.get(v.tab).map_or(0.0, |&a| a + widths[v.tab]);
    let shift = (shown_end - fits).max(0.0).min((all - fits).max(0.0));
    for (i, name) in v.tabs.iter().enumerate() {
        let (a, b) = (room0 + starts[i] - shift, room0 + starts[i] - shift + widths[i]);
        if a < room0 - 0.5 || b > room1 + 0.5 {
            continue;
        }
        let ink = if i == v.tab {
            c.rect(a, tab_mid - s(18.0), b, tab_mid + s(18.0), WHITE, 1.0, true);
            DARK
        } else {
            MIST
        };
        c.at_mid(a + s(9.0), tab_mid, name, tab_f, ink);
    }

    // The rows.
    let top = y0 + s(HEAD_H);
    let band_x = (x0 + s(12.0), x1 - s(12.0));
    for (i, (l, &(a, b))) in v.lines.iter().zip(&ys).enumerate() {
        let (a, b) = (a - scroll, b - scroll);
        if a < -0.5 || b > rows_h + 0.5 {
            continue;
        }
        // A heading is not left at the foot without its first row.
        if matches!(l, Line::Heading(_)) && ys.get(i + 1).is_some_and(|&(_, next)| next - scroll > rows_h + 0.5) {
            continue;
        }
        let (ra, rb) = (top + a, top + b);
        let mid = (ra + rb) / 2.0;
        match l {
            Line::Heading(title) => {
                c.at_mid(x0 + side, mid + s(2.0), title, head_f, MIST);
                c.rect(x0 + side, rb - k.max(1.0), x1 - side, rb, WHITE, 0.24, true);
            }
            Line::Row { label, value, values, control, dim, pending } => {
                let picked = i == v.picked;
                if picked {
                    c.rect(band_x.0, ra, band_x.1, rb, BAND, 1.0, true);
                } else {
                    c.rect(x0 + side, rb - k.max(1.0), x1 - side, rb, WHITE, 0.09, true);
                }
                if *pending {
                    c.rect(band_x.0, ra, band_x.0 + s(5.0), rb - k.max(1.0), AMBER, 1.0, true);
                }
                let ink = if picked { DARK } else if *dim { FAINT } else { WHITE };
                let value_ink = if picked {
                    DARK
                } else if *dim {
                    FAINT
                } else if matches!(control, Control::Switch(true)) {
                    WHITE
                } else {
                    MIST
                };
                let mut right = x1 - side;
                let arrows = picked && values.len() > 1;
                let chevron_h = s(13.0);
                if arrows {
                    c.chevron(right - s(4.0), mid, chevron_h, true, DARK);
                    right -= s(22.0);
                }
                // (Dark letters on the light band, semibold: thin ones looked grey.)
                let (label_f, value_f) = if picked { ((label_f.0, label_f.1, 600), (value_f.0, value_f.1, 600)) } else { (label_f, value_f) };
                let shown = c.fitted(&first_up(value), value_f, inner * 0.56);
                c.at_mid_right(right, mid, &shown, value_f, value_ink);
                let value_left = right - c.width(&shown, value_f);
                if arrows {
                    c.chevron(value_left - s(14.0), mid, chevron_h, false, DARK);
                }
                let label_room = (value_left - s(if arrows { 34.0 } else { 18.0 })) - (x0 + side);
                let label = c.fitted(label, label_f, label_room.max(s(60.0)));
                c.at_mid(x0 + side, mid, &label, label_f, ink);
            }
        }
    }
    // More above or below: a thin bar at the right as long as the part shown.
    if content > rows_h + 0.5 {
        let (bx0, bx1) = (x1 - s(9.0), x1 - s(5.0));
        c.rect(bx0, top, bx1, top + rows_h, WHITE, 0.10, true);
        let (t0, t1) = (top + rows_h * scroll / content, top + rows_h * (scroll + rows_h) / content);
        c.rect(bx0, t0, bx1, t1, WHITE, 0.55, true);
    }

    // The foot.
    let mut fy = top + rows_h + s(FOOT_GAP) + s(STEP) / 2.0;
    for l in &foot {
        let ink = if l.band {
            c.rect(band_x.0, fy - s(STEP) / 2.0, band_x.1, fy + s(STEP) / 2.0, BAND, 1.0, true);
            DARK
        } else {
            l.ink
        };
        let f = if l.band { (help_f.0, help_f.1, 600) } else { help_f };
        let text = c.fitted(&l.text, f, inner);
        c.at_mid(x0 + side, fy, &text, f, ink);
        fy += s(STEP);
    }
    if let Some(note) = strip {
        let sy = y1 - s(KEYS_H) - s(STRIP_H) - s(6.0);
        c.rect(x0, sy, x1, sy + s(STRIP_H), STRIP, 1.0, true);
        c.rect(x0, sy, x0 + s(5.0), sy + s(STRIP_H), AMBER, 1.0, true);
        let text = c.fitted(note, help_f, inner);
        c.at_mid(x0 + side, sy + s(STRIP_H) / 2.0, &text, help_f, AMBER);
    }
    let keys: Vec<(&str, Vec<&str>)> = match (v.ask_reset, v.choosing.is_some(), v.pad) {
        (false, false, false) if v.go => vec![("ESCOLHER", vec!["W", "S"]), ("IR", vec!["ENTER"]), ("FECHAR", vec!["F1"])],
        (false, false, true) if v.go => vec![("ESCOLHER", vec!["D-PAD"]), ("IR", vec!["A"]), ("FECHAR", vec!["B"])],
        (true, _, false) => vec![("SIM", vec!["ENTER"]), ("NÃO", vec!["ESC"])],
        (true, _, true) => vec![("SIM", vec!["A"]), ("NÃO", vec!["B"])],
        (false, true, false) => vec![("ESCOLHER", vec!["W", "S"]), ("USAR", vec!["ENTER"]), ("VOLTAR", vec!["ESC"])],
        (false, true, true) => vec![("ESCOLHER", vec!["D-PAD"]), ("USAR", vec!["A"]), ("VOLTAR", vec!["B"])],
        (false, false, false) => {
            vec![("ESCOLHER", vec!["W", "S"]), ("MUDAR", vec!["A", "D"]), ("PADRÃO", vec!["DEL"]), ("FECHAR", vec!["F1"])]
        }
        (false, false, true) => vec![("ESCOLHER", vec!["D-PAD"]), ("MUDAR", vec!["A"]), ("PADRÃO", vec!["X"]), ("FECHAR", vec!["B"])],
    };
    let key_mid = y1 - s(KEYS_H) / 2.0;
    let mut x = x0 + side;
    for (word, caps) in keys {
        c.at_mid(x, key_mid, word, key_f, WHITE);
        x += c.width(word, key_f) + s(7.0);
        for name in caps {
            x += c.cap(x, key_mid, name, cap_f, kt) + s(3.0);
        }
        x += s(13.0);
    }

    let rect = (x0 as u32, y0 as u32, x1 as u32, y1 as u32);
    Some((w, h, finish_in(c, rect)))
}

/// The picture as RGBA, clear outside `(x0, y0, x1, y1)`; inside it GDI's
/// letters (alpha left at 0) made solid.
fn finish_in(mut c: Canvas, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Vec<[u8; 4]> {
    let w = c.w.max(1) as u32;
    c.px()
        .chunks_exact(4)
        .enumerate()
        .map(|(i, p)| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }]
            } else {
                [0, 0, 0, 0]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Words, View};
    use super::*;

    fn row(label: &str, value: &str, values: &[&str], control: Control, pending: bool) -> Line {
        Line::Row {
            label: label.to_owned(),
            value: value.to_owned(),
            values: values.iter().map(|v| (*v).to_owned()).collect(),
            control,
            dim: false,
            pending,
        }
    }

    fn example(choosing: Option<usize>, ask_reset: bool, pad: bool) -> View {
        let lines = vec![
            Line::Heading("SAÍDA".into()),
            row("Console", "Xbox Series X", &["Xbox Series X", "Xbox Series S"], Control::Choice, true),
            row("Modo de janela", "tela cheia sem bordas", &["janela", "tela cheia sem bordas"], Control::Choice, false),
            row("Resolução", "1920 × 1080", &["padrão", "1280 × 720", "1920 × 1080", "2560 × 1440"], Control::Choice, false),
            row("Limite de quadros", "60", &["padrão", "30", "60"], Control::Choice, false),
            row("Intervalo de sincronização", "padrão", &["padrão", "0", "1", "2"], Control::Choice, false),
            Line::Heading("IMAGEM".into()),
            row("Gama", "padrão", &["padrão", "1", "2"], Control::Choice, false),
            row("Exposição", "ativado", &["desativado", "ativado"], Control::Switch(true), false),
            Line::Heading("IDIOMA".into()),
            row("Idioma", "Português (Brasil)", &["automático", "English", "Português (Brasil)"], Control::Choice, false),
            Line::Heading("MENU".into()),
            row("Transparência do menu", "0 %", &["0 %", "10 %"], Control::Choice, false),
            row("Tamanho do texto da interface", "Pequeno", &["Pequeno", "Médio"], Control::Choice, false),
            row("Reiniciar jogo", "Reiniciar agora", &["Reiniciar agora"], Control::Choice, false),
        ];
        View {
            chinese: false,
            title: String::new(),
            tabs: ["TELA", "QUADROS", "CONTROLES", "HUD E ESTATÍSTICAS", "MEMÓRIA", "QUALIDADE"].map(String::from).to_vec(),
            tab: 0,
            layout: super::super::ListLayout::new(&lines, 3, 0.0),
            lines,
            picked: 3,
            help_title: "RESOLUÇÃO".into(),
            help_text: "O tamanho da imagem que o jogo entrega à tela. Vale quando o jogo reiniciar.".into(),
            options: vec![("padrão".into(), false), ("1280 × 720".into(), false), ("1920 × 1080".into(), true), ("2560 × 1440".into(), false)],
            choosing,
            notes: vec!["Aplicado na próxima inicialização.".into()],
            foot_note: Some("Algumas mudanças valem quando o jogo reiniciar.".into()),
            pad,
            ask_reset,
            go: false,
            see: 0,
            text: 1.0,
            words: Words {
                options: "Opções".into(),
                buttons: [
                    ("REDEFINIR TUDO".into(), 'Y'),
                    ("RESTAURAR PADRÃO".into(), 'X'),
                    ("TROCAR ABA".into(), 'T'),
                    ("SELECIONAR".into(), 'A'),
                    ("VOLTAR".into(), 'B'),
                ],
                reset_title: "Restaurar as configurações padrão?".into(),
                reset_text: "As configurações desta aba voltarão aos valores padrão.".into(),
                yes: "SIM".into(),
                no: "NÃO".into(),
            },
        }
    }

    /// The Teleport tab, as the game shows it from the start of the story.
    fn teleport_example(pad: bool) -> View {
        let place = |label: &str, value: &str| row(label, value, &[value], Control::Choice, false);
        let mut v = example(None, false, pad);
        v.tabs = ["TELA", "TELEPORTE", "CONTROLES", "OVERLAY", "MEMÓRIA", "QUADROS", "QUALIDADE"].map(String::from).to_vec();
        v.tab = 1;
        v.go = true;
        v.lines = vec![
            Line::Heading("MAPA DO JOGO".into()),
            place("Ponto do mapa", "1,4 km"),
            Line::Heading("KEY LENTO".into()),
            place("Casa do Jason", "12 m"),
            place("Rua da casa", "56 m"),
            place("Rodovia", "352 m"),
            place("Ponte levadiça", "1,2 km"),
            Line::Heading("LOJAS E SERVIÇOS".into()),
            place("Perto da Armas Chuck's", "257 m"),
            place("Posto 247 e Marbles", "395 m"),
            place("Mercadinho Leonida", "915 m"),
            place("Oficina Coastal", "1,3 km"),
            Line::Heading("MEUS LUGARES".into()),
            place("Guardar onde estou", "Guardar"),
            Line::Heading("SALTO".into()),
            place("Subir 3 m", "Subir"),
        ];
        v.picked = 3;
        v.help_title = "CASA DO JASON".into();
        v.help_text = "Leva o personagem até lá.".into();
        v.options = Vec::new();
        v.notes = vec!["\tUse a pé e parado: o salto espera uns 2 s sem você se mexer e dá um passo antes. Dentro de carro não funciona.".into()];
        v.foot_note = Some("Pronto. Se o mapa estiver aberto, feche.".into());
        v
    }

    /// The F1 menu as Welcome to Vice has it now: the Teleport tab and the
    /// overlay's, here the overlay's (every other option is the launcher's).
    fn overlay_example(pad: bool) -> View {
        let mut v = example(None, false, pad);
        v.tabs = ["TELEPORTE", "OVERLAY"].map(String::from).to_vec();
        v.tab = 1;
        v.lines = vec![
            Line::Heading("OVERLAY DE DESEMPENHO".into()),
            row("Overlay agora", "Uma linha", &["desativado", "Uma linha", "Completo"], Control::Choice, false),
            row("Overlay ao iniciar (F3)", "desativado", &["desativado", "Uma linha", "Completo"], Control::Choice, false),
            row("Canto do overlay", "Superior esquerdo", &["Superior esquerdo", "Superior direito"], Control::Choice, false),
            row("Tamanho do overlay", "100%", &["90%", "100%", "110%"], Control::Choice, false),
            row("Fundo do overlay", "50%", &["0%", "50%", "100%"], Control::Choice, false),
            Line::Heading("OVERLAY EM UMA LINHA".into()),
            row("Tempo de quadro e 1% mínimo", "ativado", &["ativado", "desativado"], Control::Switch(true), false),
        ];
        v.picked = 1;
        v.help_title = "OVERLAY AGORA".into();
        v.help_text = "O overlay que aparece agora: desligado, uma linha ou completo. F3 troca.".into();
        v.options = vec![("desativado".into(), false), ("Uma linha".into(), true), ("Completo".into(), false)];
        v.notes = Vec::new();
        v.foot_note = None;
        v
    }

    /// The panel stands at the left, the rest of the output clear, at
    /// several outputs and in each state.
    #[test]
    fn the_panel_is_at_the_left() {
        for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)] {
            for v in [example(None, false, false), example(Some(2), false, true), example(None, true, false)] {
                let Some((pw, ph, px)) = paint(&v, w, h) else { return };
                assert_eq!((pw, ph, px.len()), (w, h, (w * h) as usize));
                let at = |x: u32, y: u32| px[(y * w + x) as usize];
                // Clear at the right and below the panel, solid inside it.
                assert_eq!(at(w - 2, h / 2)[3], 0);
                assert_eq!(at(w / 2 + w / 4, h - 2)[3], 0);
                let k = h as f32 / 1080.0;
                assert_eq!(at((60.0 * k) as u32, (70.0 * k) as u32)[3], 255);
            }
        }
    }

    /// The pictures, written where `WTV_MENU_PICTURES` says (nothing is
    /// written without it), as PPM over a grey picture.
    #[test]
    fn pictures() {
        let Some(dir) = std::env::var_os("WTV_MENU_PICTURES") else { return };
        for (name, v, (w, h)) in [
            ("f1-1080", example(None, false, false), (1920u32, 1080u32)),
            ("f1-lista", example(Some(2), false, false), (1920, 1080)),
            ("f1-padrao", example(None, true, true), (1920, 1080)),
            ("f1-1440", example(None, false, true), (2560, 1440)),
            ("f1-teleporte", teleport_example(true), (1920, 1080)),
            ("f1-overlay", overlay_example(false), (1920, 1080)),
        ] {
            let Some((w, h, px)) = paint(&v, w, h) else { return };
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for p in &px {
                let a = u32::from(p[3]);
                for (n, under) in [96u32, 110, 120].into_iter().enumerate() {
                    out.push(((u32::from(p[n]) * a + under * (255 - a)) / 255) as u8);
                }
            }
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).expect("written");
        }
    }
}
