//! Lights on particles start as soon as what they read is there (tequila-sunrise, `LARP_X_EARLY_LIGHT=1`).
//!
//! The title computes the lights on particles beside the graphics queue: a compute queue waits for a word, runs that one list and writes another word.
//! The graphics queue writes the first word late, and stands before the second: 0.16 to 0.46 ms in each of six frames that were written down (1440p, RTX 5080), of which the list itself is a part and the two hand-overs are the rest. But what the list reads was there about 1.8 ms
//! before the first word: the last lists of the graphics queue that wrote any of it are that far in front.
//!
//! **What is done.** The compute queue waits for a fence of ours in place of the title's word. Each list the graphics queue is given from then on is held
//! against what the light's list reads and writes ([`overlap::End::meets`], and more strictly than there: [`overlap::End::strict`]). When the graphics
//! queue is given the word itself, all lists in front of it are known, and so is the last of them that the light's list has to be behind. A queue without
//! any work of its own waits for that one, and for every word the graphics queue waited for in between, and signals the fence. So the processor is as far
//! as it was before, and nothing the light's list needs can be missing: lists of the graphics queue were looked at one by one, and those of other queues
//! are only ordered by words the graphics queue waited for.
//!
//! Whatever is not plain (a list that does not say what it touches, a frame's end or builds of structures in between, the word written by somebody
//! else) signals the fence where the word is written: then it starts when it always did.
//!
//! `LARP_X_SELF_TEST=light` has it take turns with the title's own way in play.
//!
//! **The wind's list too** (`LARP_X_EARLY_WIND=1`, off when missing; self-test `wind`). Wind and cloth are computed beside the graphics queue in the same
//! way, and where water is in view its list stands behind them on the same queue, and the graphics queue before the water: 14 to 594 us in 8 of 28 frames
//! that were written down. What the wind reads was there 2.7 to 5.3 ms before it began. The rule is the one above, with three things of its own:
//! - Only the list itself goes ahead. All that its queue is given behind it, the word it writes too, comes behind the title's word
//!   ([`super::submit`], `holds_rest`): who waits for the wind may take all in front of that word for done.
//! - Lists that say `few` tell of the textures that wind lists write, too ([`is_winds`]). (Those lists write no bytes: 75 of 75 written down.)
//! - The form that also writes data of the frame's own (every other frame, with `5ee34f7a`) starts with the word: lists of the graphics queue do not say
//!   which such data they read.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;

use super::layouts::Split;
use super::overlap::{By, End, Spans, Touch, Why};
use super::recorder::Open;
use super::submit::lock;
use crate::d3d::err;

/// The programs of that list: `ptfx_CS_lightAtlas_*`.
const LIGHT: [u64; 4] = [0xcabb_8759_9722_e59a, 0x2561_af95_77c4_7289, 0xc06a_a621_12ff_ba4c, 0xe8f6_ae05_9784_6841];

/// Programs of the wind's list: `CS_AdvectFromParentStep` in both forms, and `CS_ApplyAeroWakesToWindField`.
/// The bits of the title's word of passes that wind and cloth go by (`engine::side_queue`).
pub(super) const WIND_PASSES: u32 = 0x5400;
const WIND: [u64; 3] = [0x2c21_eabe_9e9c_0bd4, 0x6279_36a2_8dc0_045d, 0xcc7b_23cc_0b6a_8eba];
/// Those of it that are given all of the title's table: the first two, and two more that step the field on.
const WIND_BY_TABLE: [u64; 4] = [WIND[0], WIND[1], 0x2fa2_f94f_560f_af39, 0xaf1b_c518_abc7_6643];

/// Whose list it is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Light,
    Wind,
}

impl Kind {
    /// For the log, and its name in the self-test.
    fn names(self) -> [&'static str; 2] {
        [["the lights on particles", "light"], ["the wind", "wind"]][self as usize]
    }

    fn of(t: &Touch) -> Option<Kind> {
        let has = |programs: &[u64], tests: u64| t.bytes_read.iter().any(|b| b[2] != 0 && (programs.contains(&b[2]) || cfg!(test) && b[2] == tests));
        if has(&LIGHT, tests_program()) {
            asked().then_some(Kind::Light)
        } else if winds() && has(&WIND, tests_wind()) {
            Some(Kind::Wind)
        } else {
            None
        }
    }
}

