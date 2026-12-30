//! tequila-sunrise: `LARP_X_GAP_STEPS=1` (with `LARP_X_GAP_MAIN=1`, or what implies it): which of its steps the hand-over of a frame hangs on. It only looks at
//! the clock.
//!
//! The hand-over (+0x3d97350: 1.3 to 1.4 ms with many draws, runs 66 and 68) is a graph of 91 steps, run by the job workers and the main thread while
//! both that thread and the one that draws stand still: what is taken out of it shortens a frame whoever sets its pace. Every step goes through one of two
//! calls of the engine's, `call [job+0x50]`: +0x63e75 on whichever thread takes a job, and +0x258dc1a on the main thread for the two that only it may do.
//!
//! In one hand-over of [`EVERY`] each step's function, beginning and end are kept. Then it is walked from its end to its beginning: the step that ended
//! last, before that the one that ended last when it began, and so on. What lies on this way is what the hand-over hangs on (as far as the clock can say:
//! nobody asks the graph who waits for whom); time between two of them is nobody's: a wake-up, or the engine's own row.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use larp_loader::callhook;

/// `lea rcx,[rbx+0xf]; mov rdx,rbx; and rcx,-0x10; call [rbx+0x50]`: `rbx` is the job.
const JOB: (usize, [u8; 14]) = (0x6_3E6A, [0x48, 0x8D, 0x4B, 0x0F, 0x48, 0x89, 0xDA, 0x48, 0x83, 0xE1, 0xF0, 0xFF, 0x53, 0x50]);
/// The same without the second word.
const MAIN_JOB: (usize, [u8; 11]) = (0x258_DC12, [0x48, 0x8D, 0x4B, 0x0F, 0x48, 0x83, 0xE1, 0xF0, 0xFF, 0x53, 0x50]);
/// Where a job has its function.
const FUNCTION: usize = 0x50;

/// One hand-over of so many is looked at.
const EVERY: usize = 4;
/// So many steps are kept (jobs of others that run meanwhile are among them).
const ROOM: usize = 2048;
/// So many functions are told of.
const TOLD: usize = 16;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
/// A hand-over that is looked at is under way.
static OPEN: AtomicBool = AtomicBool::new(false);
static BEGUN: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// Function, beginning and end (nanoseconds; the end is written last, nought: not there yet).
static STEPS: [[AtomicUsize; 3]; ROOM] = [const { [const { AtomicUsize::new(0) }; 3] }; ROOM];
/// Hand-overs with more steps than places (their last ones, where the way begins, are missing: not counted).
static FULL: AtomicUsize = AtomicUsize::new(0);
static ALL: Mutex<Option<All>> = Mutex::new(None);
/// To the thread that sums up (beginning and end); it has the places until [`FREE`].
static SUMS: OnceLock<std::sync::mpsc::SyncSender<(usize, usize)>> = OnceLock::new();
static FREE: AtomicBool = AtomicBool::new(true);

pub(super) fn now() -> usize {
    static FIRST: OnceLock<Instant> = OnceLock::new();
    FIRST.get_or_init(Instant::now).elapsed().as_nanos() as usize + 1
}

/// What the engine's job is given and gives: its captures (sixteen bytes aligned) and itself.
type Function = extern "system" fn(usize, usize) -> usize;

extern "system" fn runs(job: usize) -> usize {
    // SAFETY: a job of the engine's that it is about to run: this is what stood at the call.
    let function = unsafe { ((job + FUNCTION) as *const usize).read() };
    // SAFETY: as above.
    let original: Function = unsafe { std::mem::transmute(function) };
    let own = (job + 0xF) & !0xF;
    let (hand, tick) = (OPEN.load(Acquire), super::tickwait::looks());
    if !hand && !tick {
        return original(own, job);
    }
    // SAFETY: as above. (Before it runs: it may be another's behind it.)
    let graph = if tick { unsafe { super::tickwait::graph_of(job) } } else { 0 };
    let began = now();
    let done = original(own, job);
    let ended = now();
    if hand {
        kept(function, began, ended);
    }
    if tick {
        super::tickwait::kept(graph, function, began, ended);
    }
    done
}

fn kept(function: usize, began: usize, ended: usize) {
    if !OPEN.load(Acquire) {
        return;
    }
    if let Some([f, from, to]) = STEPS.get(NEXT.fetch_add(1, AcqRel)) {
        f.store(function, Relaxed);
        from.store(began, Relaxed);
        to.store(ended, Release);
    }
}

