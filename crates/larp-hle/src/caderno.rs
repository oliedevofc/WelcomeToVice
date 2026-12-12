//! Welcome to Vice's caderno de bordo (10/12): the new F1 (and LB + RB + d-pad down on a controller), made
//! anew in place of the old menu. A panel at the right with this game's figures so far (from the
//! performance diary, `larp_gpu::diario`), "Marcar este lugar" (the place goes into the diary, which the
//! launcher shows, and into the player's places, `crate::travel`, to go back to) and the places to go to:
//! the map's point, the marks, back, 3 m up and the places known. While it is open the title gets no input.
//! The picture is `larp_gpu::overlay::caderno`'s.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use larp_gpu::overlay::caderno::{Linha, Pagina};

use crate::settings::{BACK, CONFIRM, DOWN, RESET, UP};
use crate::travel;

fn t(key: &str) -> String {
    larp_core::i18n::text(key).to_owned()
}

fn tf(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    larp_core::i18n::format(key, args)
}

/// A known place's name in the language shown.
fn known_name(i: usize) -> String {
    larp_core::i18n::lookup(&format!("wtv.travel.known.{i:02}")).map_or_else(|| travel::KNOWN[i].0.to_owned(), str::to_owned)
}

/// What a row does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fazer {
    Nada,
    Marcar,
    Mapa,
    Lugar(usize),
    Conhecido(usize),
    Antes,
    Subir,
}

struct Caderno {
    open: bool,
    /// The row chosen, among those that can be (an index into `fazer`).
    at: usize,
    held: u32,
    /// After closing: nothing goes to the title until all is let go.
    swallow: bool,
    aviso: Option<(String, Instant)>,
    /// A direction held: which, and when it moves again.
    repeat: Option<(u32, Instant)>,
    shown_at: Option<Instant>,
    controle: bool,
    places_read: bool,
}

static CADERNO: Mutex<Caderno> = Mutex::new(Caderno {
    open: false,
    at: 0,
    held: 0,
    swallow: false,
    aviso: None,
    repeat: None,
    shown_at: None,
    controle: false,
    places_read: false,
});

const REPEAT_AFTER: Duration = Duration::from_millis(380);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Shown anew this often while open (the figures and the distances move).
const REFRESH: Duration = Duration::from_secs(1);
const AVISO_FOR: Duration = Duration::from_secs(6);

fn caderno() -> std::sync::MutexGuard<'static, Caderno> {
    CADERNO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the caderno is open (the mouse is the caderno's then, not the title's).
pub fn open() -> bool {
    caderno().open
}

/// A word from another thread (a jump done), shown at once if the caderno is open.
pub fn say(text: &str) {
    let mut c = caderno();
    c.aviso = Some((text.to_owned(), Instant::now()));
    if c.open {
        show(&mut c);
    }
}

/// The caderno's share of a poll of the input: the actions `held` (the menu's bits), whether F1 or the
/// controller's chord is down (`toggle`), whether anything is pressed and whether the last press was on a
/// controller. True when the title is to get nothing from this poll.
pub fn input(held: u32, toggle: bool, anything: bool, pad: bool) -> bool {
    let mut c = caderno();
    if anything {
        c.controle = pad;
    }
    let toggle_bit = 0x8000_0000u32;
    let held = held | if toggle { toggle_bit } else { 0 };
    let pressed = held & !c.held;
    c.held = held;
    if pressed & toggle_bit != 0 {
        if c.open {
            close(&mut c);
        } else {
            c.open = true;
            c.swallow = false;
            c.repeat = None;
            if !c.places_read {
                c.places_read = true;
                if let Some(path) = crate::settings::file_path() {
                    travel::kept_in(&path);
                }
            }
            show(&mut c);
        }
        return true;
    }
    if !c.open {
        if c.swallow && anything {
            return true;
        }
        c.swallow = false;
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    let dirs = UP | DOWN;
    match c.repeat {
        _ if pressed & dirs != 0 => c.repeat = Some((pressed & dirs, now + REPEAT_AFTER)),
        Some((d, _)) if held & d == 0 => c.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            c.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(&mut c, act);
        if c.open {
            show(&mut c);
        }
    } else if c.shown_at.is_none_or(|t| now.duration_since(t) >= REFRESH) {
        show(&mut c);
    }
    true
}

fn close(c: &mut Caderno) {
    c.open = false;
    c.swallow = true;
    c.repeat = None;
    larp_gpu::overlay::caderno::esconder();
}

fn act_on(c: &mut Caderno, act: u32) {
    let (_, fazer) = page(c);
    let rows: Vec<Fazer> = fazer.iter().copied().filter(|f| *f != Fazer::Nada).collect();
    if rows.is_empty() {
        if act & BACK != 0 {
            close(c);
        }
        return;
    }
    if act & BACK != 0 {
        close(c);
        return;
    }
    if act & UP != 0 {
        c.at = (c.at + rows.len() - 1) % rows.len();
    }
    if act & DOWN != 0 {
        c.at = (c.at + 1) % rows.len();
    }
    c.at = c.at.min(rows.len() - 1);
    let row = rows[c.at];
    if act & RESET != 0 {
        if let Fazer::Lugar(i) = row {
            travel::clear(i);
            c.aviso = Some((larp_core::i18n::text("travel.say.cleared").to_owned(), Instant::now()));
        }
        return;
    }
    if act & CONFIRM == 0 {
        return;
    }
    let word = match row {
        Fazer::Nada => return,
        Fazer::Marcar => marcar(),
        Fazer::Mapa => travel::jump_map(),
        Fazer::Lugar(i) => match travel::slot(i) {
            Some(to) => travel::jump(to),
            None => return,
        },
        Fazer::Conhecido(i) => travel::jump(travel::KNOWN[i].1),
        Fazer::Antes => match travel::before() {
            Some(to) => travel::jump(to),
            None => larp_core::i18n::text("travel.say.no_jump").to_owned(),
        },
        Fazer::Subir => travel::lift(),
    };
    c.aviso = Some((word, Instant::now()));
}

/// The place marked: in the diary and, if there is room, among the player's places, named by the hour.
fn marcar() -> String {
    let here = travel::here();
    let n = larp_gpu::diario::marcar(here);
    if here.is_none() || travel::title().is_none() {
        return tf("wtv.caderno.marked.nowhere", &[&n]);
    }
    match travel::free() {
        Some(i) => {
            travel::keep(i);
            let (h, m) = hour_minute();
            travel::rename(i, &tf("wtv.caderno.mark.name", &[&format!("{h:02}:{m:02}")]));
            t("wtv.caderno.marked")
        }
        None => t("wtv.caderno.marked.full"),
    }
}

fn hour_minute() -> (u16, u16) {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: a plain structure the call fills in.
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wHour, t.wMinute)
}