/// The entries of table `slot` that this program takes, where it is given all of the title's own table and only ever reads it at places its code fixes.
/// `None`: nobody looked, any may be read. (Read from its text: 46 reads of the tables' words, each at such a place; the
/// title's own form of it, 82, takes the same ones.)
///
/// The table has about 270, and what others write there held this list back in every frame of the world: run 59.
pub(super) fn takes_only(program: u64, slot: u8) -> Option<&'static [u32]> {
    const OF_THE_TITLES: [u32; 25] = [0, 15, 18, 38, 48, 53, 60, 61, 63, 78, 100, 108, 109, 119, 129, 157, 162, 171, 172, 186, 197, 212, 217, 253, 257];
    // (Of the wind's: 15 in the forms that run, 0 and 6 as well in others there are. The table also has a view of all the frames' data, 242 MB, and the last
    // list but one in front of the word writes 16 bytes there: with it the wind would start with the word in each of 36 frames written down.)
    const OF_THE_WINDS: [u32; 3] = [0, 6, 15];
    if slot != 0 {
        None
    } else if program == LIGHT[1] {
        Some(&OF_THE_TITLES)
    } else if WIND_BY_TABLE.contains(&program) && winds() {
        Some(&OF_THE_WINDS)
    } else {
        None
    }
}

pub(super) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(test) || std::env::var("LARP_X_EARLY_LIGHT").is_ok_and(|v| v.trim() == "1"))
}

/// The wind's list may start ahead too.
pub(super) fn winds() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(test) || std::env::var("LARP_X_EARLY_WIND").is_ok_and(|v| v.trim() == "1"))
}

/// Lists have to say what they read and write.
#[inline]
pub(super) fn watches() -> bool {
    asked() && !super::sides::gone("light") || winds() && !super::sides::gone("wind")
}

/// `LARP_X_EARLY_LEAN=1` (off when missing): lists of the graphics queue say only what the lights' list is held against: all they write, the depth they are
/// tested against, and of what they read only the textures the lights write. In nine frames written down at nine places that is one
/// texture and no bytes, and the lists of a frame noted about 160,000 things for it, on the threads that record: 0.45 to 0.75 ms on each of the five, on a bench.
pub(super) fn is_lean() -> bool {
    // (Lists are lean for the stretches beside the draws only where they are for the lights: those tests want both.)
    #[cfg(test)]
    if super::feed::LEAN.get() == Some(true) {
        return true;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        // (For the wind alone they never say more: all they touch would cost more than the wind can win.)
        let on = std::env::var("LARP_X_EARLY_LEAN").is_ok_and(|v| v.trim() == "1") || winds() && !asked();
        if on {
            tracing::info!("PC renderer: LARP_X_EARLY_LEAN=1: lists say only what the lights on particles have to know of them");
        }
        on
    })
}

/// So many textures that lists of the lights wrote are known, the last ones.
const LAST: u64 = 8;
/// Their numbers, in turns, and how many there were so far.
static THEIRS: Apart<[AtomicU32; LAST as usize]> = Apart([const { AtomicU32::new(0) }; LAST as usize]);
static COUNT: Apart<AtomicU64> = Apart(AtomicU64::new(0));

/// (In a line of the processor's cache of its own: every view of every draw is held against them, and a neighbour that is written would cost all of those.)
#[repr(align(128))]
struct Apart<T>(T);

/// The same of the wind's: ten or so in turns, for the two forms of its list write different ones.
const LAST_WINDS: u64 = 16;
struct Winds {
    /// A bit for each of them, by the last six bits of its number: nearly every other texture is told from them by this alone.
    bits: AtomicU64,
    count: AtomicU64,
    all: [AtomicU32; LAST_WINDS as usize],
}
static WINDS: Apart<Winds> = Apart(Winds { bits: AtomicU64::new(0), count: AtomicU64::new(0), all: [const { AtomicU32::new(0) }; LAST_WINDS as usize] });

/// For a list of the graphics queue that begins now ([`Touch::few`], [`Touch::wind`]).
pub(super) fn few() -> [u64; 2] {
    if is_lean() && !super::sides::before("lean") { [COUNT.0.load(Acquire) + 1, if winds() { WINDS.0.count.load(Acquire) + 1 } else { 0 }] } else { [0; 2] }
}

