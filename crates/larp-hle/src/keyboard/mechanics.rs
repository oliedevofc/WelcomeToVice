//! How the keyboard and the mouse play, beyond which key does what
//! (Settings > Teclado / Mouse, group "Mecânicas e mouse",
//! `crate::game_menu`): each option has a few values, Enter (or a click)
//! on its row takes the next. Kept in `mecanicas.txt` in the layer's data
//! folder, read at start.
//!
//! The camera's easing and acceleration go to the mouse's camera
//! (`crate::mousehook`). The others change the keys held as the title gets
//! them ([`apply`], each poll of the devices): the wheel opened and closed
//! by a tap of its key, aiming held or switched, and running by holding its
//! key (the title wants it tapped again and again: we tap it while it is
//! held). With one of the title's menus shown, keys go as they are and the
//! switches are let go.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::*};

use super::keymap;

/// An option: its name in the file, its name and what it does as the menu
/// shows them, its values' names and the value at first.
pub(crate) struct Choice {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) about: &'static str,
    pub(crate) values: &'static [&'static str],
    pub(crate) first: u8,
}

pub(crate) const SMOOTHING: usize = 0;
pub(crate) const ACCELERATION: usize = 1;
pub(crate) const WHEEL: usize = 2;
pub(crate) const AIM: usize = 3;
pub(crate) const SPRINT: usize = 4;

pub(crate) const OPTIONS: [Choice; 5] = [
    Choice {
        id: "camera.suavizacao",
        name: "Suavização da câmera",
        about: "A câmera acelera e freia aos poucos em vez de começar e parar de uma vez. Desligada: o movimento exato do mouse.",
        values: &["Desligada", "Leve", "Média", "Forte"],
        first: 2,
    },
    Choice {
        id: "camera.aceleracao",
        name: "Aceleração do mouse",
        about: "Movimentos rápidos do mouse giram a câmera mais do que os lentos, para virar rápido e mirar com calma.",
        values: &["Desligada", "Leve", "Forte"],
        first: 0,
    },
    Choice {
        id: "roda.modo",
        name: "Roda de armas",
        about: "Segurar: a roda fica aberta enquanto a tecla está apertada (tocar guarda a arma). Tocar: um toque abre, outro fecha.",
        values: &["Segurar a tecla", "Tocar para abrir e fechar"],
        first: 0,
    },
    Choice {
        id: "mirar.modo",
        name: "Mirar",
        about: "Segurar: mira enquanto o botão está apertado. Alternar: um toque começa a mirar, outro para.",
        values: &["Segurar", "Alternar"],
        first: 0,
    },
    Choice {
        id: "correr.modo",
        name: "Correr",
        about: "Segurar: corre enquanto a tecla está apertada. Tocar: como no controle, toque seguidas vezes para correr.",
        values: &["Segurar a tecla", "Tocar seguidas vezes"],
        first: 0,
    },
];
const N: usize = OPTIONS.len();

/// The camera's easing (milliseconds) and acceleration, by value.
const SMOOTH_MS: [f32; 4] = [0.0, 15.0, 30.0, 60.0];
const ACCEL: [f32; 3] = [0.0, 0.3, 0.7];

/// The options' values now, read from the file once.
fn values() -> &'static [AtomicU8; N] {
    static VALUES: std::sync::OnceLock<[AtomicU8; N]> = std::sync::OnceLock::new();
    VALUES.get_or_init(|| {
        let values: [AtomicU8; N] = std::array::from_fn(|i| AtomicU8::new(OPTIONS[i].first));
        if let Some(path) = keymap::data_file(FILE)
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            for (i, v) in read_file(&text) {
                values[i].store(v, Relaxed);
            }
        }
        values
    })
}
const FILE: &str = "mecanicas.txt";

/// Each change, counted (the menu's texts follow).
static VERSION: AtomicU32 = AtomicU32::new(0);

pub(crate) fn version() -> u32 {
    VERSION.load(Acquire)
}

/// The value of option `i` now.
pub(crate) fn value(i: usize) -> u8 {
    values().get(i).map_or(0, |v| v.load(Relaxed))
}

/// The name of option `i`'s value now.
pub(crate) fn value_name(i: usize) -> &'static str {
    OPTIONS.get(i).and_then(|o| o.values.get(usize::from(value(i)))).copied().unwrap_or("—")
}