/// The main thread is about to run the steps: when it began, if this one is looked at.
pub(super) fn begins() -> Option<usize> {
    if !ON.load(Relaxed) || BEGUN.fetch_add(1, Relaxed) % EVERY != 0 || !FREE.load(Acquire) {
        return None;
    }
    let began = now();
    OPEN.store(true, Release);
    Some(began)
}

/// All steps are done.
pub(super) fn over(began: Option<usize>) {
    let Some(began) = began else { return };
    let ended = now();
    OPEN.store(false, Release);
    FREE.store(false, Release);
    if !SUMS.get().is_some_and(|s| s.try_send((began, ended)).is_ok()) {
        clear();
        FREE.store(true, Release);
    }
}

fn clear() {
    STEPS.iter().take(NEXT.swap(0, AcqRel)).for_each(|s| s[2].store(0, Relaxed));
}

/// Begins the thread that sums up. (Without it nothing is summed and nobody waits.)
fn summer() {
    let (send, next) = std::sync::mpsc::sync_channel::<(usize, usize)>(1);
    let made = std::thread::Builder::new().name("hand steps".into()).spawn(move || {
        while let Ok((began, ended)) = next.recv() {
            sums(began, ended);
            FREE.store(true, Release);
        }
    });
    if made.is_ok() {
        _ = SUMS.set(send);
    }
}

/// On a thread of its own: the main thread has the frame to begin.
fn sums(began: usize, ended: usize) {
    if NEXT.load(Acquire) > ROOM {
        FULL.fetch_add(1, Relaxed);
        clear();
        return;
    }
    let base = BASE.load(Relaxed);
    let steps: Vec<Step> = STEPS
        .iter()
        .take(NEXT.load(Acquire))
        .filter_map(|[f, from, to]| {
            let to = to.load(Acquire);
            // (One that began before is somebody else's.)
            (to != 0 && from.load(Relaxed) >= began).then(|| Step { function: f.load(Relaxed).wrapping_sub(base), from: from.load(Relaxed), to })
        })
        .collect();
    clear();
    ALL.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().add(began, ended, &steps);
}

#[derive(Clone, Copy)]
struct Step {
    function: usize,
    from: usize,
    to: usize,
}

/// The way from the end of a hand-over back to its beginning: each step on it with what of it lies in front of the one behind.
fn way(began: usize, ended: usize, steps: &[Step]) -> Vec<(usize, usize)> {
    let mut by_end: Vec<_> = steps.iter().copied().filter(|s| s.from >= began && s.to <= ended && s.from < s.to).collect();
    by_end.sort_by_key(|s| s.to);
    let mut at = ended;
    let mut on = Vec::new();
    while let Some(s) = by_end.pop() {
        if s.to <= at {
            on.push((s.function, s.to - s.from));
            at = s.from;
        }
    }
    on
}

#[derive(Default)]
struct All {
    looked: u64,
    ns: u64,
    steps: u64,
    /// Behind the last step that has to be over before the next tick begins.
    behind: u64,
    /// By function: how often on the way and for how long, how often at all and for how long.
    by: HashMap<usize, [u64; 4]>,
}

impl All {
    fn add(&mut self, began: usize, ended: usize, steps: &[Step]) {
        self.looked += 1;
        self.ns += (ended - began) as u64;
        self.steps += steps.len() as u64;
        // (With none of them in it nothing is known: then all of it had to be over.)
        let last = steps.iter().filter(|s| s.to <= ended && super::hand_beside::BEFORE_THE_NEXT_TICK.contains(&s.function)).map(|s| s.to).max();
        self.behind += (ended - last.unwrap_or(ended).max(began)) as u64;
        for (function, took) in way(began, ended, steps) {
            let b = self.by.entry(function).or_default();
            b[0] += 1;
            b[1] += took as u64;
        }
        for s in steps {
            let b = self.by.entry(s.function).or_default();
            b[2] += 1;
            b[3] += s.to.saturating_sub(s.from) as u64;
        }
    }