/// Whether lists of the wind write this texture, as far as is known.
#[inline]
pub(super) fn is_winds(texture: u32) -> bool {
    WINDS.0.bits.load(Relaxed) >> (texture % 64) & 1 != 0 && texture != 0 && WINDS.0.all.iter().any(|t| t.load(Relaxed) == texture)
}

/// As [`nth`]. (Called with [`Early::state`] held as well.)
fn nth_wind(texture: u32) -> u64 {
    let Winds { bits, count, all } = &WINDS.0;
    let n = count.load(Relaxed);
    let place = |nth: u64| &all[(nth % LAST_WINDS) as usize];
    if let Some(known) = (n.saturating_sub(LAST_WINDS)..n).rev().find(|&nth| place(nth).load(Relaxed) == texture) {
        return known;
    }
    place(n).store(texture, Relaxed);
    // (Without the one that had its place. A list that begins from now on sees both, for the count comes last.)
    bits.store(all.iter().map(|t| t.load(Relaxed)).filter(|&t| t != 0).fold(0, |bits, t| bits | 1 << (t % 64)), Relaxed);
    count.store(n + 1, Release);
    n
}

/// Whether lists of the lights write this texture, as far as is known.
#[inline]
pub(super) fn is_lights(texture: u32) -> bool {
    texture != 0 && THEIRS.0.iter().any(|t| t.load(Relaxed) == texture)
}

/// The how manieth of those the texture is; a new one is told of from now on. (Called with [`Early::state`] held.)
fn nth(texture: u32) -> u64 {
    let n = COUNT.0.load(Relaxed);
    let place = |nth: u64| &THEIRS.0[(nth % LAST) as usize];
    if let Some(known) = (n.saturating_sub(LAST)..n).rev().find(|&nth| place(nth).load(Relaxed) == texture) {
        return known;
    }
    place(n).store(texture, Release);
    COUNT.0.store(n + 1, Release);
    n
}

/// The first and the last of the textures the list `t` writes, by [`nth`] or [`nth_wind`]. `None`: it is at more than what lists that say `few` tell of.
fn of_theirs(t: &Touch, nth: fn(u32) -> u64) -> Option<[u64; 2]> {
    if !t.bytes_written.is_empty() || t.reads.iter().any(|r| r.1 == By::Test) {
        return None;
    }
    t.writes.iter().map(|&texture| nth(texture)).fold(None, |all, n| Some(all.map_or([n, n], |[first, last]: [u64; 2]| [first.min(n), last.max(n)])))
}

/// Whether a list that says `few` told of all that a list of the lights writes: those textures were known when it began, and are still among the last
/// ones, so they were all the while. `count`: how many there were by now.
fn says_enough(few: u64, theirs: Option<[u64; 2]>, count: u64) -> bool {
    few == 0 || theirs.is_some_and(|[first, last]| few > last + 1 && count - first <= LAST)
}

/// The same for a list of the wind. (A list can say `few` for others and nothing of the wind.)
fn says_enough_of_wind(t: &Touch, theirs: Option<[u64; 2]>, count: u64) -> bool {
    t.few == 0 || theirs.is_some_and(|[first, last]| t.wind > last + 1 && count - first <= LAST_WINDS)
}

/// `LARP_X_EARLY_NET=1` (off when missing): a start that was handed to our queue and does not come although the title's word is there is made good
/// ([`Early::frees`]).
fn net() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(test) || std::env::var("LARP_X_EARLY_NET").is_ok_and(|v| v.trim() == "1"))
}

/// The word is there for so long, and our fence is not: nothing will bring it any more. (As a rule ours is there before the word.)
const STUCK: Duration = Duration::from_millis(20);

/// Why one did not start ahead: names for the log. (In run 59 only 3,258 of 73,411 did, and nothing said why.)
const KEPT: [&str; 8] = ["nothing known", "a list that does not say what it touches", "a texture", "bytes", "data of the frame's own or constants", "a texture out of its place", "a frame's end or builds in between", "the word came from elsewhere"];
const SAYS_NOTHING: usize = 1;
const TEXTURE: usize = 2;
const BYTES: usize = 3;
const OWN: usize = 4;
const AWAY: usize = 5;
const BETWEEN: usize = 6;
const ELSEWHERE: usize = 7;

