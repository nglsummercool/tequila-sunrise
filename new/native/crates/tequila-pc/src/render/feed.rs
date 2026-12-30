//! A stretch of the title's compute jobs runs beside its draws (tequila-sunrise, `LARP_X_FEED=<first>-<last>[@<front>][+<first>-<last>..]`, off when missing).
//!
//! The graphics queue does one thing after the other wherever the title waits, and much of a frame there only computes. A stretch is named by its first
//! and its last program. When a graphics context comes to the first ([`Recorder::dispatch`](super::recorder::Recorder)), its list ends, all textures at
//! home, and what follows goes into a list for a queue that only computes: every list of ours sets all it needs anew, so nothing has to be carried over.
//! Behind the last program (it may run several times), or in front of whatever is no dispatch, that list ends and the next one is for graphics again.
//! The same programs may stand at several places of a frame, one with its reader far behind and one with it right there: with `@<front>` only the place
//! counts where that program was the last to run in front.
//!
//! **Order.** The stretch goes to a queue of its own ([`super::submit`], `Order::Fed`) behind a signal of the graphics queue: it starts no sooner than it
//! did. The graphics queue goes on. Each list it is given from then on is held against what the stretch reads and writes ([`Fed::meets`]), and the first
//! that could get in its way waits for it, with all that come behind. Who does not say what he touches waits too. So do every word the graphics queue
//! writes (other queues wait for those, and the processor hears of memory by them), the end of a frame and the present; and the title hears of a batch
//! only when the stretches sent up to then are through. Every wait is for a signal that is on its queue already: nothing here can wait for itself.
//!
//! **Whatever is not plain** (structures for rays, the card's clock, work of our own, views looked up by numbers, a frame's end that runs beside the next)
//! runs in the same place on the other queue, with the graphics queue standing still meanwhile: the order is the one it always was.
//!
//! **Layouts.** The title's word for a texture holds for a whole segment, and each of our lists began by taking all that shaders write there to that layout
//! and ended by taking them back: some dozens that the list is not at. Of what a stretch is at that is a change under its hands. So while stretches go
//! beside, such a texture stays at home until a draw or dispatch of the list is at it ([`super::layouts::Tracker::wakes`]).
//!
//! **Lists that say few things** (`LARP_X_FEED_LEAN=1`, off when missing). To say all it touches costs a list about as much time on the threads that record
//! as the stretch wins on the card. What a list has to say hangs on what the stretch does:
//! - it *writes* what the stretch reads or writes, or moves it to another layout: every list says all it writes and is tested against, lean or not;
//! - it *reads* what the stretch writes: only for this it has to look at what it reads, and only for the textures the stretch writes. Those are known from
//!   the frames before ([`Theirs`]). A list takes them along when it begins, and says with what it was recorded.
//!
//! The stretch itself says all, so what it writes is known when it is sent. A list whose [`Theirs`] lack any of that waits ([`Fed::knows_enough`]), so what
//! is new in this very frame is met at the next list. A stretch that writes bytes, or more textures than there is room for, has all lists say all again:
//! a program is given whole tables of bytes, and to look through those is what costs. With that only a texture of [`Theirs`] sleeps (above): of any other
//! nobody would know when to wake it. (39 frames written down in runs 60 and 61: the lists between a stretch and its reader moved the one texture it
//! writes and none of the 36 it reads.)
//!
//! **The net that moves people's faces** (`LARP_X_FEED_NET=1`, off when missing). 184 to 1,845 small jobs of one family ([`NET`]) stand in one piece early
//! in a frame and wait for each other 33 to 50 times: the card is nearly empty for 0.17 to 0.49 ms. Held against each other by their bytes other lists would
//! seem to need it, for their views reach far; in 379 maps of runs 51 to 74 only the heads ([`HEADS`]) take what it gives. So it goes by names:
//! - which jobs are its own is asked by the program of each, whatever the first and the last one is in this frame;
//! - the graphics queue waits for it in front of the list with the heads, with a job of the net's own family that did not come along, or with a dispatch whose
//!   program nobody knows ([`needs`]); and as for every stretch at words, at the end of a frame and at the present. (The title writes a word right in front
//!   of the heads.) Lists of the graphics queue say no more than without it.
//! - It says itself all it touches. If that is a texture, or not the buffer for the heads, it is not the net we know and runs in its place.
//!
//! Beside what stands behind it alone it wins next to nothing (bench: 0.03 ms), for the heads are 0.25 ms behind it. So it **starts with the
//! frame**: behind the last word the graphics queue waited for in this frame, or the end of the last frame. What stands between that and its place says what it
//! writes; if a list of it does not, or writes what the net is at (a face that was just loaded), the net starts where it always did ([`Front`]).
//!
//! A stretch that nearly never has a list beside it is given up ([`Stretch::judge`]). `LARP_X_SELF_TEST=feed` has it take turns in play.

#[cfg(not(test))]
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use super::layouts::Split;
use super::overlap::{By, End, Spans, Touch, Why};
use super::recorder::Open;

/// One stretch, and how it went so far.
#[derive(Debug, Default)]
pub(crate) struct Stretch {
    pub(super) first: u64,
    pub(super) last: u64,
    /// The program that ran right in front of it (0: whichever).
    front: u64,
    /// It ran beside the draws; in its place, with the graphics queue standing still; and of the first, how often the very next list needed it.
    beside: AtomicU64,
    in_place: [AtomicU64; IN_PLACE.len()],
    at_once: AtomicU64,
    /// Lists of the graphics queue that went by meanwhile, and why the first that did not could not.
    went_by: AtomicU64,
    waited: [AtomicU64; WAITED.len()],
    gone: AtomicBool,
    /// It is the net of the faces, and goes by names.
    net: Option<Net>,
}

/// What is said of the net (see the module).
#[derive(Debug)]
struct Net {
    /// Its programs, in order; and who needs what it gives, in the buffer of so many bytes.
    programs: &'static [u64],
    heads: &'static [u64],
    gives: u64,
    /// A bit for each of these and of [`FAMILY`], by the first ten of its number.
    bits: [u64; 16],
    /// So many times it started with the frame, and why not.
    early: AtomicU64,
    not_early: [AtomicU64; NOT_EARLY.len()],
    /// So many ran beside the draws since heads were seen last.
    unseen: AtomicU64,
}

