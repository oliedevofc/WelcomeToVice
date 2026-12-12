//! Diagnostics: `VICTORY_READ_WATCH=1` (10/12, the mouse's click): which code
//! of the title asks about shooting on foot (ATTACK) and which reads the
//! first pad's triggers and buttons itself. The pad's RT shoots and the
//! click does not, though both put the same input's actions on, with the
//! same values and states: so the shot asks something more than the input,
//! or reads the pad itself. Hardware breakpoints (the debug registers, four
//! a thread) on up to four places: per place, the first [`KEYS`] distinct
//! places of code (the instruction after the access and up to [`CALLERS`]
//! callers found on the stack: words that point right after a call), how
//! often each, logged every two seconds as what changed, to line up with the
//! keys' own logs. Then the registers are cleared in every thread they were
//! set in. Nothing of the title changes. The P0b watch of 04/12 (VIctory's
//! `readwatch.rs`), for this base, with the callers.
//!
//! - `VICTORY_READ_WATCH_AT=<s>`: armed that many seconds after the world is
//!   on the screen (30).
//! - `VICTORY_READ_WATCH_FOR=<s>`: for at most so long (240; 600 at most).
//! - `VICTORY_READ_WATCH_PLACES=<who>+<hex>:<length>,...`: up to four; `who`
//!   is `pad` (the first pad), `attack` (shooting's input) or `input<i>` (the
//!   title's input i), or with `.k` the input's k-th action (`attack.0+40:8`:
//!   the pad's own action's flag of being past its point, the first in the
//!   list; ours is after it); lengths 1, 2, 4 or 8, the place aligned to it; by
//!   default `attack+158:8,attack+d0:8,pad+30:8,pad+48:8` (the input's flags
//!   its value is asked by, the start of its value, the pad's buttons now and
//!   before, the values of its first two: the triggers'). Read or write.
//!
//! The exception handler takes a single step only with one of our four bits
//! in DR6; it reads the thread's own stack (within the limits its block
//! gives) and the title's code, notes the place in fixed tables of atomics
//! (no allocation, no lock, no log) and goes on; anything else goes on to the
//! next handler. A thread is suspended only while its registers are read and
//! written. A thread started later is armed at the next look (every 250 ms).
//! The handler stays installed once added: an exception of ours already on
//! its way in another thread must still find it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, EXCEPTION_SINGLE_STEP, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, EXCEPTION_CONTINUE_EXECUTION,
    EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, GetThreadContext, SetThreadContext,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
    THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
};

use super::{DEVICES, GIVEN_KEYS, INPUT, INPUT_NUMBER, INPUTS, INPUTS_AT, INPUTS_COUNT, pointer, word};

/// Of 1.0.2.1: a pad's class (slots 1 to 4 of the devices' table, run P0 of
/// 04/12); shooting on foot's number; the image's size and where its code
/// ends (the callers looked for are in it; past it, read-only data).
const PAD_CLASS: usize = 0x065f_1cc0;
const ATTACK: u32 = 0x07ce_1e61;
/// In an input: how many actions, and the list of pointers to them.
const ACTIONS_COUNT: usize = 0x4;
const ACTIONS_LIST: usize = 0x8;
const IMAGE: usize = 0x0b06_d000;
const CODE_END: usize = 0x05fc_0000;

const DEFAULT: &str = "attack+158:8,attack+d0:8,pad+30:8,pad+48:8";

/// Distinct places of code kept per place watched; callers kept with each.
const KEYS: usize = 64;
const CALLERS: usize = 16;
/// Words of the stack looked at for callers.
const STACK_WORDS: usize = 640;

/// A place of code noted: the instruction after the access, its callers
/// (offsets in the title's image, 0 = none), how often.
struct Entry {
    ready: AtomicBool,
    key: [AtomicUsize; 1 + CALLERS],
    hits: AtomicU32,
}

impl Entry {
    const fn new() -> Self {
        Entry { ready: AtomicBool::new(false), key: [const { AtomicUsize::new(0) }; 1 + CALLERS], hits: AtomicU32::new(0) }
    }
}

