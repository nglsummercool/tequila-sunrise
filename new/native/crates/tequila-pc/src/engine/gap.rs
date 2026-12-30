//! tequila-sunrise: `LARP_X_GAP=1`: what the thread that draws does between the end of one frame's recording and the beginning of the next (3.1 ms in run 60,
//! the same with few draws as with many). It only looks at the clock; nothing is done sooner, later or otherwise. Not set: nothing is changed.
//!
//! The engine's frame on that thread (+0x23cf4c0) is always the same row, and three plain calls in it cut it into parts:
//!
//! 1. +0x23cf4ed the frame's jobs are queued and waited for. What this thread does itself behind the last job is in there too, the frame's end among it
//!    (+0x12099b): so the parts add up to less than the time from the last job to the next frame's first;
//! 2. the word to the main thread that the frame is drawn (+0x23cf547);
//! 3. +0x23cf5b4 (in +0x23cf5a0) it waits until the main thread has come to where the two meet: nothing, if that one was there first;
//! 4. the loop's own (+0x23cefe0);
//! 5. +0x23cf4d7 it waits for a semaphore of the next frame's list: the main thread hands that frame over meanwhile (+0x3d97300);
//! 6. the frame's beginning, up to the next call of 1.
//!
//! (The present is in none of them: the engine puts it into a ring that a thread of its own empties, as it does with lists and signals.)
//!
//! `LARP_X_GAP_MAIN=1`: the other side of the same meeting (+0x23cf6a0), and the frame's end. How long the main thread waits for the thread that draws
//! (+0x23cf730) is the room it has: with none it is the limit, and faster recording gains nothing.
//!
//! `LARP_X_GAP_LOOK=<microseconds>` (100 to 5000; off when missing) changes something: at these three semaphores a thread looks on for a moment before it
//! sleeps. Asleep it is up some 30 us after the word (run 60), and twice in every frame the other side stands and waits for just that: the main thread is
//! woken for the hand-over, the thread that draws for the list. The thread that draws looks for the list so long (the hand-over takes 1.25 ms), and for the
//! main thread [`SHORT`] at most (if that one is late it is late by milliseconds, and needs the processors). The main thread sleeps on until the frame's
//! end begins, half a millisecond before the word, and looks from then on. Nothing is done sooner than its semaphore allows, or in another order.
//! With `LARP_X_GAP_LOOK` the parts are measured as well.
//!
//! `LARP_X_GAP_PHASES=1` (only looks): what lies between the last job and the frame's end, behind that, and before the first job, and which phases of a
//! frame the thread that draws records itself.
//!
//! `LARP_X_GAP_FIRSTS=1` (only looks): the frame's first phase (+0x2246990) is a row of plain calls and takes 0.7 ms with few draws as with many, before the
//! first job can begin. Which of them is dear.
//!
//! `LARP_X_GAP_STEPS=1` (only looks): which of its steps the hand-over hangs on ([`super::handsteps`]).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

/// The call, its bytes, where it goes, what stands there instead.
type Call = (usize, [u8; 5], usize, One);
const CALLS: [Call; 3] =
    [(0x23C_F4D7, [0xE8, 0x04, 0xE2, 0x3E, 0xFF], WAIT, list), (0x23C_F4ED, [0xE8, 0xAE, 0x43, 0xFF, 0x01], RUN, run), (0x23C_F5B4, [0xE8, 0x27, 0xE1, 0x3E, 0xFF], WAIT, main_thread)];
const WAIT: usize = 0x17B_D6E0;
const RUN: usize = 0x43C_38A0;
/// The same for the main thread's side: it waits for the thread that draws, has the frame heaps turn, runs the steps and hands the list over. And the frame's end.
const MAINS: [Call; 4] = [
    (0x23C_F730, [0xE8, 0x7B, 0xF7, 0xFF, 0xFF], WAIT_DRAWN, drawn),
    (0x3D9_7304, [0xE8, 0xB7, 0x13, 0x8E, 0xFE], TURN, turn),
    (0x3D9_731C, [0xE8, 0x2F, 0x00, 0x00, 0x00], HANDS_OVER, steps),
    (0x12_099B, [0xE8, 0x90, 0xD9, 0xB7, 0x00], END, end),
];
const WAIT_DRAWN: usize = 0x23C_EEB0;
const TURN: usize = 0x267_86C0;
const HANDS_OVER: usize = 0x3D9_7350;
const END: usize = 0xC9_E330;

type One = extern "system" fn(usize) -> usize;

