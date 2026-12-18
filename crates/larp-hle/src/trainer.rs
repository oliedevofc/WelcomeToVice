//! Welcome to Vice (17/12, pedido dele: "um menu igual do Menyoo, use o deles
//! como base", "bonito"): the F7 menu, a trainer for the story.
//!
//! Its order is the Menyoo's (joeplenty/menyoo-dx12, MIT): a main page of
//! pages (Jogador, Veículo, Armas, Teleporte, Mundo, Cidade), rows that open
//! pages, switch, choose or act, Backspace (B) back a page, F7 (RB + down on
//! a pad) to open and close it. Nothing of its code is here: the pages, the
//! title's places and what is written are ours. It is painted at the left by
//! `larp_gpu::overlay::trainer_paint` in the title's colours.
//!
//! While it shows, the title gets no input (as with F1), but for the step a
//! jump asks for ([`step`]). A thread of its own writes what is held (the
//! clock stopped, the weather chosen) every tenth of a second and paints the
//! page again for the box under it (where the player is, the clock).

mod travel;
mod world;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use larp_gpu::overlay::trainer_paint::{self as paint, Kind, Line, Page};

pub(crate) use travel::step;

/// Where the settings' file is: the places of Meus lugares are kept beside it.
pub(crate) fn kept_in(settings_file: &std::path::Path) {
    travel::kept_in(settings_file);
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
const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;

const REPEAT_AFTER: Duration = Duration::from_millis(380);
const REPEAT_EVERY: Duration = Duration::from_millis(85);
/// How long a press is not given to the title after the menu closes, at most.
const SWALLOW: Duration = Duration::from_millis(1500);
/// How long a word after a press shows.
const SAID_FOR: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Main,
    Player,
    Vehicle,
    Weapons,
    Teleport,
    Known,
    Mine,
    World,
    City,
}

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Open(Screen),
    /// One of the settings' options, by its key, one choice on or back.
    Option(&'static str),
    Hour,
    StopClock,
    Time(u32, u32),
    Weather,
    MapPoint,
    Lift,
    Return,
    Known(usize),
    Keep,
    Mine(usize),
    Nothing,
}

struct Row {
    line: Line,
    act: Do,
    about: &'static str,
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
    /// The weather chosen (an index into `world::WEATHERS`), none: the title's.
    weather: Option<usize>,
}

