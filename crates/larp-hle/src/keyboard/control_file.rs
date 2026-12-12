//! The title's control file as it loads (`super`, B5; from the VIctory
//! tree's `kbm_pso`, 4/12, where the title used the bindings it gives): the
//! keys W, S, A and D written into it as sources of its own beside its pad's,
//! so that walking reads them as it reads the left stick: no pad made up, and
//! nothing changed in the title's tables once they live. `super::Mode::Read`
//! checks all of it and only says what it found; `On` hands the changed
//! block over.
//!
//! The file (a PSO of `data.rpf`, inflated in blocks of 65,536 bytes) keeps
//! the pad's sources, the bindings that combine them and the entries
//! `{action, a, b}` that give each action its binding; it keeps no keyboard.
//! In its first block:
//!
//! - four sources of ours `{key, code, flags}`, the codes being the keys'
//!   virtual codes, in the first free places of the sources' second group,
//!   with the low seven bits of their keys as control bytes, as the table's
//!   own have;
//! - the count of sources, from 22 to 26;
//! - two bindings no entry uses (three elements each, shared with none) made
//!   the stick's axis and two keys: MOVE_UD's axis (3011) with W and S,
//!   MOVE_LR's (3010) with A and D;
//! - the `b` of the on-foot entries of MOVE_UD and MOVE_LR, pointed at those
//!   two (the binding they had, which other actions share, stays as it was);
//! - eight bytes of alignment between two parts of the file, which nothing
//!   points into, made what keeps the file's sum running as it ran: the sum
//!   (CHKS, in the second block: Jenkins' one-at-a-time over every byte taken
//!   as signed, from 3fac7125) still holds, and nothing after them changes.
//!
//! The block is handed over only if it is the one of 1.0.2.1 (SHA-256 of the
//! whole block), its changed copy is the one worked out beforehand (SHA-256
//! again) and the sum running to the end of the eight bytes is the same;
//! otherwise it goes on as it came.

use std::sync::atomic::{AtomicU32, Ordering};

/// The block looked at: the file's first, whole.
const BLOCK: usize = 65_536;
/// How the file starts: its first part's tag and size.
const HEAD: [u8; 8] = *b"PSIN\x00\x01\x56\x90";
/// SHA-256 of the first block as 1.0.2.1 has it, and as it is handed over.
const SHA_BEFORE: [u32; 8] =
    hex_words("c6a2a84fc68f012619b3903f8e6252dfa5c2788c5cbbd039c6b8dd92f0f8be2f");
const SHA_AFTER: [u32; 8] =
    hex_words("fe6c21379715440986ab8f135e2fa8c1239b75c1122a711c36c9cc73bc07c25f");
/// Where the file's sum starts.
const SEED: u32 = 0x3fac_7125;

/// The sources' second group: sixteen control bytes, then sixteen places of
/// twelve bytes `{key, code, flags}`, the first seven taken.
const GROUP_CONTROL: usize = 0x4c0;
const GROUP_PLACES: usize = 0x4d0;
/// The flags of every source of the file.
const FLAGS: u32 = 0xf000;
/// The count of sources, among the tables' headers, and what it becomes.
const COUNT: (usize, u32) = (0x3b44, 22 + 4);

/// Our keys: `joaat` of names of ours, picked to fall in the second group
/// with control bytes no source there has (`_2` where the plain name fell in
/// the first).
const W: u32 = joaat("victory_kbm_w");
const S: u32 = joaat("victory_kbm_s_2");
const A: u32 = joaat("victory_kbm_a_2");
const D: u32 = joaat("victory_kbm_d");
/// `(place in the group, key, the key's virtual code)`.
const SOURCES: [(usize, u32, u8); 4] = [(7, W, b'W'), (8, S, b'S'), (9, A, b'A'), (10, D, b'D')];