/// How long is looked, in microseconds (nought: not at all).
static LOOK: AtomicU64 = AtomicU64::new(0);
const SHORT: u64 = 100;
/// Where the title keeps the semaphore that +0x23ceeb0 waits for.
const DRAWN_AT: usize = 0xA21_0CF8;
/// Ours: the frame's end has begun.
static ENDING: AtomicUsize = AtomicUsize::new(0);
/// Of the looks at each of the three: taken at once or while looking, and slept after all.
static LOOKED: [[AtomicU64; 2]; 3] = [const { [const { AtomicU64::new(0) }; 2] }; 3];

fn looks() -> u64 {
    let look = LOOK.load(Relaxed);
    if look == 0 || crate::render::takes_turns_as_before("gap") { 0 } else { look }
}

/// Whether `semaphore` could be taken within so many microseconds. It is taken then, as by the title's own wait.
fn looked(semaphore: usize, micros: u64) -> bool {
    use windows_sys::Win32::{Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT}, System::Threading::WaitForSingleObject};
    let began = Instant::now();
    loop {
        // SAFETY: a wait that does not wait, at a handle that is the title's (with one that is none it fails, and the title's own wait follows).
        match unsafe { WaitForSingleObject(semaphore as _, 0) } {
            WAIT_OBJECT_0 => return true,
            WAIT_TIMEOUT if (began.elapsed().as_micros() as u64) < micros => (0..64).for_each(|_| std::arch::x86_64::_mm_pause()),
            _ => return false,
        }
    }
}

/// The title's wait for one of these semaphores, behind a look.
fn taken(which: usize, semaphore: usize, micros: u64) -> bool {
    if micros == 0 {
        return false;
    }
    let taken = looked(semaphore, micros);
    LOOKED[which][usize::from(!taken)].fetch_add(1, Relaxed);
    taken
}

/// The main thread's: asleep until the thread that draws comes to the frame's end, looking from there on.
fn drawn_taken(semaphore: usize, ending: usize, micros: u64) -> bool {
    use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::{INFINITE, ResetEvent, WaitForMultipleObjects}};
    if micros == 0 || ending == 0 {
        return false;
    }
    // SAFETY: the title's semaphore and our event. Only what ended the wait is changed by it: the first of the two if both are there.
    let taken = match unsafe { WaitForMultipleObjects(2, [semaphore as _, ending as _].as_ptr(), 0, INFINITE) } {
        WAIT_OBJECT_0 => true,
        n if n == WAIT_OBJECT_0 + 1 => looked(semaphore, micros),
        _ => false,
    };
    LOOKED[0][usize::from(!taken)].fetch_add(1, Relaxed);
    if taken {
        // (The frame is drawn: its end lies behind, and the next one cannot come before the main thread has handed that over.)
        // SAFETY: our event.
        unsafe { ResetEvent(ending as _) };
    }
    taken
}
static BASE: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static MAIN_ON: AtomicBool = AtomicBool::new(false);

/// The parts, as the line names them.
const PARTS: [&str; 5] = ["the word to the main thread", "waiting for the main thread", "between", "waiting for the list (the hand-over)", "the beginning"];
const MAIN_PARTS: [&str; 5] = ["waiting for the thread that draws (its room)", "until the frame heaps' turn", "that turn", "the steps and the list", "its own frame, with the tick's hold"];
/// A tenth of a millisecond each; the last one has all that is longer.
const STEPS: usize = 200;

struct Gap {
    /// Which end of a part came last, and when (us). None: the row was broken, the next frame begins anew.
    last: Option<(usize, u64)>,
    now: [u64; PARTS.len()],
    each: [[u32; STEPS]; PARTS.len()],
    sums: [u64; PARTS.len()],
    frames: u32,
}

impl Gap {
    const NEW: Gap = Gap { last: None, now: [0; PARTS.len()], each: [[0; STEPS]; PARTS.len()], sums: [0; PARTS.len()], frames: 0 };

    /// `place`: 0 recording is over, 1 to 4 the parts' ends in their order, 5 the next recording begins. A row that is not whole is not counted.
    fn at(&mut self, place: usize, us: u64) {
        if place == 0 {
            self.last = Some((0, us));
            return;
        }
        let Some((_, before)) = self.last.take_if(|l| l.0 + 1 == place) else {
            self.last = None;
            return;
        };
        self.now[place - 1] = us.saturating_sub(before);
        if place < PARTS.len() {
            self.last = Some((place, us));
            return;
        }
        self.frames += 1;
        for (i, &took) in self.now.iter().enumerate() {
            self.sums[i] += took;
            self.each[i][(took as usize / 100).min(STEPS - 1)] += 1;
        }
    }

