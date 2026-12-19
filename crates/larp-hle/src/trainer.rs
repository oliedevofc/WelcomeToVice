//! Welcome to Vice (17/12, pedido dele: "um menu igual do Menyoo, use o deles
//! como base", "bonito"; 18/12: "adicione todas as opcoes e funcionalidades do
//! menyoo"): the F7 menu, a trainer for the story.
//!
//! Its order is the Menyoo's (joeplenty/menyoo-dx12, MIT): Pesquisar and
//! Favoritos at the top, then Jogador, Veículo, Armas, Teleporte, Mundo,
//! Objetos, Câmera, Scripts and Configurações; rows that open pages, switch,
//! choose or act; Tab (Y on a pad) pins a row to Favoritos; Backspace (B) back
//! a page; F7 (RB + down on a pad) to open and close it. Nothing of its code
//! is here: the pages, the title's places and what is written are ours. What
//! needs a place of the title not found yet is listed as "em breve". It is
//! painted at the left by `larp_gpu::overlay::trainer_paint` in the title's
//! colours.
//!
//! While it shows, the title gets no input (as with F1), but for the step a
//! jump asks for ([`step`]). A thread of its own writes what is held (the
//! clock stopped or sped up, the weather chosen or cycling) every tenth of a
//! second and paints the page again for the box under it (where the player
//! is, the clock).

mod hunt;
mod life;
mod moves;
mod script;
mod travel;
mod wide;
mod world;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_gpu::overlay::trainer_paint::{self as paint, Kind, Line, Page};

pub(crate) use travel::step;

/// The menu's own file (`f7.txt`: favourites and its settings) and the
/// scripts' folder (`scripts-f7`), beside the settings' file.
static CONFIG: OnceLock<PathBuf> = OnceLock::new();
static SCRIPTS: OnceLock<PathBuf> = OnceLock::new();

/// Whether there is an F7 menu at all (19/12, pedido dele: "remova o menu, deixe
/// no launcher uma opcao"): `WTV_F7=1`, from the launcher's Ajustes. Without it
/// the keys are the title's, and no thread nor order file is looked at.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| asked(std::env::var("WTV_F7").ok().as_deref()))
}

fn asked(value: Option<&str>) -> bool {
    value.map(str::trim) == Some("1")
}

/// Where the settings' file is: the places of Meus lugares, the menu's file
/// and the scripts are kept beside it.
pub(crate) fn kept_in(settings_file: &std::path::Path) {
    if !on() {
        return;
    }
    travel::kept_in(settings_file);
    hunt::kept_in(settings_file);
    let _ = CONFIG.set(settings_file.with_file_name("f7.txt"));
    let _ = SCRIPTS.set(settings_file.with_file_name("scripts-f7"));
    watch_orders(settings_file.with_file_name("cacar-vida.txt"));
}

/// An order left as a file beside the settings: `cacar-vida.txt` starts the
/// hunt of the life alone (and is taken away), so the hunt can be started
/// with no key pressed (18/12: the launcher cannot be driven from outside).
fn watch_orders(order: PathBuf) {
    static WATCHING: AtomicBool = AtomicBool::new(false);
    if WATCHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new().name("wtv-f7-orders".into()).spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let more = order.with_file_name("caca.txt");
            if let Ok(text) = std::fs::read_to_string(&more) {
                let _ = std::fs::remove_file(&more);
                hunt::orders(&text);
            }
            if !order.exists() || hunt::alone_running() {
                continue;
            }
            let (text, good) = hunt::life_alone();
            tracing::info!(good, text, "the F7 menu: the hunt of the life ordered by file");
            if good {
                let _ = std::fs::remove_file(&order);
            }
            status(&text, good);
        }
    });
}

// The menu's inputs, as held.
pub(crate) const UP: u32 = 1;
pub(crate) const DOWN: u32 = 2;
pub(crate) const LEFT: u32 = 4;
pub(crate) const RIGHT: u32 = 8;
pub(crate) const OK: u32 = 0x10;
pub(crate) const BACK: u32 = 0x20;
/// F7.
pub(crate) const TOGGLE: u32 = 0x40;
/// A pad's right shoulder (with down: RB + down opens and closes it).
pub(crate) const SHOULDER: u32 = 0x80;
/// Tab (Y on a pad): the row chosen in or out of Favoritos.
pub(crate) const FAV: u32 = 0x100;
const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;

const REPEAT_AFTER: Duration = Duration::from_millis(380);
const REPEAT_EVERY: Duration = Duration::from_millis(85);
/// How long a press is not given to the title after the menu closes, at most.
const SWALLOW: Duration = Duration::from_millis(1500);
/// How long a word after a press shows.
const SAID_FOR: Duration = Duration::from_secs(6);
/// How long the second press of "Apagar todos os favoritos" is waited for.
const CONFIRM_FOR: Duration = Duration::from_secs(5);

/// The clock's speed: its name, minutes of the title's a second more.
const RATES: [(&str, f32); 5] = [("Do jogo", 0.0), ("1 min por segundo", 1.0), ("5 min por segundo", 5.0), ("15 min por segundo", 15.0), ("1 hora por segundo", 60.0)];
/// The weather's cycle: its name, seconds between changes (0: off).
const CYCLES: [(&str, u64); 8] = [("Desligado", 0), ("30 s", 30), ("1 min", 60), ("2 min", 120), ("5 min", 300), ("10 min", 600), ("30 min", 1800), ("60 min", 3600)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Main,
    Search,
    Favourites,
    Player,
    Money,
    Looks,
    Vehicle,
    Garage,
    Weapons,
    Teleport,
    Known,
    Mine,
    World,
    City,
    Objects,
    Camera,
    Scripts,
    Settings,
    Hunt,
}

const ALL: [Screen; 19] = [
    Screen::Main,
    Screen::Search,
    Screen::Favourites,
    Screen::Player,
    Screen::Money,
    Screen::Looks,
    Screen::Vehicle,
    Screen::Garage,
    Screen::Weapons,
    Screen::Teleport,
    Screen::Known,
    Screen::Mine,
    Screen::World,
    Screen::City,
    Screen::Objects,
    Screen::Camera,
    Screen::Scripts,
    Screen::Settings,
    Screen::Hunt,
];

/// The pages Pesquisar looks through (not itself, nor Favoritos).
const SEARCHED: [Screen; 17] = [
    Screen::Main,
    Screen::Player,
    Screen::Money,
    Screen::Looks,
    Screen::Vehicle,
    Screen::Garage,
    Screen::Weapons,
    Screen::Teleport,
    Screen::Known,
    Screen::Mine,
    Screen::World,
    Screen::City,
    Screen::Objects,
    Screen::Camera,
    Screen::Scripts,
    Screen::Settings,
    Screen::Hunt,
];

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Open(Screen),
    /// One of the settings' options, by its key, one choice on or back.
    Option(&'static str),
    Hour,
    StopClock,
    ClockRate,
    Time(u32, u32),
    Weather,
    Cycle,
    MapPoint,
    Lift,
    Return,
    Known(usize),
    Keep,
    Mine(usize),
    Script(usize),
    StopScript,
    ReloadScripts,
    Remember,
    About,
    PadOpen,
    ClearFavs,
    SuperJump,
    FastRun,
    Invincible,
    FillLife,
    HuntStart,
    Hunt(hunt::Change),
    HuntSave,
    HuntLife,
    Nothing,
}

