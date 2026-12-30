//! Other seats for the engine's recording threads and its workers: `LARP_X_SEATS` (missing: nothing is changed, and nothing is looked at).
//!
//! On an AMD with two halves all of the game's threads are bound to one of them ([`placement`]), sixteen processors that are eight cores. The thirteen
//! workers keep half of those busy, so a recording thread mostly shares its core with one of them, and what it records takes longer. The names:
//!
//! - `today`: as [`placement`] has it.
//! - `apart`: each recording thread has a core of its own on the game's half; the workers have the other cores there, but for four that have the other half.
//! - `wide`: the same with seven of the workers on the other half.
//! - `near`: the same with none there: all of the workers on the cores that are left.
//! - `far`: each recording thread has a core of its own on the other half, the workers stay.
//! - `long`: one core is kept free of all of them, and the thread that records the frame's longest job (the lighting) sits there as long as that takes
//!   ([`sits`]); two of the workers are on the other half.
//!
//! (A model of it, five threads that read and thirteen that work: recording takes 14 to 16 % less with `apart`, 5 to 15 with `wide`, 5 to 24
//! with `near`, but there the workers are late. With `far` it is 20 % less to 27 % more: that hangs on how much of what is read a worker just wrote.)
//!
//! `LARP_X_SEATS=<name>` keeps one for as long as the world is drawn. `LARP_X_SEATS=today,<name>[,<name>[,<name>]]` (or `turns`: [`USUAL`]) has them take
//! turns: today, the first, today, the second. Each turn of [`TURN`] is compared with the two of today's beside it, among frames with as many draws, and the
//! log says what came of it. Not together with other turns as long as these (`LARP_PC_JOB_LOOK` with several); the short ones of `LARP_X_SELF_TEST` even out.
//!
//! Taking turns ends by itself: a seating with which recording surely takes less, and the frame no more, is kept as soon as each had [`TRIED`] turns
//! ([`settles`]); if none is after [`TIRED`], today's is.
//!
//! (With SIX recording threads, one job that takes the whole frame, and a main and a render thread that hardly work, as they do here: that job takes 16 to 23 %
//! less with `long`, all of them together 6 to 13; with `apart` 11 to 15, both.) `LARP_X_SEATS_TURN=<2 to 60>`: how many seconds a turn is ([`TURN`] if
//! missing), for somebody who plays for two minutes.
//!
//! Only which processors these threads may use is changed, by the thread that begins the engine's frames, between two of them (with `long` also by the one that
//! records that job, for itself). Until the first world is drawn all sit as today
//! (later loads keep the seats). Whatever goes wrong puts them back there for good.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::SystemInformation::GROUP_AFFINITY;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;

use super::placement;

/// How long a turn is, and so many of its first frames do not count.
const TURN: Duration = Duration::from_secs(10);
const SETTLES: u32 = 30;
/// Frames are told apart by their draws, so many to a step. A step counts where both sides have so many frames of it, and two turns are compared where
/// they have so many of the same steps in all.
const STEP: u64 = 500;
const STEPS: usize = 32;
const FEW: u32 = 5;
const ENOUGH: u32 = 60;
/// From so many draws on a place is a busy one: that is said by itself.
const BUSY: usize = 7_000 / STEP as usize;
/// (A frame that took longer is a hitch or a load.)
const ODD: u32 = 100_000;
const SAYS: Duration = Duration::from_secs(60);
/// So many compared turns of each before one is kept, and before all are given up.
const TRIED: usize = 6;
const TIRED: usize = 24;
/// Less than this is not worth a word (milliseconds a frame).
const WORTH: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seating {
    Today,
    Apart,
    Wide,
    Near,
    Far,
    Long,
}
use Seating::*;

const NAMES: [(&str, Seating); 6] = [("today", Today), ("apart", Apart), ("wide", Wide), ("near", Near), ("far", Far), ("long", Long)];
/// What `turns` stands for.
const USUAL: [Seating; 2] = [Apart, Wide];

impl Seating {
    fn name(self) -> &'static str {
        NAMES.iter().find(|n| n.1 == self).map_or("?", |n| n.0)
    }
}