    /// The middle of the step that `part` of a hundred frames stay below.
    fn below(&self, i: usize, part: u32) -> f64 {
        let mut left = (u64::from(self.frames) * u64::from(part)).div_ceil(100);
        let step = self.each[i].iter().position(|&n| {
            left = left.saturating_sub(u64::from(n));
            left == 0
        });
        step.unwrap_or(STEPS - 1) as f64 / 10.0 + 0.05
    }

    /// `what` was measured, and what its parts are called.
    fn line(&mut self, what: &str, names: &[&str; PARTS.len()]) -> Option<String> {
        if self.frames == 0 {
            return None;
        }
        let each = |us: u64| us as f64 / 1000.0 / f64::from(self.frames);
        let parts: Vec<String> =
            names.iter().enumerate().map(|(i, name)| format!("{name} {:.2} ({:.2} / {:.2} / {:.2})", each(self.sums[i]), self.below(i, 10), self.below(i, 50), self.below(i, 90))).collect();
        let said = format!("{what}: {} frames, {:.2} ms each (ms: middle, and 10 / 50 / 90 of a hundred stay below): {}", self.frames, each(self.sums.iter().sum()), parts.join("; "));
        *self = Gap { last: self.last, ..Gap::NEW };
        Some(said)
    }
}

static GAP: Mutex<Gap> = Mutex::new(Gap::NEW);
static MAIN: Mutex<Gap> = Mutex::new(Gap::NEW);
/// Of the frame's end since the last line: how many, how long (us), how much of it was ours, the longest.
static ENDS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn at(of: &Mutex<Gap>, place: usize) {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    let us = BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64;
    of.lock().unwrap_or_else(PoisonError::into_inner).at(place, us);
}

fn through(to: usize, own: usize) -> usize {
    // SAFETY: the function the call named before, with what the engine gives it: one word in or none, and what comes back is not read behind any of the calls.
    let original: One = unsafe { std::mem::transmute(BASE.load(Relaxed) + to) };
    original(own)
}

extern "system" fn run(own: usize) -> usize {
    at(&GAP, 5);
    REST.run_begins();
    let done = through(RUN, own);
    REST.run_is_over();
    at(&GAP, 0);
    done
}

extern "system" fn main_thread(own: usize) -> usize {
    at(&GAP, 1);
    let began = super::balance::begins();
    let done = if taken(1, own, looks().min(SHORT)) { 0 } else { through(WAIT, own) };
    super::balance::main_came(began);
    at(&GAP, 2);
    done
}

extern "system" fn list(own: usize) -> usize {
    at(&GAP, 3);
    let done = if taken(2, own, looks()) { 0 } else { through(WAIT, own) };
    at(&GAP, 4);
    done
}

extern "system" fn drawn(own: usize) -> usize {
    at(&MAIN, 5);
    at(&MAIN, 0);
    // SAFETY: the word of the title's image that its own function reads for this wait.
    let semaphore = || unsafe { ((BASE.load(Relaxed) + DRAWN_AT) as *const usize).read_volatile() };
    let look = looks();
    let began = super::balance::begins();
    let done = if look != 0 && drawn_taken(semaphore(), ENDING.load(Relaxed), look) { 0 } else { through(WAIT_DRAWN, own) };
    super::balance::main_waited(began);
    at(&MAIN, 1);
    done
}

extern "system" fn turn(own: usize) -> usize {
    at(&MAIN, 2);
    let done = through(TURN, own);
    at(&MAIN, 3);
    done
}

extern "system" fn steps(own: usize) -> usize {
    let looked = super::handsteps::begins();
    let done = through(HANDS_OVER, own);
    at(&MAIN, 4);
    super::handsteps::over(looked);
    done
}

extern "system" fn end(own: usize) -> usize {
    let ending = ENDING.load(Relaxed);
    if ending != 0 && looks() != 0 {
        // SAFETY: our event.
        unsafe { windows_sys::Win32::System::Threading::SetEvent(ending as _) };
    }
    REST.end_begins();
    let began = Instant::now();
    let done = through(END, own);
    let took = began.elapsed().as_micros() as u64;
    REST.end_is_over();
    ENDS[0].fetch_add(1, Relaxed);
    ENDS[1].fetch_add(took, Relaxed);
    ENDS[3].fetch_max(took, Relaxed);
    done
}

/// Our own part of the frame's end begins. (None: nobody asked.)
pub(crate) fn begins() -> Option<Instant> {
    MAIN_ON.load(Relaxed).then(Instant::now)
}

/// It is over.
pub(crate) fn ours(began: Option<Instant>) {
    if let Some(began) = began {
        ENDS[2].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    }
}

