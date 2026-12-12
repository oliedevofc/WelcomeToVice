//! Scripted gamepad input, `LARP_INPUT_SCRIPT=<path>`: timed steps that
//! press host pad slot 0's buttons, sticks and triggers, for runs nobody
//! plays. Slot 0 is then always connected: the script's state on top of the
//! host pad there (buttons added, a stick or trigger the script sets taking
//! its value), or the script's alone with none there. The steps run in the
//! poll thread, so a reading is made per change of the merged state.
//!
//! One step a line, `#` starts a comment:
//!
//! ```text
//! <when> <what>
//! <when>: <seconds>s since the process started | f<frame> (frames begun)
//! <what>: press <button> [<ms>]   down, held <ms> (150), up
//!         down <button> | up <button>
//!         stick <l|r> <x> <y>     -1 to 1, up positive; held until the
//!                                 next; 0 0 hands it back to the host
//!         trigger <l|r> <v>       0 to 1; 0 hands it back to the host
//!         key <key> [<ms>]        a key of the keyboard down, held <ms>
//!                                 (150), up (Welcome to Vice)
//!         keydown <key> | keyup <key>
//! ```
//!
//! Keys: a letter or a digit, SPACE, ENTER, ESC, TAB, SHIFT, CTRL or a
//! virtual code `0x..`; they are held on top of the host's keyboard.
//! Buttons: A, B, X, Y, MENU, VIEW, UP, DOWN, LEFT, RIGHT, LEFT_SHOULDER,
//! RIGHT_SHOULDER, LEFT_STICK, RIGHT_STICK (any case). Each step happens
//! once, at the first poll at or after its moment; steps due at the same
//! poll happen in file order. A bad line refuses the whole script.

use std::fmt;
use std::time::{Duration, Instant};

use super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, Source, UP, VIEW, X, Y,
};

const BUTTONS: [(&str, u32); 14] = [
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("MENU", MENU),
    ("VIEW", VIEW),
    ("UP", UP),
    ("DOWN", DOWN),
    ("LEFT", LEFT),
    ("RIGHT", RIGHT),
    ("LEFT_SHOULDER", LEFT_SHOULDER),
    ("RIGHT_SHOULDER", RIGHT_SHOULDER),
    ("LEFT_STICK", LEFT_STICK),
    ("RIGHT_STICK", RIGHT_STICK),
];

const PRESS: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Seconds(Duration),
    Frame(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Press(u32, Duration),
    Down(u32),
    Up(u32),
    /// Left (0) or right (1), x, y.
    Stick(usize, f32, f32),
    Trigger(usize, f32),
    /// A key of the keyboard (its virtual code).
    Key(u8, Duration),
    KeyDown(u8),
    KeyUp(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    when: When,
    what: What,
}

fn button_name(bit: u32) -> &'static str {
    BUTTONS.iter().find(|b| b.1 == bit).map_or("?", |b| b.0)
}

fn side_name(side: usize) -> &'static str {
    if side == 0 { "l" } else { "r" }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            What::Press(b, held) => write!(f, "press {} {} ms", button_name(b), held.as_millis()),
            What::Down(b) => write!(f, "down {}", button_name(b)),
            What::Up(b) => write!(f, "up {}", button_name(b)),
            What::Stick(s, x, y) => write!(f, "stick {} {x} {y}", side_name(s)),
            What::Trigger(s, v) => write!(f, "trigger {} {v}", side_name(s)),
            What::Key(k, held) => write!(f, "key {k:#04x} {} ms", held.as_millis()),
            What::KeyDown(k) => write!(f, "keydown {k:#04x}"),
            What::KeyUp(k) => write!(f, "keyup {k:#04x}"),
        }
    }
}

/// A key's virtual code from its name (see the module's notes).
fn key(word: &str) -> Result<u8, String> {
    const NAMED: [(&str, u8); 6] =
        [("SPACE", 0x20), ("ENTER", 0x0d), ("ESC", 0x1b), ("TAB", 0x09), ("SHIFT", 0xa0), ("CTRL", 0xa2)];
    if let Some(&(_, vk)) = NAMED.iter().find(|n| n.0.eq_ignore_ascii_case(word)) {
        return Ok(vk);
    }
    if let Some(hex) = word.strip_prefix("0x") {
        return u8::from_str_radix(hex, 16)
            .ok()
            .filter(|&vk| vk >= 0x08)
            .ok_or_else(|| format!("`{word}` is no virtual code"));
    }
    match word.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => Ok(c.to_ascii_uppercase()),
        _ => Err(format!("unknown key `{word}`")),
    }
}