/// `CS_*Operation_*` and `CS_*Technique_*`: all of them that ran in 379 frames written down.
const NET: [u64; 24] = [
    0x0709_e835_6abd_9082, 0x0aa7_9340_9479_4dbf, 0x13c8_daa0_bad7_6f2a, 0x164a_8fa9_2a2c_699f, 0x21e3_0428_bed8_410d, 0x2666_062b_d7f4_c95d,
    0x3058_0928_1f57_812f, 0x3d65_925d_7cd4_a39a, 0x5e5d_98e4_ff3a_7cf9, 0x6a04_b371_a8e2_6853, 0x6b17_6df5_514d_9a3f, 0x7a38_ed7f_5205_f384,
    0x7de0_f9db_96dd_d295, 0x7dfd_9a07_e164_f011, 0x9180_81d4_df02_c5bc, 0xa06e_f094_46bd_6e70, 0xaaf7_da7a_94dc_72a9, 0xb22a_16a1_7897_6e1b,
    0xd4bc_6660_2252_0dfd, 0xe457_6c6e_ca0f_8ce3, 0xe4d8_50a7_baf1_8270, 0xe882_0cb2_54b5_c681, 0xeb10_9d09_3eb4_ddbe, 0xf842_5d3c_03df_62a0,
];
/// The others of that family. (None ran. One that does ends the stretch, and comes behind it.)
const FAMILY: [u64; 41] = [
    0x0887_35d9_99e0_c9f4, 0x17fb_a369_586b_4b79, 0x1c14_9749_f2e4_5123, 0x2088_8698_baa6_ea53, 0x24a8_3bd1_f400_880f, 0x25c0_eac2_493c_a478,
    0x2768_07e0_9cc5_ac96, 0x2d2b_f473_555f_8dd5, 0x38a6_5783_327c_30b6, 0x3931_481a_3e2f_f49f, 0x3a73_8c1d_82dd_3fe3, 0x3eed_5349_5087_63fb,
    0x433e_7b2c_5496_ceea, 0x4467_9bc2_9abc_f17a, 0x52a3_f6d2_c90c_9919, 0x5a07_a7d6_687e_7087, 0x5a8a_378f_351c_86c3, 0x5b10_547f_431b_1355,
    0x60c4_f9d7_6c3a_ed89, 0x6617_7c42_64e3_c6bc, 0x6831_220e_1ed5_878f, 0x6b1e_c09d_ad51_d662, 0x6b60_e764_2632_c2b9, 0x6eea_8cd1_3a31_0ddc,
    0x7031_554d_409c_394f, 0x7519_e751_5cb3_d703, 0x77c6_39e3_289f_168d, 0x8184_d604_81fa_0125, 0x8625_79ca_496e_9d31, 0x94ed_3044_f86c_c704,
    0x95ef_e597_345a_9e17, 0xa26a_38d6_1f25_6901, 0xc41e_e784_53b1_eed8, 0xd603_b4c3_b650_5026, 0xe451_7260_2f62_80b6, 0xe52a_6557_e730_c889,
    0xe724_89e9_4f2e_167a, 0xf3a1_6846_866f_61ab, 0xf421_56fd_1b46_c292, 0xfcbb_2e25_040a_325b, 0xfd49_b6d7_aca6_08d3,
];
/// `CS_BlendshapeTranslationsHSSGraphOutputExtra`, and the bytes of the buffer they take.
const HEADS: [u64; 1] = [0x970c_4fbb_3b01_7c0e];
const FACES: u64 = 1_064_960;
/// So many nets with no heads behind them, and the next ones run in their place until heads come again: perhaps they have another name now.
const UNSEEN: u64 = 600;

/// What is in a list, as far as the net goes ([`Open::needs_net`]).
pub(super) const TAKES: u8 = 1;
pub(super) const NAMELESS: u8 = 2;
pub(super) const ITS_OWN: u8 = 4;

/// Why the net did not start with the frame.
const NOT_EARLY: [&str; 5] = [
    "nothing marks the frame's start", "a list in front does not say what it writes", "a list in front writes what the net is at", "a second one in the frame",
    "the end of the last frame runs beside this one",
];

/// Why one ran in its place.
pub(super) const IN_PLACE: [&str; 7] = [
    "it does not say what it touches", "structures for rays", "work of our own or an answer for the processor", "copies of ours in place of textures", "the end of a frame",
    "it is not the net we know", "no heads came behind it for a long time",
];
const OTHER: usize = 5;
const NO_HEADS: usize = 6;
/// Why the graphics queue waited for one.
pub(super) const WAITED: [&str; 12] = [
    "a list that does not say what it touches", "a texture", "bytes", "work of our own", "a texture out of its place", "a copy of ours", "a word", "the end of a frame", "the light's measure",
    "a list that did not know yet what the stretch writes", "a list that needs it by name", "a dispatch whose program is not known",
];
pub(super) const SAYS_NOTHING: usize = 0;
const TEXTURE: usize = 1;
pub(super) const BYTES: usize = 2;
const OURS: usize = 3;
const AWAY: usize = 4;
const COPY: usize = 5;
pub(super) const WORD: usize = 6;
pub(super) const END: usize = 7;
pub(super) const MEASURE: usize = 8;
pub(super) const TOO_EARLY: usize = 9;
pub(super) const BY_NAME: usize = 10;
pub(super) const UNKNOWN: usize = 11;

/// So many times one is tried before it is judged, and in so many of a hundred it has to have had a list beside it.
const TRIES: u64 = 300;
const LEAST: u64 = 10;

/// So many textures that stretches write are known, the last ones.
const LAST: usize = 16;

/// The textures stretches write, as far as was known when a list of the graphics queue began: of what it reads it says only these.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Theirs {
    ids: [u32; LAST],
    /// A bit for each by its number's last six: nearly every texture that is asked for is told from these by it alone.
    bits: u64,
}

impl Theirs {
    #[inline]
    pub(crate) fn has(&self, texture: u32) -> bool {
        self.bits >> (texture % 64) & 1 != 0 && texture != 0 && self.ids.contains(&texture)
    }

    /// The oldest one goes for it.
    fn learns(&mut self, texture: u32) {
        self.ids.rotate_right(1);
        self.ids[0] = texture;
        self.bits = self.ids.iter().filter(|id| **id != 0).fold(0, |bits, id| bits | 1 << (id % 64));
    }
}

/// What is known of all stretches so far.
#[derive(Default)]
struct Known {
    theirs: Theirs,
    /// Lists have to say all they touch after all: why.
    all: Option<&'static str>,
    /// So many textures were new, of so many stretches.
    learned: u64,
    of: u64,
}