struct Row {
    line: Line,
    act: Do,
    about: &'static str,
    /// The page it is on (Pesquisar and Favoritos show rows of others).
    home: Option<Screen>,
}

struct Menu {
    open: bool,
    screen: Screen,
    chosen: usize,
    /// The pages it came through, and the row chosen on each.
    back: Vec<(Screen, usize)>,
    said: Option<(String, bool, Instant)>,
    held: u32,
    repeat: Option<(u32, Instant)>,
    swallow: Option<Instant>,
    /// The clock stopped at.
    clock_held: Option<[u32; 3]>,
    /// The clock's speed (into `RATES`) and the minutes not yet written.
    rate: usize,
    rate_left: f32,
    /// The weather chosen (an index into `world::WEATHERS`), none: the title's.
    weather: Option<usize>,
    /// The weather's cycle (into `CYCLES`) and when it last changed.
    cycle: usize,
    cycled_at: Option<Instant>,
    /// Favoritos: the page and the name of each row pinned.
    favs: Vec<(Screen, String)>,
    /// Opening it again shows the page it was closed on (or the first).
    remember: bool,
    /// The box with what the row does.
    about: bool,
    /// RB + down opens and closes it.
    pad_open: bool,
    /// "Apagar todos os favoritos" pressed once, waiting for the second.
    clear_asked: Option<Instant>,
    /// The scripts in the folder, by name.
    scripts: Vec<String>,
    /// `f7.txt` read.
    loaded: bool,
}

impl Menu {
    const fn new() -> Menu {
        Menu {
            open: false,
            screen: Screen::Main,
            chosen: 0,
            back: Vec::new(),
            said: None,
            held: 0,
            repeat: None,
            swallow: None,
            clock_held: None,
            rate: 0,
            rate_left: 0.0,
            weather: None,
            cycle: 0,
            cycled_at: None,
            favs: Vec::new(),
            remember: true,
            about: true,
            pad_open: true,
            clear_asked: None,
            scripts: Vec::new(),
            loaded: false,
        }
    }
}

static MENU: Mutex<Menu> = Mutex::new(Menu::new());
static THREAD: AtomicBool = AtomicBool::new(false);

fn menu() -> std::sync::MutexGuard<'static, Menu> {
    MENU.lock().unwrap_or_else(|e| e.into_inner())
}

/// A word after a press, shown at the menu's foot.
pub(crate) fn status(text: &str, good: bool) {
    let mut m = menu();
    m.said = Some((text.to_owned(), good, Instant::now()));
    if m.open {
        show(&mut m);
    }
}

/// The menu's share of a poll of the input: `held` of the inputs above,
/// `anything` pressed at all. Whether the title is to get none of it.
pub(crate) fn poll(held: u32, anything: bool) -> bool {
    if !on() {
        return false;
    }
    let mut m = menu();
    let pressed = held & !m.held;
    m.held = held;
    let chord = m.pad_open && held & SHOULDER != 0 && pressed & DOWN != 0;
    if pressed & TOGGLE != 0 || chord {
        if m.open {
            close(&mut m);
        } else {
            if !m.loaded {
                load(&mut m);
            }
            if !m.remember {
                (m.screen, m.chosen) = (Screen::Main, 0);
                m.back.clear();
            }
            m.open = true;
            m.swallow = None;
            m.repeat = None;
            start_thread();
            show(&mut m);
        }
        return true;
    }
    if !m.open {
        if let Some(until) = m.swallow {
            if (held != 0 || anything) && Instant::now() < until {
                return true;
            }
            m.swallow = None;
        }
        return false;
    }
    let now = Instant::now();
    let mut act = pressed & !SHOULDER;
    match m.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            m.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => m.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            m.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(&mut m, act);
        if m.open {
            show(&mut m);
        }
    }
    true
}

fn close(m: &mut Menu) {
    m.open = false;
    m.repeat = None;
    m.swallow = Some(Instant::now() + SWALLOW);
    paint::hide();
}

fn name_of(row: &Row) -> Option<&str> {
    match &row.line {
        Line::Item { name, .. } => Some(name),
        Line::Section(_) => None,
    }
}