fn when(word: &str) -> Result<When, String> {
    if let Some(frame) = word.strip_prefix('f') {
        frame
            .parse()
            .map(When::Frame)
            .map_err(|_| format!("bad frame `{word}`"))
    } else if let Some(seconds) = word.strip_suffix('s') {
        seconds
            .parse::<f64>()
            .ok()
            .filter(|s| *s >= 0.0)
            .and_then(|s| Duration::try_from_secs_f64(s).ok())
            .map(When::Seconds)
            .ok_or_else(|| format!("bad time `{word}`"))
    } else {
        Err(format!("`{word}` is no time (`<seconds>s` or `f<frame>`)"))
    }
}

fn button(word: &str) -> Result<u32, String> {
    BUTTONS
        .iter()
        .find(|b| b.0.eq_ignore_ascii_case(word))
        .map(|b| b.1)
        .ok_or_else(|| format!("unknown button `{word}`"))
}

fn side(word: &str) -> Result<usize, String> {
    match word {
        "l" | "L" => Ok(0),
        "r" | "R" => Ok(1),
        _ => Err(format!("`{word}` is neither l nor r")),
    }
}

fn level(word: &str, low: f32) -> Result<f32, String> {
    word.parse::<f32>()
        .ok()
        .filter(|v| (low..=1.0).contains(v))
        .ok_or_else(|| format!("`{word}` is not a number from {low} to 1"))
}

fn hold(ms: &str) -> Result<Duration, String> {
    ms.parse::<u64>()
        .ok()
        .filter(|&ms| ms > 0)
        .map(Duration::from_millis)
        .ok_or_else(|| format!("`{ms}` is no hold in milliseconds"))
}

fn what(words: &[&str]) -> Result<What, String> {
    Ok(match words {
        ["press", b] => What::Press(button(b)?, PRESS),
        ["press", b, ms] => What::Press(button(b)?, hold(ms)?),
        ["down", b] => What::Down(button(b)?),
        ["up", b] => What::Up(button(b)?),
        ["stick", s, x, y] => What::Stick(side(s)?, level(x, -1.0)?, level(y, -1.0)?),
        ["trigger", s, v] => What::Trigger(side(s)?, level(v, 0.0)?),
        ["key", k] => What::Key(key(k)?, PRESS),
        ["key", k, ms] => What::Key(key(k)?, hold(ms)?),
        ["keydown", k] => What::KeyDown(key(k)?),
        ["keyup", k] => What::KeyUp(key(k)?),
        _ => return Err("not a step (press, down, up, stick, trigger, key, keydown, keyup)".into()),
    })
}

/// The steps of a script, or the first bad line (from 1) and what is wrong.
/// A UTF-8 byte order mark before the first line is skipped.
fn parse(text: &str) -> Result<Vec<Step>, (usize, String)> {
    let mut steps = Vec::new();
    for (i, line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        let step = when(first).and_then(|when| what(rest).map(|what| Step { when, what }));
        steps.push(step.map_err(|e| (i + 1, e))?);
    }
    Ok(steps)
}

#[cfg(test)]
mod parse_tests {
    use super::{What, When, X, parse};
    use std::time::Duration;

    /// PowerShell 5's `-Encoding UTF8` and Notepad's "UTF-8 with BOM" start the file
    /// with a byte order mark; the first step is still read.
    #[test]
    fn a_byte_order_mark_does_not_refuse_the_script() {
        let steps = parse("\u{FEFF}1s press X\r\nf10 down X\r\n").expect("the script is read");
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].when, When::Seconds(Duration::from_secs(1)));
        assert_eq!(steps[0].what, What::Press(X, Duration::from_millis(150)));
        assert_eq!(steps[1].when, When::Frame(10));
        // A bad line is still named by its number.
        assert_eq!(parse("\u{FEFF}1s press X\nnope\n").unwrap_err().0, 2);
    }
}

