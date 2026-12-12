//! Diagnostics (`VICTORY_UI_DUMP=<s>,<s>..`): at those seconds after the
//! title's Settings layer is put, the title's screens are made to measure
//! their icons again (see `key_icons`), and on that the tree of each screen
//! whose icons are measured is written to the log once: each element's
//! class, flags, children and the words where its place should lie. To learn
//! where an element is on the screen (the mouse in the menus).
//!
//! An element: its parent at `+0x70`, its children at `+0x78` (a pointer
//! to `{array, u16 count}`), its scale at `+0x108` (`+0x530E230`), its flags at
//! `+0x14C`. The title's measuring of an element's icons (`+0x1BE3BB0`,
//! the element in RCX) is called by the icon text's update (`+0x58C95C8`).
//!
//! Grand Theft Auto VI 1.0.2.1 only: the call is checked first.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{BASE, Room, retarget};

const MEASURE: usize = 0x1BE_3BB0;
const MEASURE_CALL: usize = 0x58C_95C8;
type Measure = unsafe extern "system" fn(usize) -> u64;
/// The handing of an event to a screen's root (`+0x591110`, root and
/// event), called for each screen by the event of icons changed.
const HAND: usize = 0x59_1110;
const HAND_CALL: usize = 0x2A8_18F6;
type Hand = unsafe extern "system" fn(usize, usize) -> u64;

const PARENT: usize = 0x70;
const CHILDREN: usize = 0x78;
/// The list of an element's children (its end: see [`children_of`]).
const KIDS: usize = 0x170;
const FLAGS: usize = 0x14C;

/// The most elements and depth written of one tree.
const MOST: usize = 1500;
const DEEPEST: usize = 24;
/// The bytes of an element read at once.
const BLOCK: usize = 0x300;

/// The seconds asked for, the next of them, when the screens were asked.
static TIMES: Mutex<Vec<f32>> = Mutex::new(Vec::new());
static NEXT: AtomicU32 = AtomicU32::new(0);
static ARMED: AtomicBool = AtomicBool::new(false);
static ARMED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static START: Mutex<Option<Instant>> = Mutex::new(None);
/// The roots written in this asking.
static DONE: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static DUMPS: AtomicUsize = AtomicUsize::new(0);

/// Whether the dump was asked for.
pub(super) fn wanted() -> bool {
    std::env::var_os("VICTORY_UI_DUMP").is_some()
}

/// Puts the call in. Whether it is.
///
/// # Safety
/// `base` is the title's image, mapped, none of whose code runs yet.
pub(super) unsafe fn install(base: usize, room: &mut Room) -> bool {
    let times: Vec<f32> = std::env::var("VICTORY_UI_DUMP")
        .unwrap_or_default()
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    // SAFETY: by the caller; the call is checked first.
    let put = unsafe { retarget(base + MEASURE_CALL, base + MEASURE, measure as Measure as usize, room) }
        && unsafe { retarget(base + HAND_CALL, base + HAND, hand as Hand as usize, room) };
    tracing::info!(put, ?times, "the screens' tree (VICTORY_UI_DUMP)");
    *TIMES.lock().unwrap_or_else(|e| e.into_inner()) = times;
    *START.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    put
}

/// Each frame (from the clearing of the flag of icons changed): whether the
/// screens are to measure their icons again now, for a dump.
pub(super) fn relayout_now() -> bool {
    let Some(start) = *START.lock().unwrap_or_else(|e| e.into_inner()) else {
        return false;
    };
    if ARMED.load(Ordering::Acquire) {
        let mut at = ARMED_AT.lock().unwrap_or_else(|e| e.into_inner());
        if at.is_some_and(|t| t.elapsed() > Duration::from_millis(600)) {
            ARMED.store(false, Ordering::Release);
            SCANNED.store(false, Ordering::Release);
            *at = None;
            let roots = std::mem::take(&mut *DONE.lock().unwrap_or_else(|e| e.into_inner()));
            tracing::info!(roots = roots.len(), "the screens' tree: the asking ended");
        }
        return false;
    }
    let times = TIMES.lock().unwrap_or_else(|e| e.into_inner());
    let next = NEXT.load(Ordering::Relaxed) as usize;
    let Some(&due) = times.get(next) else {
        return false;
    };
    if start.elapsed().as_secs_f32() < due {
        return false;
    }
    NEXT.store(next as u32 + 1, Ordering::Relaxed);
    *ARMED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    ARMED.store(true, Ordering::Release);
    tracing::info!(due, "the screens' tree: the screens are asked to measure again");
    true
}

