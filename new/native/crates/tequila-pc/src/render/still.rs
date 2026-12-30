//! `LARP_X_SLOW=1` (unset or `0`: off; `watch`: counts, leaves nothing out): a table the title works out from constants alone is not worked out again
//! while those constants are the same, byte for byte, and nobody else wrote into it.
//!
//! The title makes some tables anew every frame that hardly ever change: colour cubes that change nothing ([`WHOLE`]), the curves of its tone mapping,
//! how much light the air lets through, and the smaller levels of a picture of ripples that is flat while it does not rain ([`MIPS`]).
//!
//! What a texture holds is told by a number: that of the program, its constants, its views and what its inputs hold. A dispatch is left out where the
//! texture holds what it would write already. Each texture has a number of its own, so two that take turns are each written once before one is left
//! alone. Whatever is not known makes it run: another writer, an input nobody told of, bytes that cannot be read, a list that did not go.
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

/// Programs that write one texture and do not read what stood in it: `CS_LUT3DIdentity`, `CS_BakeLUT_2DBezier_2Segment`, `.._3Segment`,
/// `CS_BakeHDRColorLUT_Custom`, `CS_BakeHDRUIColorLUT_Custom`, `CS_LUT3DBlend4WithTonalAdjustments`, `CS_Transmittance`, `CS_MultipleScattering`.
const WHOLE: [u64; 8] = [
    0x0560ac646b358460,
    0xa133bf0a24aff410,
    0x4c0ac499ad613809,
    0x6a2b9ab638f6567e,
    0xd063d9204b96af62,
    0x497f59fd986aaebb,
    0x53e3931a17a13ac5,
    0x545138fdb1d94e1b,
];
/// Programs that write smaller levels of the texture they read, never the level that is drawn into: `CS_Texture2DMipmap4_RG`, `CS_Texture2DMipmap1_RG`.
const MIPS: [u64; 2] = [0x754e38ca2378a43e, 0xcedbff472d562f54];
/// `PS_clearRipple`: always drawn, but what it leaves is known.
const DRAWN: [u64; 1] = [0xe2945217ae6bb2de];

/// So often a texture is written on top of what it holds before nothing is known of it any more.
const MOST_STEPS: usize = 32;

/// How a texture is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    Whole,
    Mips,
    /// By a draw, which is never left out.
    Drawn,
    /// By a clear, which is not either, and leaves nothing of what was there.
    Cleared,
}

/// How a program we know writes; `None`: it is none of them.
#[inline]
pub(super) fn how(program: Option<u64>) -> Option<How> {
    let program = program?;
    if WHOLE.contains(&program) {
        Some(How::Whole)
    } else if MIPS.contains(&program) {
        Some(How::Mips)
    } else {
        DRAWN.contains(&program).then_some(How::Drawn)
    }
}

#[derive(Default)]
struct Held {
    /// What was written since it was last written from the start, in order; the last is what it holds.
    chain: Vec<u64>,
    /// What still stands in it.
    held: Vec<u64>,
}

/// What the textures hold.
#[derive(Default)]
pub(super) struct Tables {
    of: HashMap<u32, Held>,
}

impl Tables {
    fn holds(&self, texture: u32) -> Option<u64> {
        self.of.get(&texture)?.chain.last().copied()
    }

    /// Something we do not know writes it.
    fn other(&mut self, texture: u32) -> bool {
        self.of.remove(&texture).is_some()
    }