/// As written in the variable: which seatings, and whether they take turns with today's. One alone stays.
fn read(said: &str) -> Option<(Vec<Seating>, bool)> {
    let said = said.trim().to_ascii_lowercase();
    if said == "turns" {
        return Some((USUAL.to_vec(), true));
    }
    let all: Vec<_> = said.split(',').map(|one| NAMES.iter().find(|n| n.0 == one.trim()).map(|n| n.1)).collect::<Option<_>>()?;
    match &all[..] {
        [_] => Some((all, false)),
        [Today, others @ ..] if others.len() <= 3 && !others.contains(&Today) => Some((others.to_vec(), true)),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Records,
    Works,
}

/// A thread of the engine's that said itself what it is. (The handle is ours, so its number is nobody else's as long as we have it.)
struct Known {
    kind: Kind,
    thread: usize,
    /// The processors it had when it came.
    home: usize,
}

struct State {
    seatings: Vec<Seating>,
    /// They take turns with today's; or the only one stays.
    turn_about: bool,
    /// The processors of each core of the game's half and of the other one.
    near: Vec<usize>,
    far: Vec<usize>,
    turns: Mutex<Turns>,
}

static STATE: OnceLock<State> = OnceLock::new();
static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());
/// How many ever came.
static CAME: AtomicUsize = AtomicUsize::new(0);
/// Whether anybody asks (a look at this word is all that is left of it otherwise).
static ON: AtomicBool = AtomicBool::new(false);

thread_local! { static SAID: Cell<bool> = const { Cell::new(false) } }

/// The calling thread is one of the engine's that record.
#[inline]
pub(super) fn records() {
    if ON.load(Relaxed) && !SAID.get() {
        came(Kind::Records);
    }
}

/// The calling thread is a worker of one of its two large pools.
#[inline]
pub(super) fn works() {
    if ON.load(Relaxed) && !SAID.get() {
        came(Kind::Works);
    }
}

#[cold]
fn came(kind: Kind) {
    SAID.set(true);
    let mut home = GROUP_AFFINITY { Mask: 0, Group: 0, Reserved: [0; 3] };
    // SAFETY: the calling thread, room for the answer, and a handle that is closed when the thread is gone.
    let thread = unsafe {
        if GetThreadGroupAffinity(GetCurrentThread(), &mut home) == 0 || home.Group != 0 || home.Mask == 0 {
            return;
        }
        OpenThread(THREAD_SET_INFORMATION | THREAD_QUERY_INFORMATION | THREAD_SYNCHRONIZE, 0, GetCurrentThreadId())
    };
    if !thread.is_null() {
        KNOWN.lock().unwrap_or_else(PoisonError::into_inner).push(Known { kind, thread: thread as usize, home: home.Mask });
        CAME.fetch_add(1, Release);
    }
}

/// With `long`: the processors of the core that is kept free, else nought. [`TAKEN`]: somebody sits there. [`EPOCH`]: how often seats were given out.
static FREE: AtomicUsize = AtomicUsize::new(0);
static TAKEN: AtomicBool = AtomicBool::new(false);
static EPOCH: AtomicUsize = AtomicUsize::new(0);
/// How long the longest job of the frame before took, as is known of its kind, and of this one so far (microseconds).
static LONGEST: AtomicU32 = AtomicU32::new(0);
static LONGER: AtomicU32 = AtomicU32::new(0);
/// A shorter job never gets that core.
const LEAST: u32 = 3_000;

/// The seat the calling thread had before the one of the long job, and when it got that.
pub(super) struct Sat {
    before: usize,
    epoch: usize,
}

/// The calling thread begins to record a job that takes `takes` microseconds as a rule: if that is about the longest there is, and the core kept for it is
/// free, it sits there until [`leaves`]. (Without `long`: one look at a word.)
#[inline]
pub(super) fn sits(takes: u32) -> Option<Sat> {
    match FREE.load(Relaxed) {
        0 => None,
        core => sits_at(core, takes),
    }
}

#[cold]
fn sits_at(core: usize, takes: u32) -> Option<Sat> {
    LONGER.fetch_max(takes, Relaxed);
    // (Nothing is known in the first frame: nobody sits there then.)
    let longest = LONGEST.load(Relaxed);
    if takes < LEAST || longest == 0 || u64::from(takes) * 5 < u64::from(longest) * 3 || TAKEN.swap(true, SeqCst) {
        return None;
    }
    let epoch = EPOCH.load(SeqCst);
    // (Seats are given out this very moment, and that core is no longer kept.)
    if FREE.load(SeqCst) != core {
        TAKEN.store(false, SeqCst);
        return None;
    }
    // SAFETY: the calling thread's own.
    let before = unsafe { SetThreadAffinityMask(GetCurrentThread(), core) };
    if before == 0 {
        TAKEN.store(false, SeqCst);
        return None;
    }
    Some(Sat { before, epoch })
}

/// The job is recorded: the thread goes back to where it sat.
#[inline]
pub(super) fn leaves(sat: Option<Sat>) {
    if let Some(sat) = sat {
        // SAFETY: the calling thread's own, and what Windows said it had.
        let back = unsafe { SetThreadAffinityMask(GetCurrentThread(), sat.before) } != 0;
        TAKEN.store(false, SeqCst);
        // (Others were given out meanwhile, and this may have undone its own; or Windows did not let it go back, and it would stay on the kept core for good:
        // all get theirs anew with the next frame.)
        if !back || EPOCH.load(SeqCst) != sat.epoch {
            CAME.fetch_add(1, Release);
        }
    }
}