#[cfg(not(test))]
fn known<R>(f: impl FnOnce(&mut Known) -> R) -> R {
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    f(KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

#[cfg(test)]
thread_local! {
    /// For the tests: each has its own.
    static KNOWN: std::cell::RefCell<Known> = std::cell::RefCell::default();
    pub(super) static LEAN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn known<R>(f: impl FnOnce(&mut Known) -> R) -> R {
    KNOWN.with_borrow_mut(f)
}

/// For the tests of others: stretches wrote these, and no more.
#[cfg(test)]
pub(super) fn knows(textures: &[u32]) {
    known(|k| {
        *k = Known::default();
        textures.iter().for_each(|t| k.theirs.learns(*t));
    });
}

/// `LARP_X_FEED_LEAN=1` (off when missing): lists say only what a stretch has to be held against (see the module).
fn is_lean() -> bool {
    #[cfg(test)]
    if let Some(on) = LEAN.get() {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_X_FEED_LEAN").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("PC renderer: LARP_X_FEED_LEAN=1: lists say only what the stretches beside the draws have to know of them");
        }
        on
    })
}

/// What a list of the graphics queue that begins now has to look for in what it reads. `None`: it has to say all it touches.
pub(super) fn theirs() -> Option<Theirs> {
    if is_lean() { known(|k| k.all.is_none().then_some(k.theirs)) } else { None }
}

/// The textures that this one writes, if that is all another queue has to know before it reads something. (It is tested against nothing, for that moves
/// what it reads.)
fn only_textures(t: &Touch) -> Option<Vec<u32>> {
    let plain = t.bytes_written.is_empty() && t.own_written.is_empty() && !t.wrote_own && t.reads.iter().all(|r| r.1 != By::Test);
    plain.then(|| {
        let mut all = t.writes.clone();
        all.sort_unstable();
        all.dedup();
        all
    })
}

/// A stretch goes beside the draws: lists that begin from now on know what it writes.
fn learns(writes: Option<&[u32]>) {
    if !is_lean() {
        return;
    }
    known(|k| {
        k.of += 1;
        let too_much = match writes {
            None => Some("one writes bytes"),
            Some(all) if all.len() > LAST => Some("one writes too many textures"),
            Some(all) => {
                for &texture in all {
                    if !k.theirs.has(texture) {
                        k.theirs.learns(texture);
                        k.learned += 1;
                    }
                }
                // (Where they are others all the time lists never know them, and every stretch is waited for at once.)
                (k.learned > 64 + k.of / 8).then_some("they write other textures all the time")
            }
        };
        if let Some(why) = too_much.filter(|_| k.all.is_none()) {
            k.all = Some(why);
            tracing::info!("PC renderer: LARP_X_FEED_LEAN: of the stretches beside the draws {why}: lists say all they touch from here on");
        }
    });
}

fn read(said: &str) -> Vec<Result<Stretch, String>> {
    let hash = |s: &str| {
        let s = s.trim();
        // (All sixteen digits: a short one would be another program's.)
        (s.len() == 16).then(|| u64::from_str_radix(s, 16).ok()).flatten().filter(|h| *h != 0)
    };
    let one = |s: &str| {
        let not = || s.trim().to_owned();
        let (these, front) = s.split_once('@').map_or((s, None), |(these, front)| (these, Some(front)));
        let front = front.map_or(Ok(0), |f| hash(f).ok_or_else(not))?;
        let (first, last) = these.split_once('-').unwrap_or((these, these));
        let (first, last) = hash(first).zip(hash(last)).ok_or_else(not)?;
        Ok(Stretch { first, last, front, ..Default::default() })
    };
    said.split('+').filter(|s| !s.trim().is_empty()).map(one).collect()
}

fn all() -> &'static [Stretch] {
    static ALL: OnceLock<Vec<Stretch>> = OnceLock::new();
    ALL.get_or_init(|| {
        let said = std::env::var("LARP_X_FEED").unwrap_or_default();
        let mut all: Vec<Stretch> = Vec::new();
        for one in read(&said) {
            match one {
                // (Of two that begin alike the second would never come.)
                Ok(s) if all.iter().any(|a| a.first == s.first && (a.front == s.front || a.front == 0)) => tracing::warn!("PC renderer: LARP_X_FEED: two stretches begin with {:016x}: the first one counts", s.first),
                Ok(s) => {
                    let front = if s.front == 0 { String::new() } else { format!(", where {:016x} ran in front of it,", s.front) };
                    tracing::info!("PC renderer: LARP_X_FEED: from {:016x} to {:016x}{front} beside the draws", s.first, s.last);
                    all.push(s);
                }
                Err(what) => tracing::warn!("PC renderer: LARP_X_FEED: \"{what}\" is not two programs' numbers of 16 digits with a - between them: left out"),
            }
        }
        if std::env::var("LARP_X_FEED_NET").is_ok_and(|v| v.trim() == "1") {
            tracing::info!("PC renderer: LARP_X_FEED_NET=1: the net that moves faces starts with the frame, beside the draws");
            all.push(Stretch { net: Some(Net::of(&NET, &HEADS, FACES)), ..Default::default() });
        }
        all
    })
}

#[cfg(test)]
thread_local! {
    /// For the tests: these alone, on this thread.
    pub(super) static TESTED: std::cell::Cell<Option<&'static Stretch>> = const { std::cell::Cell::new(None) };
}

/// Whether it was asked for in this run at all.
#[inline]
pub(super) fn asked() -> bool {
    #[cfg(test)]
    if TESTED.get().is_some() {
        return true;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !all().is_empty())
}

/// Whether stretches go beside now, and lists of the graphics queue say all they touch. (In turns of the old way neither costs anything.)
#[inline]
pub(super) fn goes() -> bool {
    asked() && !super::sides::gone("feed") && !super::sides::before("feed") && some()
}

/// Whether there is one that lists are held against by all they touch: not so the net.
fn some() -> bool {
    #[cfg(test)]
    if let Some(s) = TESTED.get() {
        return s.net.is_none();
    }
    all().iter().any(|s| s.net.is_none() && (cfg!(test) || !s.gone.load(Relaxed)))
}

/// The net, if it was asked for.
#[inline]
fn net() -> Option<(&'static Stretch, &'static Net)> {
    #[cfg(test)]
    if let Some(s) = TESTED.get() {
        return s.net.as_ref().map(|n| (s, n));
    }
    // (It is the last one.)
    all().last().and_then(|s| Some((s, s.net.as_ref()?)))
}

/// Whether a stretch may begin with this program, in whatever place. (The net is asked for by [`needs`].)
pub(super) fn is_first(program: Option<u64>) -> bool {
    let is = |s: &Stretch| s.net.is_none() && Some(s.first) == program;
    #[cfg(test)]
    if let Some(s) = TESTED.get() {
        return is(s);
    }
    all().iter().any(is)
}

/// Whether the net was asked for at all: without it nothing is looked at that was not before.
#[inline]
pub(super) fn has_net() -> bool {
    net().is_some()
}