static TABLE: [[Entry; KEYS]; 4] = [const { [const { Entry::new() }; KEYS] }; 4];
static NEXT: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static OUTSIDE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static FULL: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
/// The title's image, for the handler.
static TITLE: AtomicUsize = AtomicUsize::new(0);

/// Called by the keyboard's thread every look: the first look with the world
/// on the screen starts the watch's thread, if asked for.
pub(super) fn look(base: usize) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.load(Relaxed) || crate::travel::here().is_none() {
        return;
    }
    STARTED.store(true, Relaxed);
    if std::env::var("VICTORY_READ_WATCH").map_or(true, |v| v.trim() != "1") {
        return;
    }
    let seconds = |name: &str, default: f32| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .and_then(|s| Duration::try_from_secs_f32(s).ok())
            .unwrap_or_else(|| Duration::from_secs_f32(default))
    };
    let at = seconds("VICTORY_READ_WATCH_AT", 30.0);
    let most = seconds("VICTORY_READ_WATCH_FOR", 240.0).min(Duration::from_secs(600));
    let asked = std::env::var("VICTORY_READ_WATCH_PLACES").ok();
    let Some(places) = places(asked.as_deref().unwrap_or(DEFAULT)) else {
        tracing::warn!(?asked, "VICTORY_READ_WATCH_PLACES: up to four <pad|attack|input<i>>+<hex>:<1|2|4|8>; nothing armed");
        return;
    };
    let started = std::thread::Builder::new().name("wtv-readwatch".into()).spawn(move || run(base, at, most, &places));
    if let Err(e) = started {
        tracing::warn!(%e, "the read watch's thread did not start");
    }
}

/// Whose place a watched place is in: the pad, shooting's input or the
/// title's input i, or one of their actions (`.k`: the k-th in its list).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    Pad,
    Attack,
    Input(usize),
    AttackAction(usize),
    InputAction(usize, usize),
    /// A place given whole (its offset is the place), by [`watch_places`].
    At,
}

/// Welcome to Vice (11/12, the menus' mouse): watches the places given
/// (each its length 1, 2, 4 or 8, aligned to it; up to four) for `most`,
/// on writes only (or reads and writes), with the same handler, logs and
/// clearing as `VICTORY_READ_WATCH`; once a run of the process. (Kept for
/// diagnostics: no use as the menus' mouse is now.)
#[allow(dead_code)]
pub(crate) fn watch_places(base: usize, places: &[(usize, u8)], most: Duration, writes_only: bool) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if places.is_empty() || places.len() > 4 || STARTED.swap(true, Relaxed) {
        return;
    }
    WRITES_ONLY.store(writes_only, Relaxed);
    let places: Vec<(Who, usize, u8)> = places.iter().map(|&(at, length)| (Who::At, at, length)).collect();
    let started = std::thread::Builder::new().name("wtv-readwatch".into()).spawn(move || run(base, Duration::ZERO, most, &places));
    if let Err(e) = started {
        tracing::warn!(%e, "the read watch's thread did not start");
    }
}

/// Whether the watch is taken on writes only ([`watch_places`]).
static WRITES_ONLY: AtomicBool = AtomicBool::new(false);

/// `<who>+<hex offset>:<length>,...`: up to four, lengths 1, 2, 4 or 8, each
/// offset a multiple of its length.
fn places(list: &str) -> Option<Vec<(Who, usize, u8)>> {
    let places: Vec<(Who, usize, u8)> = list
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let (who, rest) = p.trim().split_once('+')?;
            let (owner, action) = match who.trim().split_once('.') {
                Some((owner, k)) => (owner, Some(k.parse::<usize>().ok().filter(|&k| k < 8)?)),
                None => (who.trim(), None),
            };
            let who = match (owner, action) {
                ("pad", None) => Who::Pad,
                ("attack", None) => Who::Attack,
                ("attack", Some(k)) => Who::AttackAction(k),
                (other, k) => {
                    let i = other.strip_prefix("input")?.parse().ok()?;
                    k.map_or(Who::Input(i), |k| Who::InputAction(i, k))
                }
            };
            let (offset, length) = rest.split_once(':')?;
            let offset = usize::from_str_radix(offset.trim().trim_start_matches("0x"), 16).ok()?;
            let length = length.trim().parse::<u8>().ok().filter(|l| matches!(l, 1 | 2 | 4 | 8))?;
            (offset % usize::from(length) == 0).then_some((who, offset, length))
        })
        .collect::<Option<_>>()?;
    (!places.is_empty() && places.len() <= 4).then_some(places)
}