/// For so many recording threads and workers the processors of each, in the order they came. `None`: they have no room so.
fn plan(seating: Seating, near: &[usize], far: &[usize], records: usize, works: usize) -> Option<(Vec<usize>, Vec<usize>)> {
    let all = |cores: &[usize]| cores.iter().fold(0, |all, c| all | c);
    // (The first core of a half has most of the system's interrupts.)
    let own = |cores: &[usize]| (records > 0 && cores.len() >= records + 2).then(|| cores[cores.len() - records..].to_vec());
    let left = |cores: &[usize]| all(&cores[..cores.len() - records]);
    Some(match seating {
        Today => return None,
        Apart | Wide | Near => {
            let away = match seating {
                Apart => 4,
                Wide => 7,
                _ => 0,
            };
            (own(near)?, (0..works).map(|n| if n + away >= works { all(far) } else { left(near) }).collect())
        }
        Far => (own(far)?, vec![all(near); works]),
        Long => {
            let left = all(&near[..near.len().checked_sub(1).filter(|&n| n >= 3 && records > 0)?]);
            (vec![left; records], (0..works).map(|n| if n + 2 >= works { all(far) } else { left }).collect())
        }
    })
}

/// Puts them where `seating` has them. Nobody may be missing: `false`, and all are where they were at first.
fn sit(state: &State, seating: Seating) -> bool {
    FREE.store(0, SeqCst);
    EPOCH.fetch_add(1, SeqCst);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY (all of it): handles of ours to threads of this process; one that has ended changes nothing any more.
    known.retain(|k| {
        let ended = unsafe { WaitForSingleObject(k.thread as HANDLE, 0) } == WAIT_OBJECT_0;
        if ended {
            unsafe { CloseHandle(k.thread as HANDLE) };
        }
        !ended
    });
    let count = |kind| known.iter().filter(|k| k.kind == kind).count();
    let planned = plan(seating, &state.near, &state.far, count(Kind::Records), count(Kind::Works));
    let Some((records, works)) = &planned else {
        known.iter().for_each(|k| unsafe { _ = SetThreadAffinityMask(k.thread as HANDLE, k.home) });
        return seating == Today;
    };
    let (mut records, mut works) = (records.iter(), works.iter());
    let done = known.iter().all(|k| {
        let mask = if k.kind == Kind::Records { records.next() } else { works.next() };
        mask.is_some_and(|&mask| unsafe { SetThreadAffinityMask(k.thread as HANDLE, mask) } != 0)
    });
    if !done {
        known.iter().for_each(|k| unsafe { _ = SetThreadAffinityMask(k.thread as HANDLE, k.home) });
    } else if seating == Long {
        FREE.store(state.near.last().copied().unwrap_or(0), SeqCst);
    }
    done
}

/// The processor time the threads of each kind had so far, in ticks of the processor's clock.
fn worked() -> [u64; 2] {
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all = [0; 2];
    for k in known.iter() {
        let mut ticks = 0;
        // SAFETY: a handle of ours, and room for the answer.
        if unsafe { QueryThreadCycleTime(k.thread as HANDLE, &mut ticks) } != 0 {
            all[k.kind as usize] += ticks;
        }
    }
    all
}

/// Of the frames with about as many draws: how many, and what they took together (microseconds): recording, the gap behind it, and both.
type Step = (u32, [u64; 3]);

#[derive(Clone)]
struct Turn {
    seating: Seating,
    steps: [Step; STEPS],
}

impl Turn {
    fn new(seating: Seating) -> Turn {
        Turn { seating, steps: [(0, [0; 3]); STEPS] }
    }

    fn one(&mut self, draws: u64, took: [u32; 3]) {
        let step = &mut self.steps[((draws / STEP) as usize).min(STEPS - 1)];
        step.0 += 1;
        step.1.iter_mut().zip(took).for_each(|(sum, us)| *sum += u64::from(us));
    }

    fn with(&self, other: &Turn) -> Turn {
        let mut both = self.clone();
        for (a, b) in both.steps.iter_mut().zip(&other.steps) {
            a.0 += b.0;
            a.1.iter_mut().zip(b.1).for_each(|(a, b)| *a += b);
        }
        both
    }

    /// By how many milliseconds a frame here took longer than one there with as many draws, from the step `from` on.
    fn against(&self, there: &Turn, from: usize) -> Option<[f64; 3]> {
        let (mut frames, mut more) = (0, [0.0; 3]);
        for (a, b) in self.steps.iter().zip(&there.steps).skip(from).filter(|(a, b)| a.0 >= FEW && b.0 >= FEW) {
            let weight = a.0.min(b.0);
            frames += weight;
            for (more, (x, y)) in more.iter_mut().zip(a.1.iter().zip(b.1)) {
                *more += f64::from(weight) * (*x as f64 / f64::from(a.0) - y as f64 / f64::from(b.0));
            }
        }
        (frames >= ENOUGH).then(|| more.map(|m| m / f64::from(frames) / 1000.0))
    }
}