    /// `texture` is about to be written `how`; `key` tells the work apart, `inputs` are the other textures it reads. `true`: it holds just that already,
    /// and the work may be left out. (What is drawn or cleared is written again
    /// all the same; the smaller levels, which it does not touch, stay.)
    fn step(&mut self, texture: u32, how: How, key: u64, inputs: &[u32]) -> bool {
        let mut all = DefaultHasher::new();
        (key, how == How::Mips).hash(&mut all);
        for &input in inputs.iter().filter(|&&i| i != texture) {
            let Some(holds) = self.holds(input) else {
                self.other(texture);
                return false;
            };
            holds.hash(&mut all);
        }
        let from_start = matches!(how, How::Whole | How::Cleared);
        if !from_start {
            let Some(before) = self.holds(texture) else {
                self.other(texture);
                return false;
            };
            before.hash(&mut all);
        }
        let result = all.finish();
        let t = self.of.entry(texture).or_default();
        if from_start {
            t.chain.clear();
        }
        let known = t.held.contains(&result);
        if !known {
            t.held.clone_from(&t.chain);
            t.held.push(result);
        }
        t.chain.push(result);
        if t.chain.len() > MOST_STEPS {
            // (Never from the start again: each step would copy all before it, for ever.)
            self.of.remove(&texture);
            return false;
        }
        known && matches!(how, How::Whole | How::Mips)
    }
}

/// 1: it acts; 2: it only counts.
fn asked() -> u8 {
    static ASKED: OnceLock<u8> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let says = match std::env::var("LARP_X_SLOW").unwrap_or_default().trim() {
            "1" => 1,
            "watch" => 2,
            _ => 0,
        };
        if says != 0 {
            tracing::info!("PC renderer: LARP_X_SLOW: tables made from the same constants again are {}", if says == 1 { "left out" } else { "counted" });
        }
        says
    })
}

#[inline]
pub(super) fn on() -> bool {
    asked() != 0
}

static TABLES: LazyLock<Mutex<Tables>> = LazyLock::new(Mutex::default);
/// Textures we know something of, by the low bits of their numbers: a look without the lock.
static WATCHED: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static MADE: AtomicU64 = AtomicU64::new(0);
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);
static UNJUDGED: AtomicU64 = AtomicU64::new(0);
static OTHERS: AtomicU64 = AtomicU64::new(0);

fn tables() -> MutexGuard<'static, Tables> {
    TABLES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn place(texture: u32) -> (usize, u64) {
    (texture as usize / 64 % 64, 1 << (texture % 64))
}

/// Whether we may know something of the texture.
#[inline]
pub(super) fn watches(texture: u32) -> bool {
    let (word, bit) = place(texture);
    WATCHED[word].load(Relaxed) & bit != 0
}

/// Somebody we do not know writes the texture.
#[inline]
pub(super) fn other(texture: u32) {
    if on() && watches(texture) && tables().other(texture) {
        OTHERS.fetch_add(1, Relaxed);
    }
}

/// A clear of all of the texture to these bytes. (Only of one that a program we know has touched: else every draw into a target that is cleared would take
/// the lock.)
pub(super) fn cleared(texture: u32, to: [f32; 4]) {
    if on() && watches(texture) {
        does(texture, How::Cleared, to.map(f32::to_bits), &[]);
    }
}

/// A list was thrown away: what it was to write is not there.
pub(super) fn lost() {
    if on() {
        tables().of.clear();
    }
}

/// See [`Tables::step`]. `true`: leave it out.
pub(super) fn does(texture: u32, how: How, key: impl Hash, inputs: &[u32]) -> bool {
    let mut of = DefaultHasher::new();
    key.hash(&mut of);
    let (word, bit) = place(texture);
    WATCHED[word].fetch_or(bit, Relaxed);
    let may = tables().step(texture, how, of.finish(), inputs);
    if matches!(how, How::Whole | How::Mips) {
        if may { &LEFT_OUT } else { &MADE }.fetch_add(1, Relaxed);
    }
    may && asked() == 1
}

/// One of the programs we know, of which something could not be told.
pub(super) fn unjudged() {
    UNJUDGED.fetch_add(1, Relaxed);
}