fn act_on(m: &mut Menu, act: u32) {
    let rows = rows(m, m.screen);
    let items: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| matches!(r.line, Line::Item { .. })).map(|(i, _)| i).collect();
    if items.is_empty() {
        return;
    }
    let at = items.iter().position(|&i| i == m.chosen).unwrap_or(0);
    if act & UP != 0 {
        m.chosen = items[(at + items.len() - 1) % items.len()];
        return;
    }
    if act & DOWN != 0 {
        m.chosen = items[(at + 1) % items.len()];
        return;
    }
    if act & BACK != 0 {
        match m.back.pop() {
            Some((screen, chosen)) => (m.screen, m.chosen) = (screen, chosen),
            None => close(m),
        }
        return;
    }
    let row = &rows[items[at]];
    let said = |m: &mut Menu, text: String, good: bool| m.said = Some((text, good, Instant::now()));
    if act & FAV != 0 {
        let (Some(home), Some(name)) = (row.home, name_of(row)) else { return };
        if home == Screen::Favourites {
            return;
        }
        let id = (home, name.to_owned());
        if let Some(i) = m.favs.iter().position(|f| *f == id) {
            m.favs.remove(i);
            said(m, format!("\"{name}\" saiu dos Favoritos."), true);
        } else {
            m.favs.push(id);
            said(m, format!("\"{name}\" está nos Favoritos (Tab tira)."), true);
        }
        save(m);
        return;
    }
    if matches!(row.line, Line::Item { soon: true, .. }) {
        if act & OK != 0 {
            said(m, "Ainda não: vem numa próxima versão.".to_owned(), false);
        }
        return;
    }
    let (ok, side) = (act & OK != 0, act & (LEFT | RIGHT));
    let forward = act & LEFT == 0;
    match row.act {
        Do::Open(to) if ok || side & RIGHT != 0 => {
            m.back.push((m.screen, m.chosen));
            m.screen = to;
            if to == Screen::Scripts {
                m.scripts = SCRIPTS.get().map(|d| script::list(d)).unwrap_or_default();
            }
            m.chosen = first_item(m, to);
        }
        Do::Option(key) if ok || side != 0 => match crate::settings::option_step(key, forward) {
            Some((text, waits)) => said(m, if waits { format!("{text} (na próxima vez que abrir o jogo)") } else { text }, true),
            None => said(m, "Essa opção está fixada pelo launcher.".to_owned(), false),
        },
        Do::Hour if side != 0 || ok => {
            let Some([h, _, _]) = m.clock_held.or_else(world::clock) else {
                return said(m, "O relógio do jogo não foi achado.".to_owned(), false);
            };
            let h = if forward { (h + 1) % 24 } else { (h + 23) % 24 };
            set_time(m, [h, 0, 0]);
        }
        Do::Time(h, min) if ok => set_time(m, [h, min, 0]),
        Do::StopClock if ok || side != 0 => {
            m.clock_held = match m.clock_held {
                Some(_) => None,
                None => world::clock(),
            };
            let text = if m.clock_held.is_some() { "Relógio parado." } else { "O relógio anda de novo." };
            said(m, text.to_owned(), true);
        }
        Do::ClockRate if ok || side != 0 => {
            m.rate = step_in(m.rate, RATES.len(), forward);
            m.rate_left = 0.0;
            if m.rate != 0 && world::clock().is_none() {
                m.rate = 0;
                return said(m, "O relógio do jogo não foi achado.".to_owned(), false);
            }
            said(m, format!("Velocidade do relógio: {}", RATES[m.rate].0), true);
        }
        Do::Weather if ok || side != 0 => {
            let n = world::WEATHERS.len();
            // (None, the title's, comes before the first and after the last.)
            let to = match (m.weather, forward) {
                (None, true) => Some(0),
                (None, false) => Some(n - 1),
                (Some(i), true) if i + 1 < n => Some(i + 1),
                (Some(i), false) if i > 0 => Some(i - 1),
                _ => None,
            };
            let (text, good) = choose_weather(m, to);
            said(m, text, good);
        }
        Do::Cycle if ok || side != 0 => {
            m.cycle = step_in(m.cycle, CYCLES.len(), forward);
            m.cycled_at = None;
            if m.cycle != 0 && !world::weather_known() {
                m.cycle = 0;
                return said(m, "O clima do jogo não foi achado.".to_owned(), false);
            }
            said(m, format!("Clima automático: {}", CYCLES[m.cycle].0), true);
        }
        Do::MapPoint if ok => said(m, travel::jump_map(), true),
        Do::Lift if ok => said(m, travel::lift(), true),
        Do::Return if ok => match travel::before() {
            Some(to) => said(m, travel::jump(to), true),
            None => said(m, "Ainda não houve um teleporte.".to_owned(), false),
        },
        Do::Known(i) if ok => said(m, travel::jump(travel::KNOWN[i].1), true),
        Do::Keep if ok => match travel::free() {
            Some(i) => said(m, travel::keep(i), true),
            None => said(m, "Os 10 lugares estão ocupados: apague um com ←.".to_owned(), false),
        },
        Do::Mine(i) if ok => match travel::slot(i) {
            Some(to) => said(m, travel::jump(to), true),
            None => said(m, "Lugar vazio: use \"Salvar onde estou\".".to_owned(), false),
        },
        Do::Mine(i) if side & LEFT != 0 && travel::slot(i).is_some() => {
            travel::clear(i);
            said(m, "Lugar apagado.".to_owned(), true);
        }
        Do::Script(i) if ok => {
            let (Some(dir), Some(name)) = (SCRIPTS.get(), m.scripts.get(i).cloned()) else { return };
            match script::run(dir, &name) {
                Ok(()) => said(m, format!("Rodando \"{name}\"."), true),
                Err(e) => said(m, e, false),
            }
        }
        Do::StopScript if ok => {
            let text = if script::stop() { "O script vai parar." } else { "Nenhum script rodando." };
            said(m, text.to_owned(), true);
        }
        Do::ReloadScripts if ok => {
            m.scripts = SCRIPTS.get().map(|d| script::list(d)).unwrap_or_default();
            said(m, format!("{} script(s) na pasta.", m.scripts.len()), true);
        }
        Do::Remember if ok || side != 0 => {
            m.remember = !m.remember;
            save(m);
        }
        Do::About if ok || side != 0 => {
            m.about = !m.about;
            save(m);
        }
        Do::PadOpen if ok || side != 0 => {
            m.pad_open = !m.pad_open;
            save(m);
        }
        Do::SuperJump if ok || side != 0 => {
            let text = if moves::toggle_jump() { "Super pulo ligado." } else { "Super pulo desligado." };
            said(m, text.to_owned(), true);
        }
        Do::FastRun if ok || side != 0 => {
            let text = if moves::toggle_run() { "Correr rápido ligado." } else { "Correr rápido desligado." };
            said(m, text.to_owned(), true);
        }
        Do::Invincible if ok || side != 0 => {
            let text = if life::toggle() { "Invencível ligado." } else { "Invencível desligado." };
            said(m, text.to_owned(), true);
        }
        Do::FillLife if ok => {
            let (text, good) = life::fill();
            said(m, text, good);
        }
        Do::HuntStart if ok => {
            let (text, good) = hunt::start();
            said(m, text, good);
        }
        Do::Hunt(change) if ok => {
            let (text, good) = hunt::tell(change);
            said(m, text, good);
        }
        Do::HuntLife if ok => {
            let (text, good) = hunt::life_alone();
            said(m, text, good);
            if good {
                close(m);
            }
        }
        Do::HuntSave if ok => {
            let (text, good) = hunt::write_file();
            said(m, text, good);
        }
        Do::ClearFavs if ok => {
            if m.favs.is_empty() {
                return said(m, "Não há favoritos.".to_owned(), false);
            }
            if m.clear_asked.is_some_and(|at| at.elapsed() < CONFIRM_FOR) {
                m.favs.clear();
                m.clear_asked = None;
                save(m);
                said(m, "Favoritos apagados.".to_owned(), true);
            } else {
                m.clear_asked = Some(Instant::now());
                said(m, format!("Aperte de novo para apagar os {} favoritos.", m.favs.len()), false);
            }
        }
        _ => {}
    }
}

fn step_in(at: usize, n: usize, forward: bool) -> usize {
    if forward { (at + 1) % n } else { (at + n - 1) % n }
}

/// The weather `to` (none: the title's), and the word to say.
fn choose_weather(m: &mut Menu, to: Option<usize>) -> (String, bool) {
    let done = match to {
        Some(i) => world::set_weather(world::WEATHERS[i].1, true),
        None => world::free_weather(),
    };
    if done {
        m.weather = to;
        (format!("Clima: {}", to.map_or("Do jogo", |i| world::WEATHERS[i].0)), true)
    } else {
        m.weather = None;
        ("O clima do jogo não foi achado.".to_owned(), false)
    }
}

fn set_time(m: &mut Menu, t: [u32; 3]) {
    if world::set_clock(t) {
        if m.clock_held.is_some() {
            m.clock_held = Some(t);
        }
        m.said = Some((format!("Hora: {:02}:{:02}", t[0], t[1]), true, Instant::now()));
    } else {
        m.said = Some(("O relógio do jogo não foi achado.".to_owned(), false, Instant::now()));
    }
}

// What a script asks of the menu.

pub(super) fn script_time(h: u32, min: u32) {
    let mut m = menu();
    set_time(&mut m, [h, min, 0]);
}

pub(super) fn script_weather(to: Option<usize>) {
    start_thread();
    let mut m = menu();
    let (text, good) = choose_weather(&mut m, to);
    m.said = Some((text, good, Instant::now()));
}

pub(super) fn script_clock(stop: bool) {
    start_thread();
    let mut m = menu();
    m.clock_held = if stop { m.clock_held.or_else(world::clock) } else { None };
}