/// What the turns of a seating came to.
#[derive(Default, Clone)]
struct Sum {
    frames: u64,
    draws: u64,
    took: [u64; 3],
    /// Frames whose processor time is known, and that time.
    clocked: u64,
    worked: [u64; 2],
    /// Against the turns of today beside each: everywhere, and in busy places.
    more: [Vec<[f64; 3]>; 2],
}

/// The middle of these, and how unsure that is (the turns are what differs, so they are what is counted).
fn middle(of: &[[f64; 3]], k: usize) -> (f64, f64) {
    let n = of.len() as f64;
    let mean = of.iter().map(|m| m[k]).sum::<f64>() / n;
    let apart = of.iter().map(|m| (m[k] - mean).powi(2)).sum::<f64>();
    (mean, if of.len() > 1 { (apart / (n - 1.0) / n).sqrt() } else { f64::INFINITY })
}

/// Which seating is kept after these turns: the one with which recording takes least, if that is sure (twice how unsure it is) and the frame takes no
/// longer, as far as one can tell (its unsureness counts against it). Today's, if none is after many turns. `None`: go on.
fn settles(sums: &[(Seating, Sum)], all: &[Seating]) -> Option<(Seating, Option<[(f64, f64); 2]>)> {
    let of = |seating: Seating| sums.iter().find(|s| s.0 == seating).map_or(&[][..], |s| &s.1.more[0][..]);
    if all.iter().any(|s| of(*s).len() < TRIED) {
        return None;
    }
    let found = all.iter().map(|&s| (s, [middle(of(s), 0), middle(of(s), 2)]));
    let best = found.filter(|(_, [less, frame])| less.0 < -WORTH && less.0 + 2.0 * less.1 < 0.0 && frame.0 + frame.1 < WORTH);
    match best.min_by(|a, b| a.1[0].0.total_cmp(&b.1[0].0)) {
        Some((seating, by)) => Some((seating, Some(by))),
        None => all.iter().all(|s| of(*s).len() >= TIRED).then_some((Today, None)),
    }
}

struct Turns {
    /// Which turn it is, counted from the first; `None`: nobody plays, or not all threads are known.
    turn: Option<usize>,
    since: Instant,
    /// How many frames it has, and what had been worked when they began to count.
    frames: u32,
    from: [u64; 2],
    now: Turn,
    /// The last turns, the newest behind.
    past: Vec<Turn>,
    sums: Vec<(Seating, Sum)>,
    came: usize,
    draws: u64,
    said: Instant,
    /// A tick of the processor's clock, and when.
    clock: (Instant, u64),
    fell: bool,
    /// Nobody takes turns any more: this one is kept.
    kept: Option<Seating>,
}

/// Whose turn the `n`th is, where `all` take turns with today's (or the only one of them stays).
fn whose(all: &[Seating], turn_about: bool, n: usize) -> Seating {
    match n % 2 {
        0 if turn_about => Today,
        _ => all[n / 2 % all.len()],
    }
}

fn ticks() -> u64 {
    // SAFETY: every processor of this kind has it.
    unsafe { std::arch::x86_64::_rdtsc() }
}

impl Turns {
    fn new() -> Turns {
        let now = Instant::now();
        Turns {
            turn: None,
            since: now,
            frames: 0,
            from: [0; 2],
            now: Turn::new(Today),
            past: Vec::new(),
            sums: Vec::new(),
            came: 0,
            draws: 0,
            said: now,
            clock: (now, ticks()),
            fell: false,
            kept: None,
        }
    }

    fn sum(&mut self, seating: Seating) -> &mut Sum {
        let at = self.sums.iter().position(|s| s.0 == seating).unwrap_or_else(|| {
            self.sums.push((seating, Sum::default()));
            self.sums.len() - 1
        });
        &mut self.sums[at].1
    }

    /// The turn is over: what it was goes to the others.
    fn over(&mut self, worked: [u64; 2]) {
        let turn = std::mem::replace(&mut self.now, Turn::new(Today));
        let (counted, from) = (self.frames.saturating_sub(SETTLES), self.from);
        let sum = self.sum(turn.seating);
        if counted > 0 && worked[0] >= from[0] && worked[1] >= from[1] {
            sum.clocked += u64::from(counted);
            (0..2).for_each(|k| sum.worked[k] += worked[k] - from[k]);
        }
        self.past.push(turn);
        // Today's, another one, today's: the one in the middle can be compared.
        if let [.., before, it, behind] = &self.past[..]
            && (before.seating, behind.seating) == (Today, Today)
            && it.seating != Today
        {
            let (both, it) = (before.with(behind), it.clone());
            for (k, from) in [0, BUSY].into_iter().enumerate() {
                if let Some(more) = it.against(&both, from) {
                    self.sum(it.seating).more[k].push(more);
                }
            }
        }
        if self.past.len() > 2 {
            self.past.remove(0);
        }
    }