/// The last list that one has to be behind, and what the two have in common.
#[derive(Clone, Copy, Default)]
struct Met {
    /// A place in [`KEPT`].
    why: usize,
    list: u64,
    program: u64,
    /// Bytes from and to, if it is about bytes (of other than the frame's own only how many); else the texture's number.
    theirs: [u64; 2],
    lights: [u64; 2],
}

/// A list of a compute queue that waits for the fence in place of the word.
struct Armed {
    kind: Kind,
    address: u64,
    value: u64,
    of: End,
    /// Which textures it writes, for lists that say only `few` ([`says_enough`]).
    theirs: Option<[u64; 2]>,
    /// What it reads of the frame's own data, and its constants: [`End`] does not look at those.
    own: Spans,
    /// The graphics queue's signal behind the last list there that it has to be behind. `None`: that signal is still to come.
    behind: Option<u64>,
    /// Words the graphics queue waited for since.
    waits: Vec<(ID3D12Fence, u64)>,
    /// It starts with the word, whatever comes.
    whole: bool,
    /// Who was in the last list that it has to be behind: a program.
    by: u64,
    met: Met,
    /// The word came by while there was no signal to start behind. (Its lists are handed over right after that, with one: too late for this.)
    passed: bool,
}

impl Armed {
    fn meets(&self, led: Option<&Split>, open: &Open) -> Option<Met> {
        let met = |why, program, theirs, lights| Some(Met { why, list: open.name, program, theirs, lights });
        let Some(t) = open.touch.as_deref() else { return met(SAYS_NOTHING, 0, [0; 2], [0; 2]) };
        let enough = match self.kind {
            Kind::Light => says_enough(t.few, self.theirs, COUNT.0.load(Acquire)),
            Kind::Wind => says_enough_of_wind(t, self.theirs, WINDS.0.count.load(Acquire)),
        };
        if !enough {
            return met(SAYS_NOTHING, t.program, [0; 2], [0; 2]);
        }
        // (A texture that a list leaves out of its place for the next one is said by the first alone, and brought back by the second.)
        let away = |s: Option<&Split>| s.is_some_and(|s| s.is_away(|id| self.of.is_at(id)));
        if let Some(why) = self.of.meets(Some(t)).first() {
            return match *why {
                Why::Bytes { at, len, program, of, .. } => met(BYTES, program, [0, of], [at, at + len]),
                Why::Writes { texture, .. } | Why::Reads { texture, .. } | Why::Both { texture } => met(TEXTURE, t.program, [texture.into(), 0], [0; 2]),
                _ => met(SAYS_NOTHING, t.program, [0; 2], [0; 2]),
            };
        }
        if let Some((b, own)) = t.own_written.iter().chain(&t.bytes_written).find_map(|b| Some((b, self.own.met(*b)?))) {
            return met(OWN, b[2], [b[0], b[1]], own);
        }
        if away(led) || away(open.leads.as_deref()) { met(AWAY, t.program, [0; 2], [0; 2]) } else { None }
    }
}

#[derive(Default)]
struct State {
    armed: Vec<Armed>,
    /// Our fence for each word, and the last value somebody waited for.
    fences: HashMap<u64, (ID3D12Fence, u64)>,
    /// What our queue was given to signal and has not yet, as far as anybody saw ([`net`]): the word, its value, and since when that is there.
    started: Vec<(u64, u64, Option<Instant>, Kind)>,
}

/// What became of the lists of one kind.
#[derive(Default)]
struct Tally {
    /// Started ahead; with the word after all; and could not be armed.
    ahead: AtomicU64,
    late: AtomicU64,
    not: AtomicU64,
    /// Those of `late` by why ([`KEPT`]).
    kept: [AtomicU64; KEPT.len()],
    /// Which programs were in the last lists that those started ahead had to be behind, and how often.
    by: Mutex<HashMap<u64, u64>>,
    /// How often one had to be made good. (Behind the first of those none of the kind is armed any more.)
    freed: AtomicU64,
}

/// See the module. (Its lock is taken behind those of the queues.)
pub(super) struct Early {
    device: ID3D12Device,
    /// They never run anything. (One for each kind: a start waits for all that its own queue was given before.)
    queues: [Option<ID3D12CommandQueue>; 2],
    state: Mutex<State>,
    /// So many are armed.
    any: AtomicUsize,
    tally: [Tally; 2],
    /// So many are in [`State::started`].
    owes: AtomicUsize,
}