/// For the log.
pub(super) fn line() -> String {
    if !on() {
        return String::new();
    }
    let [made, left, unjudged, others] = [&MADE, &LEFT_OUT, &UNJUDGED, &OTHERS].map(|n| n.load(Relaxed));
    let what = if asked() == 1 { "left out" } else { "could be left out" };
    format!("; still tables: {made} made, {left} {what}, {unjudged} not judged, {others} written by others")
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u32 = 7;

    #[test]
    fn the_same_constants_are_worked_out_once() {
        let mut t = Tables::default();
        assert!(!t.step(T, How::Whole, 1, &[]));
        assert!(t.step(T, How::Whole, 1, &[]));
        assert!(!t.step(T, How::Whole, 2, &[]), "other constants");
        assert!(!t.step(T, How::Whole, 1, &[]), "and back: it holds the others");
        assert!(t.step(T, How::Whole, 1, &[]));
    }

    #[test]
    fn two_that_take_turns_are_each_written_first() {
        let mut t = Tables::default();
        assert_eq!([1, 2, 1, 2].map(|texture| t.step(texture, How::Whole, 5, &[])), [false, false, true, true]);
    }

    #[test]
    fn another_writer_makes_it_run() {
        let mut t = Tables::default();
        t.step(T, How::Whole, 1, &[]);
        assert!(t.other(T) && !t.other(T));
        assert!(!t.step(T, How::Whole, 1, &[]));
    }

    #[test]
    fn what_it_reads_has_to_be_known_and_the_same() {
        let mut t = Tables::default();
        assert!(!t.step(T, How::Whole, 1, &[3]));
        assert!(!t.step(T, How::Whole, 1, &[3]), "nobody told of 3");
        t.step(3, How::Whole, 9, &[]);
        assert!(!t.step(T, How::Whole, 1, &[3]));
        assert!(t.step(3, How::Whole, 9, &[]) && t.step(T, How::Whole, 1, &[3]));
        assert!(!t.step(3, How::Whole, 8, &[]) && !t.step(T, How::Whole, 1, &[3]), "3 holds something else");
    }

    /// Clear, draw, two dispatches for the levels: as the ripples are made.
    fn ripples(t: &mut Tables, colour: u64, drawn: Option<u64>) -> [bool; 2] {
        assert!(!t.step(T, How::Cleared, colour, &[]));
        if let Some(drawn) = drawn {
            assert!(!t.step(T, How::Drawn, drawn, &[]));
        }
        [10, 11].map(|key| t.step(T, How::Mips, key, &[T]))
    }

    #[test]
    fn levels_stay_while_the_picture_does() {
        let mut t = Tables::default();
        assert_eq!(ripples(&mut t, 0, Some(1)), [false; 2]);
        assert_eq!(ripples(&mut t, 0, Some(1)), [true; 2]);
        assert_eq!(ripples(&mut t, 0, Some(2)), [false; 2], "another picture");
        assert_eq!(ripples(&mut t, 0, None), [false; 2], "none at all");
        assert_eq!(ripples(&mut t, 0, None), [true; 2]);
        assert_eq!(ripples(&mut t, 3, None), [false; 2], "another colour");
    }

    #[test]
    fn rain_makes_the_levels_run() {
        let mut t = Tables::default();
        ripples(&mut t, 0, Some(1));
        t.step(T, How::Cleared, 0, &[]);
        t.other(T);
        assert_eq!([10, 11].map(|key| t.step(T, How::Mips, key, &[T])), [false; 2]);
        assert_eq!(ripples(&mut t, 0, Some(1)), [false; 2], "and once more after it");
        assert_eq!(ripples(&mut t, 0, Some(1)), [true; 2]);
    }

    #[test]
    fn what_is_never_begun_anew_does_not_grow() {
        let mut t = Tables::default();
        t.step(7, How::Cleared, 1, &[]);
        for n in 0..10 * MOST_STEPS as u64 {
            assert!(!t.step(7, How::Drawn, n, &[]));
            assert!(t.of.get(&7).is_none_or(|h| h.chain.len() <= MOST_STEPS && h.held.len() <= MOST_STEPS + 1));
        }
        assert!(t.holds(7).is_none());
    }

    #[test]
    fn only_the_named_programs_take_part() {
        assert_eq!(how(Some(WHOLE[0])), Some(How::Whole));
        assert_eq!(how(Some(MIPS[1])), Some(How::Mips));
        assert_eq!(how(Some(DRAWN[0])), Some(How::Drawn));
        assert_eq!((how(None), how(Some(1))), (None, None));
    }
}