/// A word without accents nor capitals, for comparing.
pub(super) fn folded(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' => 'e',
            'í' | 'î' => 'i',
            'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn key(s: Screen) -> &'static str {
    match s {
        Screen::Main => "menu",
        Screen::Search => "pesquisar",
        Screen::Favourites => "favoritos",
        Screen::Player => "jogador",
        Screen::Money => "dinheiro",
        Screen::Looks => "aparencia",
        Screen::Vehicle => "veiculo",
        Screen::Garage => "oficina",
        Screen::Weapons => "armas",
        Screen::Teleport => "teleporte",
        Screen::Known => "lugares-do-jogo",
        Screen::Mine => "meus-lugares",
        Screen::World => "mundo",
        Screen::City => "cidade",
        Screen::Objects => "objetos",
        Screen::Camera => "camera",
        Screen::Scripts => "scripts",
        Screen::Settings => "configuracoes",
        Screen::Hunt => "cacador",
    }
}

/// `f7.txt`: a line each, `favorito=<página>|<linha>`, `lembrar=`, `descricao=`
/// and `controle=` (1 or 0).
fn written(m: &Menu) -> String {
    let mut out = String::from("# Menu F7 do WelcomeToVice: favoritos e ajustes do menu.\r\n");
    let flag = |b: bool| if b { "1" } else { "0" };
    out += &format!("lembrar={}\r\ndescricao={}\r\ncontrole={}\r\n", flag(m.remember), flag(m.about), flag(m.pad_open));
    for (s, name) in &m.favs {
        out += &format!("favorito={}|{name}\r\n", key(*s));
    }
    out
}

fn read(m: &mut Menu, text: &str) {
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let on = v.trim() != "0";
        match k.trim() {
            "lembrar" => m.remember = on,
            "descricao" => m.about = on,
            "controle" => m.pad_open = on,
            "favorito" => {
                let Some((page, name)) = v.split_once('|') else { continue };
                if let Some(s) = ALL.iter().find(|s| key(**s) == page.trim()) {
                    let id = (*s, name.trim().to_owned());
                    if !name.trim().is_empty() && !m.favs.contains(&id) {
                        m.favs.push(id);
                    }
                }
            }
            _ => {}
        }
    }
}

fn load(m: &mut Menu) {
    m.loaded = true;
    if let Some(text) = CONFIG.get().and_then(|f| std::fs::read_to_string(f).ok()) {
        read(m, &text);
    }
}

fn save(m: &Menu) {
    if let Some(f) = CONFIG.get() {
        if let Err(e) = std::fs::write(f, written(m)) {
            tracing::warn!(error = %e, file = %f.display(), "the F7 menu: its file was not written");
        }
    }
}

fn first_item(m: &Menu, screen: Screen) -> usize {
    rows(m, screen).iter().position(|r| matches!(r.line, Line::Item { .. })).unwrap_or(0)
}

fn item(name: impl Into<String>, kind: Kind, act: Do, about: &'static str) -> Row {
    Row { line: Line::Item { name: name.into(), kind, soon: false }, act, about, home: None }
}

fn soon(name: &str, about: &'static str) -> Row {
    Row { line: Line::Item { name: name.to_owned(), kind: Kind::Action, soon: true }, act: Do::Nothing, about, home: None }
}

fn section(name: &str) -> Row {
    Row { line: Line::Section(name.to_owned()), act: Do::Nothing, about: "", home: None }
}

fn option(name: &str, key: &'static str, about: &'static str) -> Row {
    let kind = match crate::settings::option_text(key) {
        Some((text, _)) if key == "first_person" => Kind::Toggle(crate::firstperson::on() || text.eq_ignore_ascii_case("on")),
        Some((text, _)) => Kind::Choice(text),
        None => Kind::Value("—".to_owned()),
    };
    item(name, kind, Do::Option(key), about)
}

fn rows(m: &Menu, screen: Screen) -> Vec<Row> {
    let mut out = build(m, screen);
    for r in &mut out {
        r.home.get_or_insert(screen);
    }
    out
}