impl Early {
    pub(super) fn new(device: &ID3D12Device) -> Result<Early, String> {
        let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, ..Default::default() };
        // SAFETY: a plain creation.
        let queue = |on: bool| on.then(|| unsafe { device.CreateCommandQueue(&desc) }.map_err(err("a queue that only waits"))).transpose();
        Ok(Early {
            device: device.clone(),
            queues: [queue(asked())?, queue(winds())?],
            state: Mutex::default(),
            any: AtomicUsize::new(0),
            tally: Default::default(),
            owes: AtomicUsize::new(0),
        })
    }

    /// Whether this list, which a compute queue is to run behind the word, may start by our fence instead: that fence. `written`: the most anybody was
    /// told to write to the word so far, which is asked for behind the arming (who writes it looks for the armed ones behind that). And whether all that
    /// comes behind the list has to wait for the word.
    pub(super) fn arms(&self, address: u64, value: u64, open: &Open, written: impl Fn() -> u64) -> Option<(ID3D12Fence, bool)> {
        let t = open.touch.as_deref()?;
        let kind = Kind::of(t)?;
        let tally = &self.tally[kind as usize];
        self.queues[kind as usize].as_ref()?;
        if super::sides::before(kind.names()[1]) || tally.freed.load(Relaxed) != 0 {
            return None;
        }
        // (`own_written`: who reads what is the frame's own is not kept for the graphics queue's lists.)
        let plain = t.keeps_own && !open.traces && !t.asks && !t.ours && !t.looks_up && !t.wrote_own && t.own_written.is_empty() && t.instead.is_empty() && t.taken.is_empty() && t.later.is_none();
        let mut state = lock(&self.state);
        let state = &mut *state;
        // (Two for one word: the first's signal, should its word be left out, may come from another queue than the second's and behind it. Our fence would fall.)
        let plain = plain && !state.armed.iter().any(|a| a.address == address);
        let fence = match state.fences.entry(address) {
            _ if !plain => None,
            std::collections::hash_map::Entry::Occupied(e) => Some(e.into_mut()),
            // SAFETY: a plain creation.
            std::collections::hash_map::Entry::Vacant(e) => unsafe { self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.ok().map(|f| e.insert((f, 0))),
        };
        // (A word that fell: our fence would be past it.)
        let Some((fence, last)) = fence.filter(|(_, last)| *last < value) else {
            tally.not.fetch_add(1, Relaxed);
            return None;
        };
        let mut of = End::strict();
        of.add(Some(t));
        let mut own = Spans::default();
        t.own_read.iter().for_each(|b| own.add(*b));
        let theirs = if is_lean() { of_theirs(t, if kind == Kind::Wind { nth_wind } else { nth }) } else { None };
        state.armed.push(Armed { kind, address, value, of, theirs, own, behind: None, waits: Vec::new(), whole: false, by: 0, met: Met::default(), passed: false });
        self.any.store(state.armed.len(), SeqCst);
        if written() >= value {
            // (It was written already, and nobody looked for this one.)
            state.armed.pop();
            self.any.store(state.armed.len(), SeqCst);
            tally.not.fetch_add(1, Relaxed);
            return None;
        }
        *last = value;
        Some((fence.clone(), kind == Kind::Wind))
    }

    /// For each that is armed.
    #[inline]
    fn each(&self, f: impl FnMut(&mut Armed)) {
        if self.any.load(SeqCst) != 0 {
            lock(&self.state).armed.iter_mut().for_each(f);
        }
    }

    /// The graphics queue runs this list next, right behind what it was given; `led`: what the one before left for it. (`end`: it is of a frame's end.)
    pub(super) fn runs(&self, end: bool, led: Option<&Split>, open: &Open) {
        self.each(|a| {
            a.whole |= end;
            if end {
                a.met.why = BETWEEN;
            }
            if !a.whole
                && let Some(met) = a.meets(led, open)
            {
                a.behind = None;
                a.met = met;
                a.by = open.touch.as_deref().map_or(0, |t| t.program);
            }
        });
    }

    /// It runs something that does not say what it touches.
    pub(super) fn unknown(&self) {
        self.each(|a| {
            a.behind = None;
            a.met.why = SAYS_NOTHING;
        });
    }

    /// What is armed starts with its word: something came in between that is not looked at here.
    pub(super) fn gives_up(&self) {
        self.each(|a| {
            a.whole = true;
            a.met.why = BETWEEN;
        });
    }

    /// Whether a signal of the graphics queue is wanted behind the lists it was given.
    pub(super) fn wants(&self) -> bool {
        let mut wants = false;
        self.each(|a| wants |= !a.whole && a.behind.is_none());
        wants
    }

    /// The graphics queue signals `n` behind all it was given.
    pub(super) fn signalled(&self, n: u64) {
        self.each(|a| a.behind = a.behind.or(Some(n)));
    }

    /// The graphics queue waits for this.
    pub(super) fn waited(&self, fence: &ID3D12Fence, value: u64) {
        self.each(|a| a.waits.push((fence.clone(), value)));
    }

    /// Those that wait for this word, or for less of it, and no longer do.
    fn take(&self, address: u64, value: u64, f: impl Fn(&Armed) -> bool) -> Vec<(ID3D12Fence, Armed)> {
        if self.any.load(SeqCst) == 0 {
            return Vec::new();
        }
        let mut state = lock(&self.state);
        let state = &mut *state;
        let taken: Vec<_> = state.armed.extract_if(.., |a| a.address == address && a.value <= value && f(a)).collect();
        self.any.store(state.armed.len(), SeqCst);
        taken.into_iter().filter_map(|a| Some((state.fences.get(&address)?.0.clone(), a))).collect()
    }

    /// The graphics queue is about to be given the word. What does not need its last lists starts behind the one it does need. `done`: that queue's fence.
    pub(super) fn starts(&self, address: u64, value: u64, done: &ID3D12Fence) {
        self.each(|a| a.passed |= a.address == address && a.value <= value && a.behind.is_none());
        super::copies::over();
        for (fence, a) in self.take(address, value, |a| !a.whole && a.behind.is_some()) {
            // (Only with one was it armed.)
            let Some(queue) = &self.queues[a.kind as usize] else { continue };
            // SAFETY: fences that live as long as `self` and the submission. (If one of these fails the device is gone, and the next call says it.)
            unsafe {
                let _ = queue.Wait(done, a.behind.unwrap_or(0));
                for (word, value) in &a.waits {
                    let _ = queue.Wait(word, *value);
                }
                let _ = queue.Signal(&fence, a.value);
            }
            if net() {
                let mut state = lock(&self.state);
                state.started.push((a.address, a.value, None, a.kind));
                self.owes.store(state.started.len(), Relaxed);
            }
            let tally = &self.tally[a.kind as usize];
            tally.ahead.fetch_add(1, Relaxed);
            *lock(&tally.by).entry(a.by).or_default() += 1;
        }
    }

    /// The word was written by this queue (`None`: by the processor): what still waits starts now.
    pub(super) fn written(&self, address: u64, value: u64, queue: Option<&ID3D12CommandQueue>) {
        super::copies::over();
        for (fence, a) in self.take(address, value, |_| true) {
            // SAFETY: as above.
            let _ = unsafe {
                match queue {
                    Some(queue) => queue.Signal(&fence, a.value),
                    None => fence.Signal(a.value),
                }
            };
            let tally = &self.tally[a.kind as usize];
            let nth = tally.late.fetch_add(1, Relaxed);
            let why = if !a.whole && a.behind.is_some() && !a.passed { ELSEWHERE } else { a.met.why };
            tally.kept[why].fetch_add(1, Relaxed);
            if nth < 8 || nth % 4096 == 0 {
                let Met { list, program, theirs, lights, .. } = a.met;
                tracing::info!(
                    "PC renderer: {} started with the title's word: {}, list {list}, program {program:016x}, {:x} to {:x} there, {:x} to {:x} of {}",
                    a.kind.names()[0], KEPT[why], theirs[0], theirs[1], lights[0], lights[1], if a.kind == Kind::Light { "the lights'" } else { "the wind's" }
                );
            }
        }
    }

    /// So that nobody waits for ever, whoever wrote the word: what is armed for one that is there by now starts. `now`: how far a word is on the card.
    #[inline]
    pub(super) fn looks(&self, now: impl Fn(u64) -> u64) {
        let mut all = Vec::new();
        self.each(|a| all.push((a.address, a.value)));
        for (address, value) in all {
            if now(address) >= value {
                self.written(address, value, None);
            }
        }
        if self.owes.load(Relaxed) != 0 {
            self.frees(&now);
        }
    }

    /// Whether somebody has to look again soon, though nothing else happens.
    #[inline]
    pub(super) fn owes(&self) -> bool {
        self.owes.load(Relaxed) != 0
    }

    /// Our queue waits for words the graphics queue waited for, and may come to that later than the graphics queue did. Should such a word have been set
    /// back in between (none was in twelve runs), our queue waits for ever, and with it the light's, the graphics queue and the title. Once the word itself
    /// is there, all that was in front of it is through: the list may start, whatever our queue says.
    #[cold]
    fn frees(&self, now: &impl Fn(u64) -> u64) {
        let mut freed = [0; 2];
        {
            let state = &mut *lock(&self.state);
            let fences = &state.fences;
            state.started.retain_mut(|(address, value, since, kind)| {
                let Some((fence, _)) = fences.get(&*address) else { return false };
                // SAFETY: a plain query. (A device that is gone says all ones.)
                if unsafe { fence.GetCompletedValue() } >= *value {
                    return false;
                }
                if now(*address) < *value || since.get_or_insert_with(Instant::now).elapsed() < STUCK {
                    return true;
                }
                super::copies::over();
                // SAFETY: a fence that lives as long as `self`.
                let _ = unsafe { fence.Signal(*value) };
                freed[*kind as usize] += 1;
                false
            });
            self.owes.store(state.started.len(), Relaxed);
        }
        for kind in [Kind::Light, Kind::Wind] {
            let freed = freed[kind as usize];
            if freed == 0 {
                continue;
            }
            self.tally[kind as usize].freed.fetch_add(freed, Relaxed);
            tracing::warn!("PC renderer: {}: our queue did not let {freed} lists go that the title's word would have; they started now, and none starts ahead any more", kind.names()[0]);
        }
    }

    pub(super) fn line(&self) -> String {
        [(Kind::Light, asked()), (Kind::Wind, winds())].into_iter().filter(|k| k.1).map(|(kind, _)| self.tally[kind as usize].line(kind.names()[0])).collect()
    }

    /// So many were kept back by bytes that both are at.
    #[cfg(test)]
    pub(super) fn by_bytes(&self) -> u64 {
        self.tally[0].kept[BYTES].load(Relaxed)
    }

    #[cfg(test)]
    pub(super) fn counts(&self) -> [u64; 4] {
        self.counts_of(0)
    }

    /// Of the lights (0) or the wind (1); the last is what is armed of both.
    #[cfg(test)]
    pub(super) fn counts_of(&self, kind: usize) -> [u64; 4] {
        let t = &self.tally[kind];
        [t.ahead.load(Relaxed), t.late.load(Relaxed), t.not.load(Relaxed), self.any.load(Relaxed) as u64]
    }
}