    /// Begins turn `n`. `false`: they have no room.
    fn begin(&mut self, state: &State, n: usize) -> bool {
        let seating = self.kept.unwrap_or_else(|| whose(&state.seatings, state.turn_about, n));
        self.came = CAME.load(Acquire);
        (self.turn, self.since, self.frames, self.now) = (Some(n), Instant::now(), 0, Turn::new(seating));
        sit(state, seating)
    }

    /// A frame of the engine's was recorded: what its recording and the gap behind it took, and how many draws there were so far. What the log is to say.
    fn frame(&mut self, state: &State, took: [u32; 2], draws: u64, plays: bool) -> Vec<String> {
        let drawn = draws.saturating_sub(std::mem::replace(&mut self.draws, draws));
        if self.fell {
            return Vec::new();
        }
        if !plays {
            // (A world is loaded, or the game ends: as today, and what the turn had so far is no whole turn.)
            if self.turn.take().is_some() {
                sit(state, Today);
                self.past.clear();
            }
            return Vec::new();
        }
        let came = CAME.load(Acquire);
        let mut says = Vec::new();
        let begun = match self.turn {
            // (Until they have all said what they are, a second or two.)
            None if self.came != came || came == 0 => {
                (self.came, self.since) = (came, Instant::now());
                return Vec::new();
            }
            None if self.since.elapsed() < Duration::from_secs(2) => return Vec::new(),
            None => self.begin(state, 0),
            // (Another one came: everybody gets a seat anew.)
            Some(n) if self.came != came => {
                self.past.clear();
                self.begin(state, n)
            }
            Some(n) if state.turn_about && self.kept.is_none() && self.since.elapsed() >= turn() => {
                self.over(worked());
                if let Some((kept, by)) = settles(&self.sums, &state.seatings) {
                    self.kept = Some(kept);
                    says.push(match by {
                        Some([less, frame]) => format!(
                            "seats: `{}` is kept from here on: recording takes {:+.2} +-{:.2} ms with it, the frame {:+.2} +-{:.2}",
                            kept.name(), less.0, less.1, frame.0, frame.1
                        ),
                        None => "seats: none is surely better than today's, which is kept from here on".into(),
                    });
                    says.extend(self.lines());
                }
                self.begin(state, n + 1)
            }
            Some(_) => true,
        };
        if !begun {
            self.fell = true;
            return vec!["seats: these threads have no room so, or Windows does not let them: they sit as before from here on".into()];
        }
        self.frames += 1;
        if self.frames == SETTLES {
            self.from = worked();
        }
        if self.frames > SETTLES && drawn > 0 && took[0] + took[1] < ODD {
            let took = [took[0], took[1], took[0] + took[1]];
            self.now.one(drawn, took);
            let sum = self.sum(self.now.seating);
            sum.frames += 1;
            sum.draws += drawn;
            sum.took.iter_mut().zip(took).for_each(|(sum, us)| *sum += u64::from(us));
        }
        if self.said.elapsed() < SAYS {
            return says;
        }
        self.said = Instant::now();
        says.extend(self.lines());
        says
    }

    fn lines(&self) -> Vec<String> {
        let rate = (ticks() - self.clock.1) as f64 / (self.clock.0.elapsed().as_secs_f64() * 1000.0).max(1.0);
        let each = |sum: u64, n: u64| sum as f64 / n.max(1) as f64;
        let ms = |us: u64, n: u64| each(us, n) / 1000.0;
        let mut lines = Vec::new();
        for (seating, s) in self.sums.iter().filter(|s| s.1.frames > 0) {
            let mut line = format!(
                "seats: {}: {} frames of {:.0} draws; recording {:.2} ms ({:.3} per 1,000 draws), the gap {:.2}, together {:.2}",
                seating.name(),
                s.frames,
                each(s.draws, s.frames),
                ms(s.took[0], s.frames),
                s.took[0] as f64 / s.draws.max(1) as f64,
                ms(s.took[1], s.frames),
                ms(s.took[2], s.frames),
            );
            if s.clocked > 0 {
                let of = |k: usize| each(s.worked[k], s.clocked) / rate;
                line += &format!("; processor time a frame: the recording threads {:.1} ms, the workers {:.1} (their looking with it)", of(0), of(1));
            }
            for (more, place) in s.more.iter().zip(["at as many draws".to_string(), format!("from {} draws on", BUSY as u64 * STEP)]) {
                if !more.is_empty() {
                    let of = |k| {
                        let (mean, unsure) = middle(more, k);
                        format!("{mean:+.2} +-{unsure:.2}")
                    };
                    line += &format!("; against today beside it, {place}, {} turns: recording {} ms, the gap {}, together {}", more.len(), of(0), of(1), of(2));
                }
            }
            lines.push(line);
        }
        lines
    }
}