/// The pad's sources of walking: the left stick's axes, 3011 up and down and
/// 3010 aside, each growing down or to the right.
const STICK_UD: u32 = 0xe40a_fd81;
const STICK_LR: u32 = 0xe84b_05b5;
/// The elements `{source, 0, mode}` of the two bindings, at their places:
/// mode 2 takes a source as it is and 3 turned, so W and A push ahead and to
/// the left.
const ELEMENTS: [(usize, u32, u32); 6] = [
    (0x3960, STICK_UD, 2),
    (0x396c, W, 3),
    (0x3978, S, 2),
    (0x3984, STICK_LR, 2),
    (0x3990, A, 3),
    (0x399c, D, 2),
];
/// Where the on-foot entries of MOVE_UD and MOVE_LR keep their `b`, and the
/// binding each gets.
const MOVE_UD: (usize, u32) = (0x5d5c, 0xfad6_a24d);
const MOVE_LR: (usize, u32) = (0x59d8, 0x9085_6649);

/// The eight bytes of alignment, and what they become.
const GAP: usize = 0x8448;
const GAP_END: usize = 0x8450;
const GAP_BYTES: [u8; 8] = [0, 0, 0, 0, 0xef, 0x01, 0xe7, 0x07];

/// From `dstorage`, for every block zlib gave: the control file's first
/// block checked, and changed when the keyboard is played natively; anything
/// else is left at once.
pub(crate) fn retouch(out: &mut [u8]) {
    static SAID: AtomicU32 = AtomicU32::new(0);
    let mode = super::mode();
    if mode == super::Mode::Off {
        return;
    }
    // Walking reads only an action's first record (`super`): the keys go in
    // as an action of their own now, and the file is only checked, unless
    // asked for as the first way was.
    let write = mode == super::Mode::On && std::env::var("VICTORY_KEYS_NATIVE_FILE").is_ok_and(|v| v.trim() == "1");
    let Some(verdict) = look(out, write, &SHA_BEFORE, &SHA_AFTER) else {
        return;
    };
    if SAID.fetch_add(1, Ordering::Relaxed) < 8 {
        tracing::info!(?mode, %verdict, "the keyboard played natively: the control file's first block");
    }
}

/// What was found in a block that starts as the control file does.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Not the first block of 1.0.2.1: the start of its SHA-256.
    Other([u32; 2]),
    /// The changes gave another block than the one worked out beforehand.
    ChangedDiffers,
    /// The sum running to the end of the eight bytes would change.
    SumWouldChange { before: u32, after: u32 },
    /// Everything holds; the changed block was handed over if `written`.
    Good { written: bool, running: u32 },
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Other([a, b]) => {
                write!(
                    f,
                    "not the block of 1.0.2.1 (SHA-256 {a:08x}{b:08x}..), left as it came"
                )
            }
            Self::ChangedDiffers => f.write_str("the changes gave another block, left as it came"),
            Self::SumWouldChange { before, after } => {
                write!(
                    f,
                    "the running sum would go from {before:08x} to {after:08x}, left as it came"
                )
            }
            Self::Good {
                written: true,
                running,
            } => {
                write!(
                    f,
                    "checked and changed, the running sum kept at {running:08x}"
                )
            }
            Self::Good {
                written: false,
                running,
            } => {
                write!(
                    f,
                    "checked and left as it came (reading), the running sum {running:08x}"
                )
            }
        }
    }
}

/// The block checked against the sums given, and changed only when `write`
/// and everything holds; `None` if it is not the control file's first block
/// (its size or how it starts).
fn look(out: &mut [u8], write: bool, before: &[u32; 8], after: &[u32; 8]) -> Option<Verdict> {
    if out.len() != BLOCK || !out.starts_with(&HEAD) {
        return None;
    }
    let sum = sha256(out);
    if sum != *before {
        return Some(Verdict::Other([sum[0], sum[1]]));
    }
    let mut changed = out.to_vec();
    change(&mut changed);
    if sha256(&changed) != *after {
        return Some(Verdict::ChangedDiffers);
    }
    let (was, is) = (
        running(&out[..GAP_END], SEED),
        running(&changed[..GAP_END], SEED),
    );
    if was != is {
        return Some(Verdict::SumWouldChange {
            before: was,
            after: is,
        });
    }
    if write {
        out.copy_from_slice(&changed);
    }
    Some(Verdict::Good {
        written: write,
        running: is,
    })
}

