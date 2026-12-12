//! Welcome to Vice's caderno de bordo (10/12), painted: the F1 panel at the right of the output. What it
//! lists and what a press does are `larp_hle::caderno`'s; this paints a [`Pagina`] in the colours of the
//! title's pause menu (slate, white, amber; the row picked on a light band), all straight.

use std::sync::{Arc, Mutex};

use super::painted::canvas::{Align, Canvas};

/// A line of the caderno.
#[derive(Clone, Debug, PartialEq)]
pub enum Linha {
    /// A heading over the lines under it.
    Secao(String),
    /// A figure: its name and its value (not chosen).
    Info(String, String),
    /// A row that can be chosen: its name and what is beside it (a distance), and whether it is the
    /// player's own (a mark: it can be deleted).
    Acao(String, String, bool),
}

/// What the caderno shows: its lines, the row chosen (an index into the lines), a word at its foot and
/// whether the keys shown are the controller's.
#[derive(Clone, Debug, Default)]
pub struct Pagina {
    pub linhas: Vec<Linha>,
    pub escolhida: usize,
    pub aviso: Option<String>,
    pub controle: bool,
}

const SLATE: [u8; 3] = [0x20, 0x20, 0x2c];
const WHITE: [u8; 3] = [0xf1, 0xf1, 0xf0];
const MIST: [u8; 3] = [178, 180, 196];
const FAINT: [u8; 3] = [120, 123, 140];
const AMBER: [u8; 3] = [0xec, 0xca, 0x64];
const BAND: [u8; 3] = [0xdc, 0xdc, 0xde];
const DARK: [u8; 3] = [0x20, 0x20, 0x2c];

// Measures at 1080 lines.
const PANEL_W: f32 = 500.0;
const MARGIN: f32 = 44.0;
const TOP: f32 = 64.0;
const PAD: f32 = 28.0;
const HEAD_H: f32 = 96.0;
const SECTION_H: f32 = 40.0;
const INFO_H: f32 = 30.0;
const ROW_H: f32 = 40.0;
/// The most the lines take before they scroll.
const LINES_MOST: f32 = 640.0;
const FOOT_H: f32 = 86.0;

fn height_of(l: &Linha) -> f32 {
    match l {
        Linha::Secao(_) => SECTION_H,
        Linha::Info(..) => INFO_H,
        Linha::Acao(..) => ROW_H,
    }
}

/// Shows `p` from the next present on (painted for the output's size when it is asked for).
pub fn mostrar(p: Pagina) {
    let painted: Mutex<Option<((u32, u32), Arc<(u32, u32, Vec<[u8; 4]>)>)>> = Mutex::new(None);
    super::show_painted(Arc::new(move |w, h| {
        let mut held = painted.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().is_none_or(|p| p.0 != (w, h)) {
            let c = pintar(&p, w, h)?;
            *held = Some(((w, h), Arc::new((c.w, c.h, super::painted::straight(&c.px)))));
        }
        let strip = &held.as_ref()?.1;
        Some((strip.0, strip.1, strip.2.clone()))
    }));
}

/// Shows it no more.
pub fn esconder() {
    super::hide();
}

/// The lines shown from where, for the row chosen to be in view.
fn first_shown(p: &Pagina) -> usize {
    let mut first = 0;
    loop {
        let used: f32 = p.linhas[first..=p.escolhida.min(p.linhas.len().saturating_sub(1))].iter().map(height_of).sum();
        if used <= LINES_MOST || first >= p.escolhida {
            // (A heading just over the row chosen comes into view with it.)
            if first > 0 && first == p.escolhida && matches!(p.linhas.get(first - 1), Some(Linha::Secao(_))) {
                return first - 1;
            }
            return first;
        }
        first += 1;
    }
}