/// In place of the title's handing of the event of icons changed to a
/// screen's root: on an asking, the screen's tree is written first.
unsafe extern "system" fn hand(root: usize, event: usize) -> u64 {
    let base = BASE.load(Ordering::Acquire);
    if ARMED.load(Ordering::Acquire) && !SCANNED.swap(true, Ordering::AcqRel) {
        // Every root of the image's data, once an asking.
        for other in roots_in_data(base) {
            let new = {
                let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
                let new = !done.contains(&other);
                if new {
                    done.push(other);
                }
                new
            };
            if new {
                dump(base, other, other);
            }
        }
    }
    if ARMED.load(Ordering::Acquire) {
        let new = {
            let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
            let new = !done.contains(&root);
            if new {
                done.push(root);
            }
            new
        };
        if new {
            dump(base, root, root);
        }
    }
    // SAFETY: the title's function, as it was called.
    let own: Hand = unsafe { std::mem::transmute(base + HAND) };
    unsafe { own(root, event) }
}

/// The image's data, and the class of a screen's root.
const DATA: usize = 0x67E_2000;
const DATA_LEN: usize = 0x43E_C398;
const ROOT_CLASS: usize = 0x631_0BD0;
static SCANNED: AtomicBool = AtomicBool::new(false);

/// The roots of screens that lie in the image's data (of the root's class,
/// no parent, some child).
fn roots_in_data(base: usize) -> Vec<usize> {
    let class = base + ROOT_CLASS;
    let mut roots = Vec::new();
    const CHUNK: usize = 0x1_0000;
    let mut at = base + DATA;
    let end = base + DATA + DATA_LEN;
    while at < end {
        let len = CHUNK.min(end - at) / 8;
        if let Some(words) = read_words::<usize>(at, len) {
            for (i, &w) in words.iter().enumerate() {
                let element = at + i * 8;
                if w == class && pointer(element + PARENT) == Some(0) && !children_of(element).is_empty() {
                    roots.push(element);
                }
            }
        }
        at += CHUNK;
    }
    tracing::info!(roots = ?roots.iter().map(|r| format!("{:#x}", r - base)).collect::<Vec<_>>(), "the screens' tree: the roots in the image's data");
    roots
}

/// In place of the title's measuring of an element's icons: on an asking,
/// its tree is written first (once a root).
unsafe extern "system" fn measure(element: usize) -> u64 {
    let base = BASE.load(Ordering::Acquire);
    if ARMED.load(Ordering::Acquire) {
        let root = root_of(element);
        let new = {
            let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
            let new = !done.contains(&root);
            if new {
                done.push(root);
            }
            new
        };
        if new {
            dump(base, root, element);
        }
    }
    // SAFETY: the title's function, as it was called.
    let own: Measure = unsafe { std::mem::transmute(base + MEASURE) };
    unsafe { own(element) }
}

/// `count` values at `at`, by one copy that fails, not faults, where
/// nothing is (far quicker than asking about the pages first).
fn read_words<T: Copy>(at: usize, count: usize) -> Option<Vec<T>> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 {
        return None;
    }
    let len = count.checked_mul(size_of::<T>())?;
    let mut out: Vec<T> = Vec::with_capacity(count);
    let mut got = 0;
    // SAFETY: room for `len` bytes; an address nothing is at makes the call fail.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), len, &mut got) };
    if ok == 0 || got != len {
        return None;
    }
    // SAFETY: all `count` values were just written.
    unsafe { out.set_len(count) };
    Some(out)
}

fn pointer(at: usize) -> Option<usize> {
    read_words::<usize>(at, 1).map(|w| w[0])
}

/// The highest of `element`'s parents that holds a list of children (the
/// screens' root does not).
fn root_of(mut element: usize) -> usize {
    for _ in 0..64 {
        match pointer(element + PARENT) {
            Some(parent) if parent > 0x1_0000 && parent != element => element = parent,
            _ => break,
        }
    }
    element
}

/// An element's children: the list at `+0x170`, up to the first that is
/// not this element's (its parent is not this one).
fn children_of(element: usize) -> Vec<usize> {
    let Some(list) = pointer(element + KIDS).filter(|&l| l > 0x1_0000) else {
        return Vec::new();
    };
    let mut kids = Vec::new();
    for i in 0..512 {
        match pointer(list + i * 8) {
            Some(child) if child > 0x1_0000 && pointer(child + PARENT) == Some(element) => kids.push(child),
            _ => break,
        }
    }
    kids
}