/// The host's input with the script's pad on host slot 0.
struct Scripted {
    host: Box<dyn Source>,
    started: Instant,
    /// Steps still to happen, in file order.
    pending: Vec<Step>,
    buttons: u32,
    /// A press's release: when, and the button.
    releases: Vec<(Instant, u32)>,
    sticks: [Option<(f32, f32)>; 2],
    triggers: [Option<f32>; 2],
    /// Keys of the keyboard held (virtual codes), and a key's release.
    keys: Vec<u8>,
    key_releases: Vec<(Instant, u8)>,
    /// Whether the real keyboard is read too (`LARP_INPUT_SCRIPT_REAL_KEYS=1`):
    /// a scripted run is one nobody plays, and its window may come to the
    /// front by itself, so by default only the script's keys are held.
    real_keys: bool,
}

impl Scripted {
    /// Brings the script up to now: releases first, so a press made in this
    /// poll is seen down by at least one reading.
    fn advance(&mut self) {
        let now = Instant::now();
        let buttons = &mut self.buttons;
        self.releases.retain(|&(at, bit)| {
            let due = at <= now;
            if due {
                *buttons &= !bit;
            }
            !due
        });
        let keys = &mut self.keys;
        self.key_releases.retain(|&(at, vk)| {
            let due = at <= now;
            if due {
                keys.retain(|&k| k != vk);
            }
            !due
        });
        if self.pending.is_empty() {
            return;
        }
        let elapsed = now.saturating_duration_since(self.started);
        let frame = larp_gpu::frame::current();
        let due = |s: &Step| match s.when {
            When::Seconds(at) => elapsed >= at,
            When::Frame(at) => frame >= at,
        };
        let (due, left): (Vec<Step>, Vec<Step>) =
            std::mem::take(&mut self.pending).into_iter().partition(due);
        self.pending = left;
        for step in due {
            tracing::debug!(
                "input script: frame {frame}, {:.1} s: {}",
                elapsed.as_secs_f64(),
                step.what
            );
            // A button's latest step decides when it goes up: a release an
            // earlier press left pending is dropped.
            match step.what {
                What::Press(bit, held) => {
                    self.buttons |= bit;
                    self.releases.retain(|&(_, b)| b != bit);
                    self.releases.push((now + held, bit));
                }
                What::Down(bit) => {
                    self.buttons |= bit;
                    self.releases.retain(|&(_, b)| b != bit);
                }
                What::Up(bit) => {
                    self.buttons &= !bit;
                    self.releases.retain(|&(_, b)| b != bit);
                }
                What::Stick(s, x, y) => self.sticks[s] = (x != 0.0 || y != 0.0).then_some((x, y)),
                What::Trigger(s, v) => self.triggers[s] = (v != 0.0).then_some(v),
                What::Key(vk, held) => {
                    if !self.keys.contains(&vk) {
                        self.keys.push(vk);
                    }
                    self.key_releases.push((now + held, vk));
                }
                What::KeyDown(vk) => {
                    if !self.keys.contains(&vk) {
                        self.keys.push(vk);
                    }
                }
                What::KeyUp(vk) => self.keys.retain(|&k| k != vk),
            }
        }
    }

    /// The host pad with the script's state on top.
    fn over(&self, pad: PadState) -> PadState {
        let [(left_x, left_y), (right_x, right_y)] = [
            self.sticks[0].unwrap_or((pad.left_x, pad.left_y)),
            self.sticks[1].unwrap_or((pad.right_x, pad.right_y)),
        ];
        PadState {
            buttons: pad.buttons | self.buttons,
            left_trigger: self.triggers[0].unwrap_or(pad.left_trigger),
            right_trigger: self.triggers[1].unwrap_or(pad.right_trigger),
            left_x,
            left_y,
            right_x,
            right_y,
        }
    }
}

impl Source for Scripted {
    fn pad(&mut self, slot: usize) -> Option<PadState> {
        let host = self.host.pad(slot);
        if slot != 0 {
            return host;
        }
        self.advance();
        Some(self.over(host.unwrap_or_default()))
    }
    fn keys(&mut self) -> Vec<super::KeyState> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC_EX, MapVirtualKeyW};
        let mut keys = if self.real_keys { self.host.keys() } else { Vec::new() };
        for &vk in &self.keys {
            if keys.iter().all(|k| k.virtual_key != vk) {
                keys.push(super::KeyState {
                    // SAFETY: a plain query.
                    scan_code: unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) },
                    virtual_key: vk,
                    ..Default::default()
                });
            }
        }
        keys
    }
    fn rumbler(&self) -> super::Rumbler {
        self.host.rumbler()
    }
}

