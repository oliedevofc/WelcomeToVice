//! Welcome to Vice (18/12, pedido dele: "adicione tudo"): the F7 menu's
//! hunter, to find where the title keeps what the trainer's rows change
//! (life, armour, wanted stars, ammunition...), as the place and the clock
//! were found: by difference.
//!
//! "Começar" takes a picture of the player's body and of what it points at,
//! two pointers deep (the paths, not the addresses, are kept: the heap's
//! addresses change from one game to the next). After the user changes one
//! thing in the game, "Diminuiu", "Aumentou", "Mudou" or "Não mudou" keeps of
//! the numbers (read as a float and as a whole number) those that did so
//! since the picture before. "Gravar a lista" writes what is left, with its
//! path and its values, to `cacador.txt` beside the settings.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use super::travel;

static FILE: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn kept_in(settings_file: &std::path::Path) {
    let _ = FILE.set(settings_file.with_file_name("cacador.txt"));
}

/// The body read, and the size of what each of its pointers (and theirs) points at.
const BODY: usize = 0x4000;
const DEEP1: usize = 0x1000;
const DEEP2: usize = 0x800;
const DEEP3: usize = 0x400;
/// How many pointers deep (a component is behind a list behind the body).
const DEPTH: usize = 3;
const REGIONS_MOST: usize = 40_000;
/// The most kept with their values in the file.
const WRITTEN_MOST: usize = 30_000;
/// With this many or fewer left, the list is written at once.
const WRITTEN_AT_ONCE: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Less,
    More,
    Changed,
    Same,
}

impl Change {
    fn name(self) -> &'static str {
        match self {
            Change::Less => "diminuiu",
            Change::More => "aumentou",
            Change::Changed => "mudou",
            Change::Same => "não mudou",
        }
    }
}

/// A number: its region, its word (of four bytes) in it, read as a float or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Found {
    region: u16,
    word: u16,
    float: bool,
}

struct Hunt {
    /// Each region's path from the body: the offsets of the pointers followed.
    paths: Vec<Vec<u16>>,
    /// The picture before, a region each (none: not read then).
    before: Vec<Option<Vec<u32>>>,
    /// What is left, and its values at each picture; none: everything (no change told yet).
    left: Option<Vec<(Found, Vec<u32>)>>,
    steps: Vec<Change>,
}

static HUNT: Mutex<Option<Hunt>> = Mutex::new(None);

fn hunt() -> std::sync::MutexGuard<'static, Option<Hunt>> {
    HUNT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads `len` bytes at `at` as words; none if any is not there.
pub(super) fn words(at: usize, len: usize) -> Option<Vec<u32>> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 || at >> 47 != 0 || at % 4 != 0 {
        return None;
    }
    let mut out = vec![0u32; len / 4];
    let mut got = 0;
    // SAFETY: room for `len` bytes; an address nothing is at makes the call fail.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), len, &mut got) };
    (ok != 0 && got == len).then_some(out)
}

/// Writes one word where one was read before; whether it went.
pub(super) fn poke(at: usize, bits: u32) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut put = 0;
    // SAFETY: four bytes to read from; the caller read the same place first.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, (&raw const bits).cast(), 4, &mut put) };
    ok != 0 && put == 4
}

/// Writes `text` to `name` beside the hunter's list; the word to say.
pub(super) fn beside(name: &str, text: &str) -> (String, bool) {
    match FILE.get().map(|f| std::fs::write(f.with_file_name(name), text)) {
        Some(Ok(())) => (format!("Gravado em {name}."), true),
        _ => (format!("{name} não pôde ser gravado."), false),
    }
}