impl Tally {
    fn line(&self, name: &str) -> String {
        let n = |v: &AtomicU64| v.load(Relaxed);
        let mut by: Vec<_> = lock(&self.by).iter().map(|(program, times)| (*times, *program)).collect();
        by.sort_unstable_by(|a, b| b.cmp(a));
        let by: Vec<_> = by.iter().take(3).map(|(times, program)| format!("{program:016x} {times}")).collect();
        format!(
            "; {name} started ahead of the title's word {} times (behind a list with {}), {} times with it ({}), {} times it was not to be had",
            n(&self.ahead),
            if by.is_empty() { "nothing".to_owned() } else { by.join(", ") },
            n(&self.late),
            KEPT.iter().zip(&self.kept).filter(|(_, times)| n(times) != 0).map(|(why, times)| format!("{why} {}", n(times))).collect::<Vec<_>>().join(", "),
            n(&self.not)
        )
    }
}

#[cfg(test)]
mod lean_tests {
    use super::*;

    #[test]
    fn a_list_that_says_few_has_to_have_known_the_texture_from_its_beginning() {
        // (`few` is one more than there were when the list began.)
        assert!(says_enough(0, None, 0), "it says all");
        assert!(!says_enough(1, None, 0) && !says_enough(9, None, 8), "the lights' list is at more");
        assert!(!says_enough(1, Some([0, 0]), 1), "told of behind its beginning");
        assert!(says_enough(2, Some([0, 0]), 1));
        assert!(!says_enough(2, Some([0, 1]), 2) && says_enough(3, Some([0, 1]), 2), "all of them");
        assert!(says_enough(9, Some([0, 0]), 8) && !says_enough(9, Some([0, 0]), 9), "no longer among the last ones");
    }