/// How long a turn is: [`TURN`], or what `LARP_X_SEATS_TURN` says in seconds.
fn turn() -> Duration {
    static LONG: OnceLock<Duration> = OnceLock::new();
    *LONG.get_or_init(|| turn_of(std::env::var("LARP_X_SEATS_TURN").ok().as_deref()))
}

fn turn_of(said: Option<&str>) -> Duration {
    said.and_then(|v| v.trim().parse().ok()).filter(|s| (2..=60).contains(s)).map_or(TURN, Duration::from_secs)
}

/// The engine begins to record a frame: the one before was recorded in `done` microseconds and took `all` (nobody records now).
pub(super) fn frame(done: u32, all: u64) {
    let Some(state) = STATE.get() else { return };
    if FREE.load(Relaxed) != 0 {
        LONGEST.store(LONGER.swap(0, Relaxed), Relaxed);
    }
    let all = u32::try_from(all).unwrap_or(u32::MAX / 2).min(u32::MAX / 2);
    let done = done.min(all);
    let lines = {
        let mut turns = state.turns.lock().unwrap_or_else(PoisonError::into_inner);
        turns.frame(state, [done, all - done], crate::render::frames::drawn(), super::jobs::plays())
    };
    lines.iter().for_each(|line| tracing::info!("{line}"));
}