static MENU: Mutex<Menu> = Mutex::new(Menu {
    open: false,
    screen: Screen::Main,
    chosen: 0,
    back: Vec::new(),
    said: None,
    held: 0,
    repeat: None,
    swallow: None,
    clock_held: None,
    weather: None,
});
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
    let mut m = menu();
    let pressed = held & !m.held;
    m.held = held;
    let chord = held & SHOULDER != 0 && pressed & DOWN != 0;
    if pressed & TOGGLE != 0 || chord {
        if m.open {
            close(&mut m);
        } else {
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
    if matches!(row.line, Line::Item { soon: true, .. }) {
        if act & OK != 0 {
            m.said = Some(("Ainda não: vem numa próxima versão.".to_owned(), false, Instant::now()));
        }
        return;
    }
    let (ok, side) = (act & OK != 0, act & (LEFT | RIGHT));
    let forward = act & LEFT == 0;
    let said = |m: &mut Menu, text: String, good: bool| m.said = Some((text, good, Instant::now()));
    match row.act {
        Do::Open(to) if ok || side & RIGHT != 0 => {
            m.back.push((m.screen, m.chosen));
            m.screen = to;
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
        Do::Weather if ok || side != 0 => {
            let n = world::WEATHERS.len();
            // (None, the title's, comes before the first and after the last.)
            m.weather = match (m.weather, forward) {
                (None, true) => Some(0),
                (None, false) => Some(n - 1),
                (Some(i), true) if i + 1 < n => Some(i + 1),
                (Some(i), false) if i > 0 => Some(i - 1),
                _ => None,
            };
            let done = match m.weather {
                Some(i) => world::set_weather(world::WEATHERS[i].1, true),
                None => world::free_weather(),
            };
            let name = m.weather.map_or("Do jogo", |i| world::WEATHERS[i].0);
            if done {
                said(m, format!("Clima: {name}"), true);
            } else {
                m.weather = None;
                said(m, "O clima do jogo não foi achado.".to_owned(), false);
            }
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
        _ => {}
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

fn first_item(m: &Menu, screen: Screen) -> usize {
    rows(m, screen).iter().position(|r| matches!(r.line, Line::Item { .. })).unwrap_or(0)
}

fn item(name: impl Into<String>, kind: Kind, act: Do, about: &'static str) -> Row {
    Row { line: Line::Item { name: name.into(), kind, soon: false }, act, about }
}

fn soon(name: &str, about: &'static str) -> Row {
    Row { line: Line::Item { name: name.to_owned(), kind: Kind::Action, soon: true }, act: Do::Nothing, about }
}

fn section(name: &str) -> Row {
    Row { line: Line::Section(name.to_owned()), act: Do::Nothing, about: "" }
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
    let open = |name: &str, to, about| item(name, Kind::Menu, Do::Open(to), about);
    match screen {
        Screen::Main => vec![
            open("Jogador", Screen::Player, "O personagem: visão em primeira pessoa e o que vem por aí."),
            open("Veículo", Screen::Vehicle, "Carros, motos e barcos."),
            open("Armas", Screen::Weapons, "Armas e munição."),
            open("Teleporte", Screen::Teleport, "Ir ao ponto marcado no mapa, a lugares do jogo ou aos seus lugares salvos."),
            open("Mundo", Screen::World, "Hora do dia, relógio e clima."),
            open("Cidade", Screen::City, "Quantas pessoas e carros andam pela rua."),
        ],
        Screen::Player => vec![
            section("Câmera"),
            option("Primeira pessoa", "first_person", "Joga com a câmera nos olhos do personagem (o mesmo do F1)."),
            option("Campo de visão (1ª pessoa)", "first_person_fov", "Quanto se vê dos lados em primeira pessoa."),
            section("Personagem"),
            soon("Invencível", "Não perde vida. Precisa achar no jogo onde fica a vida (com rodadas de teste suas)."),
            soon("Sem procurado", "Tira as estrelas de procurado."),
            soon("Vida e colete cheios", "Enche a vida e o colete de uma vez."),
            soon("Super pulo", "Pula muito mais alto."),
        ],
        Screen::Vehicle => vec![
            section("Veículo"),
            soon("Criar veículo", "Escolhe um carro, moto ou barco e ele aparece do seu lado."),
            soon("Consertar", "Deixa o veículo em que você está como novo."),
            soon("Indestrutível", "O veículo não quebra."),
            soon("Turbo", "Mais força no acelerador."),
        ],
        Screen::Weapons => vec![
            section("Armas"),
            soon("Todas as armas", "Dá todas as armas do jogo."),
            soon("Munição infinita", "A munição não acaba."),
            soon("Sem recarregar", "Atira sem parar para recarregar."),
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
                item("Manhã (08:00)", Kind::Action, Do::Time(8, 0), "Põe a hora em 08:00."),
                item("Meio-dia (12:00)", Kind::Action, Do::Time(12, 0), "Põe a hora em 12:00."),
                item("Pôr do sol (18:30)", Kind::Action, Do::Time(18, 30), "Põe a hora em 18:30."),
                item("Noite (23:00)", Kind::Action, Do::Time(23, 0), "Põe a hora em 23:00."),
                section("Clima"),
                item("Clima", Kind::Choice(weather), Do::Weather, "← e → escolhem: Sol, Névoa, Neblina, Nuvens, Nublado, Garoa, Chuva, Trovões, Tempestade ou Furacão. \"Do jogo\" devolve a escolha ao jogo."),
            ]
        }
        Screen::City => vec![
            section("Rua"),
            option("Pessoas na rua", "crowd_density", "Quantas pessoas andam pela cidade (0% a 150%). Menos pessoas também alivia o processador."),
            option("Trânsito", "traffic_density", "Quantos carros andam e ficam estacionados (0% a 150%)."),
        ],
    }
}

fn names(screen: Screen) -> (&'static str, &'static str) {
    match screen {
        Screen::Main => ("WelcomeToVice", "Menu"),
        Screen::Player => ("Jogador", "Menu › Jogador"),
        Screen::Vehicle => ("Veículo", "Menu › Veículo"),
        Screen::Weapons => ("Armas", "Menu › Armas"),
        Screen::Teleport => ("Teleporte", "Menu › Teleporte"),
        Screen::Known => ("Lugares do jogo", "Menu › Teleporte › Lugares do jogo"),
        Screen::Mine => ("Meus lugares", "Menu › Teleporte › Meus lugares"),
        Screen::World => ("Mundo", "Menu › Mundo"),
        Screen::City => ("Cidade", "Menu › Cidade"),
    }
}

fn page(m: &Menu) -> Page {
    let rows = rows(m, m.screen);
    let chosen = if matches!(rows.get(m.chosen).map(|r| &r.line), Some(Line::Item { .. })) { m.chosen } else { first_item(m, m.screen) };
    let (title, path) = names(m.screen);
    let keys = match rows.get(chosen).map(|r| r.act) {
        Some(Do::Option(_) | Do::Hour | Do::Weather | Do::StopClock) => "↑↓ mover · ←→ trocar · Backspace voltar · F7 fechar",
        Some(Do::Open(_)) => "↑↓ mover · Enter abrir · Backspace voltar · F7 fechar",
        _ => "↑↓ mover · Enter fazer · Backspace voltar · F7 fechar",
    };
    let said = m.said.as_ref().filter(|s| s.2.elapsed() < SAID_FOR).map(|s| (s.0.clone(), s.1));
    let mut hud = Vec::new();
    if let Some([x, y, z]) = crate::player_at::here() {
        hud.push(("Posição".to_owned(), format!("{:.0} · {:.0} · {:.0}", x, y, z)));
    }
    if let Some([h, min, _]) = world::clock() {
        let stopped = if m.clock_held.is_some() { " (parado)" } else { "" };
        hud.push(("Hora no jogo".to_owned(), format!("{h:02}:{min:02}{stopped}")));
    }
    if let Some(kind) = world::weather_now().filter(|_| world::weather_known()) {
        hud.push(("Clima".to_owned(), world::weather_name(kind).to_owned()));
    }
    Page {
        title: title.to_owned(),
        path: path.to_owned(),
        about: rows.get(chosen).map_or("", |r| r.about).to_owned(),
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

/// Every tenth of a second: what is held written again, and the page
/// painted again four times a second while it shows (the box under it).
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

    fn fresh() -> Menu {
        Menu { open: true, screen: Screen::Main, chosen: 0, back: Vec::new(), said: None, held: 0, repeat: None, swallow: None, clock_held: None, weather: None }
    }

    #[test]
    fn pages_open_and_go_back() {
        let mut m = fresh();
        act_on(&mut m, DOWN);
        act_on(&mut m, DOWN);
        act_on(&mut m, DOWN);
        assert_eq!(m.chosen, 3);
        act_on(&mut m, OK);
        assert_eq!(m.screen, Screen::Teleport);
        // (The page's first row is under a heading.)
        assert_eq!(m.chosen, 1);
        act_on(&mut m, UP);
        assert_eq!(m.chosen, 6, "up from the first row goes round to the last");
        act_on(&mut m, BACK);
        assert_eq!((m.screen, m.chosen), (Screen::Main, 3));
        act_on(&mut m, BACK);
        assert!(!m.open);
    }

    #[test]
    fn every_page_has_rows_and_names() {
        let m = fresh();
        for s in [Screen::Main, Screen::Player, Screen::Vehicle, Screen::Weapons, Screen::Teleport, Screen::Known, Screen::Mine, Screen::World, Screen::City] {
            let rows = rows(&m, s);
            assert!(rows.iter().any(|r| matches!(r.line, Line::Item { .. })), "{s:?}");
            assert!(rows.iter().all(|r| matches!(r.line, Line::Section(_)) || !r.about.is_empty()), "{s:?}");
            assert!(!names(s).0.is_empty());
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
    }
}