/// When the process was created; the script's seconds count from it.
fn process_start() -> Instant {
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let now = Instant::now();
    // FILETIME: 100 ns units since 1601, 11,644,473,600 s before 1970.
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let created = Duration::from_nanos(created.saturating_mul(100));
    let since_1601 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        + Duration::from_secs(11_644_473_600);
    let start = since_1601
        .checked_sub(created)
        .filter(|_| ok != 0 && created != Duration::ZERO)
        .and_then(|age| now.checked_sub(age));
    match start {
        Some(start) => start,
        None => {
            tracing::warn!("input script: no process start time; seconds count from now");
            now
        }
    }
}

/// The host's input, with the script `LARP_INPUT_SCRIPT` names played on
/// slot 0; the host's alone when it is unset, unreadable or has a bad line.
pub(super) fn wrap(host: Box<dyn Source>) -> Box<dyn Source> {
    let Some(path) = std::env::var_os("LARP_INPUT_SCRIPT").filter(|p| !p.is_empty()) else {
        return host;
    };
    let path = std::path::PathBuf::from(path);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            tracing::warn!(path = %path.display(), %e, "input script: not read, none is played");
            return host;
        }
    };
    match parse(&text) {
        Ok(steps) => {
            let started = process_start();
            tracing::info!(
                path = %path.display(),
                steps = steps.len(),
                process_age_s = format_args!("{:.1}", started.elapsed().as_secs_f64()),
                "input script: played on pad slot 0, which is connected from now on"
            );
            Box::new(Scripted {
                host,
                started,
                pending: steps,
                buttons: 0,
                releases: Vec::new(),
                sticks: [None; 2],
                triggers: [None; 2],
                keys: Vec::new(),
                key_releases: Vec::new(),
                real_keys: std::env::var("LARP_INPUT_SCRIPT_REAL_KEYS").is_ok_and(|v| v.trim() == "1"),
            })
        }
        Err((line, e)) => {
            tracing::warn!(path = %path.display(), line, "input script: refused, none is played: {e}");
            host
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoPad;

    impl Source for NoPad {
        fn pad(&mut self, _: usize) -> Option<PadState> {
            None
        }
        fn keys(&mut self) -> Vec<super::super::KeyState> {
            Vec::new()
        }
        fn rumbler(&self) -> super::super::Rumbler {
            Box::new(|_, _, _| {})
        }
    }

    fn scripted(text: &str) -> Scripted {
        Scripted {
            host: Box::new(NoPad),
            started: Instant::now(),
            pending: parse(text).unwrap(),
            buttons: 0,
            releases: Vec::new(),
            sticks: [None; 2],
            triggers: [None; 2],
            keys: Vec::new(),
            key_releases: Vec::new(),
            real_keys: false,
        }
    }

    #[test]
    fn a_held_button_outlasts_an_earlier_press_of_it() {
        // `down` holds the button until an `up`: the release a `press` of the
        // same button left pending must not let it go.
        let mut s = scripted("0s press A 1\n0s down A\n");
        s.advance();
        std::thread::sleep(Duration::from_millis(20));
        s.advance();
        assert_eq!(s.buttons & A, A);

        // A second press holds the button for its own time from when it is made.
        let mut s = scripted("0s press B 1\n0s press B 10000\n");
        s.advance();
        std::thread::sleep(Duration::from_millis(20));
        s.advance();
        assert_eq!(s.buttons & B, B);
    }
}

#[cfg(test)]
mod keys_tests {
    use super::*;

    #[test]
    fn keys_of_the_keyboard_are_steps_too() {
        let steps = parse("1s key w 400
2s keydown SPACE
3s keyup 0x20
f9 key 7").unwrap();
        let whats: Vec<What> = steps.iter().map(|s| s.what).collect();
        assert_eq!(
            whats,
            [
                What::Key(b'W', Duration::from_millis(400)),
                What::KeyDown(0x20),
                What::KeyUp(0x20),
                What::Key(b'7', PRESS)
            ]
        );
        assert!(parse("1s key ww").is_err());
        assert!(parse("1s key 0x02").is_err());
        assert!(parse("1s keydown").is_err());
    }
}