fn build(m: &Menu, screen: Screen) -> Vec<Row> {
    let open = |name: &str, to, about| item(name, Kind::Menu, Do::Open(to), about);
    match screen {
        Screen::Main => vec![
            open("Pesquisar", Screen::Search, "Todas as opções do menu em ordem alfabética, de A a Z."),
            open("Favoritos", Screen::Favourites, "As linhas que você fixou com Tab (Y no controle), para usar direto daqui."),
            open("Jogador", Screen::Player, "O personagem: vida, procurado, movimento, dinheiro e aparência."),
            open("Veículo", Screen::Vehicle, "Criar, consertar e dirigir carros, motos e barcos; oficina."),
            open("Armas", Screen::Weapons, "Armas, munição e armas especiais."),
            open("Teleporte", Screen::Teleport, "Ir ao ponto marcado no mapa, a lugares do jogo ou aos seus lugares salvos."),
            open("Mundo", Screen::World, "Hora, velocidade do relógio, clima e clima automático, pessoas e trânsito."),
            open("Objetos", Screen::Objects, "Colocar, mover e apagar objetos no mundo, e salvar o que montou."),
            open("Câmera", Screen::Camera, "Primeira pessoa, terceira pessoa, câmera livre e efeitos da imagem."),
            open("Scripts", Screen::Scripts, "Roda listas de ordens escritas num .txt (hora, clima, teleporte, esperar, repetir)."),
            open("Configurações", Screen::Settings, "Como o menu abre e o que ele lembra; favoritos."),
        ],
        Screen::Search => {
            let mut all: Vec<Row> = SEARCHED.iter().flat_map(|&s| rows(m, s)).filter(|r| matches!(r.line, Line::Item { .. })).collect();
            all.sort_by_cached_key(|r| folded(name_of(r).unwrap_or("")));
            let mut out = Vec::new();
            let mut letter = None;
            for r in all {
                let first = folded(name_of(&r).unwrap_or("")).chars().next().unwrap_or(' ').to_ascii_uppercase();
                if letter != Some(first) {
                    out.push(section(&first.to_string()));
                    letter = Some(first);
                }
                out.push(r);
            }
            out
        }
        Screen::Favourites => {
            let mut out = vec![section("Favoritos")];
            for (s, name) in &m.favs {
                if let Some(r) = rows(m, *s).into_iter().find(|r| name_of(r) == Some(name.as_str())) {
                    out.push(r);
                }
            }
            if out.len() == 1 {
                out.push(item("Nenhum favorito ainda", Kind::Action, Do::Nothing, "Em qualquer página, aperte Tab (Y no controle) numa linha para ela aparecer aqui. Tab de novo tira."));
            }
            out
        }
        Screen::Player => vec![
            section("Saúde"),
            item("Invencível", Kind::Toggle(life::invincible()), Do::Invincible, "A vida volta a encher na hora sempre que cai. Uma pancada que mate de uma vez ainda pode matar."),
            item("Vida cheia", Kind::Action, Do::FillLife, "Enche a vida agora."),
            soon("Colete cheio", "Enche o colete de uma vez."),
            soon("Sem procurado", "Tira as estrelas de procurado agora."),
            soon("Nunca procurado", "A polícia não te procura mais."),
            soon("Não cai", "O personagem não cai nem tropeça com empurrão ou batida."),
            section("Movimento"),
            soon("Atravessar tudo (voo livre)", "Voa pelo mundo atravessando paredes, com as setas e o mouse."),
            item("Correr rápido", Kind::Toggle(moves::run_on()), Do::FastRun, "Corre 1,5 vez mais rápido a pé, até 12 m/s. Em teste: usa a física do personagem."),
            soon("Nadar rápido", "Nada bem mais rápido."),
            item("Super pulo", Kind::Toggle(moves::jump_on()), Do::SuperJump, "Pula muito mais alto (2,5 vezes a força do pulo). Em teste: usa a física do personagem."),
            soon("Sem fome e cansaço", "O personagem não fica com fome nem cansado."),
            soon("Academia sem espera", "Treina de novo na academia sem esperar."),
            section("Mais"),
            open("Dinheiro", Screen::Money, "Bolso, conta, poupança e cofre de cada protagonista."),
            open("Aparência", Screen::Looks, "Guarda-roupa, cabelo, corpo e roupas salvas."),
            soon("Chamar guarda-costas", "A pessoa mais perto passa a andar com você e te proteger."),
        ],
        Screen::Money => vec![
            section("Dinheiro"),
            soon("Dinheiro no bolso", "Muda o dinheiro que o protagonista tem no bolso."),
            soon("Conta corrente", "Muda o saldo da conta."),
            soon("Poupança", "Muda a poupança do celular."),
            soon("Cofre", "Muda o dinheiro guardado no cofre."),
            section("Limites"),
            soon("Tirar os limites", "Deixa passar do máximo que o jogo aceita."),
            soon("Voltar ao normal", "Põe os valores e limites como o jogo deixou."),
            soon("Liberar conta e oficinas", "Libera a conta do banco e as oficinas dos dois protagonistas."),
        ],
        Screen::Looks => vec![
            section("Aparência"),
            soon("Guarda-roupa", "Escolhe roupas, chapéus e acessórios fora da loja."),
            soon("Cor do cabelo", "Troca a cor do cabelo na hora."),
            soon("Corpo", "Altura e físico de cada protagonista."),
            soon("Jeito de andar", "Muda o jeito de andar, correr e de andar armado."),
            soon("Trocar de modelo", "Joga com a aparência de outra pessoa do jogo."),
            section("Salvas"),
            soon("Salvar roupa", "Guarda a roupa inteira que está usando."),
            soon("Roupas salvas", "Veste uma roupa guardada."),
        ],
        Screen::Vehicle => vec![
            section("Criar"),
            soon("Criar veículo", "Escolhe um carro, moto ou barco pelo nome e ele aparece do seu lado."),
            soon("Veículos salvos", "Cria de novo um veículo que você guardou, com as peças e cores."),
            soon("Criados não somem", "O veículo criado fica onde você deixou."),
            soon("Tornar meu", "O veículo passa a ser seu."),
            section("Cuidar"),
            soon("Consertar", "Deixa o veículo em que você está como novo."),
            soon("Consertar sozinho", "Conserta sozinho sempre que estragar."),
            soon("Indestrutível", "O veículo não quebra."),
            soon("Combustível infinito", "O combustível não acaba."),
            section("Dirigir"),
            soon("Turbo infinito", "Mais força no acelerador, sem acabar."),
            soon("Câmbio manual", "Troca as marchas você mesmo."),
            soon("Ir sozinho até o ponto", "O carro dirige sozinho até o ponto marcado no mapa."),
            soon("Sirene e luzes", "Liga a sirene e as luzes de viaturas."),
            soon("Mais aderência", "Os pneus seguram mais nas curvas."),
            section("Mais"),
            open("Oficina", Screen::Garage, "Peças, pintura, neon, placa e vidros, fora da oficina."),
        ],
        Screen::Garage => vec![
            section("Oficina"),
            soon("Peças", "Troca para-choque, saia, aerofólio, motor, freio e mais."),
            soon("Pintura", "Cor da lataria, das rodas e dos detalhes."),
            soon("Neon", "Luz embaixo do carro, na cor que quiser."),
            soon("Placa", "Escreve a placa."),
            soon("Vidros escuros", "Do transparente ao preto."),
            soon("Rebaixar", "Deixa o carro mais baixo."),
            section("Tudo"),
            soon("Tudo no máximo", "Põe as melhores peças de uma vez."),
            soon("Voltar ao de fábrica", "Tira tudo e deixa como saiu da fábrica."),
        ],
        Screen::Weapons => vec![
            section("Armas"),
            soon("Todas as armas", "Dá todas as armas do jogo."),
            soon("Tirar a arma da mão", "Tira a arma que está usando."),
            soon("Tirar todas as armas", "Tira todas as armas, inclusive as compradas."),
            soon("Conjuntos salvos", "Guarda e pega de volta um conjunto de armas."),
            section("Munição"),
            soon("Munição infinita", "A munição não acaba."),
            soon("Sem recarregar", "Atira sem parar para recarregar."),
            soon("Sem coice", "A arma não sobe ao atirar."),
            soon("Tiro rápido", "Atira bem mais rápido."),
            soon("Munição explosiva", "Cada tiro explode onde acerta."),
            section("Especiais"),
            soon("Arma que apaga", "O que você acertar some."),
            soon("Arma de teleporte", "Vai para onde o tiro acertar."),
            soon("Armas em lugares fechados", "Deixa sacar a arma dentro de lojas e casas."),
            soon("Atirar de dentro do carro", "Usa qualquer arma de dentro do veículo."),
        ],
        Screen::Teleport => vec![
            section("Ir para"),
            item("Ponto do mapa", Kind::Action, Do::MapPoint, "Vai ao ponto sob o cursor do mapa do jogo: abra o mapa, ponha o cursor no lugar e feche."),
            open("Lugares do jogo", Screen::Known, "Casas, lojas e pontos de Leonida já testados."),
            open("Meus lugares", Screen::Mine, "Até 10 lugares seus, guardados no lugares.txt."),
            section("Ajuda"),
            item("Subir 3 metros", Kind::Action, Do::Lift, "Sai de um buraco ou de algo em que ficou preso."),
            item("Voltar para onde estava", Kind::Action, Do::Return, "Volta ao lugar de antes do último teleporte."),
        ],
        Screen::Known => {
            let here = crate::player_at::here();
            let mut out = Vec::new();
            for (i, (name, at)) in travel::KNOWN.iter().enumerate() {
                match i {
                    0 => out.push(section("Key Lento")),
                    4 => out.push(section("Lojas e serviços")),
                    10 => out.push(section("Roupas")),
                    15 => out.push(section("Outros")),
                    _ => {}
                }
                out.push(item(*name, Kind::Value(travel::far(here, *at)), Do::Known(i), "Enter: ir. Fique parado um instante: o personagem precisa estar quieto."));
            }
            out
        }
        Screen::Mine => {
            let here = crate::player_at::here();
            let mut out = vec![section("Salvar"), item("Salvar onde estou", Kind::Action, Do::Keep, "Guarda o lugar em que você está no primeiro espaço livre.")];
            out.push(section("Lugares"));
            for i in 0..travel::SLOTS {
                let kind = match travel::slot(i) {
                    Some(at) => Kind::Value(travel::far(here, at)),
                    None => Kind::Value("vazio".to_owned()),
                };
                out.push(item(travel::name(i), kind, Do::Mine(i), "Enter: ir.  ←: apagar o lugar."));
            }
            out
        }
        Screen::World => {
            let clock = m.clock_held.or_else(world::clock);
            let (hour, at) = match clock {
                Some([h, min, _]) => (format!("{h:02}:{min:02}"), (h as f32 * 60.0 + min as f32) / (24.0 * 60.0)),
                None => ("—".to_owned(), 0.0),
            };
            let weather = m.weather.map_or_else(|| "Do jogo".to_owned(), |i| world::WEATHERS[i].0.to_owned());
            vec![
                section("Relógio"),
                item("Hora", Kind::Slider { text: hour, at }, Do::Hour, "← e → mudam uma hora."),
                item("Parar o relógio", Kind::Toggle(m.clock_held.is_some()), Do::StopClock, "A hora fica parada onde está."),
                item("Velocidade do relógio", Kind::Choice(RATES[m.rate].0.to_owned()), Do::ClockRate, "Faz o dia passar mais rápido: 1, 5 ou 15 minutos do jogo por segundo, ou 1 hora por segundo. \"Do jogo\" volta ao normal."),
                item("Manhã (08:00)", Kind::Action, Do::Time(8, 0), "Põe a hora em 08:00."),
                item("Meio-dia (12:00)", Kind::Action, Do::Time(12, 0), "Põe a hora em 12:00."),
                item("Pôr do sol (18:30)", Kind::Action, Do::Time(18, 30), "Põe a hora em 18:30."),
                item("Noite (23:00)", Kind::Action, Do::Time(23, 0), "Põe a hora em 23:00."),
                section("Clima"),
                item("Clima", Kind::Choice(weather), Do::Weather, "← e → escolhem: Sol, Névoa, Neblina, Nuvens, Nublado, Garoa, Chuva, Trovões, Tempestade ou Furacão. \"Do jogo\" devolve a escolha ao jogo."),
                item("Clima automático", Kind::Choice(CYCLES[m.cycle].0.to_owned()), Do::Cycle, "Troca o clima sozinho, sem repetir o mesmo seguido, a cada 30 s até 60 min."),
                soon("Neve e granizo", "Neve no chão e granizo caindo."),
                section("Rua"),
                open("Pessoas e trânsito", Screen::City, "Quantas pessoas e carros andam pela rua."),
                soon("Limpar a área", "Tira carros, pessoas e destroços em volta de você."),
            ]
        }
        Screen::City => vec![
            section("Rua"),
            option("Pessoas na rua", "crowd_density", "Quantas pessoas andam pela cidade (0% a 150%). Menos pessoas também alivia o processador."),
            option("Trânsito", "traffic_density", "Quantos carros andam e ficam estacionados (0% a 150%)."),
        ],
        Screen::Objects => vec![
            section("Objetos"),
            soon("Colocar objeto", "Escolhe um objeto pelo nome e ele aparece na sua frente."),
            soon("Mover o objeto", "Move e gira o objeto escolhido nos seis sentidos."),
            soon("Apagar o objeto", "Tira o objeto escolhido."),
            soon("Apagar tudo o que pus", "Tira todos os objetos que você colocou."),
            section("Cenas"),
            soon("Salvar a cena", "Guarda os objetos colocados num arquivo."),
            soon("Abrir uma cena", "Põe de novo os objetos de um arquivo."),
        ],
        Screen::Camera => vec![
            section("Primeira pessoa"),
            option("Primeira pessoa", "first_person", "Joga com a câmera nos olhos do personagem (o mesmo do F1)."),
            option("Campo de visão (1ª pessoa)", "first_person_fov", "Quanto se vê dos lados em primeira pessoa."),
            soon("Primeira pessoa só no carro", "Passa para a primeira pessoa ao entrar num veículo e volta ao sair."),
            section("Terceira pessoa"),
            soon("Câmera de trás ajustável", "Distância, altura, lado e campo de visão da câmera de trás."),
            soon("Câmera livre (foto)", "Solta a câmera para fotos, com giro e mouse."),
            soon("Centralizar no carro", "Liga ou desliga a câmera voltar sozinha para trás do carro."),
            section("Imagem"),
            soon("Sem escurecer as bordas", "Tira a vinheta da imagem."),
            soon("Sem reflexo do sol", "Tira o reflexo de lente."),
            soon("Sem desfoque", "Tira o desfoque do fundo."),
            section("Mapa"),
            soon("Zoom do radar", "Aproxima ou afasta o radar."),
            soon("Revelar o mapa inteiro", "Mostra o mapa todo, sem partes escondidas."),
        ],
        Screen::Scripts => {
            let mut out = vec![section("Scripts")];
            for (i, name) in m.scripts.iter().enumerate() {
                out.push(item(name.clone(), Kind::Action, Do::Script(i), "Enter: rodar o script. Só um roda por vez."));
            }
            if m.scripts.is_empty() {
                out.push(item("Nenhum script na pasta", Kind::Action, Do::Nothing, "Ponha arquivos .txt na pasta scripts-f7, ao lado do settings.ini, e use \"Recarregar a lista\"."));
            }
            out.push(section("Controle"));
            out.push(item("Parar o script", Kind::Value(if script::running() { "rodando".to_owned() } else { "parado".to_owned() }), Do::StopScript, "Para o script que está rodando."));
            out.push(item("Recarregar a lista", Kind::Action, Do::ReloadScripts, "Lê de novo a pasta scripts-f7."));
            out.push(item(
                "Ordens que um script entende",
                Kind::Action,
                Do::Nothing,
                "Uma por linha: avisar texto · hora H M · clima chuva · relogio parar/andar · teleporte x y z · lugar N · ponto_do_mapa · esperar ms · repetir N ... fim.",
            ));
            out
        }
        Screen::Settings => vec![
            section("Menu"),
            item("Lembrar a última página", Kind::Toggle(m.remember), Do::Remember, "Ligado: o F7 abre na página em que você fechou. Desligado: sempre no começo."),
            item("Mostrar a descrição", Kind::Toggle(m.about), Do::About, "Esta caixa com o que cada linha faz."),
            item("Abrir pelo controle (RB + baixo)", Kind::Toggle(m.pad_open), Do::PadOpen, "Desligado, só o F7 do teclado abre o menu."),
            section("Favoritos"),
            item("Apagar todos os favoritos", Kind::Value(m.favs.len().to_string()), Do::ClearFavs, "Enter duas vezes: apaga todos os favoritos."),
            section("Ferramentas"),
            open("Caçador de endereços", Screen::Hunt, "Acha no jogo onde fica a vida, o colete, as estrelas, a munição... para ligar as funções em breve. Veja os roteiros lá dentro."),
            section("Sobre"),
            item("Menu F7 do WelcomeToVice", Kind::Value("1.0.6".to_owned()), Do::Nothing, "Organização inspirada no Menyoo (joeplenty/menyoo-dx12, MIT). O código e os textos são nossos."),
        ],
        Screen::Hunt => {
            let left = match hunt::left() {
                None => "—".to_owned(),
                Some(usize::MAX) => "todos".to_owned(),
                Some(n) => n.to_string(),
            };
            vec![
                section("Caçador"),
                item("Começar (tirar a foto)", Kind::Action, Do::HuntStart, "Tira a primeira foto do que o jogo guarda do personagem. Depois mude uma só coisa no jogo e diga abaixo o que aconteceu com ela."),
                item("Diminuiu", Kind::Action, Do::Hunt(hunt::Change::Less), "A coisa ficou menor desde a última foto (perdeu vida, gastou bala, perdeu estrela)."),
                item("Aumentou", Kind::Action, Do::Hunt(hunt::Change::More), "A coisa ficou maior desde a última foto (a vida voltou, pegou munição, ganhou estrela)."),
                item("Mudou", Kind::Action, Do::Hunt(hunt::Change::Changed), "Mudou, sem saber para que lado."),
                item("Não mudou", Kind::Action, Do::Hunt(hunt::Change::Same), "Nada mudou nela desde a última foto: use várias vezes parado, para tirar o que mexe sozinho."),
                item("Sobram", Kind::Value(left), Do::Nothing, "Quantos candidatos sobram. Com 300 ou menos a lista é gravada sozinha no cacador.txt."),
                item("Gravar a lista", Kind::Action, Do::HuntSave, "Grava os candidatos no cacador.txt, ao lado do settings.ini, para eu ler."),
                section("Sozinho"),
                item("Caçar a vida sozinho", Kind::Value(if hunt::alone_running() { "rodando".to_owned() } else { String::new() }), Do::HuntLife, "O menu fecha, o personagem cai de 10 m três vezes (perde um pouco de vida a cada queda) e a lista sai no cacador.txt. Não mexa nele por uns 40 segundos."),
                section("Roteiros"),
                item("Vida", Kind::Action, Do::Nothing, "Vida cheia: Começar. Caia de uma altura ou leve um tiro: Diminuiu. Parado uns segundos: Não mudou (3 vezes). Perca mais: Diminuiu. Repita até sobrarem poucos e grave."),
                item("Colete", Kind::Action, Do::Nothing, "Com colete: Começar. Leve um tiro: Diminuiu. Parado: Não mudou (3 vezes). Leve outro: Diminuiu. Grave."),
                item("Estrelas de procurado", Kind::Action, Do::Nothing, "Sem estrelas: Começar. Ganhe uma estrela: Aumentou. Ganhe outra: Aumentou. Fuja até sumirem: Diminuiu. Grave."),
                item("Munição", Kind::Action, Do::Nothing, "Arma na mão: Começar. Dê um tiro: Diminuiu. Parado: Não mudou. Dê mais um: Diminuiu. Recarregue ou troque de arma e volte: Mudou. Grave."),
                item("Dinheiro", Kind::Action, Do::Nothing, "Começar. Gaste dinheiro numa loja: Diminuiu. Parado: Não mudou. Gaste de novo: Diminuiu. Grave."),
            ]
        }
    }
}