/// Whether the net goes beside the draws now.
pub(super) fn net_goes() -> bool {
    net().is_some_and(|(s, _)| s.may_go())
}

/// What the dispatch of this program, on the graphics queue, has to do with the net ([`TAKES`] and the others; 0: nothing).
#[inline]
pub(super) fn needs(program: Option<u64>) -> u8 {
    let Some((_, n)) = net() else { return 0 };
    match program {
        None => NAMELESS,
        // (Nearly every other program is told from these by one bit.)
        Some(p) if n.bits[Net::place(p).0] & Net::place(p).1 == 0 => 0,
        Some(p) if n.heads.contains(&p) => TAKES,
        Some(p) if n.programs.binary_search(&p).is_ok() || FAMILY.binary_search(&p).is_ok() => ITS_OWN,
        _ => 0,
    }
}

/// The graphics queue is given a list with this in it.
#[inline]
pub(super) fn sees(needs: u8) {
    if needs & TAKES != 0
        && let Some((_, n)) = net()
    {
        n.unseen.store(0, Relaxed);
    }
}

/// What the graphics queue was given in this frame since a signal that the net may start behind.
#[derive(Default)]
pub(super) struct Front {
    /// That signal (0: there is none).
    begun: u64,
    written: Spans,
    /// One of the lists does not say all it writes, or has to do with the net itself.
    unsaid: bool,
    /// The frame had its net.
    pub(super) over: bool,
}

/// What a list touches, if that tells of all bytes it writes.
#[inline]
fn says_writes(open: &Open) -> Option<&Touch> {
    // (Rows brought to the title's memory stand by themselves, not among the bytes.)
    open.touch.as_deref().filter(|t| !t.looks_up && !t.ours && !(t.wrote_own && t.own_written.is_empty()) && t.rows.is_empty())
}

impl Front {
    /// The graphics queue signals this where the frame begins, or behind a word it waited for.
    pub(super) fn begins(&mut self, n: u64) {
        *self = Front { begun: n, over: self.over, ..Default::default() };
    }

    #[inline]
    pub(super) fn adds(&mut self, open: &Open) {
        if self.begun == 0 || self.over || self.unsaid {
            return;
        }
        // (Every list says all bytes it writes, also one that says few things: [`Touch::few`].)
        match says_writes(open) {
            Some(t) if open.needs_net == 0 => t.bytes_written.iter().chain(&t.own_written).for_each(|b| self.written.add(*b)),
            _ => self.unsaid = true,
        }
    }

    /// The signal behind which a net that touches this may start, or why it cannot be in front of all that ([`NOT_EARLY`]).
    fn lets(&self, t: &Touch, late_end: bool) -> Result<u64, usize> {
        match () {
            _ if self.over => Err(3),
            _ if self.begun == 0 => Err(0),
            _ if late_end => Err(4),
            _ if self.unsaid => Err(1),
            _ if t.bytes_read.iter().chain(&t.bytes_written).chain(&t.own_read).any(|b| self.written.meet(*b)) => Err(2),
            _ => Ok(self.begun),
        }
    }
}

impl Net {
    fn of(programs: &'static [u64], heads: &'static [u64], gives: u64) -> Net {
        let mut bits = [0; 16];
        programs.iter().chain(heads).chain(&FAMILY).map(|p| Net::place(*p)).for_each(|(word, bit)| bits[word] |= bit);
        Net { programs, heads, gives, bits, early: AtomicU64::new(0), not_early: Default::default(), unseen: AtomicU64::new(0) }
    }

    /// Where [`Net::bits`] has a program: the word and the bit.
    #[inline]
    fn place(program: u64) -> (usize, u64) {
        ((program >> 60) as usize, 1 << (program >> 54 & 63))
    }
}

/// The stretch that begins with this program, where `front` was the last to run (0: a draw, or nobody knows).
pub(super) fn from(program: u64, front: u64) -> Option<&'static Stretch> {
    let is = |s: &Stretch| match &s.net {
        Some(net) => net.programs.binary_search(&program).is_ok(),
        None => s.first == program && (s.front == 0 || s.front == front),
    };
    #[cfg(test)]
    if let Some(s) = TESTED.get() {
        return is(s).then_some(s);
    }
    all().iter().find(|s| is(s) && !s.gone.load(Relaxed))
}

impl Stretch {
    pub(super) fn is_net(&self) -> bool {
        self.net.is_some()
    }

    /// Whether it goes beside now.
    pub(super) fn may_go(&self) -> bool {
        if self.net.is_none() { goes() } else { !super::sides::gone("feed") && !super::sides::before("feed") && !self.gone.load(Relaxed) }
    }

    /// Whether the dispatch of `next` is still of it; `last`: its last program ran.
    pub(super) fn goes_on(&self, next: Option<u64>, last: bool) -> bool {
        match &self.net {
            Some(net) => next.is_some_and(|p| net.programs.binary_search(&p).is_ok()),
            None => !last || next == Some(self.last),
        }
    }

    /// The signal of the graphics queue behind which this one, which is plain, may start ahead of its place. (Only the net does.)
    pub(super) fn starts(&self, front: &Front, t: &Touch, late_end: bool) -> Option<u64> {
        let net = self.net.as_ref()?;
        let lets = front.lets(t, late_end);
        match lets {
            Ok(_) => &net.early,
            Err(why) => &net.not_early[why],
        }
        .fetch_add(1, Relaxed);
        lets.ok()
    }

    /// It ran in its place after all.
    pub(super) fn stays(&self, why: usize) {
        self.in_place[why].fetch_add(1, Relaxed);
        self.judge();
    }

    /// Not again in this run.
    pub(super) fn drops(&self, why: &str) {
        if !self.gone.swap(true, Relaxed) {
            tracing::warn!("PC renderer: the stretch from {:016x} stays on the graphics queue from here on: {why}", self.first);
        }
    }

    /// What has next to nothing beside it only costs the two hand-overs.
    fn judge(&self) {
        let n = |v: &AtomicU64| v.load(Relaxed);
        let (beside, at_once) = (n(&self.beside), n(&self.at_once));
        // (Where no heads are it is right that the net waits for some.)
        let all = beside + self.in_place[..NO_HEADS].iter().map(n).sum::<u64>();
        if all >= TRIES && (beside - at_once.min(beside)) * 100 < all * LEAST {
            self.drops(&format!("of {all} times only {} had a list of the graphics queue beside it", beside - at_once.min(beside)));
        }
    }