fn pintar(p: &Pagina, w: u32, h: u32) -> Option<Canvas> {
    if w < 320 || h < 240 {
        return None;
    }
    let k = h as f32 / 1080.0;
    let first = first_shown(p);
    let mut lines_h = 0.0;
    let mut last = first;
    for l in &p.linhas[first..] {
        if lines_h + height_of(l) > LINES_MOST {
            break;
        }
        lines_h += height_of(l);
        last += 1;
    }
    let panel_h = HEAD_H + lines_h + FOOT_H;
    let panel_w = PANEL_W.min(w as f32 / k - 2.0 * MARGIN);
    let x0 = w as f32 / k - MARGIN - panel_w;
    let mut c = Canvas::new(w, h);
    c.k = k;
    let px = |v: f32| v * k;
    c.rect(px(x0), px(TOP), px(x0 + panel_w), px(TOP + panel_h), SLATE, 0.92);
    c.rect(px(x0), px(TOP), px(x0 + 5.0), px(TOP + panel_h), AMBER, 1.0);
    // The head.
    let left = x0 + PAD;
    let right = x0 + panel_w - PAD;
    c.text(px(left), px(TOP + 22.0), px(24.0), 700, WHITE, 1.0, Align::Left, larp_core::i18n::text("wtv.caderno.title"));
    c.text(px(left), px(TOP + 56.0), px(14.0), 400, MIST, 1.0, Align::Left, "Welcome to Vice");
    c.rect(px(left), px(TOP + HEAD_H - 8.0), px(right), px(TOP + HEAD_H - 7.0), MIST, 0.3);
    // The lines.
    let mut y = TOP + HEAD_H;
    let write_right = |c: &mut Canvas, y: f32, size: f32, weight: i32, color: [u8; 3], text: &str| {
        let tw = c.measure(px(size), weight, text) / k;
        c.text(px(right - tw), px(y), px(size), weight, color, 1.0, Align::Left, text);
    };
    for (i, l) in p.linhas.iter().enumerate().take(last).skip(first) {
        match l {
            Linha::Secao(t) => {
                c.text(px(left), px(y + 16.0), px(13.0), 600, AMBER, 1.0, Align::Left, &t.to_uppercase());
            }
            Linha::Info(name, value) => {
                c.text(px(left), px(y + 5.0), px(16.0), 400, MIST, 1.0, Align::Left, name);
                write_right(&mut c, y + 4.0, 17.0, 600, WHITE, value);
            }
            Linha::Acao(name, value, _) => {
                let chosen = i == p.escolhida;
                if chosen {
                    c.rect(px(left - 12.0), px(y + 2.0), px(right + 12.0), px(y + ROW_H - 2.0), BAND, 1.0);
                }
                let (ink, side) = if chosen { (DARK, DARK) } else { (WHITE, MIST) };
                c.text(px(left), px(y + 9.0), px(17.0), 400, ink, 1.0, Align::Left, name);
                if !value.is_empty() {
                    write_right(&mut c, y + 10.0, 15.0, 400, side, value);
                }
            }
        }
        y += height_of(l);
    }
    // The foot: a word, and the keys.
    let foot = TOP + HEAD_H + lines_h;
    c.rect(px(left), px(foot + 6.0), px(right), px(foot + 7.0), MIST, 0.3);
    if let Some(aviso) = &p.aviso {
        c.text(px(left), px(foot + 16.0), px(15.0), 400, AMBER, 1.0, Align::Left, aviso);
    }
    let removable = matches!(p.linhas.get(p.escolhida), Some(Linha::Acao(_, _, true)));
    let keys = larp_core::i18n::text(match (p.controle, removable) {
        (true, true) => "wtv.caderno.keys.pad_remove",
        (true, false) => "wtv.caderno.keys.pad",
        (false, true) => "wtv.caderno.keys.kb_remove",
        (false, false) => "wtv.caderno.keys.kb",
    });
    c.text(px(left), px(foot + 48.0), px(14.0), 400, FAINT, 1.0, Align::Left, keys);
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exemplo(escolhida: usize) -> Pagina {
        use larp_core::i18n::{format as tf, text as t};
        let s = |k: &str| t(k).to_owned();
        let pt = larp_core::i18n::language().starts_with("pt");
        let n = |v: &str| if pt { v.replace('.', ",") } else { v.to_owned() };
        let mut linhas = vec![
            Linha::Secao(s("wtv.caderno.section.game")),
            Linha::Info(s("wtv.caderno.fps"), "58  ·  1% 47".into()),
            Linha::Info(s("wtv.caderno.hitches"), tf("wtv.caderno.hitches.value", &[&4, &n("0.2"), &180])),
            Linha::Info(s("wtv.caderno.time"), format!("23 min  ·  {}", t("wtv.caderno.marks.one"))),
            Linha::Secao(s("wtv.caderno.section.mark")),
            Linha::Acao(s("wtv.caderno.mark"), s("wtv.caderno.mark.hint"), false),
            Linha::Secao(s("wtv.caderno.section.go")),
            Linha::Acao(s("wtv.caderno.map"), n("1.2 km"), false),
            Linha::Acao(tf("wtv.caderno.mark.name", &[&"21:43"]), "340 m".into(), true),
            Linha::Acao(s("wtv.caderno.lift"), s("wtv.caderno.lift.hint"), false),
            Linha::Secao(s("wtv.caderno.section.known")),
        ];
        for i in 0..17 {
            let name = larp_core::i18n::lookup(&format!("wtv.travel.known.{i:02}")).unwrap_or("?").to_owned();
            linhas.push(Linha::Acao(name, n(&format!("{:.1} km", 0.4 + i as f32 * 0.6)), false));
        }
        Pagina { linhas, escolhida, aviso: Some(s("wtv.caderno.marked")), controle: false }
    }

    #[test]
    fn the_row_chosen_is_in_view() {
        for e in [5, 8, 20, 26] {
            let p = exemplo(e);
            let first = first_shown(&p);
            let used: f32 = p.linhas[first..=e].iter().map(height_of).sum();
            assert!(first <= e && used <= LINES_MOST + SECTION_H, "{e}: {first} {used}");
        }
    }

    /// The caderno over a grey picture, written where `LARP_PANEL_PICTURES` says (nothing without it).
    #[test]
    fn pictures() {
        let Some(dir) = std::env::var_os("LARP_PANEL_PICTURES") else { return };
        larp_core::i18n::initialize(None);
        for (name, e) in [("caderno", 8), ("caderno-baixo", 24)] {
            let (w, h) = (1920u32, 1080u32);
            let c = pintar(&exemplo(e), w, h).expect("painted");
            let shown = super::super::painted::straight(&c.px);
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for (i, [r, g, b, a]) in shown.iter().enumerate() {
                let o = [60u8 + (i % 1920 / 30) as u8, 90, 110];
                let mix = |o: u8, c: u8| ((u32::from(c) * u32::from(*a) + u32::from(o) * (255 - u32::from(*a))) / 255) as u8;
                out.extend([mix(o[0], *r), mix(o[1], *g), mix(o[2], *b)]);
            }
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).expect("written");
        }
    }
}