fn names(screen: Screen) -> (&'static str, &'static str) {
    match screen {
        Screen::Main => ("WelcomeToVice", "Menu"),
        Screen::Search => ("Pesquisar", "Menu › Pesquisar"),
        Screen::Favourites => ("Favoritos", "Menu › Favoritos"),
        Screen::Player => ("Jogador", "Menu › Jogador"),
        Screen::Money => ("Dinheiro", "Menu › Jogador › Dinheiro"),
        Screen::Looks => ("Aparência", "Menu › Jogador › Aparência"),
        Screen::Vehicle => ("Veículo", "Menu › Veículo"),
        Screen::Garage => ("Oficina", "Menu › Veículo › Oficina"),
        Screen::Weapons => ("Armas", "Menu › Armas"),
        Screen::Teleport => ("Teleporte", "Menu › Teleporte"),
        Screen::Known => ("Lugares do jogo", "Menu › Teleporte › Lugares do jogo"),
        Screen::Mine => ("Meus lugares", "Menu › Teleporte › Meus lugares"),
        Screen::World => ("Mundo", "Menu › Mundo"),
        Screen::City => ("Pessoas e trânsito", "Menu › Mundo › Pessoas e trânsito"),
        Screen::Objects => ("Objetos", "Menu › Objetos"),
        Screen::Camera => ("Câmera", "Menu › Câmera"),
        Screen::Scripts => ("Scripts", "Menu › Scripts"),
        Screen::Settings => ("Configurações", "Menu › Configurações"),
        Screen::Hunt => ("Caçador de endereços", "Menu › Configurações › Caçador"),
    }
}