/// `LARP_X_GAP_PHASES`: moments of a frame (us, nought: none yet), and what lay between them. Each belongs to one thread at a time, but the last job's.
struct Rest {
    on: AtomicBool,
    last_job: AtomicU64,
    end_over: AtomicU64,
    run_began: AtomicU64,
    /// From the last job to the frame's end, from that to the end of the title's function, from its beginning to the first job; frames.
    sums: [AtomicU64; 4],
    /// The phases that the thread that draws records itself: the place of each one's function in the title, how often, how long (us).
    own: [[AtomicU64; 3]; 128],
}

static REST: Rest = Rest::NEW;

fn clock() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64 + 1
}

impl Rest {
    #[allow(clippy::declare_interior_mutable_const, reason = "one of it is made, and one for each test")]
    const NEW: Rest = Rest {
        on: AtomicBool::new(false),
        last_job: AtomicU64::new(0),
        end_over: AtomicU64::new(0),
        run_began: AtomicU64::new(0),
        sums: [const { AtomicU64::new(0) }; 4],
        own: [const { [const { AtomicU64::new(0) }; 3] }; 128],
    };

    fn is_on(&self) -> bool {
        self.on.load(Relaxed)
    }

    /// The time since `from`, which is used up, goes to `sum`.
    fn since(&self, from: &AtomicU64, sum: usize, now: u64) {
        let from = from.swap(0, Relaxed);
        if from != 0 {
            self.sums[sum].fetch_add(now.saturating_sub(from), Relaxed);
        }
    }

    fn job_done(&self) {
        if self.is_on() {
            self.last_job.fetch_max(clock(), Relaxed);
        }
    }

    fn end_begins(&self) {
        if self.is_on() {
            self.since(&self.last_job, 0, clock());
        }
    }

    fn end_is_over(&self) {
        if self.is_on() {
            self.end_over.store(clock(), Relaxed);
        }
    }

    fn run_is_over(&self) {
        if self.is_on() {
            self.since(&self.end_over, 1, clock());
        }
    }

    fn run_begins(&self) {
        if self.is_on() {
            self.run_began.store(clock(), Relaxed);
        }
    }

    fn first_job(&self) {
        if self.is_on() && self.run_began.load(Relaxed) != 0 {
            self.since(&self.run_began, 2, clock());
            self.sums[3].fetch_add(1, Relaxed);
        }
    }

    fn records<T>(&self, function: usize, f: impl FnOnce() -> T) -> T {
        if !self.is_on() {
            return f();
        }
        let began = clock();
        let done = f();
        let took = clock() - began;
        // (One thread records them. The last place is for all that find none.)
        let place = self.own.iter().position(|[f, ..]| [0, function as u64].contains(&f.load(Relaxed))).unwrap_or(self.own.len() - 1);
        let [f, n, us] = &self.own[place];
        f.store(function as u64, Relaxed);
        n.fetch_add(1, Relaxed);
        us.fetch_add(took, Relaxed);
        done
    }

    fn line(&self) -> Option<String> {
        let [last, end, first, frames] = self.sums.each_ref().map(|n| n.swap(0, Relaxed));
        let mut own: Vec<_> = self.own.iter().map(|[f, n, us]| (us.swap(0, Relaxed), n.swap(0, Relaxed), f.load(Relaxed))).filter(|o| o.1 != 0).collect();
        if !self.is_on() || frames == 0 {
            return None;
        }
        own.sort_by_key(|o| std::cmp::Reverse(o.0));
        let each = |us: u64| us as f64 / 1000.0 / frames as f64;
        let all = each(own.iter().map(|o| o.0).sum());
        let most: Vec<_> = own.iter().take(10).map(|&(us, n, function)| format!("+{:#x} {:.3} ms ({:.1}x)", (function as usize).saturating_sub(BASE.load(Relaxed)), each(us), n as f64 / frames as f64)).collect();
        Some(format!(
            "the rest of the gap: {frames} frames, from the last job to the frame's end {:.2} ms, behind it {:.2}, from the next recording's beginning to its first job {:.2}; phases the thread that draws records itself, anywhere in the frame: {all:.2} ms, by function: {}",
            each(last),
            each(end),
            each(first),
            most.join(", ")
        ))
    }
}

/// A recording thread is through with a job.
pub(super) fn job_done() {
    REST.job_done();
}

/// The frame's first job is queued.
pub(super) fn first_job() {
    REST.first_job();
}

/// The thread that draws records a phase itself: the function it is, at `phase` + 8 (+0x43c3890 jumps there).
///
/// # Safety
/// `phase` is what the title gives that function.
pub(super) unsafe fn records<T>(phase: usize, f: impl FnOnce() -> T) -> T {
    if !REST.is_on() {
        return f();
    }
    // SAFETY: by contract.
    REST.records(unsafe { ((phase + 8) as *const usize).read() }, f)
}