    #[test]
    fn what_is_left_out_is_only_what_the_lights_do_not_write() {
        let ours = 4_000_000_001;
        let known = nth(ours);
        assert_eq!(nth(ours), known);
        assert!(is_lights(ours) && !is_lights(0) && !is_lights(4_000_000_002));
        let mut t = Touch { few: 1, program: 5, ..Default::default() };
        t.reads(4_000_000_002, By::View(5));
        t.bytes(0x1_0000, 64, false);
        assert!(t.reads.is_empty() && t.bytes_read.is_empty());
        t.reads(ours, By::View(5));
        t.reads(4_000_000_002, By::Test);
        t.bytes(0x1_0000, 64, true);
        t.writes.push(9);
        assert_eq!((t.reads.len(), t.bytes_written.len()), (2, 1));
        // The lights' list writes the texture, and reads one that the other writes, and the depth it is tested against.
        let meets = |reads: &[(u32, By)], writes: &[u32]| {
            let mut end = End::strict();
            end.add(Some(&Touch { reads: reads.to_vec(), writes: writes.to_vec(), ..Default::default() }));
            !end.meets(Some(&t)).is_empty()
        };
        assert!(meets(&[], &[ours]) && meets(&[(9, By::View(1))], &[]) && meets(&[(4_000_000_002, By::View(1))], &[]));
        assert!(!meets(&[(8, By::View(1))], &[7]));
        // Who is not the lights' takes it for one that says nothing.
        assert_eq!(End::default().meets(Some(&t)), [Why::Unsaid]);
        assert!(!t.is_all(false) && !t.is_all(true));
    }