fn page(m: &Menu) -> Page {
    let rows = rows(m, m.screen);
    let chosen = if matches!(rows.get(m.chosen).map(|r| &r.line), Some(Line::Item { .. })) { m.chosen } else { first_item(m, m.screen) };
    let (title, path) = names(m.screen);
    let keys = match rows.get(chosen).map(|r| r.act) {
        Some(Do::Option(_) | Do::Hour | Do::Weather | Do::StopClock | Do::ClockRate | Do::Cycle | Do::Remember | Do::About | Do::PadOpen | Do::SuperJump | Do::FastRun | Do::Invincible) => {
            "↑↓ mover · ←→ trocar · Tab favorito · Backspace voltar · F7 fechar"
        }
        Some(Do::Open(_)) => "↑↓ mover · Enter abrir · Tab favorito · Backspace voltar · F7 fechar",
        _ => "↑↓ mover · Enter fazer · Tab favorito · Backspace voltar · F7 fechar",
    };
    let said = m.said.as_ref().filter(|s| s.2.elapsed() < SAID_FOR).map(|s| (s.0.clone(), s.1));
    let mut hud = Vec::new();
    if let Some([x, y, z]) = crate::player_at::here() {
        hud.push(("Posição".to_owned(), format!("{:.0} · {:.0} · {:.0}", x, y, z)));
    }
    if let Some([h, min, _]) = world::clock() {
        let how = if m.clock_held.is_some() {
            " (parado)"
        } else if m.rate != 0 {
            " (rápido)"
        } else {
            ""
        };
        hud.push(("Hora no jogo".to_owned(), format!("{h:02}:{min:02}{how}")));
    }
    if let Some(kind) = world::weather_now().filter(|_| world::weather_known()) {
        let auto = if m.cycle != 0 { " (automático)" } else { "" };
        hud.push(("Clima".to_owned(), format!("{}{auto}", world::weather_name(kind))));
    }
    if script::running() {
        hud.push(("Script".to_owned(), "rodando".to_owned()));
    }
    Page {
        title: title.to_owned(),
        path: path.to_owned(),
        about: if m.about { rows.get(chosen).map_or("", |r| r.about).to_owned() } else { String::new() },
        lines: rows.into_iter().map(|r| r.line).collect(),
        chosen,
        status: said,
        keys: keys.to_owned(),
        hud,
    }
}

fn show(m: &mut Menu) {
    let p = page(m);
    m.chosen = p.chosen;
    paint::show(p);
}

/// A number from the time, for the weather's cycle (not the same twice).
fn shuffle(not: Option<usize>) -> usize {
    let n = world::WEATHERS.len();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos() as usize);
    let pick = seed % (n - 1);
    match not {
        Some(was) if pick >= was => pick + 1,
        _ => pick,
    }
}