/// A short text at `at`, if it reads as one.
fn text_at(at: usize) -> Option<String> {
    let bytes = read_words::<u8>(at, 48)?;
    let end = bytes.iter().position(|&b| b == 0)?;
    let text = &bytes[..end];
    (text.len() >= 2 && text.iter().all(|&b| (0x20..0x7f).contains(&b) || b >= 0xc0)).then(|| String::from_utf8_lossy(text).into_owned())
}

fn dump(base: usize, root: usize, from: usize) {
    let n = DUMPS.fetch_add(1, Ordering::Relaxed);
    tracing::info!(n, root = format_args!("{root:#x}"), from = format_args!("{from:#x}"), "the screens' tree: a tree");
    // The chain of parents, raw: what the words about the parent and the
    // children hold.
    let mut at = from;
    for up in 0..12 {
        let class = pointer(at).map_or(0, |c| c.wrapping_sub(base));
        let raw: Vec<String> = read_words::<usize>(at + 0x30, 16).unwrap_or_default().iter().map(|w| format!("{w:x}")).collect();
        let behind = pointer(at + CHILDREN).filter(|&c| c > 0x1_0000);
        let list: Vec<String> = behind.and_then(|c| read_words::<usize>(c, 3)).unwrap_or_default().iter().map(|w| format!("{w:x}")).collect();
        tracing::info!(n, up, at = format_args!("{at:#x}"), class = format_args!("{class:#x}"), raw30 = %raw.join(" "), behind78 = %list.join(" "), "the screens' tree: a parent");
        match pointer(at + PARENT) {
            Some(p) if p > 0x1_0000 && p != at => {
                // Where the parent holds this child: a word of it, or a list
                // a word of it points to.
                let words = read_words::<usize>(p, 0x400 / 8).unwrap_or_default();
                let mut hold = Vec::new();
                for (i, &w) in words.iter().enumerate() {
                    if w == at {
                        hold.push(format!("+{:x}", i * 8));
                    } else if w > 0x1_0000 && w & 7 == 0 {
                        if let Some(list) = read_words::<usize>(w, 64) {
                            if let Some(k) = list.iter().position(|&e| e == at) {
                                let near: Vec<String> = words.get(i + 1..i + 3).unwrap_or_default().iter().map(|v| format!("{v:x}")).collect();
                                hold.push(format!("+{:x}->[{k}] then {}", i * 8, near.join(" ")));
                            }
                        }
                    }
                }
                tracing::info!(n, up, parent = format_args!("{p:#x}"), holds = %hold.join(", "), "the screens' tree: where the parent holds it");
                at = p;
            }
            _ => break,
        }
    }
    let mut stack = vec![(root, 0usize)];
    let mut lines = Vec::new();
    while let Some((element, depth)) = stack.pop() {
        if lines.len() >= MOST {
            lines.push("more not written".to_owned());
            break;
        }
        // One read of the element's words.
        let Some(block) = read_words::<u8>(element, BLOCK) else {
            lines.push(format!("n={n} depth={depth} at={element:#x} unreadable"));
            continue;
        };
        let u64_at = |o: usize| u64::from_le_bytes(block[o..o + 8].try_into().unwrap_or_default()) as usize;
        let u32_at = |o: usize| u32::from_le_bytes(block[o..o + 4].try_into().unwrap_or_default());
        let f32_at = |o: usize| f32::from_bits(u32_at(o));
        let class = u64_at(0).wrapping_sub(base);
        let flags = u32_at(FLAGS);
        let kids = children_of(element);
        let rect = [f32_at(0x118), f32_at(0x11C), f32_at(0x120), f32_at(0x124)];
        let texts: Vec<String> = [0x160usize, 0x190, 0x1B0]
            .iter()
            .filter_map(|&o| Some(u64_at(o)).filter(|&p| p > 0x1_0000).and_then(text_at).map(|t| format!("+{o:x}={t}")))
            .collect();
        let raw: Vec<String> = (0x30..BLOCK).step_by(4).map(|o| format!("{:x}", u32_at(o))).collect();
        lines.push(format!(
            "n={n} depth={depth} at={element:#x} class={class:#x} flags={flags:#x} count={} texts={} rect={rect:?} raw30={}",
            kids.len(),
            texts.join(" "),
            raw.join(" ")
        ));
        if depth < DEEPEST {
            for &child in kids.iter().rev() {
                stack.push((child, depth + 1));
            }
        }
    }
    // Written off the title's thread.
    let _ = std::thread::Builder::new().name("ui-tree-log".into()).spawn(move || {
        for line in lines {
            tracing::info!("the screens' tree: an element {line}");
        }
    });
}