/// DR7 for places of these lengths, in order in DR0 to DR3: each enabled
/// locally, taken on a read or a write (RW 11), of its length (LEN 00 = 1,
/// 01 = 2, 11 = 4, 10 = 8).
fn dr7(lengths: &[u8], writes_only: bool) -> u64 {
    lengths.iter().enumerate().fold(0, |all, (i, &length)| {
        let length: u64 = match length {
            1 => 0b00,
            2 => 0b01,
            8 => 0b10,
            _ => 0b11,
        };
        // RW 01: writes only (`watch_places`).
        let rw: u64 = if writes_only { 0b01 } else { 0b11 };
        all | (1 << (2 * i)) | (rw << (16 + 4 * i)) | (length << (18 + 4 * i))
    })
}

/// Shooting's input in the title's list, as the keyboard's thread found it.
fn attack_input() -> Option<usize> {
    let k = GIVEN_KEYS.iter().position(|g| g.0 == "ATTACK")?;
    let at = INPUTS_AT[k].load(Acquire);
    (at != 0 && word(at + INPUT_NUMBER) == Some(ATTACK)).then_some(at)
}

/// The thread's work: waits, finds the places, arms every thread for a
/// while (logging what changed every two seconds), clears them all, logs
/// what it found.
fn run(base: usize, at: Duration, most: Duration, places: &[(Who, usize, u8)]) {
    std::thread::sleep(at);
    let pad = pointer(base + DEVICES + 8).filter(|&p| p != 0 && pointer(p) == Some(base + PAD_CLASS));
    let attack = attack_input();
    let count = word(base + INPUTS_COUNT).unwrap_or(0) as usize;
    let list = pointer(base + INPUTS).unwrap_or(0);
    let mut registers = Registers { at: [0; 4], dr7: dr7(&places.iter().map(|p| p.2).collect::<Vec<_>>(), WRITES_ONLY.load(Relaxed)), on: true };
    for (slot, &(who, offset, length)) in registers.at.iter_mut().zip(places) {
        let input = |i: usize| (i < count && list != 0).then_some(list + i * INPUT);
        // An input's k-th action: its list of actions' k-th pointer, if it has that many.
        let action = |input: Option<usize>, k: usize| {
            let input = input?;
            (k < word(input + ACTIONS_COUNT)? as usize).then(|| pointer(pointer(input + ACTIONS_LIST)? + 8 * k)).flatten().filter(|&a| a != 0)
        };
        let owner = match who {
            Who::Pad => pad,
            Who::Attack => attack,
            Who::Input(i) => input(i),
            Who::AttackAction(k) => action(attack, k),
            Who::InputAction(i, k) => action(input(i), k),
            Who::At => Some(0),
        };
        let Some(owner) = owner else {
            tracing::warn!(?who, ?pad, ?attack, "read watch: a place's owner not found; nothing armed");
            return;
        };
        let place = owner + offset;
        // A breakpoint's place must be a multiple of its length (the
        // processor drops the low bits): the owner's own place counts.
        if place % usize::from(length) != 0 {
            tracing::warn!(place = format_args!("{place:#x}"), length, "read watch: a place is not aligned to its length; nothing armed");
            return;
        }
        *slot = place as u64;
    }
    TITLE.store(base, Relaxed);
    // SAFETY: the handler touches only fixed atomics, the context it is
    // given, its thread's own stack and the title's code.
    if unsafe { AddVectoredExceptionHandler(1, Some(on_step)) }.is_null() {
        tracing::warn!("read watch: the exception handler could not be added; nothing armed");
        return;
    }
    let shown: Vec<String> = registers.at.iter().zip(places).map(|(at, p)| format!("{:?}+{:#x}:{}={at:#x}", p.0, p.1, p.2)).collect();
    tracing::info!(?shown, seconds = most.as_secs_f32(), "read watch armed");
    // SAFETY: plain query.
    let mine = unsafe { GetCurrentThreadId() };
    let (mut armed, mut tried, mut busy) = (Vec::new(), Vec::new(), 0usize);
    let mut seen = vec![[0u32; KEYS]; places.len()];
    let began = Instant::now();
    let mut told = Instant::now();
    while began.elapsed() < most {
        if attack.is_some() && attack_input() != attack {
            tracing::info!("read watch: shooting's input moved (the title rebuilt its inputs); stopped early");
            break;
        }
        // (The list is made before any thread is suspended: it allocates.)
        for id in threads(mine) {
            if tried.contains(&id) {
                continue;
            }
            tried.push(id);
            match set(id, &registers) {
                Set::Done => armed.push(id),
                Set::Busy(_) => busy += 1,
                Set::Gone => {}
            }
        }
        if told.elapsed() >= Duration::from_secs(2) {
            told = Instant::now();
            tell_changes(places, &mut seen, began);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    registers.on = false;
    let alive = threads(mine);
    let (mut cleared, mut ended, mut lost, mut other, mut failed) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut other_dr7 = 0u64;
    for &id in &armed {
        if !alive.contains(&id) {
            ended += 1;
            continue;
        }
        match set(id, &registers) {
            Set::Done => cleared += 1,
            Set::Busy(0) => lost += 1,
            Set::Busy(v) => {
                other += 1;
                other_dr7 = v;
            }
            Set::Gone => failed += 1,
        }
    }
    tell_changes(places, &mut seen, began);
    tracing::info!(
        threads = armed.len(),
        cleared,
        ended,
        lost,
        other,
        failed,
        other_dr7 = format_args!("{other_dr7:#x}"),
        busy,
        seconds = began.elapsed().as_secs_f32(),
        "read watch off (of the threads armed: cleared now, ended, lost = DR7 already 0, other = another DR7, failed)"
    );
    for (i, p) in places.iter().enumerate() {
        let mut all: Vec<(String, u32)> = entries(i).map(|(key, hits)| (key_text(&key), hits)).collect();
        all.sort_by_key(|&(_, hits)| std::cmp::Reverse(hits));
        let code: Vec<String> = all.iter().map(|(key, hits)| format!("{key}x{hits}")).collect();
        tracing::info!(
            place = format_args!("{:?}+{:#x}:{}", p.0, p.1, p.2),
            full = FULL[i].load(Relaxed),
            outside = OUTSIDE[i].load(Relaxed),
            code = code.join(" "),
            "read watch: the title's code that touched it (instruction after the access < its callers, and how often)"
        );
    }
}

/// The ready entries of place `i`: key and hits.
fn entries(i: usize) -> impl Iterator<Item = ([usize; 1 + CALLERS], u32)> {
    let n = NEXT[i].load(Acquire).min(KEYS);
    TABLE[i][..n]
        .iter()
        .filter(|e| e.ready.load(Acquire))
        .map(|e| (std::array::from_fn(|j| e.key[j].load(Relaxed)), e.hits.load(Relaxed)))
}

/// `+rip<+caller<..`, offsets in the image.
fn key_text(key: &[usize; 1 + CALLERS]) -> String {
    key.iter().filter(|&&k| k != 0).map(|k| format!("+{k:#x}")).collect::<Vec<_>>().join("<")
}

/// Logs, per place, the places of code whose count changed since the last
/// time, and by how much.
fn tell_changes(places: &[(Who, usize, u8)], seen: &mut [[u32; KEYS]], began: Instant) {
    for (i, p) in places.iter().enumerate() {
        let n = NEXT[i].load(Acquire).min(KEYS);
        let mut changed = Vec::new();
        for (j, e) in TABLE[i][..n].iter().enumerate() {
            if !e.ready.load(Acquire) {
                continue;
            }
            let hits = e.hits.load(Relaxed);
            if hits != seen[i][j] {
                let key: [usize; 1 + CALLERS] = std::array::from_fn(|k| e.key[k].load(Relaxed));
                changed.push(format!("{}x{}", key_text(&key), hits - seen[i][j]));
                seen[i][j] = hits;
            }
        }
        if !changed.is_empty() {
            tracing::info!(
                t = format_args!("{:.1}", began.elapsed().as_secs_f32()),
                place = format_args!("{:?}+{:#x}", p.0, p.1),
                changed = changed.join(" "),
                "read watch: what touched it in the last two seconds"
            );
        }
    }
}

/// The four registers to set, or to clear (`on` false: only where they are
/// still ours).
struct Registers {
    at: [u64; 4],
    dr7: u64,
    on: bool,
}

enum Set {
    Done,
    /// Its DR7 is not the one looked for (0 to arm, ours to clear): left as
    /// it is. What it was.
    Busy(u64),
    Gone,
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// Sets thread `id`'s debug registers (or clears them). The thread is
/// suspended only while they are read and written; in between nothing
/// allocates, logs or takes a lock (it may hold the heap's, or the log's).
fn set(id: u32, registers: &Registers) -> Set {
    // SAFETY: opens a thread of this process.
    let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_SET_CONTEXT, 0, id) };
    if thread.is_null() {
        return Set::Gone;
    }
    // SAFETY: zeroed is a valid CONTEXT; made before the thread is suspended.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
    // SAFETY: a thread of this process that is not this one; resumed on every way out.
    let outcome = unsafe {
        if SuspendThread(thread) == u32::MAX {
            Set::Gone
        } else {
            let outcome = if GetThreadContext(thread, &mut context.0) == 0 {
                Set::Gone
            } else if (registers.on && context.0.Dr7 != 0)
                || (!registers.on
                    && context.0.Dr7 != registers.dr7
                    // (11/12, run BAF3: 94 of 133 left as "other"; the
                    // places themselves say the registers are still ours.)
                    && [context.0.Dr0, context.0.Dr1, context.0.Dr2, context.0.Dr3] != registers.at)
            {
                Set::Busy(context.0.Dr7)
            } else {
                let at = if registers.on { registers.at } else { [0; 4] };
                (context.0.Dr0, context.0.Dr1, context.0.Dr2, context.0.Dr3) = (at[0], at[1], at[2], at[3]);
                context.0.Dr6 = 0;
                context.0.Dr7 = if registers.on { registers.dr7 } else { 0 };
                if SetThreadContext(thread, &context.0) != 0 { Set::Done } else { Set::Gone }
            };
            ResumeThread(thread);
            outcome
        }
    };
    // SAFETY: we opened it.
    unsafe { CloseHandle(thread) };
    outcome
}

/// The ids of this process's threads but `mine`.
fn threads(mine: u32) -> Vec<u32> {
    // SAFETY: plain queries and a snapshot of the threads, walked with a sized entry.
    unsafe {
        let process = GetCurrentProcessId();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..std::mem::zeroed() };
        let mut ids = Vec::new();
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == process && entry.th32ThreadID != mine {
                ids.push(entry.th32ThreadID);
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        ids
    }
}

/// The handler: a single step with one of our bits in DR6 is noted and
/// cleared, and the thread goes on (a data breakpoint stops after the
/// instruction, so nothing runs twice). With the trap flag's step there too
/// (bit 14) it is also another's: the next handler takes that.
unsafe extern "system" fn on_step(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the system passes the exception being dispatched and its context.
    let (record, context) = unsafe { (&*(*info).ExceptionRecord, &mut *(*info).ContextRecord) };
    if record.ExceptionCode != EXCEPTION_SINGLE_STEP {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let ours = context.Dr6 & 0xf;
    if ours == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let base = TITLE.load(Relaxed);
    let mut key = [0usize; 1 + CALLERS];
    let rip = context.Rip as usize;
    let inside = base != 0 && rip >= base && rip < base + IMAGE;
    if inside {
        key[0] = rip - base;
        // SAFETY: this thread's own stack, from its pointer up to the base
        // its block gives, and the title's code.
        unsafe { callers(base, context.Rsp as usize, &mut key[1..]) };
    }
    for which in 0..4 {
        if ours & (1 << which) != 0 {
            if inside {
                note(which, &key);
            } else {
                OUTSIDE[which].fetch_add(1, Relaxed);
            }
        }
    }
    context.Dr6 &= !0xf;
    if context.Dr6 & (1 << 14) != 0 { EXCEPTION_CONTINUE_SEARCH } else { EXCEPTION_CONTINUE_EXECUTION }
}

/// The thread's stack base, from its own block (`gs:[8]`).
fn stack_base() -> usize {
    let top: usize;
    // SAFETY: reads a word of this thread's own block.
    unsafe { std::arch::asm!("mov {}, gs:[8]", out(reg) top, options(nostack, readonly, preserves_flags)) };
    top
}

/// Fills `out` with the first words of the stack from `rsp` that point into
/// the title's code right after a call instruction.
///
/// # Safety
/// `rsp` must be this thread's stack pointer (as the exception's context
/// gives it) and `base` the title's image.
unsafe fn callers(base: usize, rsp: usize, out: &mut [usize]) {
    let top = stack_base();
    if rsp == 0 || rsp % 8 != 0 || rsp >= top {
        return;
    }
    let words = ((top - rsp) / 8).min(STACK_WORDS);
    let mut found = 0;
    for i in 0..words {
        // SAFETY: within this thread's stack (below its base).
        let w = unsafe { std::ptr::read_volatile((rsp + i * 8) as *const usize) };
        if w < base + 0x1000 + 7 || w >= base + CODE_END {
            continue;
        }
        let mut before = [0u8; 7];
        // SAFETY: the title's code, mapped as long as the title is.
        unsafe { std::ptr::copy_nonoverlapping((w - 7) as *const u8, before.as_mut_ptr(), 7) };
        if after_call(&before) {
            out[found] = w - base;
            found += 1;
            if found == out.len() {
                return;
            }
        }
    }
}

/// Whether the seven bytes before a place end with a call instruction
/// (`before[6]` is the byte just before it): `call rel32`, `call [rip+d32]`,
/// `call [reg+d32]`, `call [reg+sib+d32]`, `call [reg+d8]`,
/// `call [reg+sib+d8]`, `call reg`, `call [reg]`.
fn after_call(b: &[u8; 7]) -> bool {
    b[2] == 0xE8
        || (b[1] == 0xFF && b[2] == 0x15)
        || (b[1] == 0xFF && (b[2] & 0xF8) == 0x90 && b[2] != 0x94)
        || (b[0] == 0xFF && b[1] == 0x94)
        || (b[4] == 0xFF && (b[5] & 0xF8) == 0x50 && b[5] != 0x54)
        || (b[3] == 0xFF && b[4] == 0x54)
        || (b[5] == 0xFF && (b[6] & 0xF8) == 0xD0)
        || (b[5] == 0xFF && (b[6] & 0xF8) == 0x10 && b[6] != 0x14 && b[6] != 0x15)
}

/// Notes `key` for place `which`: no allocation, no lock (two threads with
/// the same new key may each make an entry of it).
fn note(which: usize, key: &[usize; 1 + CALLERS]) {
    let n = NEXT[which].load(Acquire).min(KEYS);
    for e in &TABLE[which][..n] {
        if e.ready.load(Acquire) && e.key.iter().zip(key).all(|(a, &b)| a.load(Relaxed) == b) {
            e.hits.fetch_add(1, Relaxed);
            return;
        }
    }
    let i = NEXT[which].fetch_add(1, Relaxed);
    let Some(e) = TABLE[which].get(i) else {
        NEXT[which].store(KEYS, Relaxed);
        FULL[which].fetch_add(1, Relaxed);
        return;
    };
    for (slot, &k) in e.key.iter().zip(key) {
        slot.store(k, Relaxed);
    }
    e.hits.store(1, Relaxed);
    e.ready.store(true, Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_read_with_their_owners() {
        assert_eq!(
            places(DEFAULT),
            Some(vec![(Who::Attack, 0x158, 8), (Who::Attack, 0xd0, 8), (Who::Pad, 0x30, 8), (Who::Pad, 0x48, 8)])
        );
        assert_eq!(places("input545+0x158:8"), Some(vec![(Who::Input(545), 0x158, 8)]));
        assert_eq!(
            places("attack.0+40:8,attack.1+40:8,input682.0+40:8"),
            Some(vec![(Who::AttackAction(0), 0x40, 8), (Who::AttackAction(1), 0x40, 8), (Who::InputAction(682, 0), 0x40, 8)])
        );
        assert_eq!(places("attack.9+40:8"), None);
        assert_eq!(places("pad.0+40:8"), None);
        // Not a multiple of its length, a length the registers have not, an
        // owner it does not know, five places, nothing.
        assert_eq!(places("pad+44:8"), None);
        assert_eq!(places("pad+40:3"), None);
        assert_eq!(places("car+40:8"), None);
        assert_eq!(places("pad+0:8,pad+8:8,pad+10:8,pad+18:8,pad+20:8"), None);
        assert_eq!(places(""), None);
    }

    #[test]
    fn dr7_takes_read_or_write_of_each_length() {
        // DR0 and DR1 8 bytes (LEN 10), DR2 and DR3 4 bytes (LEN 11), all RW 11, L0-L3 on.
        assert_eq!(dr7(&[8, 8, 4, 4], false), 0xFFBB_0055);
        assert_eq!(dr7(&[1], false), 0x0003_0001);
        assert_eq!(dr7(&[2], false), 0x0007_0001);
    }

    #[test]
    fn dr7_takes_writes_only_when_asked() {
        // RW 01 (writes) with LEN 11 (4 bytes): 0xD in the place's nibble.
        assert_eq!(dr7(&[4, 4], true), 0x00DD_0005);
    }

    #[test]
    fn a_caller_is_a_place_right_after_a_call() {
        // call rel32; call [rip+d32]; call rax; call qword ptr [rax+10h]; call [rax+0B0h]; call [rax].
        assert!(after_call(&[0, 0, 0xE8, 1, 2, 3, 4]));
        assert!(after_call(&[0, 0xFF, 0x15, 1, 2, 3, 4]));
        assert!(after_call(&[0, 0, 0, 0, 0, 0xFF, 0xD0]));
        assert!(after_call(&[0, 0, 0, 0, 0xFF, 0x50, 0x10]));
        assert!(after_call(&[0, 0xFF, 0x90, 0xB0, 0, 0, 0]));
        assert!(after_call(&[0, 0, 0, 0, 0, 0xFF, 0x10]));
        // Not a call: mov eax, 1 / add rbx, 48h.
        assert!(!after_call(&[0, 0, 0xB8, 1, 0, 0, 0]));
        assert!(!after_call(&[0, 0, 0, 0x48, 0x83, 0xC3, 0x48]));
    }

    #[test]
    fn notes_keep_each_place_of_code_once_and_count_it() {
        // (Place 3's tables: this test only.)
        let key = |caller: usize| -> [usize; 1 + CALLERS] { std::array::from_fn(|i| [0x7a_4300, caller][..].get(i).copied().unwrap_or(0)) };
        note(3, &key(0x10));
        note(3, &key(0x10));
        note(3, &key(0x20));
        let seen: Vec<([usize; 1 + CALLERS], u32)> = entries(3).collect();
        assert_eq!(seen, vec![(key(0x10), 2), (key(0x20), 1)]);
        assert_eq!(key_text(&seen[0].0), "+0x7a4300<+0x10");
    }
}