/// `0x1f` or `1f`, as written in an order.
fn hex(s: &str) -> Option<usize> {
    usize::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// The words (0x800 bytes) a path of offsets from the body leads to, to
/// `ver.txt`: each as a float, a whole number and a pointer.
fn see(args: &[&str]) -> (String, bool) {
    let path: Option<Vec<u16>> = args.iter().map(|a| hex(a).and_then(|v| u16::try_from(v).ok())).collect();
    let (Some(path), Some(body)) = (path, travel::body()) else {
        return ("Caminho não entendido, ou personagem não achado.".to_owned(), false);
    };
    let Some((at, w)) = resolve(body, &path).and_then(|at| Some((at, words(at, 0x800)?))) else {
        return ("O caminho não leva a nada agora.".to_owned(), false);
    };
    beside("ver.txt", &format!("# {} em 0x{at:x}\r\n{}", path_text(&path), shown(&w)))
}

/// The same for an address (`exe+0x..` too).
fn see_at(arg: &str) -> (String, bool) {
    let at = match arg.strip_prefix("exe+") {
        Some(off) => hex(off).and_then(|o| Some(travel::image()?.0 + o)),
        None => hex(arg),
    };
    match at.and_then(|at| Some((at, words(at, 0x800)?))) {
        Some((at, w)) => beside("ver.txt", &format!("# 0x{at:x}\r\n{}", shown(&w))),
        None => ("Nada nesse endereço.".to_owned(), false),
    }
}

fn shown(w: &[u32]) -> String {
    let image = travel::image().unwrap_or((0, 0));
    let mut out = String::new();
    for (i, two) in w.chunks_exact(2).enumerate() {
        let p = (two[0] as u64 | (two[1] as u64) << 32) as usize;
        let p = if (image.0..image.0 + image.1).contains(&p) { format!("exe+0x{:x}", p - image.0) } else { format!("0x{p:x}") };
        out += &format!("+0x{:03x} | {} {} | {} {} | {p}\r\n", i * 8, f32::from_bits(two[0]), f32::from_bits(two[1]), two[0] as i32, two[1] as i32);
    }
    out
}

/// The pointers in `w` (as addresses of the heap: not in the title's image).
fn pointers(w: &[u32], image: (usize, usize)) -> impl Iterator<Item = (u16, usize)> + '_ {
    (0..w.len() / 2).filter_map(move |i| {
        let p = (w[2 * i] as u64 | (w[2 * i + 1] as u64) << 32) as usize;
        let heap = p >= 0x1_0000 && p >> 47 == 0 && p % 8 == 0 && !(image.0..image.0 + image.1).contains(&p);
        heap.then_some(((i * 8) as u16, p))
    })
}

fn size_of(path: &[u16]) -> usize {
    match path.len() {
        0 => BODY,
        1 => DEEP1,
        2 => DEEP2,
        _ => DEEP3,
    }
}

/// Where a path leads now.
pub(super) fn resolve(body: usize, path: &[u16]) -> Option<usize> {
    let mut at = body;
    for off in path {
        let w = words(at + *off as usize, 8)?;
        at = (w[0] as u64 | (w[1] as u64) << 32) as usize;
    }
    Some(at)
}

/// The regions of a first picture: the body, what it points at, and what those point at.
fn regions(body: usize, image: (usize, usize)) -> (Vec<Vec<u16>>, Vec<Option<Vec<u32>>>) {
    let mut seen = std::collections::HashSet::new();
    let mut paths: Vec<Vec<u16>> = vec![Vec::new()];
    let mut read: Vec<Option<Vec<u32>>> = vec![words(body, BODY)];
    seen.insert(body);
    let mut i = 0;
    while i < paths.len() && paths.len() < REGIONS_MOST {
        if paths[i].len() < DEPTH {
            if let Some(w) = read[i].clone() {
                for (off, p) in pointers(&w, image) {
                    if paths.len() >= REGIONS_MOST {
                        break;
                    }
                    let mut path = paths[i].clone();
                    path.push(off);
                    if !seen.insert(p) {
                        continue;
                    }
                    if let Some(w) = words(p, size_of(&path)) {
                        paths.push(path);
                        read.push(Some(w));
                    }
                }
            }
        }
        i += 1;
    }
    (paths, read)
}

fn plausible_float(bits: u32) -> bool {
    let x = f32::from_bits(bits);
    x.is_finite() && x.abs() < 1.0e6 && (x == 0.0 || x.abs() > 1.0e-4)
}

fn kept(change: Change, float: bool, was: u32, now: u32) -> bool {
    if float && !(plausible_float(was) && plausible_float(now)) {
        return false;
    }
    if !float && (was as i32).unsigned_abs() > 10_000_000 {
        return false;
    }
    let order = if float { f32::from_bits(now).partial_cmp(&f32::from_bits(was)) } else { Some((now as i32).cmp(&(was as i32))) };
    match change {
        Change::Less => order == Some(std::cmp::Ordering::Less),
        Change::More => order == Some(std::cmp::Ordering::Greater),
        Change::Changed => was != now,
        Change::Same => was == now,
    }
}