fn looks_line() -> Option<String> {
    if LOOK.load(Relaxed) == 0 {
        return None;
    }
    let names = ["the main thread for the frame", "the thread that draws for the main thread", "for the list"];
    let said: Vec<_> = names.iter().zip(&LOOKED).map(|(name, [taken, slept])| format!("{name} {} without sleep, {} asleep after all", taken.swap(0, Relaxed), slept.swap(0, Relaxed))).collect();
    Some(format!("the gap, looks before a sleep: {}", said.join("; ")))
}

fn ends_line() -> Option<String> {
    let [frames, all, ours, longest] = ENDS.each_ref().map(|n| n.swap(0, Relaxed));
    let each = |us: u64| us as f64 / 1000.0 / frames as f64;
    (frames != 0).then(|| format!("the frame's end on the thread that draws: {frames} of them, {:.2} ms each, the longest {:.2}; of it ours {:.2} ms", each(all), longest as f64 / 1000.0, each(ours)))
}

/// # Safety
/// As [`install`]; ours call what stood there with what they were given.
unsafe fn put(base: usize, calls: &[Call], what: &str) -> bool {
    for &(call, is, _, ours) in calls {
        // SAFETY: by contract; the loader compares the bytes first.
        if let Err(e) = unsafe { larp_loader::call_site(base + call, &is, ours as *const () as usize) } {
            tracing::warn!("the engine: {what} is not measured: the call at +{call:#x}: {e}");
            return false;
        }
    }
    true
}

/// What `LARP_X_GAP_LOOK` says (nought: nothing, or no number).
fn look(asked: Option<&str>) -> u64 {
    asked.and_then(|v| v.trim().parse::<u64>().ok()).filter(|&us| us != 0).map_or(0, |us| us.clamp(100, 5000))
}

/// Whether [`LOOK`] is asked for: it can take turns then.
pub(crate) fn looks_asked() -> bool {
    LOOK.load(Relaxed) != 0
}

/// Only with the switches. What cannot be put in place is said, and the game runs as without it.
///
/// # Safety
/// The program of build `hash` is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(hash: &str, base: usize) {
    let asked = |name: &str| std::env::var(name).is_ok_and(|v| v.trim() == "1");
    let look = look(std::env::var("LARP_X_GAP_LOOK").ok().as_deref());
    let phases = asked("LARP_X_GAP_PHASES");
    let (gap, main) = (asked("LARP_X_GAP") || look != 0 || phases, asked("LARP_X_GAP_MAIN") || look != 0 || phases);
    if !gap && !main {
        return;
    }
    if !crate::title::BUILD.eq_ignore_ascii_case(hash) {
        tracing::warn!("the engine: the gap between two recordings is not measured: another build");
        return;
    }
    BASE.store(base, Relaxed);
    // SAFETY: by contract.
    if gap && unsafe { put(base, &CALLS, "the gap between two recordings") } {
        ON.store(true, Relaxed);
        tracing::info!("the engine: the gap between two recordings is measured in {} parts (LARP_X_GAP)", PARTS.len());
    }
    // SAFETY: by contract.
    if main && unsafe { put(base, &MAINS, "the main thread's side of the gap") } {
        MAIN_ON.store(true, Relaxed);
        tracing::info!("the engine: the main thread's side of the gap is measured in {} parts, and the frame's end (LARP_X_GAP_MAIN)", MAIN_PARTS.len());
    }
    let there = ON.load(Relaxed) && MAIN_ON.load(Relaxed);
    if asked("LARP_X_GAP_FIRSTS") && there {
        // SAFETY: by contract.
        let n = unsafe { put_firsts(base) };
        tracing::info!("the engine: {n} of {} calls of the frame's first phase and its last are measured (LARP_X_GAP_FIRSTS)", FIRSTS.len());
    }
    if asked("LARP_X_GAP_STEPS") {
        if there {
            // SAFETY: by contract.
            unsafe { super::handsteps::install(base) };
        } else {
            tracing::warn!("the engine: the steps of the hand-over are not measured: the main thread's side of the gap is not (LARP_X_GAP_STEPS)");
        }
    }
    if phases && there {
        REST.on.store(true, Relaxed);
        tracing::info!("the engine: the rest of the gap is measured (LARP_X_GAP_PHASES)");
    }
    if look != 0 && there {
        // SAFETY: an event of our own that resets itself, unnamed.
        let ending = unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) } as usize;
        ENDING.store(ending, Relaxed);
        LOOK.store(look, Relaxed);
        tracing::info!("the engine: the thread that draws and the main thread look on for {look} us where they meet, before they sleep (LARP_X_GAP_LOOK)");
    }
}