    fn line(&self) -> String {
        let n = |v: &AtomicU64| v.load(Relaxed);
        let whys = |names: &[&str], counts: &[AtomicU64]| {
            let all: Vec<_> = names.iter().zip(counts).filter(|(_, c)| n(c) != 0).map(|(name, c)| format!("{name} {}", n(c))).collect();
            if all.is_empty() { "nothing".to_owned() } else { all.join(", ") }
        };
        if let Some(net) = &self.net {
            return format!(
                "the net of the faces{}: {} times beside the draws, {} of them from the frame's start, else because of: {}; {:.1} lists by each, {} times the next list needed it already; the graphics queue came to the one that waits because of: {}; in its place because of: {}",
                if self.gone.load(Relaxed) { " (given up)" } else { "" },
                n(&self.beside),
                n(&net.early),
                whys(&NOT_EARLY, &net.not_early),
                n(&self.went_by) as f64 / n(&self.beside).max(1) as f64,
                n(&self.at_once),
                whys(&WAITED, &self.waited),
                whys(&IN_PLACE, &self.in_place),
            );
        }
        format!(
            "{:016x}-{:016x}{}{}: {} times beside the draws, {:.1} lists by each, {} times the next list needed it already; the graphics queue waited because of: {}; in its place because of: {}",
            self.first,
            self.last,
            if self.front == 0 { String::new() } else { format!("@{:016x}", self.front) },
            if self.gone.load(Relaxed) { " (given up)" } else { "" },
            n(&self.beside),
            n(&self.went_by) as f64 / n(&self.beside).max(1) as f64,
            n(&self.at_once),
            whys(&WAITED, &self.waited),
            whys(&IN_PLACE, &self.in_place),
        )
    }

    #[cfg(test)]
    pub(super) fn of(first: u64, last: u64) -> &'static Stretch {
        Stretch::behind(first, last, 0)
    }

    #[cfg(test)]
    pub(super) fn behind(first: u64, last: u64, front: u64) -> &'static Stretch {
        Box::leak(Box::new(Stretch { first, last, front, ..Default::default() }))
    }

    /// A net of these programs, whose results of so many bytes the program `heads` takes.
    #[cfg(test)]
    pub(super) fn of_net(programs: &'static [u64], heads: &'static [u64], gives: u64) -> &'static Stretch {
        Box::leak(Box::new(Stretch { net: Some(Net::of(programs, heads, gives)), ..Default::default() }))
    }

    /// How often it started with the frame, and why not.
    #[cfg(test)]
    pub(super) fn early(&self) -> (u64, Vec<u64>) {
        let net = self.net.as_ref().unwrap();
        (net.early.load(Relaxed), net.not_early.iter().map(|v| v.load(Relaxed)).collect())
    }

    #[cfg(test)]
    pub(super) fn counts(&self) -> ([u64; 3], Vec<u64>, Vec<u64>) {
        let n = |v: &AtomicU64| v.load(Relaxed);
        ([n(&self.beside), n(&self.at_once), n(&self.went_by)], self.waited.iter().map(n).collect(), self.in_place.iter().map(n).collect())
    }
}

pub(super) fn line() -> String {
    let lean = is_lean().then(|| {
        known(|k| match k.all {
            Some(why) => format!("; lists say all they touch, for of the stretches {why}"),
            None => format!("; lists look for {} textures that stretches write", k.theirs.ids.iter().filter(|id| **id != 0).count()),
        } + &format!(" ({} were new in {} stretches)", k.learned, k.of))
    });
    all().iter().map(|s| format!("; {}", s.line())).chain(lean).collect()
}

/// Whether such a list can run while the graphics queue goes on; else why not ([`IN_PLACE`]).
pub(super) fn is_plain_for(of: &Stretch, open: &Open) -> Result<(), usize> {
    is_plain(open)?;
    if let (Some(net), Some(t)) = (&of.net, open.touch.as_deref()) {
        let is_it = t.reads.is_empty() && t.writes.is_empty() && !t.wrote_own && t.own_written.is_empty() && t.bytes_written.iter().any(|b| b[1] - b[0] == net.gives);
        if !is_it {
            return Err(OTHER);
        }
        if net.unseen.load(Relaxed) >= UNSEEN {
            return Err(NO_HEADS);
        }
    }
    Ok(())
}

fn is_plain(open: &Open) -> Result<(), usize> {
    let Some(t) = open.touch.as_deref().filter(|t| t.few == 0 && t.keeps_own && !t.looks_up) else { return Err(0) };
    if open.traces {
        return Err(1);
    }
    if t.asks || t.ours {
        return Err(2);
    }
    if !t.instead.is_empty() || !t.taken.is_empty() || !t.copied.is_empty() || t.later.is_some() {
        return Err(3);
    }
    Ok(())
}

/// One that runs beside the graphics queue, which has not waited for it so far.
pub(super) struct Fed {
    /// The signal behind it on its queue.
    pub(super) n: u64,
    stretch: &'static Stretch,
    of: End,
    /// All bytes it is at, and those it writes, the frame's own and constants among them: [`End`] does not look at those.
    at: Spans,
    written: Spans,
    /// All that a list has to have looked for in what it reads, if that is only textures ([`Theirs`]).
    writes: Option<Vec<u32>>,
    /// So many lists went by.
    lists: u64,
}

impl Fed {
    /// Of a list that [`is_plain`].
    pub(super) fn new(n: u64, stretch: &'static Stretch, t: &Touch) -> Fed {
        let (mut of, mut at, mut written) = (End::strict(), Spans::default(), Spans::default());
        if let Some(net) = &stretch.net {
            stretch.beside.fetch_add(1, Relaxed);
            net.unseen.fetch_add(1, Relaxed);
            t.bytes_read.iter().chain(&t.bytes_written).chain(&t.own_read).for_each(|b| at.add(*b));
            return Fed { n, stretch, of, at, written, writes: None, lists: 0 };
        }
        of.add(Some(t));
        for b in t.bytes_written.iter().chain(&t.own_written) {
            at.add(*b);
            written.add(*b);
        }
        t.bytes_read.iter().chain(&t.own_read).for_each(|b| at.add(*b));
        stretch.beside.fetch_add(1, Relaxed);
        let writes = only_textures(t);
        learns(writes.as_deref());
        Fed { n, stretch, of, at, written, writes, lists: 0 }
    }

    /// Why a list of the graphics queue cannot run beside it ([`WAITED`]). `led`: what the list before left for this one.
    pub(super) fn meets(&self, led: Option<&Split>, open: &Open) -> Option<usize> {
        if self.stretch.is_net() {
            // Who reads what it gives is known by name. Who writes over what it is at (another face that is loaded there) says so, as every list does.
            return match open.needs_net {
                0 => match says_writes(open) {
                    None => Some(SAYS_NOTHING),
                    Some(t) => t.bytes_written.iter().chain(&t.own_written).any(|b| self.at.meet(*b)).then_some(BYTES),
                },
                NAMELESS => Some(UNKNOWN),
                _ => Some(BY_NAME),
            };
        }
        let away = |s: Option<&Split>| s.is_some_and(|s| s.is_away(|id| self.of.is_at(id)));
        match open.touch.as_deref() {
            None => Some(SAYS_NOTHING),
            Some(t) => self.meets_touch(t).or_else(|| (away(led) || away(open.leads.as_deref())).then_some(AWAY)),
        }
    }