/// Takes the first picture; the word to say.
pub(crate) fn start() -> (String, bool) {
    let (Some(body), Some(image)) = (travel::body(), travel::image()) else {
        return ("O personagem não foi achado agora.".to_owned(), false);
    };
    let (paths, before) = regions(body, image);
    let n = paths.len();
    *hunt() = Some(Hunt { paths, before, left: None, steps: Vec::new() });
    tracing::info!(regions = n, "the F7 menu's hunter: first picture");
    (format!("Foto tirada ({n} partes). Agora mude a coisa no jogo e diga o que aconteceu."), true)
}

/// A new picture to compare with, what is left kept as it is (the life may
/// come back between two falls: the picture before each is taken anew).
pub(crate) fn rebase() -> bool {
    let mut guard = hunt();
    let (Some(h), Some(body)) = (guard.as_mut(), travel::body()) else { return false };
    h.before = h.paths.iter().map(|p| resolve(body, p).and_then(|at| words(at, size_of(p)))).collect();
    true
}

/// Keeps what did `change` since the picture before; the word to say.
pub(crate) fn tell(change: Change) -> (String, bool) {
    let mut guard = hunt();
    let Some(h) = guard.as_mut() else {
        return ("Use \"Começar\" antes.".to_owned(), false);
    };
    let Some(body) = travel::body() else {
        return ("O personagem não foi achado agora.".to_owned(), false);
    };
    let now: Vec<Option<Vec<u32>>> = h.paths.iter().map(|p| resolve(body, p).and_then(|at| words(at, size_of(p)))).collect();
    let all = h.left.is_none();
    let mut left = Vec::new();
    let mut check = |f: Found, mut seen: Vec<u32>| {
        let (Some(was), Some(is)) = (&h.before[f.region as usize], &now[f.region as usize]) else { return };
        let (was, is) = (was[f.word as usize], is[f.word as usize]);
        if kept(change, f.float, was, is) {
            if seen.is_empty() {
                seen.push(was);
            }
            seen.push(is);
            left.push((f, seen));
        }
    };
    if all {
        for (r, w) in h.before.iter().enumerate() {
            let Some(w) = w else { continue };
            for word in 0..w.len() {
                for float in [true, false] {
                    check(Found { region: r as u16, word: word as u16, float }, Vec::new());
                }
            }
        }
    } else {
        for (f, seen) in h.left.take().unwrap_or_default() {
            check(f, seen);
        }
    }
    h.before = now;
    h.steps.push(change);
    let n = left.len();
    h.left = Some(left);
    tracing::info!(step = change.name(), left = n, "the F7 menu's hunter");
    drop(guard);
    if n <= WRITTEN_AT_ONCE {
        let _ = write_file();
    }
    (format!("{}: sobram {n}.", capital(change.name())), n > 0)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The hunt of the player's life done alone: the player is dropped from
/// `DROP_HEIGHT` a few times and the pictures taken in between.
const DROP_HEIGHT: f32 = 10.0;
const DROPS: usize = 3;
static ALONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn alone_running() -> bool {
    ALONE.load(std::sync::atomic::Ordering::Acquire)
}

/// Starts the hunt of the life alone; the word to say.
pub(crate) fn life_alone() -> (String, bool) {
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    if travel::body().is_none() {
        return ("O personagem não foi achado agora.".to_owned(), false);
    }
    if ALONE.swap(true, Ordering::AcqRel) {
        return ("A caça sozinha já está rodando.".to_owned(), false);
    }
    let spawned = std::thread::Builder::new().name("wtv-f7-hunt".into()).spawn(|| {
        let say = |text: String, good: bool| super::status(&text, good);
        // (The menu is closed by then, or the drops wait for the player to rest.)
        std::thread::sleep(Duration::from_secs(2));
        let (text, good) = start();
        say(text, good);
        let mut done = good;
        for round in 1..=DROPS {
            if !done {
                break;
            }
            // (The drop rests first: the picture just before it.)
            std::thread::sleep(Duration::from_secs(3));
            rebase();
            if !travel::drop_from(DROP_HEIGHT) {
                say("A queda não deu certo: o personagem não subiu.".to_owned(), false);
                done = false;
                break;
            }
            std::thread::sleep(Duration::from_millis(2500));
            let (text, _) = tell(Change::Less);
            say(format!("Caça da vida, queda {round} de {DROPS}: {text}"), true);
            tracing::info!(round, left = ?left(), "the F7 menu's hunter: life, alone");
            if left().is_some_and(|n| n <= 3) {
                break;
            }
        }
        if done {
            let (text, good) = write_file();
            say(format!("Caça da vida terminada. {text}"), good);
        }
        ALONE.store(false, Ordering::Release);
    });
    if spawned.is_err() {
        ALONE.store(false, Ordering::Release);
        return ("A caça não pôde começar.".to_owned(), false);
    }
    ("Caça da vida começando: feche o menu e não mexa no personagem por uns 40 segundos.".to_owned(), true)
}

/// Orders of a file (`caca.txt`), one a line, done in order on a thread of
/// their own: `comecar`, `foto` (a new picture, what is left kept), `menos`,
/// `mais`, `mudou`, `igual`, `cair <metros>`, `esperar <segundos>`, `gravar`;
/// by value (`wide.rs`): `procurar <n>`, `agora <n>`, `agora_menos`,
/// `agora_mais`, `agora_igual`, `gravar_procura`, `quem <endereço> [perto]`;
/// to look and try: `ver <desvio>...`, `ver_em <endereço>`, `por <endereço>
/// <n> [inteiro]`, `vida` (fills it), `invencivel` (on or off).
pub(crate) fn orders(text: &str) {
    use std::time::Duration;
    let lines: Vec<String> = text.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let _ = std::thread::Builder::new().name("wtv-f7-orders-run".into()).spawn(move || {
        let mut done = String::new();
        for line in lines {
            let args: Vec<&str> = line.split_whitespace().collect();
            let (order, args) = (args[0], &args[1..]);
            let number = |i: usize| args.get(i).and_then(|a| a.replace(',', ".").parse::<f64>().ok());
            let arg = number(0).map(|v| v as f32);
            let (text, good) = match order {
                "comecar" => start(),
                "foto" => (if rebase() { "Foto nova." } else { "Sem caça." }.to_owned(), true),
                "menos" => tell(Change::Less),
                "mais" => tell(Change::More),
                "mudou" => tell(Change::Changed),
                "igual" => tell(Change::Same),
                "gravar" => write_file(),
                "procurar" if arg.is_some() => super::wide::look(number(0).unwrap_or(0.0)),
                "agora" if arg.is_some() => super::wide::now_is(number(0).unwrap_or(0.0)),
                "agora_menos" => super::wide::now_did(std::cmp::Ordering::Less),
                "agora_mais" => super::wide::now_did(std::cmp::Ordering::Greater),
                "agora_igual" => super::wide::now_did(std::cmp::Ordering::Equal),
                "gravar_procura" => super::wide::write_file(),
                "quem" if !args.is_empty() => match hex(args[0]) {
                    Some(at) => super::wide::who(at, args.get(1).and_then(|a| hex(a)).unwrap_or(0x800)),
                    None => ("Endereço não entendido.".to_owned(), false),
                },
                "ver" => see(args),
                "ver_em" if !args.is_empty() => see_at(args[0]),
                "por" if args.len() >= 2 => match (hex(args[0]), number(1)) {
                    (Some(at), Some(v)) if words(at, 4).is_some() => {
                        let bits = if args.get(2) == Some(&"inteiro") { v as i32 as u32 } else { (v as f32).to_bits() };
                        let good = poke(at, bits);
                        (format!("{} em 0x{at:x}: {}", v, if good { "posto" } else { "não foi" }), good)
                    }
                    _ => ("Endereço ou número não entendido.".to_owned(), false),
                },
                "vida" => super::life::fill(),
                "invencivel" => (if super::life::toggle() { "Invencível ligado." } else { "Invencível desligado." }.to_owned(), true),
                "cair" => {
                    let h = arg.unwrap_or(DROP_HEIGHT).clamp(1.0, 40.0);
                    (format!("Queda de {h} m: {}", if travel::drop_from(h) { "foi" } else { "não subiu" }), true)
                }
                "esperar" => {
                    std::thread::sleep(Duration::from_secs_f32(arg.unwrap_or(1.0).clamp(0.0, 120.0)));
                    continue;
                }
                _ => (format!("Pedido não entendido: {line}"), false),
            };
            tracing::info!(line, text, "the F7 menu's hunter: an order");
            done += &format!("{line} = {text}\r\n");
            let _ = beside("caca-feita.txt", &done);
            super::status(&text, good);
        }
    });
}

/// How many are left (none: no hunt; `usize::MAX`: everything).
pub(crate) fn left() -> Option<usize> {
    hunt().as_ref().map(|h| h.left.as_ref().map_or(usize::MAX, Vec::len))
}

fn path_text(path: &[u16]) -> String {
    let mut out = "corpo".to_owned();
    for off in path {
        out += &format!(" ->[+0x{off:x}]");
    }
    out
}

/// Writes what is left to `cacador.txt`; the word to say.
pub(crate) fn write_file() -> (String, bool) {
    let h = hunt();
    let Some(h) = h.as_ref() else {
        return ("Use \"Começar\" antes.".to_owned(), false);
    };
    let Some(left) = &h.left else {
        return ("Diga o que mudou ao menos uma vez antes de gravar.".to_owned(), false);
    };
    let Some(file) = FILE.get() else {
        return ("A pasta do jogo não foi achada.".to_owned(), false);
    };
    let mut out = format!(
        "# Caçador do menu F7: {} candidatos depois de: {}\r\n# caminho | número em bytes | tipo | valores (primeira foto > ... > agora)\r\n",
        left.len(),
        h.steps.iter().map(|s| s.name()).collect::<Vec<_>>().join(", ")
    );
    for (f, seen) in left.iter().take(WRITTEN_MOST) {
        let value = seen
            .iter()
            .map(|bits| if f.float { format!("{}", f32::from_bits(*bits)) } else { format!("{}", *bits as i32) })
            .collect::<Vec<_>>()
            .join(" > ");
        out += &format!("{} | +0x{:x} | {} | {value}\r\n", path_text(&h.paths[f.region as usize]), f.word as usize * 4, if f.float { "float" } else { "inteiro" });
    }
    if left.len() > WRITTEN_MOST {
        out += &format!("# ... e mais {}\r\n", left.len() - WRITTEN_MOST);
    }
    match std::fs::write(file, out) {
        Ok(()) => (format!("Lista gravada em {} ({} linhas).", file.file_name().and_then(|n| n.to_str()).unwrap_or("cacador.txt"), left.len().min(WRITTEN_MOST)), true),
        Err(_) => ("A lista não pôde ser gravada.".to_owned(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_told_apart_as_floats_and_whole_numbers() {
        let f = |x: f32| x.to_bits();
        assert!(kept(Change::Less, true, f(200.0), f(150.0)));
        assert!(!kept(Change::Less, true, f(150.0), f(200.0)));
        assert!(kept(Change::More, true, f(-1.0), f(0.0)));
        assert!(!kept(Change::Less, true, f(f32::NAN), f(1.0)), "not a number is never kept");
        assert!(!kept(Change::Less, true, f(1.0e9), f(1.0)), "too big is not a game's value");
        assert!(kept(Change::More, false, 2, 3));
        assert!(kept(Change::Less, false, 0, (-1i32) as u32));
        assert!(!kept(Change::More, false, 0x4000_0000, 0x4000_0001), "a pointer's half is not a count");
        assert!(kept(Change::Same, false, 7, 7) && !kept(Change::Changed, false, 7, 7));
    }

    #[test]
    fn pointers_into_the_image_are_not_followed() {
        let image = (0x1_4000_0000usize, 0x100_0000usize);
        let heap = 0x2_0000_1000u64;
        let inside = 0x1_4000_2000u64;
        let w = [heap as u32, (heap >> 32) as u32, inside as u32, (inside >> 32) as u32, 5, 0];
        let found: Vec<_> = pointers(&w, image).collect();
        assert_eq!(found, [(0, heap as usize)]);
        assert_eq!(path_text(&[0x20, 0x8]), "corpo ->[+0x20] ->[+0x8]");
    }

    #[test]
    fn without_the_title_nothing_is_read() {
        assert!(!start().1);
        assert!(!tell(Change::Less).1);
        assert_eq!(left(), None);
    }
}