/// `LARP_X_GAP_FIRSTS`: the calls of the frame's first phase, and where each goes. (Not the one at +0x22469b5: a thread makes that once in its life.)
const FIRSTS: [(usize, usize); 23] = [
    (0x224_6994, 0x12_0CE0),
    (0x224_69CF, 0x36_9A50),
    (0x224_69D4, 0x200_9CC0),
    (0x224_69D9, 0xFE_FE90),
    (0x224_69DE, 0x1F8_FD70),
    (0x224_69E3, 0xF7_AF80),
    (0x224_69E8, 0x9F_47D0),
    (0x224_69ED, 0x1F9_0080),
    (0x224_69F2, 0x201_62B0),
    (0x224_69F7, 0x262_26B0),
    (0x224_69FC, 0x35C_9840),
    (0x224_6A01, 0x9F_4920),
    (0x224_6A06, 0x6B_8880),
    (0x224_6A0B, 0x9F_4920),
    (0x224_6A10, 0x1F9_0F20),
    (0x224_6A15, 0x11B_7A00),
    (0x224_6A1A, 0x25E_0AC0),
    (0x224_6A1F, 0x97_8220),
    (0x224_6A24, 0x11_F970),
    (0x224_6A29, 0xA2_EC00),
    (0x224_6A2E, 0x12C_B190),
    // (The frame's last phase, for the wait that is in it.)
    (0x224_6A44, 0x3EF_D050),
    (0x224_6A49, 0x32_4090),
];
/// The second of them is given two words, the others none.
type Two = extern "system" fn(usize, usize) -> usize;
macro_rules! each_first {
    ($($i:literal)*) => { [$(first::<$i>),*] };
}
const FIRST: [Two; FIRSTS.len()] = each_first!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22);
/// How often each was called, how long all of them took and the longest (ns).
static TOOK: [[AtomicU64; 3]; FIRSTS.len()] = [const { [const { AtomicU64::new(0) }; 3] }; FIRSTS.len()];

extern "system" fn first<const I: usize>(one: usize, two: usize) -> usize {
    // SAFETY: the function the call named before, with what the engine gives it.
    let original: Two = unsafe { std::mem::transmute(BASE.load(Relaxed) + FIRSTS[I].1) };
    let began = Instant::now();
    let done = original(one, two);
    let took = began.elapsed().as_nanos() as u64;
    TOOK[I][0].fetch_add(1, Relaxed);
    TOOK[I][1].fetch_add(took, Relaxed);
    TOOK[I][2].fetch_max(took, Relaxed);
    done
}

/// The five bytes of the call at `call` to `to`.
fn call_bytes(call: usize, to: usize) -> [u8; 5] {
    let [a, b, c, d] = ((to as i64 - call as i64 - 5) as i32).to_le_bytes();
    [0xE8, a, b, c, d]
}

/// # Safety
/// As [`install`].
unsafe fn put_firsts(base: usize) -> usize {
    let mut there = 0;
    for (&(call, to), ours) in FIRSTS.iter().zip(FIRST) {
        // SAFETY: by contract; the loader compares the bytes first. One that is not put leaves the others as they are: each calls what stood there.
        match unsafe { larp_loader::call_site(base + call, &call_bytes(call, to), ours as *const () as usize) } {
            Ok(_) => there += 1,
            Err(e) => tracing::warn!("the engine: a call of the frame's first phase is not measured: +{call:#x}: {e}"),
        }
    }
    there
}

fn firsts_line() -> Option<String> {
    let mut took: Vec<_> = TOOK.iter().zip(FIRSTS).map(|([n, all, longest], (call, to))| (all.swap(0, Relaxed), n.swap(0, Relaxed), longest.swap(0, Relaxed), call, to)).filter(|t| t.1 != 0).collect();
    let frames = took.iter().map(|t| t.1).max()?;
    let each = |ns: u64| ns as f64 / 1e6 / frames as f64;
    let (first, last): (Vec<_>, Vec<_>) = took.iter().partition(|t| t.3 < 0x224_6A40);
    let sum = |of: &[(u64, u64, u64, usize, usize)]| each(of.iter().map(|t| t.0).sum());
    let (first, last) = (sum(&first), sum(&last));
    took.sort_by_key(|t| std::cmp::Reverse(t.0));
    let most: Vec<_> = took.iter().take(12).map(|&(ns, _, longest, call, to)| format!("+{to:#x} (called at +{call:#x}) {:.3} ms, the longest {:.2}", each(ns), longest as f64 / 1e6)).collect();
    Some(format!("the frame's first phase, call by call: {frames} frames, {first:.3} ms each in its calls, and {last:.3} in two of its last phase: {}", most.join("; ")))
}