/// Option `i` takes its next value (after the last, the first).
pub(crate) fn next(i: usize) {
    let Some(o) = OPTIONS.get(i) else { return };
    let v = (value(i) + 1) % o.values.len() as u8;
    values()[i].store(v, Release);
    VERSION.fetch_add(1, AcqRel);
    tracing::info!(option = o.id, value = o.values[usize::from(v)], "the mechanics: an option changed");
    save();
}

/// The mouse camera's easing, in milliseconds (`VICTORY_MOUSE_SMOOTH_MS`
/// before any choice in the menu).
pub(crate) fn smooth_ms() -> Option<f32> {
    chosen(SMOOTHING).then(|| SMOOTH_MS[usize::from(value(SMOOTHING)).min(SMOOTH_MS.len() - 1)])
}

/// The mouse camera's acceleration (0: none).
pub(crate) fn acceleration() -> f32 {
    ACCEL[usize::from(value(ACCELERATION)).min(ACCEL.len() - 1)]
}

/// Whether option `i` was set in the menu or the file (else it is as at
/// first, and a key of the environment may stand).
fn chosen(i: usize) -> bool {
    value(i) != OPTIONS[i].first || READ_ANY.load(Relaxed) & (1 << i) != 0
}
static READ_ANY: AtomicU32 = AtomicU32::new(0);

fn read_file(text: &str) -> Vec<(usize, u8)> {
    let read: Vec<(usize, u8)> = text
        .lines()
        .filter_map(|l| {
            let (id, v) = l.split_once('=')?;
            let i = OPTIONS.iter().position(|o| o.id == id.trim())?;
            let v: u8 = v.trim().parse().ok()?;
            (usize::from(v) < OPTIONS[i].values.len()).then_some((i, v))
        })
        .collect();
    for &(i, _) in &read {
        READ_ANY.fetch_or(1 << i, Relaxed);
    }
    read
}

fn file_text() -> String {
    OPTIONS.iter().enumerate().map(|(i, o)| format!("{}={}\n", o.id, value(i))).collect()
}

fn save() {
    static SAVING: Mutex<()> = Mutex::new(());
    let Some(path) = keymap::data_file(FILE) else { return };
    let text = file_text();
    std::thread::spawn(move || {
        let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(error) = std::fs::write(&path, text) {
            tracing::warn!(path = %path.display(), %error, "the mechanics: options not written");
        }
    });
}

/// The switches' state between polls.
#[derive(Default)]
struct Held {
    wheel_on: bool,
    wheel_was: bool,
    aim_on: bool,
    aim_was: bool,
    sprint_since: Option<u64>,
}

/// While running is held: its key is down so long in each period
/// (milliseconds), as quick taps.
const SPRINT_PERIOD: u64 = 200;
const SPRINT_DOWN: u64 = 90;

/// The keys of the wheel, of aiming and of running, as the title gets them.
#[derive(Clone, Copy)]
struct Keys {
    wheel: u8,
    aim: u8,
    sprint: u8,
}

fn row_code(id: &str) -> u8 {
    keymap::ROWS.iter().position(|r| r.id == id).map_or(0, |i| keymap::title_code(keymap::key(i)))
}

/// The keys held (virtual keys, the mouse's buttons as their keys) as the
/// title gets them, by the options; `menu`: one of the title's menus is
/// shown; `now`: milliseconds.
pub(crate) fn apply(held: &[u8], menu: bool, now: u64) -> Vec<u8> {
    static HELD: Mutex<Held> = Mutex::new(Held { wheel_on: false, wheel_was: false, aim_on: false, aim_was: false, sprint_since: None });
    let keys = Keys { wheel: row_code("pe.roda"), aim: row_code("pe.mirar"), sprint: row_code("pe.correr") };
    let modes = [value(WHEEL) == 1, value(AIM) == 1, value(SPRINT) == 0];
    let mut state = HELD.lock().unwrap_or_else(|e| e.into_inner());
    step(&mut state, modes, keys, held, menu, now)
}

