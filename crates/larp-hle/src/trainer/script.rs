//! Welcome to Vice (18/12): the F7 menu's scripts. A script is a `.txt` in
//! the `scripts-f7` folder beside the settings' file, an order a line (in
//! Portuguese or English), `#` to the end of a line is a note:
//!
//! ```text
//! avisar Bom dia!          (notify)
//! hora 7 30                (set_time)
//! clima chuva              (weather; "jogo" gives it back to the title)
//! relogio parar            (clock stop / run)
//! teleporte 100 -200 30    (teleport x y z)
//! lugar 3                  (place: one of Meus lugares)
//! ponto_do_mapa            (map_point)
//! esperar 2000             (wait, in milliseconds)
//! repetir 3 ... fim        (repeat ... end)
//! ```
//!
//! One runs at a time, on a thread of its own; "Parar o script" stops it at
//! its next order.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::{travel, world};

#[derive(Debug, PartialEq)]
pub(crate) enum Cmd {
    Say(String),
    Time(u32, u32),
    /// A weather (into `world::WEATHERS`), none: the title's.
    Weather(Option<usize>),
    /// The clock stopped (or let run).
    Clock(bool),
    Go([f32; 3]),
    Mine(usize),
    MapPoint,
    Wait(u64),
    Repeat(u32, Vec<Cmd>),
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

/// The longest wait and the most turns of a `repetir`.
const WAIT_MOST: u64 = 3_600_000;
const TURNS_MOST: u32 = 1000;
/// A rest after every order (a script without waits is not a busy loop).
const REST: Duration = Duration::from_millis(10);

const EXAMPLE: &str = "# Exemplo de script do menu F7 (pode mudar, copiar ou apagar).\r\n\
# Uma ordem por linha; o que vem depois de # e comentario.\r\n\
avisar Comecou o exemplo.\r\n\
hora 7 30\r\n\
clima sol\r\n\
esperar 3000\r\n\
repetir 2\r\n\
  clima chuva\r\n\
  esperar 4000\r\n\
  clima sol\r\n\
  esperar 4000\r\n\
fim\r\n\
clima jogo\r\n\
avisar Fim do exemplo.\r\n";

pub(crate) fn running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// Asks the script running to stop; whether one was.
pub(crate) fn stop() -> bool {
    let was = running();
    if was {
        STOP.store(true, Ordering::Release);
    }
    was
}

/// The scripts in `dir`, by name (made, with an example, if it is not there).
pub(crate) fn list(dir: &Path) -> Vec<String> {
    if !dir.exists() && std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(dir.join("exemplo.txt"), EXAMPLE);
    }
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
        .collect();
    out.sort_by_key(|n| super::folded(n));
    out
}

/// Runs the script `name` of `dir`, or says why not.
pub(crate) fn run(dir: &Path, name: &str) -> Result<(), String> {
    let path: PathBuf = dir.join(format!("{name}.txt"));
    let text = std::fs::read(&path).map_err(|_| format!("\"{name}\" não foi lido."))?;
    let cmds = parse(&String::from_utf8_lossy(&text))?;
    if RUNNING.swap(true, Ordering::AcqRel) {
        return Err("Já há um script rodando: pare-o antes.".to_owned());
    }
    STOP.store(false, Ordering::Release);
    let name = name.to_owned();
    let spawned = std::thread::Builder::new().name("wtv-f7-script".into()).spawn(move || {
        let done = run_all(&cmds);
        RUNNING.store(false, Ordering::Release);
        super::status(&if done { format!("Script \"{name}\" terminou.") } else { format!("Script \"{name}\" parado.") }, true);
    });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::Release);
        return Err("O script não pôde começar.".to_owned());
    }
    Ok(())
}

/// Whether it ran to the end (not stopped).
fn run_all(cmds: &[Cmd]) -> bool {
    for cmd in cmds {
        if STOP.load(Ordering::Acquire) {
            return false;
        }
        match cmd {
            Cmd::Say(text) => super::status(text, true),
            Cmd::Time(h, min) => super::script_time(*h, *min),
            Cmd::Weather(to) => super::script_weather(*to),
            Cmd::Clock(stop) => super::script_clock(*stop),
            Cmd::Go(to) => super::status(&travel::jump(*to), true),
            Cmd::Mine(i) => match travel::slot(*i) {
                Some(to) => super::status(&travel::jump(to), true),
                None => super::status(&format!("Script: o lugar {} está vazio.", i + 1), false),
            },
            Cmd::MapPoint => super::status(&travel::jump_map(), true),
            Cmd::Wait(ms) => {
                let until = std::time::Instant::now() + Duration::from_millis(*ms);
                while std::time::Instant::now() < until {
                    if STOP.load(Ordering::Acquire) {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(50).min(until.saturating_duration_since(std::time::Instant::now())));
                }
            }
            Cmd::Repeat(turns, body) => {
                for _ in 0..*turns {
                    if !run_all(body) {
                        return false;
                    }
                }
            }
        }
        std::thread::sleep(REST);
    }
    true
}

/// A weather by its name (Portuguese or the title's): none for "jogo".
fn weather(name: &str) -> Option<Option<usize>> {
    let name = super::folded(name);
    if name == "jogo" || name == "game" {
        return Some(None);
    }
    world::WEATHERS.iter().position(|w| super::folded(w.0) == name || w.2 == name).map(Some)
}