/// Before the engine makes its threads.
pub(super) fn install() {
    let Ok(said) = std::env::var("LARP_X_SEATS") else { return };
    if said.trim().is_empty() || said.trim() == "0" {
        return;
    }
    let Some((seatings, turn_about)) = read(&said) else {
        let names: Vec<_> = NAMES.iter().map(|n| n.0).collect();
        tracing::warn!("seats: LARP_X_SEATS={said} says nothing: turns, one of {}, or today and up to three others; they sit as before", names.join(", "));
        return;
    };
    let Some(half) = placement::free_half() else {
        tracing::info!("seats: this processor has no second half that is free, or the threads are not held on one: they sit as before");
        return;
    };
    let cores: Vec<usize> = placement::topology().0.iter().map(|c| c.1 as usize).collect();
    let (far, near): (Vec<usize>, Vec<usize>) = cores.iter().partition(|&&c| c & half != 0);
    if far.len() < 4 || near.len() < 4 {
        tracing::info!("seats: {} and {} cores are too few: they sit as before", near.len(), far.len());
        return;
    }
    tracing::info!(
        "seats: {}{} (cores of the game's half {near:x?}, of the other {far:x?})",
        seatings.iter().map(|s| s.name()).collect::<Vec<_>>().join(", "),
        if turn_about { " in turns with today's" } else { " for as long as one plays" },
    );
    let _ = STATE.set(State { seatings, turn_about, near, far, turns: Mutex::new(Turns::new()) });
    ON.store(true, Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEAR: [usize; 8] = [0x3, 0xC, 0x30, 0xC0, 0x300, 0xC00, 0x3000, 0xC000];

    fn far() -> Vec<usize> {
        NEAR.iter().map(|c| c << 16).collect()
    }

    #[test]
    fn the_surely_better_one_is_kept_and_no_other() {
        let sum = |less: &[f64], frame: f64| Sum { more: [less.iter().map(|l| [*l, 0.0, frame]).collect(), Vec::new()], ..Sum::default() };
        let six = |mid: f64| [mid - 0.1, mid + 0.1, mid - 0.05, mid + 0.05, mid, mid];
        let of = |a: Sum, w: Sum| settles(&[(Today, Sum::default()), (Apart, a), (Wide, w)], &[Apart, Wide]).map(|s| s.0);
        assert_eq!(of(sum(&six(-0.8), 0.0), sum(&six(-0.5), -0.2)), Some(Apart));
        assert_eq!(of(sum(&six(-0.8), 0.6), sum(&six(-0.5), -0.2)), Some(Wide), "the frame took longer with the first");
        assert_eq!(of(sum(&six(-0.8), 0.0), sum(&six(-0.5)[..5], 0.0)), None, "the second had too few turns");
        let shaky = Sum { more: [(0..6).map(|n| [-0.8, 0.0, if n % 2 == 0 { -1.0 } else { 1.0 }]).collect(), Vec::new()], ..Sum::default() };
        assert_eq!(settles(&[(Apart, shaky)], &[Apart]), None, "nobody knows what the frame does");
        assert_eq!(of(sum(&six(0.8), 0.8), sum(&six(-0.02), 0.0)), None, "nothing sure yet");
        let many = |mid: f64| six(mid).repeat(4);
        assert_eq!(of(sum(&many(0.8), 0.8), sum(&many(-0.02), 0.0)), Some(Today), "and never will be");
        assert_eq!(settles(&[], &[Apart]), None);
    }

    #[test]
    fn what_the_variable_says() {
        assert_eq!(read("turns"), Some((USUAL.to_vec(), true)));
        assert_eq!(read(" Apart "), Some((vec![Apart], false)));
        assert_eq!(read("today"), Some((vec![Today], false)));
        assert_eq!(read("today, far"), Some((vec![Far], true)));
        assert_eq!(read("today,long,apart"), Some((vec![Long, Apart], true)));
        assert_eq!(["", "x", "1", "61", " 4 "].map(|s| turn_of(Some(s)).as_secs()), [10, 10, 10, 10, 4]);
        assert_eq!(turn_of(None), TURN);
        assert_eq!(read("today,far,near"), Some((vec![Far, Near], true)));
        for not in ["", "x", "far,today", "apart,wide", "today,", "today,today", "today,apart,wide,near,far"] {
            assert_eq!(read(not), None, "{not}");
        }
        assert_eq!((0..6).map(|n| whose(&[Apart, Far], true, n)).collect::<Vec<_>>(), [Today, Apart, Today, Far, Today, Apart]);
        assert_eq!((0..4).map(|n| whose(&[Far], true, n)).collect::<Vec<_>>(), [Today, Far, Today, Far]);
        assert_eq!((0..3).map(|n| whose(&[Far], false, n)).collect::<Vec<_>>(), [Far; 3]);
    }

    #[test]
    fn everybody_has_a_seat_and_nobody_sits_beside_one_that_records() {
        for seating in [Apart, Wide, Near, Far] {
            let (records, works) = plan(seating, &NEAR, &far(), 5, 13).unwrap();
            assert_eq!((records.len(), works.len()), (5, 13));
            for (n, r) in records.iter().enumerate() {
                assert_eq!(r.count_ones(), 2);
                assert!(records[..n].iter().chain(&works).all(|other| other & r == 0), "{seating:?}");
            }
        }
        for (seating, there) in [(Apart, 9), (Wide, 6), (Near, 13)] {
            let (_, works) = plan(seating, &NEAR, &far(), 5, 13).unwrap();
            assert!(works[..there].iter().all(|&w| w == 0x3F) && works[there..].iter().all(|&w| w == 0xFFFF_0000), "{seating:?}");
        }
        let (records, works) = plan(Long, &NEAR, &far(), 6, 13).unwrap();
        assert_eq!((&records[..], &works[..11], &works[11..]), (&[0x3FFF; 6][..], &[0x3FFF; 11][..], &[0xFFFF_0000; 2][..]), "the last core is free");
        assert_eq!((plan(Long, &NEAR[..3], &far(), 6, 13), plan(Long, &NEAR, &far(), 0, 13)), (None, None));
        let (records, works) = plan(Apart, &NEAR, &far(), 6, 13).unwrap();
        assert!(records.iter().all(|r| r.count_ones() == 2) && works[..9].iter().all(|&w| w == 0xF), "six have a core each too");
        assert_eq!(plan(Apart, &NEAR, &far(), 7, 13), None, "too many");
        assert_eq!(plan(Apart, &NEAR, &far(), 0, 13), None, "none");
        assert_eq!(plan(Today, &NEAR, &far(), 5, 13), None);
    }

    #[test]
    fn a_turn_is_compared_at_as_many_draws_with_those_beside_it() {
        let mut turns = Turns::new();
        // The scene has more and more draws, each thousand costs a millisecond and a half, and the other seating saves one of recording.
        for n in 0..7u64 {
            let seating = whose(&[Apart, Far], true, n as usize);
            turns.now = Turn::new(seating);
            turns.frames = SETTLES + 500;
            for k in 0..500u64 {
                let draws = 6_000 + n * 250 + k * 4;
                let less = if seating == Apart { 1_000 } else { 0 };
                let took = (draws * 3 / 2) as u32 - less;
                turns.now.one(draws, [took, 3_000, took + 3_000]);
            }
            turns.over([1_000 * n, 0]);
        }
        let more = |turns: &mut Turns, seating, k: usize| middle(&turns.sum(seating).more[k], 0);
        for k in [0, 1] {
            let (apart, unsure) = more(&mut turns, Apart, k);
            assert!((apart + 1.0).abs() < 0.1 && unsure < 0.1, "{apart} {unsure}");
        }
        let (far, _) = more(&mut turns, Far, 0);
        assert!(far.abs() < 0.1, "{far}");
        assert_eq!(turns.past.len(), 2);
    }

    #[test]
    fn threads_are_moved_and_put_back_and_the_ended_forgotten() {
        let of = |t: usize| {
            let mut now = GROUP_AFFINITY { Mask: 0, Group: 0, Reserved: [0; 3] };
            // SAFETY: a thread's handle and room for the answer.
            assert!(unsafe { GetThreadGroupAffinity(t as HANDLE, &mut now) } != 0);
            now.Mask
        };
        let cores: Vec<usize> = placement::topology().0.iter().map(|c| c.1 as usize).collect();
        if cores.len() < 16 {
            return;
        }
        ON.store(true, Release);
        let state = State { seatings: vec![Apart, Far], turn_about: true, near: cores[..8].to_vec(), far: cores[8..].to_vec(), turns: Mutex::new(Turns::new()) };
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let spawn = |works_too: bool| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                if works_too { works() } else { records() }
                // (Once is enough.)
                records();
                while !stop.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(1));
                }
            })
        };
        let mut threads: Vec<_> = (0..18).map(|n| spawn(n >= 5)).collect();
        while CAME.load(Acquire) < 18 {
            std::thread::yield_now();
        }
        let masks = |kind| KNOWN.lock().unwrap().iter().filter(|k| k.kind == kind).map(|k| of(k.thread)).collect::<Vec<_>>();
        let home = of(KNOWN.lock().unwrap()[0].thread);
        assert!(sit(&state, Apart));
        assert_eq!(masks(Kind::Records), cores[3..8]);
        assert!(sit(&state, Far));
        assert_eq!(masks(Kind::Records), cores[11..16]);
        // The core that is kept free: only for the longest job, for one at a time, and back again; and who still sat there when others were given out says so.
        assert!(sits(9_000).is_none(), "no core is kept free");
        assert!(sit(&state, Long));
        let left: usize = cores[..7].iter().sum();
        assert!(masks(Kind::Records).iter().all(|&m| m == left));
        let me = || of(unsafe { GetCurrentThread() } as usize);
        let mine = me();
        assert!(sits(9_000).is_none(), "nothing is known yet");
        LONGEST.store(LONGER.swap(0, Relaxed), Relaxed);
        assert_eq!(LONGEST.load(Relaxed), 9_000);
        assert!(sits(5_000).is_none() && sits(2_000).is_none(), "too short");
        let sat = sits(6_000);
        assert!(sat.is_some() && sits(9_000).is_none(), "one at a time");
        assert_eq!(me(), cores[7]);
        let came = CAME.load(Acquire);
        leaves(sat);
        assert_eq!((me(), CAME.load(Acquire)), (mine, came));
        let sat = sits(9_000);
        assert!(sit(&state, Today) && sat.is_some());
        leaves(sat);
        assert_eq!((me(), CAME.load(Acquire)), (mine, came + 1));
        assert!(sits(9_000).is_none(), "and no core is kept any more");
        assert!(sits_at(cores[7], 9_000).is_none() && !TAKEN.load(SeqCst), "who looked before that does not sit there, and leaves it free");
        assert_eq!(me(), mine);
        // Windows does not let it go back (no processors at all are none): all get their seats anew.
        let came = CAME.load(Acquire);
        leaves(Some(Sat { before: 0, epoch: EPOCH.load(SeqCst) }));
        assert_eq!((me(), CAME.load(Acquire)), (mine, came + 1));
        CAME.store(came, Release);
        assert!(masks(Kind::Records).iter().chain(&masks(Kind::Works)).all(|&m| m == home));
        // A whole run in small: it waits for the threads, begins with today's, and goes back when nobody plays.
        let mut turns = state.turns.lock().unwrap();
        assert!(turns.frame(&state, [10_000, 3_000], 9_000, true).is_empty() && turns.turn.is_none());
        turns.since -= Duration::from_secs(3);
        turns.frame(&state, [10_000, 3_000], 18_000, true);
        assert_eq!((turns.turn, turns.now.seating), (Some(0), Today));
        turns.since -= TURN;
        turns.frame(&state, [10_000, 3_000], 27_000, true);
        assert_eq!((turns.turn, turns.now.seating), (Some(1), Apart));
        assert_eq!(masks(Kind::Records), cores[3..8]);
        for n in 0..200 {
            turns.frame(&state, [10_000, 3_000], 36_000 + n * 9_000, true);
        }
        assert_eq!(turns.sum(Apart).frames, 201 - u64::from(SETTLES));
        turns.said -= SAYS;
        let lines = turns.frame(&state, [10_000, 3_000], 3_000_000, true);
        assert!(lines.iter().any(|l| l.starts_with("seats: apart: ") && l.contains("recording 10.00 ms")), "{lines:?}");
        turns.frame(&state, [10_000, 3_000], 3_009_000, false);
        assert_eq!((turns.turn, masks(Kind::Records)), (None, vec![home; 5]));
        // One ends, another one comes in its place.
        stop.store(true, Relaxed);
        threads.drain(..).for_each(|t| t.join().unwrap());
        assert!(!sit(&state, Apart), "nobody is left");
        assert!(KNOWN.lock().unwrap().is_empty());
    }
}