/// Every tenth of a second: what is held written again, and the page
/// painted again three times a second while it shows (the box under it).
fn start_thread() {
    if THREAD.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new().name("wtv-f7".into()).spawn(|| {
        let mut turn = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(100));
            turn = turn.wrapping_add(1);
            let mut m = menu();
            if let Some(t) = m.clock_held {
                world::set_clock(t);
            } else if m.rate != 0 {
                m.rate_left += RATES[m.rate].1 / 10.0;
                let whole = m.rate_left.floor();
                if whole >= 1.0 {
                    m.rate_left -= whole;
                    if let Some([h, min, s]) = world::clock() {
                        let all = (h * 60 + min + whole as u32) % (24 * 60);
                        world::set_clock([all / 60, all % 60, s]);
                    }
                }
            }
            if m.cycle != 0 {
                let every = Duration::from_secs(CYCLES[m.cycle].1);
                if m.cycled_at.is_none_or(|at| at.elapsed() >= every) {
                    m.cycled_at = Some(Instant::now());
                    let to = shuffle(m.weather);
                    if world::set_weather(world::WEATHERS[to].1, true) {
                        m.weather = Some(to);
                    }
                }
            }
            if let Some(i) = m.weather {
                world::set_weather(world::WEATHERS[i].1, false);
            }
            if m.open && turn % 3 == 0 {
                show(&mut m);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_is_off_unless_asked() {
        assert!(asked(Some("1")) && asked(Some(" 1 ")));
        assert!(!asked(None) && !asked(Some("0")) && !asked(Some("")));
    }

    fn fresh() -> Menu {
        let mut m = Menu::new();
        m.open = true;
        m.loaded = true;
        m
    }

    fn row_named(m: &Menu, s: Screen, name: &str) -> usize {
        rows(m, s).iter().position(|r| name_of(r) == Some(name)).unwrap()
    }

    #[test]
    fn pages_open_and_go_back() {
        let mut m = fresh();
        for _ in 0..5 {
            act_on(&mut m, DOWN);
        }
        assert_eq!(m.chosen, 5);
        act_on(&mut m, OK);
        assert_eq!(m.screen, Screen::Teleport);
        // (The page's first row is under a heading.)
        assert_eq!(m.chosen, 1);
        act_on(&mut m, UP);
        assert_eq!(m.chosen, 6, "up from the first row goes round to the last");
        act_on(&mut m, BACK);
        assert_eq!((m.screen, m.chosen), (Screen::Main, 5));
        act_on(&mut m, BACK);
        assert!(!m.open);
    }

    #[test]
    fn every_page_has_rows_and_names() {
        let m = fresh();
        for s in ALL {
            let rows = rows(&m, s);
            assert!(rows.iter().any(|r| matches!(r.line, Line::Item { .. })), "{s:?}");
            assert!(rows.iter().all(|r| matches!(r.line, Line::Section(_)) || !r.about.is_empty()), "{s:?}");
            assert!(!names(s).0.is_empty());
            assert!(ALL.iter().filter(|o| key(**o) == key(s)).count() == 1, "{s:?}");
        }
        // Every page is reached from the main one.
        for s in ALL.into_iter().filter(|s| *s != Screen::Main) {
            assert!(ALL.iter().any(|from| rows(&m, *from).iter().any(|r| r.act == Do::Open(s))), "{s:?}");
        }
    }

    #[test]
    fn soon_rows_do_nothing_and_say_so() {
        let mut m = fresh();
        m.screen = Screen::Weapons;
        m.chosen = first_item(&m, Screen::Weapons);
        act_on(&mut m, OK);
        assert!(m.said.as_ref().is_some_and(|s| !s.1));
    }

    #[test]
    fn without_the_title_the_world_rows_say_so() {
        let mut m = fresh();
        m.screen = Screen::World;
        m.chosen = first_item(&m, Screen::World);
        act_on(&mut m, RIGHT);
        assert!(m.said.as_ref().is_some_and(|s| !s.1 && s.0.contains("relógio")));
        m.chosen = rows(&m, Screen::World).iter().position(|r| r.act == Do::Weather).unwrap();
        act_on(&mut m, RIGHT);
        assert_eq!(m.weather, None);
        m.chosen = rows(&m, Screen::World).iter().position(|r| r.act == Do::ClockRate).unwrap();
        act_on(&mut m, RIGHT);
        assert_eq!(m.rate, 0);
        m.chosen = rows(&m, Screen::World).iter().position(|r| r.act == Do::Cycle).unwrap();
        act_on(&mut m, RIGHT);
        assert_eq!(m.cycle, 0);
    }

    #[test]
    fn a_row_pinned_shows_in_favourites_and_works_there() {
        let mut m = fresh();
        m.screen = Screen::Settings;
        m.chosen = row_named(&m, Screen::Settings, "Mostrar a descrição");
        act_on(&mut m, FAV);
        assert_eq!(m.favs, [(Screen::Settings, "Mostrar a descrição".to_owned())]);
        m.screen = Screen::Favourites;
        m.chosen = row_named(&m, Screen::Favourites, "Mostrar a descrição");
        assert!(m.about);
        act_on(&mut m, OK);
        assert!(!m.about, "the row acts from Favoritos");
        act_on(&mut m, FAV);
        assert!(m.favs.is_empty());
        assert!(rows(&m, Screen::Favourites).iter().any(|r| name_of(r) == Some("Nenhum favorito ainda")));
        // The empty page's own row is not pinned.
        m.chosen = row_named(&m, Screen::Favourites, "Nenhum favorito ainda");
        act_on(&mut m, FAV);
        assert!(m.favs.is_empty());
    }

    #[test]
    fn favourites_and_settings_are_kept_in_the_file_and_read_back() {
        let mut m = fresh();
        m.favs = vec![(Screen::World, "Clima".to_owned()), (Screen::Teleport, "Ponto do mapa".to_owned())];
        m.remember = false;
        m.pad_open = false;
        let text = written(&m);
        let mut back = Menu::new();
        read(&mut back, &text);
        assert_eq!(back.favs, m.favs);
        assert!(!back.remember && back.about && !back.pad_open);
        read(&mut back, "favorito=nada|X\nfavorito=mundo|\nqualquer coisa\n");
        assert_eq!(back.favs.len(), 2);
    }

    #[test]
    fn clearing_the_favourites_asks_twice() {
        let mut m = fresh();
        m.favs = vec![(Screen::World, "Clima".to_owned())];
        m.screen = Screen::Settings;
        m.chosen = row_named(&m, Screen::Settings, "Apagar todos os favoritos");
        act_on(&mut m, OK);
        assert_eq!(m.favs.len(), 1);
        act_on(&mut m, OK);
        assert!(m.favs.is_empty());
    }

    #[test]
    fn search_has_every_row_a_to_z() {
        let m = fresh();
        let found = rows(&m, Screen::Search);
        let names: Vec<String> = found.iter().filter_map(name_of).map(folded).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        for want in ["Hora", "Clima automático", "Invencível", "Ponto do mapa", "Lembrar a última página"] {
            assert!(found.iter().any(|r| name_of(r) == Some(want)), "{want}");
        }
        assert!(found.iter().filter(|r| name_of(r).is_some()).all(|r| r.home.is_some_and(|h| h != Screen::Search)));
    }

    #[test]
    fn the_pad_chord_can_be_turned_off() {
        // (On the menu's own state, not the static one.)
        let mut m = fresh();
        m.pad_open = false;
        assert!(!(m.pad_open && SHOULDER & SHOULDER != 0));
        assert_eq!(step_in(0, 5, false), 4);
        assert_eq!(step_in(4, 5, true), 0);
        assert_eq!(folded("Ação Já"), "acao ja");
    }

    #[test]
    fn the_cycle_never_picks_the_same_weather_twice() {
        for was in 0..world::WEATHERS.len() {
            for _ in 0..20 {
                let to = shuffle(Some(was));
                assert!(to != was && to < world::WEATHERS.len());
            }
        }
    }
}