pub(crate) fn parse(text: &str) -> Result<Vec<Cmd>, String> {
    // The orders of each `repetir` open, its turns and line.
    let mut open: Vec<(u32, Vec<Cmd>, usize)> = vec![(1, Vec::new(), 0)];
    for (n, line) in text.lines().enumerate() {
        let n = n + 1;
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.split_whitespace();
        let order = super::folded(words.next().unwrap_or(""));
        let rest: Vec<&str> = words.collect();
        let bad = || format!("Linha {n}: \"{line}\" não foi entendida.");
        let number = |w: &&str| w.parse::<f32>().ok().filter(|x| x.is_finite());
        let whole = |w: &&str| w.parse::<u64>().ok();
        let cmd = match (order.as_str(), &rest[..]) {
            ("avisar" | "notify", [_, ..]) => Cmd::Say(rest.join(" ")),
            ("hora" | "set_time", [h, more @ ..]) if more.len() <= 1 => {
                let h = whole(h).filter(|h| *h < 24).ok_or_else(bad)?;
                let min = more.first().map_or(Some(0), |m| whole(m)).filter(|m| *m < 60).ok_or_else(bad)?;
                Cmd::Time(h as u32, min as u32)
            }
            ("clima" | "weather", [name]) => Cmd::Weather(weather(name).ok_or_else(bad)?),
            ("relogio" | "clock", [how]) => match super::folded(how).as_str() {
                "parar" | "stop" => Cmd::Clock(true),
                "andar" | "run" => Cmd::Clock(false),
                _ => return Err(bad()),
            },
            ("teleporte" | "teleport", [x, y, z]) => Cmd::Go([number(x).ok_or_else(bad)?, number(y).ok_or_else(bad)?, number(z).ok_or_else(bad)?]),
            ("lugar" | "place", [k]) => Cmd::Mine(whole(k).filter(|k| (1..=travel::SLOTS as u64).contains(k)).ok_or_else(bad)? as usize - 1),
            ("ponto_do_mapa" | "map_point", []) => Cmd::MapPoint,
            ("esperar" | "wait", [ms]) => Cmd::Wait(whole(ms).ok_or_else(bad)?.min(WAIT_MOST)),
            ("repetir" | "repeat", [k]) => {
                let k = whole(k).filter(|k| (1..=TURNS_MOST as u64).contains(k)).ok_or_else(bad)?;
                open.push((k as u32, Vec::new(), n));
                continue;
            }
            ("fim" | "end", []) => {
                if open.len() == 1 {
                    return Err(format!("Linha {n}: \"fim\" sem \"repetir\"."));
                }
                let (turns, body, _) = open.pop().expect("more than one open");
                Cmd::Repeat(turns, body)
            }
            _ => return Err(bad()),
        };
        open.last_mut().expect("the script's own").1.push(cmd);
    }
    if open.len() > 1 {
        let line = open.last().map_or(0, |o| o.2);
        return Err(format!("Linha {line}: falta o \"fim\" do \"repetir\"."));
    }
    Ok(open.pop().map(|o| o.1).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_is_understood() {
        let cmds = parse(EXAMPLE).unwrap();
        assert_eq!(cmds[0], Cmd::Say("Comecou o exemplo.".to_owned()));
        assert_eq!(cmds[1], Cmd::Time(7, 30));
        assert_eq!(cmds[2], Cmd::Weather(Some(0)));
        assert!(matches!(&cmds[4], Cmd::Repeat(2, body) if body.len() == 4));
        assert_eq!(cmds[5], Cmd::Weather(None));
    }

    #[test]
    fn both_languages_and_accents_work() {
        let cmds = parse("NOTIFY oi\nset_time 23\nweather Trovões\nclock stop\nRelógio andar\nteleport 1.5 -2 30\nplace 10\nmap_point\nwait 5\n").unwrap();
        assert_eq!(
            cmds,
            [
                Cmd::Say("oi".to_owned()),
                Cmd::Time(23, 0),
                Cmd::Weather(Some(7)),
                Cmd::Clock(true),
                Cmd::Clock(false),
                Cmd::Go([1.5, -2.0, 30.0]),
                Cmd::Mine(9),
                Cmd::MapPoint,
                Cmd::Wait(5),
            ]
        );
    }

    #[test]
    fn mistakes_say_their_line() {
        for (text, line) in [("hora 25", 1), ("\nclima neve", 2), ("lugar 11", 1), ("repetir 2\navisar x", 1), ("fim", 1), ("voar", 1), ("teleporte 1 2", 1), ("repetir 0\nfim", 1)] {
            let e = parse(text).unwrap_err();
            assert!(e.starts_with(&format!("Linha {line}:")), "{text}: {e}");
        }
        assert_eq!(parse("esperar 99999999").unwrap(), [Cmd::Wait(WAIT_MOST)]);
        assert_eq!(parse("# só nota\n\n").unwrap(), []);
    }

    #[test]
    fn the_folder_is_made_with_the_example() {
        let dir = std::env::temp_dir().join(format!("wtv-f7-scripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(list(&dir), ["exemplo"]);
        std::fs::write(dir.join("Ábaco.TXT"), "avisar a").unwrap();
        std::fs::write(dir.join("nota.md"), "x").unwrap();
        assert_eq!(list(&dir), ["Ábaco", "exemplo"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