    /// A list that says few things of what it reads told of all that the stretch writes: it knew those textures from its beginning.
    fn knows_enough(&self, t: &Touch) -> bool {
        self.writes.as_ref().is_some_and(|all| all.iter().all(|id| t.theirs.has(*id)))
    }

    fn meets_touch(&self, t: &Touch) -> Option<usize> {
        if t.looks_up || t.few == 0 && !t.keeps_own {
            return Some(SAYS_NOTHING);
        }
        if t.few != 0 && !self.knows_enough(t) {
            return Some(TOO_EARLY);
        }
        if t.ours {
            return Some(OURS);
        }
        if t.later.is_some() {
            return Some(MEASURE);
        }
        // (Which of two such a list is at is settled behind this, and a copy that is not of now is made anew in front of it.)
        if t.instead.iter().any(|i| self.of.is_at(i.tex.id)) || t.taken.iter().any(|(tex, _)| self.of.is_at(tex.id)) {
            return Some(COPY);
        }
        if let Some(why) = self.of.meets(Some(t)).first() {
            return Some(match why {
                Why::Bytes { .. } => BYTES,
                Why::Writes { .. } | Why::Reads { .. } | Why::Both { .. } => TEXTURE,
                Why::Ours => OURS,
                Why::Unsaid | Why::Structures => SAYS_NOTHING,
            });
        }
        let writes = t.bytes_written.iter().chain(&t.own_written).any(|b| self.at.meet(*b));
        let reads = t.bytes_read.iter().chain(&t.own_read).any(|b| self.written.meet(*b));
        (writes || reads).then_some(BYTES)
    }

    pub(super) fn goes_by(&mut self) {
        self.lists += 1;
    }

    /// The graphics queue waits for it now.
    pub(super) fn waited(self, why: usize) {
        let s = self.stretch;
        s.went_by.fetch_add(self.lists, Relaxed);
        s.at_once.fetch_add(u64::from(self.lists == 0), Relaxed);
        s.waited[why].fetch_add(1, Relaxed);
        s.judge();
    }
}

#[cfg(test)]
mod tests {
    use super::super::overlap::By;
    use super::*;

    #[test]
    fn what_is_no_pair_of_programs_is_left_out() {
        let all = read("00000000000000ab-ffffffffffffffff+ 1234567812345678 +12-34+x-y++0000000000000000-1234567812345678");
        let all: Vec<_> = all.into_iter().map(|s| s.map(|s| (s.first, s.last))).collect();
        let said = |s: &str| Err(s.to_owned());
        assert_eq!(all, [Ok((0xab, u64::MAX)), Ok((0x1234_5678_1234_5678, 0x1234_5678_1234_5678)), said("12-34"), said("x-y"), said("0000000000000000-1234567812345678")]);
        assert!(read("").is_empty());
        let front: Vec<_> = read("00000000000000ab-ffffffffffffffff@1234567812345678+00000000000000ab-ffffffffffffffff@12").into_iter().map(|s| s.map(|s| (s.first, s.last, s.front))).collect();
        assert_eq!(front, [Ok((0xab, u64::MAX, 0x1234_5678_1234_5678)), Err("00000000000000ab-ffffffffffffffff@12".to_owned())]);
    }

    /// The net's jobs are told by their programs alone, and lists of the graphics queue are asked for nothing because of it.
    #[test]
    fn the_net_is_known_by_the_programs_of_its_family() {
        assert!(NET.is_sorted() && FAMILY.is_sorted() && NET.iter().all(|p| !FAMILY.contains(p)) && !NET.contains(&HEADS[0]) && !FAMILY.contains(&HEADS[0]));
        let of = Stretch::of_net(&NET, &HEADS, FACES);
        TESTED.set(Some(of));
        assert!(asked() && net_goes() && !goes() && theirs().is_none());
        assert!(NET.iter().all(|p| from(*p, 7).is_some() && of.goes_on(Some(*p), false) && of.goes_on(Some(*p), true) && needs(Some(*p)) == ITS_OWN));
        assert_eq!([Some(FAMILY[3]), Some(HEADS[0]), Some(5), None].map(|p| (from(p.unwrap_or(0), 0).is_some(), of.goes_on(p, false), needs(p))), [(false, false, ITS_OWN), (false, false, TAKES), (false, false, 0), (false, false, NAMELESS)]);
        // Another stretch has nothing to do with names.
        TESTED.set(Some(Stretch::of(1, 2)));
        assert!(goes() && !net_goes());
        assert_eq!([Some(NET[0]), Some(HEADS[0]), None].map(needs), [0; 3]);
        TESTED.set(None);
        if all().is_empty() {
            assert_eq!([Some(NET[0]), Some(HEADS[0]), None].map(needs), [0; 3]);
        }
    }

    /// The same programs at two places of a frame: only the one behind the program that is named.
    #[test]
    fn a_stretch_begins_only_behind_the_program_in_front() {
        TESTED.set(Some(Stretch::behind(1, 2, 7)));
        assert_eq!([(1, 7), (1, 8), (1, 0), (2, 7)].map(|(program, front)| from(program, front).is_some()), [true, false, false, false]);
        TESTED.set(Some(Stretch::of(1, 2)));
        assert_eq!([(1, 7), (1, 0), (2, 7)].map(|(program, front)| from(program, front).is_some()), [true, true, false]);
        TESTED.set(None);
    }