    #[test]
    fn a_list_that_says_few_tells_of_the_winds_textures_too() {
        // (Nobody else in the tests has the wind write textures while lists say few: these places are this test's.)
        let ids: Vec<u32> = (0..=LAST_WINDS as u32).map(|n| 4_100_000_000 + 3 * n).collect();
        assert!(!is_winds(0) && !is_winds(ids[0]));
        let first = nth_wind(ids[0]);
        assert_eq!((nth_wind(ids[0]), is_winds(ids[0]), is_lights(ids[0])), (first, true, false));
        assert!(!is_winds(ids[0] + 1) && !is_winds(ids[0] + 64), "another number, and one with the same bit");
        let mut t = Touch { few: 1, wind: first + 2, program: 5, ..Default::default() };
        t.reads(ids[0] + 1, By::View(5));
        assert!(t.reads.is_empty());
        t.reads(ids[0], By::View(5));
        assert_eq!(t.reads.len(), 1);
        // Told from its beginning; one that began before the texture was known; one that says nothing of the wind; and one that says all.
        let (theirs, count) = (of_theirs(&Touch { writes: vec![ids[0]], ..Default::default() }, nth_wind), WINDS.0.count.load(Acquire));
        assert_eq!(theirs, Some([first; 2]));
        assert!(says_enough_of_wind(&t, theirs, count));
        for wind in [first + 1, 0] {
            assert!(!says_enough_of_wind(&Touch { few: 1, wind, ..Default::default() }, theirs, count));
        }
        assert!(says_enough_of_wind(&Touch::default(), None, count) && !says_enough_of_wind(&t, None, count));
        // Sixteen more: the first one's place is another's, and nobody can say any more whether a list told of it all the while.
        ids[1..].iter().for_each(|&id| _ = nth_wind(id));
        assert!(!is_winds(ids[0]) && ids[1..].iter().all(|&id| is_winds(id)));
        assert!(!says_enough_of_wind(&t, theirs, WINDS.0.count.load(Acquire)));
    }

    #[test]
    fn a_lights_list_that_writes_bytes_or_tests_is_for_lists_that_say_all() {
        assert_eq!(of_theirs(&Touch { bytes_written: vec![[1, 2, 3]], writes: vec![5], ..Default::default() }, nth), None);
        assert_eq!(of_theirs(&Touch { reads: vec![(5, By::Test)], writes: vec![5], ..Default::default() }, nth), None);
        assert_eq!(of_theirs(&Touch::default(), nth), None);
    }
}

/// A program that the tests' lists have; and one of the wind's there.
const fn tests_program() -> u64 {
    0x7e57
}

const fn tests_wind() -> u64 {
    0x7e58
}
