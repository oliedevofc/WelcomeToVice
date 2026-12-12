//! The controller (XInput, and PlayStation pads read by `sony`): its buttons become the same commands as the
//! keyboard's, and only while the launcher is in front (the title's own window gets them otherwise). A slot with
//! nothing in it is asked again only every two seconds: asking an empty slot is slow.

mod sony;

use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::XboxController::*;

pub use sony::Kind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// What the keyboard and the controller both ask for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Move(Dir),
    Select,
    Back,
    /// A setting back to its default (X, Delete).
    Reset,
    /// A value typed (Y, F2).
    Write,
    /// The tab before or after (LB, RB, Q, E).
    Tab(i32),
    Menu,
    /// A page down or up (the triggers).
    Scroll(f32),
    /// The launcher's own window: full screen or a window.
    Window,
}

/// How a controller's battery stands: wired, or its level from 0 (empty) to 3 (full).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    Wired,
    Level(u8),
    Unknown,
}

#[derive(Default)]
pub struct Pads {
    pub on: [bool; 4],
    pub power: [Option<Power>; 4],
    /// The PlayStation pads connected: their kind and whether by Bluetooth.
    pub sony: Vec<(Kind, bool)>,
    /// The PlayStation pad an XInput slot only repeats (DS4Windows, Steam make an Xbox pad of it): found when both
    /// press the same buttons.
    pub mirror: [Option<usize>; 4],
    /// The pad last pressed is a PlayStation pad: its buttons are shown by their shapes.
    pub playstation: bool,
    /// All the pads' buttons together, so that a pad and its repeat press once.
    last: u16,
    triggers: [bool; 2],
    empty_after: Option<Instant>,
    power_after: Option<Instant>,
    held: Option<(Dir, Instant)>,
}

const FIRST_REPEAT: Duration = Duration::from_millis(380);
const REPEAT: Duration = Duration::from_millis(110);

fn direction(g: &XINPUT_GAMEPAD) -> Option<Dir> {
    let b = g.wButtons;
    if b & XINPUT_GAMEPAD_DPAD_UP != 0 {
        return Some(Dir::Up);
    }
    if b & XINPUT_GAMEPAD_DPAD_DOWN != 0 {
        return Some(Dir::Down);
    }
    if b & XINPUT_GAMEPAD_DPAD_LEFT != 0 {
        return Some(Dir::Left);
    }
    if b & XINPUT_GAMEPAD_DPAD_RIGHT != 0 {
        return Some(Dir::Right);
    }
    let (x, y) = (i32::from(g.sThumbLX), i32::from(g.sThumbLY));
    const FAR: i32 = 18000;
    if x.abs().max(y.abs()) < FAR {
        return None;
    }
    Some(if x.abs() > y.abs() {
        if x > 0 { Dir::Right } else { Dir::Left }
    } else if y > 0 {
        Dir::Up
    } else {
        Dir::Down
    })
}

fn power(slot: u32) -> Power {
    let mut info = XINPUT_BATTERY_INFORMATION::default();
    // SAFETY: a plain structure for the call to fill.
    if unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut info) } != 0 {
        return Power::Unknown;
    }
    match info.BatteryType {
        BATTERY_TYPE_WIRED => Power::Wired,
        BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => Power::Level(info.BatteryLevel.min(3)),
        _ => Power::Unknown,
    }
}