/// [`apply`] on its state: `modes` are the wheel by taps, aiming switched,
/// running held.
fn step(st: &mut Held, [wheel_taps, aim_switch, sprint_held]: [bool; 3], keys: Keys, held: &[u8], menu: bool, now: u64) -> Vec<u8> {
    let down = |k: u8| k != 0 && held.contains(&k);
    if menu {
        st.wheel_on = false;
        st.aim_on = false;
        st.wheel_was = down(keys.wheel);
        st.aim_was = down(keys.aim);
        st.sprint_since = None;
        return held.to_vec();
    }
    let mut out = held.to_vec();
    let mut switch = |key: u8, on: bool, was: &mut bool, active: &mut bool| {
        let pressed = down(key);
        if !on {
            *active = false;
        } else {
            if pressed && !*was {
                *active = !*active;
            }
            out.retain(|&k| k != key);
            if *active {
                out.push(key);
            }
        }
        *was = pressed;
    };
    switch(keys.wheel, wheel_taps, &mut st.wheel_was, &mut st.wheel_on);
    switch(keys.aim, aim_switch, &mut st.aim_was, &mut st.aim_on);
    // The wheel's key with running's held is another key to the title (the
    // wheel never opened running, his test of 08/12): running lets go.
    if down(keys.wheel) || st.wheel_on {
        out.retain(|&k| k != keys.sprint);
        st.sprint_since = None;
    } else if sprint_held && down(keys.sprint) {
        let since = *st.sprint_since.get_or_insert(now);
        if now.saturating_sub(since) % SPRINT_PERIOD >= SPRINT_DOWN {
            out.retain(|&k| k != keys.sprint);
        }
    } else {
        st.sprint_since = None;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: Keys = Keys { wheel: 0x09, aim: 0x7D, sprint: 0xA0 };

    #[test]
    fn the_wheel_opens_running() {
        let mut st = Held::default();
        let out = step(&mut st, [false, false, true], K, &[0x57, 0xA0, 0x09], false, 0);
        assert_eq!(out, vec![0x57, 0x09]);
        assert_eq!(step(&mut st, [false, false, true], K, &[0x57, 0xA0], false, 50), vec![0x57, 0xA0]);
    }

    #[test]
    fn the_options_are_read_as_written() {
        assert_eq!(read_file("roda.modo=1\ncorrer.modo=1\nmirar.modo=7\nnada=1\n"), vec![(WHEEL, 1), (SPRINT, 1)]);
        assert!(OPTIONS.iter().all(|o| usize::from(o.first) < o.values.len()));
    }

    #[test]
    fn a_tap_opens_the_wheel_and_another_closes_it() {
        let mut st = Held::default();
        let modes = [true, false, false];
        assert_eq!(step(&mut st, modes, K, &[0x09], false, 0), vec![0x09]);
        assert_eq!(step(&mut st, modes, K, &[], false, 10), vec![0x09], "stays open");
        assert_eq!(step(&mut st, modes, K, &[0x09], false, 20), Vec::<u8>::new(), "closed");
        assert_eq!(step(&mut st, modes, K, &[], false, 30), Vec::<u8>::new());
        // Held as it is pressed, without the option.
        assert_eq!(step(&mut st, [false; 3], K, &[0x09, b'W'], false, 40), vec![0x09, b'W']);
    }

    #[test]
    fn aiming_switches_and_a_menu_lets_it_go() {
        let mut st = Held::default();
        let modes = [false, true, false];
        assert_eq!(step(&mut st, modes, K, &[0x7D], false, 0), vec![0x7D]);
        assert_eq!(step(&mut st, modes, K, &[b'W'], false, 10), vec![b'W', 0x7D]);
        assert_eq!(step(&mut st, modes, K, &[], true, 20), Vec::<u8>::new(), "a menu");
        assert_eq!(step(&mut st, modes, K, &[], false, 30), Vec::<u8>::new());
    }

    #[test]
    fn running_held_is_tapped() {
        let mut st = Held::default();
        let modes = [false, false, true];
        assert_eq!(step(&mut st, modes, K, &[0xA0], false, 1000), vec![0xA0]);
        assert_eq!(step(&mut st, modes, K, &[0xA0], false, 1000 + SPRINT_DOWN + 5), Vec::<u8>::new());
        assert_eq!(step(&mut st, modes, K, &[0xA0], false, 1000 + SPRINT_PERIOD + 5), vec![0xA0]);
        assert_eq!(step(&mut st, [false; 3], K, &[0xA0], false, 1000 + SPRINT_DOWN + 5), vec![0xA0], "taps as pressed");
    }
}