    fn line(&self) -> Option<String> {
        if self.looked == 0 {
            return None;
        }
        let each = |ns: u64| ns as f64 / 1e6 / self.looked as f64;
        let on: u64 = self.by.values().map(|b| b[1]).sum();
        let mut most: Vec<_> = self.by.iter().filter(|(_, b)| b[0] != 0).collect();
        most.sort_by_key(|(f, b)| (std::cmp::Reverse(b[1]), **f));
        let most: Vec<_> = most
            .iter()
            .take(TOLD)
            .map(|(f, b)| format!("+{f:#x} {:.3} ms (on it in {:.0} %; all of its kind {:.3} ms, {:.1} of them)", each(b[1]), 100.0 * b[0] as f64 / self.looked as f64, each(b[3]), b[2] as f64 / self.looked as f64))
            .collect();
        Some(format!(
            "the hand-over step by step: {} of them looked at, {:.3} ms each with {:.0} steps; what they hang on, from the end back: {:.3} ms in steps, {:.3} ms between them: {}; behind the last step that has to be over before the next tick begins: {:.3} ms",
            self.looked,
            each(self.ns),
            self.steps as f64 / self.looked as f64,
            each(on),
            each(self.ns.saturating_sub(on)),
            most.join("; "),
            each(self.behind)
        ))
    }
}

/// Since the start of the game (the way needs many hand-overs, not the last few).
pub(super) fn line() -> Option<String> {
    let line = ALL.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(All::line);
    let full = FULL.load(Relaxed);
    if full == 0 { line } else { Some(format!("{} ({full} hand-overs had more steps than places)", line.unwrap_or_default())) }
}

/// `mov rcx,rbx; call rel32` and nothing for the rest.
fn instead<const N: usize>() -> [u8; N] {
    let mut new = [0x90; N];
    new[..8].copy_from_slice(&[0x48, 0x89, 0xD9, 0xE8, 0, 0, 0, 0]);
    new
}

/// # Safety
/// As [`install`].
unsafe fn put<const N: usize>(at: usize, is: &[u8; N]) -> Result<(), String> {
    let new = instead::<N>();
    // SAFETY: by contract; the bytes are compared first.
    unsafe { callhook::patch_bytes(at, is, &new) }.map_err(|e| e.to_string())?;
    // SAFETY: the call that was just put there.
    if let Err(e) = unsafe { larp_loader::call_site(at + 3, &[0xE8, 0, 0, 0, 0], runs as *const () as usize) } {
        // SAFETY: back to what stood there.
        let back = unsafe { callhook::patch_bytes(at, &new, is) };
        assert!(back.is_ok(), "the engine's call of a job is broken and cannot be mended: {e}");
        return Err(e.to_string());
    }
    Ok(())
}

/// Ours stands in both calls (put there once, for this and for [`super::tickwait`]).
///
/// # Safety
/// As [`install`].
pub(super) unsafe fn hooked(base: usize) -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        now();
        // SAFETY: by contract. (With one alone the other's steps are missing in the way: they count as time between.)
        let there = unsafe { [put(base + JOB.0, &JOB.1), put(base + MAIN_JOB.0, &MAIN_JOB.1)] };
        for why in there.iter().filter_map(|t| t.as_ref().err()) {
            tracing::warn!("the engine: a call of the engine's jobs is not measured: {why}");
        }
        there[0].is_ok()
    })
}