/// What was measured since the last lines.
pub(crate) fn lines() -> Vec<String> {
    let of = |on: &AtomicBool, gap: &Mutex<Gap>, what: &str, names| on.load(Relaxed).then(|| gap.lock().unwrap_or_else(PoisonError::into_inner).line(what, names)).flatten();
    let ends = MAIN_ON.load(Relaxed).then(ends_line).flatten();
    [of(&ON, &GAP, "the gap between two recordings", &PARTS), of(&MAIN_ON, &MAIN, "the main thread between two meetings with the thread that draws", &MAIN_PARTS), ends, REST.line(), firsts_line(), super::handsteps::line(), looks_line(), super::balance::line(), super::parts_first::line(), super::hand_beside::line()].into_iter().flatten().chain(super::tickwait::lines()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_phases_calls_are_the_ones_of_the_title() {
        // (Two of them as they stand in the program, read there.)
        assert_eq!(call_bytes(0x23C_F4ED, RUN), CALLS[1].1);
        assert_eq!(call_bytes(0x12_099B, END), MAINS[3].1);
        assert!(FIRSTS.is_sorted_by(|a, b| a.0 < b.0), "each call once, in the order of the program");
        TOOK[1][0].store(2, Relaxed);
        TOOK[1][1].store(3_000_000, Relaxed);
        TOOK[1][2].store(2_500_000, Relaxed);
        TOOK[21][0].store(2, Relaxed);
        TOOK[21][1].store(1_000_000, Relaxed);
        let said = firsts_line().unwrap();
        assert!(said.contains("2 frames, 1.500 ms each in its calls, and 0.500 in two of its last phase: +0x369a50 (called at +0x22469cf) 1.500 ms, the longest 2.50; +0x3efd050"), "{said}");
        assert!(firsts_line().is_none());
    }

    #[test]
    fn a_whole_row_counts_and_a_broken_one_does_not() {
        let mut gap = Gap::NEW;
        // (The first recording of all has nothing before it.)
        gap.at(5, 10);
        for (place, us) in [(0, 1000), (1, 1700), (2, 3200), (3, 3210), (4, 3220), (5, 4100)] {
            gap.at(place, us);
        }
        assert_eq!((gap.frames, gap.sums), (1, [700, 1500, 10, 10, 880]));
        // Without the wait for the main thread it is another way through the engine's function.
        for (place, us) in [(0, 9000), (3, 9100), (4, 9200), (5, 9300)] {
            gap.at(place, us);
        }
        assert_eq!(gap.frames, 1);
        for (place, us) in [(0, 10_000), (1, 10_100), (2, 40_100), (3, 40_100), (4, 40_100), (5, 40_200)] {
            gap.at(place, us);
        }
        assert_eq!((gap.frames, gap.each[1][STEPS - 1]), (2, 1));
        let said = gap.line("the gap between two recordings", &PARTS).unwrap();
        assert!(said.contains("2 frames, 16.65 ms each"), "{said}");
        assert!(said.contains("waiting for the main thread 15.75 (1.55 / 1.55 / 19.95)"), "{said}");
        assert!(gap.line("the gap between two recordings", &PARTS).is_none());
    }

    fn semaphore() -> usize {
        // SAFETY: a semaphore of the test's own, unnamed.
        unsafe { windows_sys::Win32::System::Threading::CreateSemaphoreW(std::ptr::null(), 0, 8, std::ptr::null()) as usize }
    }

    fn gives(semaphore: usize) {
        // SAFETY: as above.
        assert_ne!(unsafe { windows_sys::Win32::System::Threading::ReleaseSemaphore(semaphore as _, 1, std::ptr::null_mut()) }, 0);
    }

    #[test]
    fn a_look_takes_the_semaphore_once_as_the_wait_would() {
        assert_eq!([look(None), look(Some("")), look(Some("0")), look(Some("x")), look(Some("7")), look(Some(" 2000 ")), look(Some("99999"))], [0, 0, 0, 0, 100, 2000, 5000]);
        let s = semaphore();
        let began = Instant::now();
        assert!(!looked(s, 300));
        assert!((300..100_000).contains(&(began.elapsed().as_micros() as u64)));
        gives(s);
        gives(s);
        assert!(looked(s, 0) && looked(s, 300) && !looked(s, 0), "each word is taken once");
        // Not a handle: over at once, and the title's wait follows.
        let began = Instant::now();
        assert!(!looked(0, 5_000_000) && began.elapsed().as_millis() < 1000);
        assert!(!taken(1, s, 0), "without the switch nothing is looked at");
    }

    #[test]
    fn the_main_thread_looks_only_behind_the_frame_s_end() {
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
        // SAFETY (all of it): an event of the test's own.
        let ending = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) } as usize;
        let s = semaphore();
        assert!(!drawn_taken(s, 0, 500) && !drawn_taken(s, ending, 0));
        // The word is there first: taken, and the end's mark does not stay for the next frame.
        unsafe { SetEvent(ending as _) };
        gives(s);
        assert!(drawn_taken(s, ending, 500));
        assert_ne!(unsafe { WaitForSingleObject(ending as _, 0) }, 0);
        // The end alone, and no word within the time: the title's wait has to follow. (Nothing is taken that was not there.)
        unsafe { SetEvent(ending as _) };
        assert!(!drawn_taken(s, ending, 500));
        // 2,000 frames of two threads: none is lost, none comes twice, none hangs.
        let there = semaphore();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for n in 0..2000u32 {
                    if n % 3 != 0 {
                        unsafe { SetEvent(ending as _) };
                    }
                    (0..n % 700).for_each(|_| std::hint::spin_loop());
                    gives(s);
                    while !looked(there, 1000) {}
                }
            });
            for _ in 0..2000 {
                if !drawn_taken(s, ending, 200) {
                    assert_eq!(unsafe { WaitForSingleObject(s as _, 10_000) }, 0, "the word came");
                }
                gives(there);
            }
        });
        assert!(!looked(s, 0) && !looked(there, 0));
    }

    #[test]
    fn the_rest_is_said_by_part_and_by_kind() {
        let rest = Rest::NEW;
        rest.job_done();
        rest.end_begins();
        assert_eq!((rest.records(7, || 5), rest.last_job.load(Relaxed)), (5, 0), "off: nothing is looked at");
        rest.on.store(true, Relaxed);
        assert!(rest.line().is_none());
        let sleeps = || std::thread::sleep(std::time::Duration::from_millis(3));
        rest.first_job();
        for _ in 0..2 {
            rest.job_done();
            sleeps();
            rest.end_begins();
            rest.end_is_over();
            rest.run_is_over();
            rest.run_begins();
            rest.records(7, sleeps);
            rest.first_job();
            rest.first_job();
        }
        rest.records(300, || ());
        let [last, end, first, frames] = rest.sums.each_ref().map(|n| n.load(Relaxed));
        assert!(last >= 6000 && end < last && first >= 6000 && frames == 2, "{last} {end} {first} {frames}");
        let said = rest.line().unwrap();
        assert!(said.contains("2 frames") && said.contains("by function: +0x7 ") && said.contains("(1.0x)"), "{said}");
        assert!(rest.line().is_none());
    }

    #[test]
    fn the_calls_go_where_ours_go_on() {
        for (call, is, to, _) in CALLS.into_iter().chain(MAINS) {
            let by = i32::from_le_bytes(is[1..].try_into().unwrap());
            assert_eq!((is[0], (call as i64 + 5 + i64::from(by)) as usize), (0xE8, to));
        }
    }

    #[test]
    fn the_main_thread_s_row_ends_where_the_next_one_begins() {
        let mut gap = Gap::NEW;
        // (As `drawn`, `turn` and `steps` say it: one frame's last place and the next one's first are the same moment.)
        for start in [0u64, 17_000, 34_000] {
            for (place, us) in [(5, 0), (0, 0), (1, 2_000), (2, 2_100), (3, 2_200), (4, 3_700)] {
                gap.at(place, start + us);
            }
        }
        assert_eq!((gap.frames, gap.sums), (2, [4_000, 200, 200, 3_000, 26_600]));
        // A frame without a hand-over (a loading screen has it elsewhere) breaks the row; the next whole one counts again.
        for (place, us) in [(5, 51_000), (0, 51_000), (1, 51_500), (5, 60_000), (0, 60_000), (1, 60_100), (2, 60_200), (3, 60_300), (4, 60_400), (5, 61_000)] {
            gap.at(place, us);
        }
        assert_eq!(gap.frames, 4);
        let said = gap.line("the main thread", &MAIN_PARTS).unwrap();
        assert!(said.starts_with("the main thread: 4 frames"), "{said}");
        assert!(said.contains("(its room) "), "{said}");
    }

    #[test]
    fn the_frame_s_end_is_said_once_and_only_if_there_was_one() {
        assert!(ends_line().is_none());
        for (n, add) in [2, 900, 100, 600].into_iter().enumerate() {
            ENDS[n].store(add, Relaxed);
        }
        let said = ends_line().unwrap();
        assert!(said.contains("2 of them, 0.45 ms each, the longest 0.60; of it ours 0.05 ms"), "{said}");
        assert!(ends_line().is_none());
    }
}