/// Every change `(where, bytes)`, in the block's order.
fn edits() -> Vec<(usize, Vec<u8>)> {
    let mut edits = Vec::with_capacity(18);
    for (place, key, _) in SOURCES {
        edits.push((GROUP_CONTROL + place, vec![key.to_le_bytes()[0] & 0x7f]));
    }
    for (place, key, code) in SOURCES {
        edits.push((
            GROUP_PLACES + 12 * place,
            words(&[key, u32::from(code), FLAGS]),
        ));
    }
    for (at, source, mode) in ELEMENTS {
        edits.push((at, words(&[source, 0, mode])));
    }
    edits.push((COUNT.0, words(&[COUNT.1])));
    for (at, binding) in [MOVE_LR, MOVE_UD] {
        edits.push((at, words(&[binding])));
    }
    edits.push((GAP, GAP_BYTES.to_vec()));
    edits
}

fn change(block: &mut [u8]) {
    for (at, bytes) in edits() {
        block[at..at + bytes.len()].copy_from_slice(&bytes);
    }
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The file's sum as it runs, before its last mix: Jenkins' one-at-a-time,
/// every byte taken as signed, as the title takes them.
const fn running(data: &[u8], mut h: u32) -> u32 {
    let mut i = 0;
    while i < data.len() {
        h = h.wrapping_add(data[i] as i8 as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h
}

/// `joaat` of a name, its bytes as they are (ours are in lower case).
const fn joaat(name: &str) -> u32 {
    let mut h = running(name.as_bytes(), 0);
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// Words of eight hex digits (lower case, spaces between them or not), at
/// compile time.
const fn hex_words<const N: usize>(text: &str) -> [u32; N] {
    let text = text.as_bytes();
    let mut out = [0; N];
    let (mut i, mut n) = (0, 0);
    while i < text.len() {
        if text[i] == b' ' {
            i += 1;
            continue;
        }
        let mut word = 0;
        let mut j = 0;
        while j < 8 {
            word = (word << 4) | digit(text[i + j]) as u32;
            j += 1;
        }
        out[n] = word;
        n += 1;
        i += 8;
    }
    assert!(n == N, "not as many words as wanted");
    out
}

const fn digit(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("not a lower-case hex digit"),
    }
}

/// SHA-256 (FIPS 180-4) as its eight words, for the block's two sums.
fn sha256(data: &[u8]) -> [u32; 8] {
    const K: [u32; 64] = hex_words(
        "428a2f98 71374491 b5c0fbcf e9b5dba5 3956c25b 59f111f1 923f82a4 ab1c5ed5 \
         d807aa98 12835b01 243185be 550c7dc3 72be5d74 80deb1fe 9bdc06a7 c19bf174 \
         e49b69c1 efbe4786 0fc19dc6 240ca1cc 2de92c6f 4a7484aa 5cb0a9dc 76f988da \
         983e5152 a831c66d b00327c8 bf597fc7 c6e00bf3 d5a79147 06ca6351 14292967 \
         27b70a85 2e1b2138 4d2c6dfc 53380d13 650a7354 766a0abb 81c2c92e 92722c85 \
         a2bfe8a1 a81a664b c24b8b70 c76c51a3 d192e819 d6990624 f40e3585 106aa070 \
         19a4c116 1e376c08 2748774c 34b0bcb5 391c0cb3 4ed8aa4a 5b9cca4f 682e6ff3 \
         748f82ee 78a5636f 84c87814 8cc70208 90befffa a4506ceb bef9a3f7 c67178f2",
    );
    let mut h: [u32; 8] =
        hex_words("6a09e667 bb67ae85 3c6ef372 a54ff53a 510e527f 9b05688c 1f83d9ab 5be0cd19");
    // The message ends with a one bit, zeros to 56 bytes of 64 and its length
    // in bits.
    let (whole, rest) = data.as_chunks::<64>();
    let mut tail = rest.to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for chunk in whole.iter().chain(tail.as_chunks::<64>().0) {
        let mut w = [0u32; 64];
        for (wi, word) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *wi = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let (x, y) = (w[i - 15], w[i - 2]);
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for (k, wi) in K.iter().zip(w) {
            let [a, b, c, d, e, f, g, hh] = v;
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*k)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            v = [
                t1.wrapping_add(s0).wrapping_add(maj),
                a,
                b,
                c,
                d.wrapping_add(t1),
                e,
                f,
                g,
            ];
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block that starts as the control file does and goes on with
    /// made-up bytes.
    fn made_up() -> Vec<u8> {
        let mut x = 0x2545_f491_u32;
        let mut block: Vec<u8> = (0..BLOCK)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x.to_le_bytes()[0]
            })
            .collect();
        block[..HEAD.len()].copy_from_slice(&HEAD);
        block
    }

    #[test]
    fn sha256_gives_the_standard_sums() {
        let sums: [(&[u8], [u32; 8]); 3] = [
            (
                b"",
                hex_words("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            ),
            (
                b"abc",
                hex_words("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                hex_words("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"),
            ),
        ];
        for (data, sum) in sums {
            assert_eq!(sha256(data), sum, "{}", String::from_utf8_lossy(data));
        }
        let zeros = hex_words("de2f256064a0af797747c2b97505dc0b9f3df0de4f489eac731c23ae9ca9cc31");
        assert_eq!(sha256(&vec![0; BLOCK]), zeros);
    }

    #[test]
    fn the_running_sum_takes_bytes_as_signed() {
        assert_eq!(joaat("a"), 0xca2e_9442);
        assert_eq!(
            joaat("The quick brown fox jumps over the lazy dog"),
            0x519e_91f5
        );
        assert_eq!(running(&[0xff], SEED), 0xf2b4_c520);
        assert_eq!(running(&[0x80, 0x7f], 0), 0x0435_6b0e);
    }

    #[test]
    fn our_keys_fall_where_they_are_put() {
        assert_eq!(
            [W, S, A, D],
            [0xcd3b_3fb6, 0x5937_f4d8, 0x6da0_1ec2, 0x6535_ef91]
        );
        // The second of two groups, with control bytes apart.
        let mut control = Vec::new();
        for (_, key, _) in SOURCES {
            assert_eq!((key >> 7) & 1, 1, "{key:08x}");
            control.push(key & 0x7f);
        }
        control.sort_unstable();
        control.dedup();
        assert_eq!(control, [0x11, 0x36, 0x42, 0x58]);
    }

    #[test]
    fn the_changes_are_apart_and_end_with_the_eight_bytes() {
        let spans: Vec<(usize, usize)> = edits()
            .iter()
            .map(|(at, bytes)| (*at, at + bytes.len()))
            .collect();
        assert_eq!(spans.len(), 18);
        assert!(spans.is_sorted());
        assert!(spans[0].0 >= HEAD.len());
        for pair in spans.windows(2) {
            assert!(pair[0].1 <= pair[1].0, "{pair:x?}");
        }
        assert_eq!(spans.last(), Some(&(GAP, GAP_END)));
    }

    #[test]
    fn the_records_are_written_as_the_file_keeps_them() {
        let mut block = vec![0; BLOCK];
        change(&mut block);
        // W and D: the control byte, then {key, code, flags} in their places.
        assert_eq!(block[0x4c7], 0x36);
        assert_eq!(
            block[0x524..0x530],
            [0xb6, 0x3f, 0x3b, 0xcd, b'W', 0, 0, 0, 0, 0xf0, 0, 0]
        );
        assert_eq!(block[0x4ca], 0x11);
        assert_eq!(
            block[0x548..0x554],
            [0x91, 0xef, 0x35, 0x65, b'D', 0, 0, 0, 0, 0xf0, 0, 0]
        );
        // The count, the first and the last element, both entries' b and the
        // eight bytes; nothing after them.
        assert_eq!(block[0x3b44..0x3b48], [26, 0, 0, 0]);
        assert_eq!(
            block[0x3960..0x396c],
            [0x81, 0xfd, 0x0a, 0xe4, 0, 0, 0, 0, 2, 0, 0, 0]
        );
        assert_eq!(
            block[0x399c..0x39a8],
            [0x91, 0xef, 0x35, 0x65, 0, 0, 0, 0, 2, 0, 0, 0]
        );
        assert_eq!(block[0x59d8..0x59dc], [0x49, 0x66, 0x85, 0x90]);
        assert_eq!(block[0x5d5c..0x5d60], [0x4d, 0xa2, 0xd6, 0xfa]);
        assert_eq!(block[GAP..GAP_END], [0, 0, 0, 0, 0xef, 0x01, 0xe7, 0x07]);
        assert!(block[GAP_END..].iter().all(|&b| b == 0));
    }

    #[test]
    fn other_blocks_are_left_without_a_word() {
        let mut short = made_up();
        short.pop();
        let kept = short.clone();
        assert_eq!(look(&mut short, true, &[0; 8], &[0; 8]), None);
        assert_eq!(short, kept);
        let mut headless = made_up();
        headless[0] = b'Q';
        assert_eq!(look(&mut headless, true, &[0; 8], &[0; 8]), None);
    }

    #[test]
    fn a_block_not_of_1_0_2_1_is_left_as_it_came() {
        let mut block = made_up();
        let kept = block.clone();
        let sum = sha256(&block);
        let verdict = look(&mut block, true, &SHA_BEFORE, &SHA_AFTER);
        assert_eq!(verdict, Some(Verdict::Other([sum[0], sum[1]])));
        assert_eq!(block, kept);
    }

    #[test]
    fn changes_that_give_another_block_are_not_handed_over() {
        let mut block = made_up();
        let kept = block.clone();
        let before = sha256(&block);
        assert_eq!(
            look(&mut block, true, &before, &[0; 8]),
            Some(Verdict::ChangedDiffers)
        );
        assert_eq!(block, kept);
    }

    #[test]
    fn a_change_of_the_running_sum_is_not_handed_over() {
        // The eight bytes are worked out for the block of 1.0.2.1 alone: on
        // any other, the sum moves.
        let mut block = made_up();
        let kept = block.clone();
        let mut changed = block.clone();
        change(&mut changed);
        let (sum, changed_sum) = (sha256(&block), sha256(&changed));
        let verdict = look(&mut block, true, &sum, &changed_sum);
        assert!(
            matches!(verdict, Some(Verdict::SumWouldChange { before, after }) if before != after),
            "{verdict:?}"
        );
        assert_eq!(block, kept);
    }

    #[test]
    fn reading_and_writing_say_good_when_everything_holds() {
        // A block that has the changes already: every check holds.
        let mut block = made_up();
        change(&mut block);
        let sum = sha256(&block);
        let kept_sum = running(&block[..GAP_END], SEED);
        let kept = block.clone();
        let read = look(&mut block, false, &sum, &sum);
        assert_eq!(
            read,
            Some(Verdict::Good {
                written: false,
                running: kept_sum
            })
        );
        let written = look(&mut block, true, &sum, &sum);
        assert_eq!(
            written,
            Some(Verdict::Good {
                written: true,
                running: kept_sum
            })
        );
        assert_eq!(block, kept);
    }
}