/// # Safety
/// The program of our build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    BASE.store(base, Relaxed);
    // SAFETY: by contract.
    if unsafe { hooked(base) } {
        summer();
        ON.store(true, Relaxed);
        tracing::info!("the engine: the steps of one hand-over in {EVERY} are measured (LARP_X_GAP_STEPS)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn step(function: usize, from: usize, to: usize) -> Step {
        Step { function, from, to }
    }

    #[test]
    fn the_way_goes_back_from_the_end_through_the_steps_that_ended_last() {
        // 1 and 2 begin together, 3 waits for the longer of them, 4 runs beside it, 5 waits for 3.
        let steps = [step(1, 100, 200), step(2, 100, 400), step(3, 410, 700), step(4, 300, 650), step(5, 720, 900), step(6, 50, 5000)];
        assert_eq!(way(90, 1000, &steps), [(5, 180), (3, 290), (2, 300)]);
        assert!(way(90, 1000, &[]).is_empty());
        let mut all = All::default();
        assert!(all.line().is_none());
        all.add(90, 1_000_090, &[step(0x3D9_5E60, 90, 600_090), step(0x44_5770, 90, 200_090), step(0x44_5770, 600_090, 900_090)]);
        all.add(0, 1_000_000, &[step(0x3D9_5E60, 0, 400_000)]);
        let said = all.line().unwrap();
        assert!(said.contains("2 of them looked at, 1.000 ms each with 2 steps") && said.contains("0.650 ms in steps, 0.350 ms between them"), "{said}");
        // (The first ends 0.6 of 1 ms, the other 0.4 of 1 ms; +0x3d95e40 touches nothing the next tick has.)
        assert!(said.ends_with("; behind the last step that has to be over before the next tick begins: 0.350 ms"), "{said}");
        all.add(0, 1_000_000, &[step(0x3D9_5E40, 0, 900_000)]);
        assert!(all.line().unwrap().ends_with("begins: 0.233 ms"));
        assert!(said.contains("+0x3d95e60 0.500 ms (on it in 100 %; all of its kind 0.500 ms, 1.0 of them); +0x445770 0.150 ms (on it in 50 %; all of its kind 0.250 ms, 1.0 of them)"), "{said}");
    }

    extern "system" fn a_job(own: usize, job: usize) -> usize {
        // (What the engine's gives back is a byte.)
        usize::from(own % 16 == 0 && own - job < 16) + 6
    }

    /// One at a time: a job the one runs would be counted by the other.
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_job_runs_as_the_engine_ran_it_and_is_kept_while_somebody_looks() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut job = [0usize; 16];
        job[FUNCTION / 8] = a_job as *const () as usize;
        let at = job.as_ptr() as usize;
        assert_eq!([runs(at), runs(at)], [7; 2]);
        assert_eq!(NEXT.load(Relaxed), 0);
        assert!(begins().is_none(), "without the switch nobody looks");
        over(None);
        assert!(line().is_none());
        summer();
        ON.store(true, Relaxed);
        for n in 0..3 * EVERY {
            let began = begins();
            assert_eq!(began.is_some(), n % EVERY == 0);
            // From many threads; the third time more than there is room for: that one does not count, and nothing else happens.
            let each = if n / EVERY == 2 { ROOM / 8 + 1 } else { 100 };
            std::thread::scope(|s| (0..8).for_each(|_| _ = s.spawn(move || (0..each).for_each(|_| assert_eq!(runs(at), 7)))));
            over(began);
            assert!(!OPEN.load(Relaxed));
            let since = Instant::now();
            while !FREE.load(Acquire) {
                assert!(since.elapsed().as_secs() < 20, "nobody sums up");
                std::thread::yield_now();
            }
            assert_eq!(NEXT.load(Relaxed), 0, "the places are free again");
        }
        ON.store(false, Relaxed);
        let said = line().unwrap();
        assert!(said.contains("2 of them looked at") && said.contains("with 800 steps") && said.contains("(1 hand-overs had more steps than places)"), "{said}");
    }

    #[test]
    fn what_stands_there_instead_does_the_same() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        // The engine's own bytes around both places are compared at the start of the game; here: ours are as long, and the call is where it is put.
        let (a, b) = (instead::<14>(), instead::<11>());
        assert_eq!((a.len(), b.len()), (JOB.1.len(), MAIN_JOB.1.len()));
        assert!(a[..4] == [0x48, 0x89, 0xD9, 0xE8] && a[8..] == [0x90; 6] && b[8..] == [0x90; 3]);
        // Run for real: a function that has the job in rbx, as the engine has, once as it was and once with ours in it.
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        // SAFETY: memory of the test's own.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
        assert_ne!(page, 0);
        // push rbx; sub rsp,0x20; mov rbx,rcx; <the call>; add rsp,0x20; pop rbx; ret
        let code: Vec<u8> = [&[0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCB][..], &JOB.1, &[0x48, 0x83, 0xC4, 0x20, 0x5B, 0xC3]].concat();
        // SAFETY: as above.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };
        // SAFETY: the code just written.
        let calls: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(page) };
        let mut job = [0usize; 16];
        job[FUNCTION / 8] = a_job as *const () as usize;
        let at = job.as_ptr() as usize;
        assert_eq!([calls(at), calls(at)], [7; 2]);
        // SAFETY: nobody runs it now.
        unsafe { put(page + 8, &JOB.1) }.expect("the bytes are there");
        assert_eq!(calls(at), 7);
        // SAFETY: as above. (Not twice: the bytes are others.)
        assert!(unsafe { put(page + 8, &JOB.1) }.is_err());
        assert_eq!(calls(at), 7);
    }
}