/// A figure as the language writes it (a comma in Portuguese).
fn figure(v: f32, decimals: usize) -> String {
    let f = format!("{v:.decimals$}");
    if larp_core::i18n::language().starts_with("pt") { f.replace('.', ",") } else { f }
}

/// The lines as they stand, and what each does (`Nada` for those that cannot be chosen).
fn page(_c: &Caderno) -> (Vec<Linha>, Vec<Fazer>) {
    let mut linhas = Vec::new();
    let mut fazer = Vec::new();
    let mut push = |l: Linha, f: Fazer| {
        linhas.push(l);
        fazer.push(f);
    };
    let a = larp_gpu::diario::agora();
    push(Linha::Secao(t("wtv.caderno.section.game")), Fazer::Nada);
    if a.contando {
        let low = if a.fps_1 > 0.0 { format!("  ·  1% {}", figure(a.fps_1, 0)) } else { String::new() };
        push(Linha::Info(t("wtv.caderno.fps"), format!("{}{low}", figure(a.fps, 0))), Fazer::Nada);
        let engasgos = if a.engasgos == 0 {
            t("wtv.caderno.hitches.none")
        } else {
            tf("wtv.caderno.hitches.value", &[&a.engasgos, &figure(a.por_minuto, 1), &figure(a.maior_ms, 0)])
        };
        push(Linha::Info(t("wtv.caderno.hitches"), engasgos), Fazer::Nada);
    } else {
        push(Linha::Info(t("wtv.caderno.fps"), t("wtv.caderno.counting")), Fazer::Nada);
    }
    let min = a.segundos / 60;
    let tempo = if min >= 60 { format!("{}h{:02}", min / 60, min % 60) } else { format!("{min} min") };
    let marcas = match a.marcas {
        0 => String::new(),
        1 => format!("  ·  {}", t("wtv.caderno.marks.one")),
        n => format!("  ·  {}", tf("wtv.caderno.marks.many", &[&n])),
    };
    push(Linha::Info(t("wtv.caderno.time"), format!("{tempo}{marcas}")), Fazer::Nada);
    push(Linha::Secao(t("wtv.caderno.section.mark")), Fazer::Nada);
    push(Linha::Acao(t("wtv.caderno.mark"), t("wtv.caderno.mark.hint"), false), Fazer::Marcar);
    if travel::title().is_none() {
        push(Linha::Secao(t("wtv.caderno.section.go")), Fazer::Nada);
        push(Linha::Info(t("wtv.caderno.teleport"), t("wtv.caderno.teleport.none")), Fazer::Nada);
        return (linhas, fazer);
    }
    let here = travel::here();
    let far = |to| {
        let f = travel::far(here, to);
        if f.is_empty() { "—".to_owned() } else { f }
    };
    push(Linha::Secao(t("wtv.caderno.section.go")), Fazer::Nada);
    let map = travel::map_point().map_or_else(|| t("wtv.caderno.map.closed"), far);
    push(Linha::Acao(t("wtv.caderno.map"), map, false), Fazer::Mapa);
    for i in 0..travel::SLOTS {
        if let Some(to) = travel::slot(i) {
            push(Linha::Acao(travel::name(i), far(to), true), Fazer::Lugar(i));
        }
    }
    if let Some(to) = travel::before() {
        push(Linha::Acao(t("wtv.caderno.back"), far(to), false), Fazer::Antes);
    }
    push(Linha::Acao(t("wtv.caderno.lift"), t("wtv.caderno.lift.hint"), false), Fazer::Subir);
    push(Linha::Secao(t("wtv.caderno.section.known")), Fazer::Nada);
    for (i, (_, to)) in travel::KNOWN.iter().enumerate() {
        push(Linha::Acao(known_name(i), far(*to), false), Fazer::Conhecido(i));
    }
    (linhas, fazer)
}

fn show(c: &mut Caderno) {
    let (linhas, fazer) = page(c);
    let rows: Vec<usize> = fazer.iter().enumerate().filter(|(_, f)| **f != Fazer::Nada).map(|(i, _)| i).collect();
    c.at = c.at.min(rows.len().saturating_sub(1));
    let escolhida = rows.get(c.at).copied().unwrap_or(0);
    if c.aviso.as_ref().is_some_and(|(_, at)| at.elapsed() > AVISO_FOR) {
        c.aviso = None;
    }
    larp_gpu::overlay::caderno::mostrar(Pagina { linhas, escolhida, aviso: c.aviso.as_ref().map(|a| a.0.clone()), controle: c.controle });
    c.shown_at = Some(Instant::now());
}