    fn stretch() -> &'static Stretch {
        Stretch::of(1, 2)
    }

    #[test]
    fn a_list_that_is_at_what_a_stretch_writes_or_writes_what_it_reads_waits() {
        let says = || Touch { keeps_own: true, ..Default::default() };
        let mut t = says();
        t.reads.push((5, By::View(1)));
        t.writes.push(6);
        t.bytes_read.push([0x1000, 0x1100, 1]);
        t.bytes_written.push([0x2000, 0x2100, 1]);
        t.own_read.push([0x3000, 0x3100, 1]);
        t.own_written.push([0x4000, 0x4100, 1]);
        let fed = Fed::new(1, stretch(), &t);
        let with = |f: &dyn Fn(&mut Touch)| {
            let mut t = says();
            f(&mut t);
            fed.meets_touch(&t)
        };
        assert_eq!(with(&|_| {}), None);
        // Both read: nobody waits.
        assert_eq!(with(&|t| t.reads.push((5, By::View(9)))), None);
        assert_eq!(with(&|t| t.bytes_read.push([0x1000, 0x1100, 9])), None);
        assert_eq!(with(&|t| t.own_read.push([0x3000, 0x3100, 9])), None);
        // Textures: it reads what the stretch writes, writes that, writes what the stretch reads, and is tested against that (which moves it).
        assert_eq!(with(&|t| t.reads.push((6, By::View(9)))), Some(TEXTURE));
        assert_eq!(with(&|t| t.writes.push(6)), Some(TEXTURE));
        assert_eq!(with(&|t| t.writes.push(5)), Some(TEXTURE));
        assert_eq!(with(&|t| t.reads.push((5, By::Test))), Some(TEXTURE));
        // Bytes, of either kind, by one byte; next to each other they are apart.
        assert_eq!(with(&|t| t.bytes_read.push([0x20ff, 0x3000, 9])), Some(BYTES));
        assert_eq!(with(&|t| t.bytes_written.push([0x10ff, 0x1200, 9])), Some(BYTES));
        assert_eq!(with(&|t| t.bytes_read.push([0x2100, 0x3000, 9])), None);
        // The frame's own, and constants that the card writes.
        assert_eq!(with(&|t| t.own_written.push([0x30ff, 0x3200, 9])), Some(BYTES));
        assert_eq!(with(&|t| t.own_read.push([0x4000, 0x4004, 9])), Some(BYTES));
        assert_eq!(with(&|t| t.own_read.push([0x2000, 0x2004, 9])), Some(BYTES));
        assert_eq!(with(&|t| t.bytes_written.push([0x3000, 0x3004, 9])), Some(BYTES));
        // Who does not say all waits.
        assert_eq!(with(&|t| t.few = 1), Some(TOO_EARLY));
        assert_eq!(with(&|t| t.keeps_own = false), Some(SAYS_NOTHING));
        assert_eq!(with(&|t| t.looks_up = true), Some(SAYS_NOTHING));
        assert_eq!(with(&|t| t.ours = true), Some(OURS));
    }

    #[test]
    fn the_last_textures_are_told_from_all_others() {
        let mut t = Theirs::default();
        assert!(!t.has(0) && !t.has(64));
        for id in 1..=100 {
            t.learns(id);
            // (Those 64 further on have the same bit.)
            assert!((0..300).all(|other| t.has(other) == (other != 0 && other <= id && other + LAST as u32 > id)), "{id}");
        }
    }

    #[test]
    fn a_list_that_says_few_things_has_to_have_looked_for_all_the_stretch_writes() {
        let says = || Touch { keeps_own: true, ..Default::default() };
        let knows = |ids: &[u32]| {
            let mut t = Theirs::default();
            ids.iter().for_each(|id| t.learns(*id));
            t
        };
        let few = |ids: &[u32]| Touch { few: 1, theirs: knows(ids), program: 7, ..Default::default() };
        let mut t = says();
        t.reads.push((5, By::View(1)));
        t.writes.extend([6, 8, 6]);
        t.bytes_read.push([0x1000, 0x1100, 1]);
        t.own_read.push([0x3000, 0x3100, 1]);
        let fed = Fed::new(1, stretch(), &t);
        let with = |ids: &[u32], f: &dyn Fn(&mut Touch)| {
            let mut t = few(ids);
            f(&mut t);
            fed.meets_touch(&t)
        };
        // What it knew: nothing, one of two, another one of the same bit, all.
        assert_eq!([&[][..], &[6], &[6, 72], &[6, 8]].map(|ids| with(ids, &|_| {})), [Some(TOO_EARLY), Some(TOO_EARLY), Some(TOO_EARLY), None]);
        // What it reads is dropped but for those; what it writes and is tested against never is.
        let ids = [1, 6, 8];
        for by in [By::View(9), By::Word(9), By::Half(9), By::Copy, By::Ours] {
            assert_eq!(with(&ids, &|t| t.reads(6, by)), Some(TEXTURE), "{by:?}");
            assert_eq!(with(&ids, &|t| t.reads(5, by)), None, "{by:?}");
            assert_eq!(with(&ids, &|t| { t.reads(70, by); assert!(t.reads.is_empty()) }), None);
        }
        assert_eq!(with(&ids, &|t| t.reads(5, By::Test)), Some(TEXTURE));
        assert_eq!([5, 6, 9].map(|id| with(&ids, &|t| t.writes.push(id))), [Some(TEXTURE), Some(TEXTURE), None]);
        assert_eq!(with(&ids, &|t| t.bytes(0x10ff, 1, true)), Some(BYTES));
        assert_eq!(with(&ids, &|t| t.bytes(0x10ff, 1, false)), None);
        assert_eq!(with(&ids, &|t| t.own_written.push([0x30ff, 0x3200, 9])), Some(BYTES));
        assert_eq!(with(&ids, &|t| t.looks_up = true), Some(SAYS_NOTHING));
        assert_eq!(with(&ids, &|t| t.ours = true), Some(OURS));
        // One that writes bytes, of either kind, or tests: lists that say few things tell too little of what they read.
        let all: [&dyn Fn(&mut Touch); 4] = [&|t| t.bytes_written.push([1, 2, 3]), &|t| t.own_written.push([1, 2, 3]), &|t| t.wrote_own = true, &|t| t.reads.push((9, By::Test))];
        for f in all {
            let mut t = says();
            f(&mut t);
            let fed = Fed::new(1, stretch(), &t);
            assert_eq!((fed.meets_touch(&few(&ids)), fed.meets_touch(&says())), (Some(TOO_EARLY), None));
        }
    }

    #[test]
    fn lists_say_all_again_where_few_things_are_no_use() {
        let goes = |f: &dyn Fn(&mut Touch)| {
            let mut t = Touch { keeps_own: true, ..Default::default() };
            f(&mut t);
            Fed::new(1, stretch(), &t);
            theirs()
        };
        knows(&[]);
        LEAN.set(Some(false));
        assert!(goes(&|t| t.writes.push(5)).is_none());
        LEAN.set(Some(true));
        assert!(theirs().is_some_and(|t| !t.has(5)), "nobody was asked then");
        assert!(goes(&|t| t.writes.push(5)).is_some_and(|t| t.has(5) && !t.has(6)));
        assert!(goes(&|t| t.writes.push(6)).is_some_and(|t| t.has(5) && t.has(6)));
        assert!(goes(&|t| t.writes.extend(100..100 + LAST as u32)).is_some_and(|t| t.has(100) && !t.has(5)));
        assert!(goes(&|t| t.writes.extend(100..=100 + LAST as u32)).is_none(), "more than there is room for");
        knows(&[]);
        assert!(goes(&|t| t.bytes_written.push([1, 2, 3])).is_none());
        assert!(goes(&|t| t.writes.push(5)).is_none(), "once is enough");
        knows(&[]);
        // (A new one each time.)
        let all = (0..1000).take_while(|n| goes(&|t| t.writes.push(10 + n)).is_some()).count();
        assert!((64..90).contains(&all), "{all}");
        knows(&[]);
        // (Three in turns, and a new one now and then.)
        assert!((0..1000).all(|n| goes(&|t| t.writes.push(if n % 20 == 0 { 100 + n } else { 10 + n % 3 })).is_some()));
        LEAN.set(None);
    }

    /// What is done wrong on purpose.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Fault {
        Nothing,
        /// A list looks for one texture less than it says it does,
        LacksOne,
        /// or for those of a frame before.
        OneFrameOld,
        /// It says nothing of what it only takes to another layout.
        Moves,
    }

    /// Frames of any lists around a stretch, recorded up to two frames ahead. How many lists went by; how many of those had to wait by all they really
    /// are at; and how many waited that had not to, though they knew all that the stretch writes.
    fn frames(fault: Fault, seed: u64) -> [u64; 3] {
        let mut seed = seed;
        let mut any = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 20) % n
        };
        knows(&[]);
        LEAN.set(Some(true));
        const TEXTURES: u64 = 60;
        let (mut went_by, mut wrong, mut for_nothing) = (0, 0, 0);
        let mut ahead: Vec<(Touch, Touch)> = Vec::new();
        let mut before = Theirs::default();
        // What the stretch writes, each of it twice in a row; now and then one of them is another from there on.
        let mut its = [10u32, 11, 12];
        for frame in 0..4000u64 {
            if any(12) == 0 {
                its[any(3) as usize] = 1 + any(TEXTURES) as u32;
            }
            // Lists that are recorded now. (Each twice: as it says it, and all it is at.)
            let now = theirs().expect("nothing in here ends that");
            for _ in 0..3 + any(6) {
                let mut all = Touch { keeps_own: true, program: 3, ..Default::default() };
                let looks = match fault {
                    Fault::LacksOne => {
                        let mut t = now;
                        let lacks = any(3) as usize;
                        t.ids[lacks] = 0;
                        t
                    }
                    Fault::OneFrameOld => before,
                    _ => now,
                };
                let mut few = Touch { few: 1, theirs: looks, program: 3, ..Default::default() };
                for _ in 0..any(5) {
                    let texture = if any(4) == 0 { its[any(3) as usize] } else { 1 + any(TEXTURES) as u32 };
                    let by = [By::View(3), By::Word(3), By::Copy, By::Test][any(4) as usize];
                    all.reads(texture, by);
                    if by != By::Test || fault != Fault::Moves {
                        few.reads(texture, by);
                    }
                }
                for _ in 0..any(3) {
                    let texture = 1 + any(TEXTURES) as u32;
                    all.writes.push(texture);
                    few.writes.push(texture);
                }
                for _ in 0..any(4) {
                    let (va, len, written) = (0x10_0000 + 64 * any(400), 1 + any(100), any(3) == 0);
                    all.bytes(va, len, written);
                    few.bytes(va, len, written);
                }
                few.theirs = now;
                ahead.push((few, all));
            }
            before = now;
            // The stretch writes one or two, and reads a few things.
            let mut t = Touch { keeps_own: true, program: 1, ..Default::default() };
            t.writes.push(its[(frame / 2 % 3) as usize]);
            if any(9) == 0 {
                t.writes.push(20);
            }
            (0..any(9)).for_each(|_| t.reads(1 + any(TEXTURES) as u32, By::View(1)));
            (0..any(3)).for_each(|_| t.bytes(0x10_0000 + 64 * any(400), 256, false));
            let fed = Fed::new(frame, stretch(), &t);
            // Those of up to two frames before go behind it, up to the first that waits.
            for (few, all) in ahead.drain(..ahead.len().saturating_sub(any(12) as usize)) {
                let is = all.writes.iter().any(|w| t.writes.contains(w) || t.reads.iter().any(|r| r.0 == *w))
                    || all.reads.iter().any(|r| t.writes.contains(&r.0) || r.1 == By::Test && t.reads.iter().any(|o| o.0 == r.0))
                    || all.bytes_written.iter().any(|w| t.bytes_read.iter().any(|r| w[0] < r[1] && r[0] < w[1]));
                assert_eq!(fed.meets_touch(&all).is_some(), is, "who says all is right as before");
                match fed.meets_touch(&few) {
                    None => {
                        went_by += 1;
                        wrong += u64::from(is);
                    }
                    Some(TOO_EARLY) => {}
                    Some(_) => for_nothing += u64::from(!is),
                }
            }
        }
        LEAN.set(None);
        [went_by, wrong, for_nothing]
    }

    #[test]
    fn random_frames_never_go_beside_what_they_need_and_faults_are_seen() {
        for seed in [0x9e37_79b9_7f4a_7c15, 0x1234_5678_9abc_def1, 77] {
            let [went_by, wrong, for_nothing] = frames(Fault::Nothing, seed);
            println!("{went_by} went by, {wrong} wrong, {for_nothing} waited for nothing");
            assert!(went_by > 8000 && wrong == 0 && for_nothing == 0, "{went_by} {wrong} {for_nothing}");
            for fault in [Fault::LacksOne, Fault::OneFrameOld, Fault::Moves] {
                let [went_by, wrong, _] = frames(fault, seed);
                println!("{fault:?}: {wrong} of {went_by} wrong");
                assert!(wrong > 5, "{fault:?} is not seen");
            }
        }
    }

    #[test]
    fn one_that_never_has_anything_beside_it_is_given_up() {
        let t = Touch { keeps_own: true, ..Default::default() };
        let [useful, useless, in_place] = [stretch(), stretch(), stretch()];
        for n in 0..TRIES {
            let mut fed = Fed::new(n, useful, &t);
            // (One in five.)
            if n % 5 == 0 {
                fed.goes_by();
            }
            fed.waited(TEXTURE);
            Fed::new(n, useless, &t).waited(WORD);
            assert!(!useless.gone.load(Relaxed) || n == TRIES - 1);
            in_place.stays(1);
        }
        assert_eq!([useful, useless, in_place].map(|s| s.gone.load(Relaxed)), [false, true, true]);
        assert_eq!(useful.counts().0, [TRIES, TRIES - TRIES / 5, TRIES / 5]);
    }
}