impl Pads {
    pub fn any(&self) -> bool {
        self.on.iter().any(|on| *on) || !self.sony.is_empty()
    }
    /// The PlayStation pad shown in an empty XInput slot (the engine gives them to the title the same way: the first
    /// empty slot the first one not repeated elsewhere, and so on).
    pub fn sony_in(&self, slot: usize) -> Option<(Kind, bool)> {
        if self.on[slot] {
            return None;
        }
        let before = self.on[..slot].iter().filter(|on| !**on).count();
        (0..self.sony.len()).filter(|r| !self.mirror.contains(&Some(*r))).nth(before).map(|r| self.sony[r])
    }
    /// How many pads there are, a PlayStation pad and its repeat counted once.
    pub fn count(&self) -> usize {
        let xinput = self.on.iter().zip(&self.mirror).filter(|(on, m)| **on && m.is_none()).count();
        xinput + self.sony.len()
    }
    /// Reads the controllers. With `input`, what was pressed since the last time (a direction held repeats);
    /// without, only which are there. The second value says whether that changed.
    pub fn poll(&mut self, input: bool) -> (Vec<Cmd>, bool) {
        let now = Instant::now();
        let look_empty = self.empty_after.is_none_or(|t| now >= t);
        if look_empty {
            self.empty_after = Some(now + Duration::from_secs(2));
        }
        let look_power = self.power_after.is_none_or(|t| now >= t);
        if look_power {
            self.power_after = Some(now + Duration::from_secs(30));
        }
        let mut out = Vec::new();
        let mut changed = false;
        let mut held = None;
        let mut triggers = [false; 2];
        let sony = sony::pads();
        let kinds: Vec<(Kind, bool)> = sony.iter().map(|(k, bt, _)| (*k, *bt)).collect();
        if kinds != self.sony {
            // (The pads' order changed: the repeats are found again.)
            self.sony = kinds;
            self.mirror = [None; 4];
            changed = true;
        }
        // Every pad's state, and whether it is a PlayStation pad (or its repeat).
        let mut pads: Vec<(XINPUT_GAMEPAD, bool)> = Vec::new();
        for slot in 0..4usize {
            if !self.on[slot] && !look_empty {
                continue;
            }
            let mut state = XINPUT_STATE::default();
            // SAFETY: a plain structure for the call to fill.
            let there = unsafe { XInputGetState(slot as u32, &mut state) } == 0;
            if there != self.on[slot] {
                self.on[slot] = there;
                changed = true;
                self.power[slot] = there.then(|| power(slot as u32));
                self.mirror[slot] = None;
            } else if there && look_power {
                let p = Some(power(slot as u32));
                changed |= p != self.power[slot];
                self.power[slot] = p;
            }
            if !there {
                continue;
            }
            let g = state.Gamepad;
            if g.wButtons != 0 && self.mirror[slot].is_none() {
                let found = (0..sony.len())
                    .find(|&r| !self.mirror.contains(&Some(r)) && sony[r].2.is_some_and(|s| s.wButtons == g.wButtons));
                if found.is_some() {
                    self.mirror[slot] = found;
                    changed = true;
                }
            }
            pads.push((g, self.mirror[slot].is_some()));
        }
        pads.extend(sony.iter().filter_map(|(_, _, state)| state.map(|s| (s, true))));
        let all = pads.iter().fold(0, |all, (g, _)| all | g.wButtons);
        let pressed = all & !self.last;
        self.last = all;
        for (bit, cmd) in [
            (XINPUT_GAMEPAD_A, Cmd::Select),
            (XINPUT_GAMEPAD_B, Cmd::Back),
            (XINPUT_GAMEPAD_X, Cmd::Reset),
            (XINPUT_GAMEPAD_Y, Cmd::Write),
            (XINPUT_GAMEPAD_LEFT_SHOULDER, Cmd::Tab(-1)),
            (XINPUT_GAMEPAD_RIGHT_SHOULDER, Cmd::Tab(1)),
            (XINPUT_GAMEPAD_START, Cmd::Menu),
        ] {
            if pressed & bit != 0 {
                out.push(cmd);
            }
        }
        // The glyphs are the pad's that pressed (a PlayStation pad's, if one of them has what was pressed).
        let moved = |g: &XINPUT_GAMEPAD| g.wButtons & pressed != 0 || direction(g).is_some() || g.bLeftTrigger > 120 || g.bRightTrigger > 120;
        if pads.iter().any(|(g, _)| moved(g)) {
            let ps = pads.iter().any(|(g, ps)| *ps && moved(g));
            if ps != self.playstation {
                self.playstation = ps;
                changed = true;
            }
        }
        for (g, _) in &pads {
            held = held.or(direction(g));
            triggers[0] |= g.bLeftTrigger > 120;
            triggers[1] |= g.bRightTrigger > 120;
        }
        for (n, by) in [(0, -1.0), (1, 1.0)] {
            if triggers[n] && !self.triggers[n] {
                out.push(Cmd::Scroll(by));
            }
        }
        self.triggers = triggers;
        match (held, self.held) {
            (Some(d), Some((was, at))) if d == was => {
                if now >= at {
                    out.push(Cmd::Move(d));
                    self.held = Some((d, now + REPEAT));
                }
            }
            (Some(d), _) => {
                out.push(Cmd::Move(d));
                self.held = Some((d, now + FIRST_REPEAT));
            }
            (None, _) => self.held = None,
        }
        if !input {
            out.clear();
            self.held = None;
        }
        (out, changed)
    }
}
