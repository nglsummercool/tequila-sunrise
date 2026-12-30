//! tequila-sunrise: `LARP_X_ASYNC_PLACES=128` (or `1`; off when missing): twice as many places for the lists of asynchronous compute. `look` changes nothing and
//! only counts who stands for a place. Turns with the way it was: `places` in `LARP_X_SELF_TEST` (`render/sides.rs`).
//!
//! The engine sends these lists in the order of the frame's jobs and keeps them in 64 places until their turn: the job with the number N in the place N % 64.
//! That one is only free once the turn has gone past job N-64, that is once ALL jobs up to that one are recorded. And every job asks for its place, at the
//! latest where it ends, whether it computed anything or not. With 80 to 87 jobs a frame (run 68) everybody behind the 64th depends on the first
//! twenty: whoever records one ahead of its turn stands in the middle of it (+0x5378c70; 9.4 % of the looks at the lighting and 15 % of those at the
//! water in run 68, half a millisecond a frame each), and whoever is quick stands behind one long job among the first. With 128 places nobody does: a
//! frame has no more jobs than that, as many as the ring they come from.
//!
//! Changed is what the places' number is written into: three masks and the step from a number to the next one of its place, and since the places grow into
//! what lies behind them, where the threads' events are ([`FURTHER`]). The object was made longer by `threads.rs` before, for the events of added threads. All of the
//! engine's code that has the object was read (eleven uses of the pointer +0x75e7088 and what they call): the sending itself, its order and its channels
//! know nothing of the number. (The 64 entries for each context at +0x18 are others: tickets a thread's own lists have, and no thread has as many open.)
//!
//! In a turn of the way it was the places stay 128, and a job behind the 64th waits as it did: for the turn to pass the job 64 before it, on the same
//! event and through the engine's own function ([`waits_for`]).
use std::arch::x86_64::cmpxchg16b;
use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::time::Instant;

/// How many places the build has, and how many it gets.
const BUILT: u32 = 64;
const MANY: u32 = 128;
/// In the engine's object: the places, 32 bytes each, and the build's place for the threads' events; those go so much further back.
const PLACES_AT: usize = 0x30;
const EVENTS_AT: usize = 0x830;
const FURTHER: usize = (MANY - BUILT) as usize * 32;
/// In a place: from bit 48 on who waits for it (one more than the thread's number, nought: nobody).
const WAITS: u32 = 48;

/// Gives a job its place and stands until it is that one's; begins with whole instructions of so many bytes.
const PLACE: usize = 0x537_8C70;
const PUSHES: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// Waits for an event (rcx): `mov edx, -1` and a jump to Windows' function.
const WAIT: usize = 0x17_84D0;
const WAIT_CODE: [u8; 7] = [0xBA, 0xFF, 0xFF, 0xFF, 0xFF, 0x48, 0xFF];
/// In the block of a thread's own data the two bytes that make its number together, as the engine adds them up there (+0x5378cd7).
const NUMBER: [usize; 2] = [0x1294, 0x1110];

/// What is changed: where, what stands there, what comes there.
const CHANGES: [(usize, &[u8], &[u8]); 20] = [
    // The place of a number: `and r8d, 3fh`, `and r9d, 3fh`. And as many are laid out before a frame: `cmp r8, 3fh`.
    (0x537_8C8D, &[0x41, 0x83, 0xE0, 0x3F], &[0x41, 0x83, 0xE0, 0x7F]),
    (0x4FD_FDAA, &[0x41, 0x83, 0xE1, 0x3F], &[0x41, 0x83, 0xE1, 0x7F]),
    (0x55A_CD47, &[0x49, 0x83, 0xF8, 0x3F], &[0x49, 0x83, 0xF8, 0x7F]),
    // Whose the place is next: `lea esi, [rbx+40h]`; `mov rax, 0FF0000000000h`; `mov qword [rdi+18h], 0`; `or rsi, rax`.
    // Then: `lea esi, [rbx+80h]`; `and qword [rdi+18h], 0`; `mov eax, 0FFh`; `shl rax, 40`; `or rsi, rax`; `nop`.
    (
        0x4FD_FE5F,
        &[0x8D, 0x73, 0x40, 0x48, 0xB8, 0, 0, 0, 0, 0, 0xFF, 0, 0, 0x48, 0xC7, 0x47, 0x18, 0, 0, 0, 0, 0x48, 0x09, 0xC6],
        &[0x8D, 0xB3, 0x80, 0, 0, 0, 0x48, 0x83, 0x67, 0x18, 0, 0xB8, 0xFF, 0, 0, 0, 0x48, 0xC1, 0xE0, 0x28, 0x48, 0x09, 0xC6, 0x90],
    ),
    // The events: who waits for a place, who wakes that one, and the two that wait and wake for the tickets.
    (0x537_8D1A, &[0x4B, 0x8B, 0x8C, 0xCE, 0x30, 0x08, 0, 0], &[0x4B, 0x8B, 0x8C, 0xCE, 0x30, 0x10, 0, 0]),
    (0x4FD_FF7D, &[0x4B, 0x8B, 0x8C, 0xC6, 0x28, 0x08, 0, 0], &[0x4B, 0x8B, 0x8C, 0xC6, 0x28, 0x10, 0, 0]),
    (0x4FB_0A18, &[0x48, 0x8B, 0x8C, 0xF8, 0x30, 0x08, 0, 0], &[0x48, 0x8B, 0x8C, 0xF8, 0x30, 0x10, 0, 0]),
    (0x13_31A8, &[0x48, 0x8B, 0x8C, 0xCE, 0x30, 0x08, 0, 0], &[0x48, 0x8B, 0x8C, 0xCE, 0x30, 0x10, 0, 0]),
    // Where the build's six are made, and where they are closed.
    (0x247_AA6B, &[0x48, 0x89, 0x86, 0x30, 0x08, 0, 0], &[0x48, 0x89, 0x86, 0x30, 0x10, 0, 0]),
    (0x247_AA77, &[0x48, 0x89, 0x86, 0x38, 0x08, 0, 0], &[0x48, 0x89, 0x86, 0x38, 0x10, 0, 0]),
    (0x247_AA83, &[0x48, 0x89, 0x86, 0x40, 0x08, 0, 0], &[0x48, 0x89, 0x86, 0x40, 0x10, 0, 0]),
    (0x247_AA8F, &[0x48, 0x89, 0x86, 0x48, 0x08, 0, 0], &[0x48, 0x89, 0x86, 0x48, 0x10, 0, 0]),
    (0x247_AA9B, &[0x48, 0x89, 0x86, 0x50, 0x08, 0, 0], &[0x48, 0x89, 0x86, 0x50, 0x10, 0, 0]),
    (0x247_AAA7, &[0x48, 0x89, 0x86, 0x58, 0x08, 0, 0], &[0x48, 0x89, 0x86, 0x58, 0x10, 0, 0]),
    (0x248_BE81, &[0x48, 0x8B, 0x8E, 0x30, 0x08, 0, 0], &[0x48, 0x8B, 0x8E, 0x30, 0x10, 0, 0]),
    (0x248_BE8D, &[0x48, 0x8B, 0x8E, 0x38, 0x08, 0, 0], &[0x48, 0x8B, 0x8E, 0x38, 0x10, 0, 0]),
    (0x248_BE99, &[0x48, 0x8B, 0x8E, 0x40, 0x08, 0, 0], &[0x48, 0x8B, 0x8E, 0x40, 0x10, 0, 0]),
    (0x248_BEA5, &[0x48, 0x8B, 0x8E, 0x48, 0x08, 0, 0], &[0x48, 0x8B, 0x8E, 0x48, 0x10, 0, 0]),
    (0x248_BEB1, &[0x48, 0x8B, 0x8E, 0x50, 0x08, 0, 0], &[0x48, 0x8B, 0x8E, 0x50, 0x10, 0, 0]),
    (0x248_BEBD, &[0x48, 0x8B, 0x8E, 0x58, 0x08, 0, 0], &[0x48, 0x8B, 0x8E, 0x58, 0x10, 0, 0]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Nothing,
    Look,
    More,
}

fn said(value: Option<&str>) -> Asked {
    match value.unwrap_or_default().trim() {
        "1" | "128" => Asked::More,
        "look" => Asked::Look,
        _ => Asked::Nothing,
    }
}

fn what() -> Asked {
    static WHAT: OnceLock<Asked> = OnceLock::new();
    *WHAT.get_or_init(|| said(std::env::var("LARP_X_ASYNC_PLACES").ok().as_deref()))
}

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Whether there are 128, and whether this frame goes by 64 all the same.
static MORE: AtomicBool = AtomicBool::new(false);
static AS_BEFORE: AtomicBool = AtomicBool::new(false);
/// The engine's function ours stands in front of.
static ENGINES: AtomicUsize = AtomicUsize::new(0);

/// How many places there are.
pub(super) fn count() -> u32 {
    if MORE.load(Acquire) { MANY } else { BUILT }
}

/// Where the threads' events are in the engine's object, which the build has at `built`.
pub(super) fn events_at(built: usize) -> usize {
    if MORE.load(Acquire) { built + FURTHER } else { built }
}

/// How much longer the engine's object has to be made.
pub(super) fn room() -> usize {
    if what() == Asked::More { FURTHER } else { 0 }
}

/// Whether the places take turns with the way it was, if they are asked to.
pub(super) fn may_take_turns() -> bool {
    MORE.load(Acquire) && ENGINES.load(Acquire) != 0
}

/// The game keeps its recording threads, and its places with them: says so to who asked for more.
pub(super) fn alone() {
    if what() != Asked::Nothing {
        tracing::warn!("asynchronous compute: LARP_X_ASYNC_PLACES does nothing without LARP_X_MORE_RECORDERS=6 or more");
    }
}

/// The engine's object is about to get [`room`]: all of [`CHANGES`] or none.
///
/// # Safety
/// The exact image is mapped at `base` and none of it runs yet; the object is made with room for the places and the events behind them.
pub(super) unsafe fn install(base: usize) {
    if what() == Asked::Nothing {
        return;
    }
    // SAFETY: bytes of the mapped image.
    let same = |rva: usize, old: &[u8]| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, old.len()) } == old;
    if let Some((rva, ..)) = CHANGES.iter().find(|(rva, old, _)| !same(*rva, old)).filter(|_| what() == Asked::More) {
        tracing::warn!("asynchronous compute: other code at +{rva:#x} than expected; it keeps its {BUILT} places (LARP_X_ASYNC_PLACES)");
        return;
    }
    if !same(WAIT, &WAIT_CODE) || !same(PLACE, &PUSHES) {
        tracing::warn!("asynchronous compute: other code than expected; it keeps its {BUILT} places and nothing is counted (LARP_X_ASYNC_PLACES)");
        return;
    }
    BASE.store(base, Release);
    // SAFETY: by contract; what stands there was compared.
    if what() == Asked::More && !unsafe { change(base) } {
        return;
    }
    // SAFETY: as above: whole instructions, nothing in them depends on where they stand.
    if let Err(e) = unsafe { larp_loader::detour(base + PLACE, &PUSHES, &[], place as *const () as usize, &ENGINES) } {
        tracing::warn!("asynchronous compute: who stands for a place is not counted, and no turns are taken: {e}");
    }
    tracing::info!("asynchronous compute: {} places for the lists of a frame's jobs (LARP_X_ASYNC_PLACES)", count());
}

/// All of [`CHANGES`], or all as it was.
///
/// # Safety
/// As [`install`].
unsafe fn change(base: usize) -> bool {
    for (k, (rva, old, new)) in CHANGES.iter().enumerate() {
        // SAFETY: by contract: instructions of the same length for others.
        if let Err(e) = unsafe { larp_loader::patch(base + rva, old, new) } {
            tracing::warn!("asynchronous compute: +{rva:#x} cannot be changed ({e}); it keeps its {BUILT} places");
            for (rva, old, new) in &CHANGES[..k] {
                // SAFETY: as above, back again.
                if let Err(e) = unsafe { larp_loader::patch(base + rva, new, old) } {
                    // (Half of it changed is worse than no game.)
                    panic!("asynchronous compute: +{rva:#x} cannot be put back: {e}");
                }
            }
            return false;
        }
    }
    MORE.store(true, Release);
    true
}

/// The kinds of jobs that are told apart, and one for all others.
const KINDS: usize = 257;

/// Since the last line in the log, the way it was and the new way: frames, how often a job stood, and how long (nanoseconds). And by kind.
struct Counts {
    frames: [AtomicU32; 2],
    stood: [AtomicU32; 2],
    long: [AtomicU64; 2],
    kinds: [AtomicU64; KINDS],
}

static COUNTS: Counts = Counts {
    frames: [const { AtomicU32::new(0) }; 2],
    stood: [const { AtomicU32::new(0) }; 2],
    long: [const { AtomicU64::new(0) }; 2],
    kinds: [const { AtomicU64::new(0) }; KINDS],
};

thread_local! {
    static KIND: Cell<usize> = const { Cell::new(KINDS - 1) };
}

/// The calling thread records a job of this kind from now on.
pub(super) fn records(kind: usize) {
    if BASE.load(Relaxed) != 0 {
        KIND.set(kind.min(KINDS - 1));
    }
}

/// Before a frame's first job is queued, while nobody records.
pub(super) fn frame() {
    if ENGINES.load(Relaxed) == 0 {
        return;
    }
    let before = !MORE.load(Relaxed) || crate::render::takes_turns_as_before("places");
    AS_BEFORE.store(before, Relaxed);
    COUNTS.frames[usize::from(!before)].fetch_add(1, Relaxed);
}

/// The number whose place this is now.
///
/// # Safety
/// The engine's object.
unsafe fn holds(object: usize, number: u32) -> u32 {
    let at = object + PLACES_AT + (number % count()) as usize * 32;
    // SAFETY: a place's first word, which only changes with locked instructions.
    unsafe { AtomicU32::from_ptr(at as *mut u32) }.load(Acquire)
}

/// In place of the engine's function that gives a job its place.
extern "system" fn place(object: usize, number: u32) -> usize {
    // SAFETY: the function this stands in front of, with its arguments.
    let engines = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32) -> usize>(ENGINES.load(Acquire)) };
    let before = AS_BEFORE.load(Relaxed);
    // SAFETY (all of it): the engine's object, on one of its recording threads, as it calls this itself.
    unsafe {
        let as_before = before && MORE.load(Relaxed) && number >= BUILT && holds(object, number - BUILT) == number - BUILT;
        if !as_before && holds(object, number) == number {
            return engines(object, number);
        }
        let began = Instant::now();
        if as_before {
            waits_for(object, number - BUILT);
        }
        let at = engines(object, number);
        let long = began.elapsed().as_nanos() as u64;
        let way = usize::from(!before);
        COUNTS.stood[way].fetch_add(1, Relaxed);
        COUNTS.long[way].fetch_add(long, Relaxed);
        COUNTS.kinds[KIND.get()].fetch_add(long, Relaxed);
        at
    }
}

/// The calling thread's number among the events (none: it has no block of the program's).
fn number() -> Option<usize> {
    #[cfg(test)]
    if let Some(n) = tests::ME.get() {
        return Some(n);
    }
    let block = super::thread_block();
    // SAFETY: two bytes of the thread's own block, as the engine reads them there.
    (block != 0).then(|| NUMBER.iter().map(|at| usize::from(unsafe { ((block + at) as *const u8).read() })).sum())
}

/// Until the turn is past job `number`: as the engine waits for a place that is still another's (+0x5378cbe).
///
/// # Safety
/// As [`place`]; no more than one thread waits for the same job, as with 64 places: that is the one 64 behind it.
unsafe fn waits_for(object: usize, number: u32) {
    let Some(me) = self::number() else { return };
    // SAFETY (all of it): a place is sixteen bytes that only change this way; the events were made with the object.
    unsafe {
        let event = ((object + EVENTS_AT + FURTHER + me * 8) as *const usize).read();
        let waits = std::mem::transmute::<usize, extern "system" fn(usize)>(BASE.load(Acquire) + WAIT);
        until(object + PLACES_AT + (number % MANY) as usize * 32, number, me, || waits(event));
    }
}

/// # Safety
/// As [`waits_for`]; the processor has `cmpxchg16b`, as the engine takes for granted.
#[target_feature(enable = "cmpxchg16b")]
unsafe fn until(place: usize, number: u32, me: usize, waits: impl Fn()) {
    let place = place as *mut u128;
    let mark = (me as u128 + 1) << WAITS;
    // SAFETY (all of it): by contract.
    unsafe {
        let mut seen = cmpxchg16b(place, 0, 0, SeqCst, SeqCst);
        while seen as u32 == number {
            let now = cmpxchg16b(place, seen, seen & !(0xFF << WAITS) | mark, SeqCst, SeqCst);
            seen = if now == seen {
                waits();
                cmpxchg16b(place, 0, 0, SeqCst, SeqCst)
            } else {
                now
            };
        }
    }
}

/// Who stood for a place since the last time, for the log.
pub(super) fn line(name: impl Fn(usize) -> String) -> Option<String> {
    if ENGINES.load(Acquire) == 0 {
        return None;
    }
    let take = |of: &[AtomicU32; 2]| [0, 1].map(|k| of[k].swap(0, Relaxed));
    let (frames, stood) = (take(&COUNTS.frames), take(&COUNTS.stood));
    let long = [0, 1].map(|k| COUNTS.long[k].swap(0, Relaxed));
    let kinds: Vec<u64> = COUNTS.kinds.iter().map(|k| k.swap(0, Relaxed)).collect();
    told(count(), frames, stood, long, &kinds, name)
}

fn told(places: u32, frames: [u32; 2], stood: [u32; 2], long: [u64; 2], kinds: &[u64], name: impl Fn(usize) -> String) -> Option<String> {
    let all = frames[0] + frames[1];
    if all == 0 {
        return None;
    }
    let ms = |ns: u64, frames: u32| ns as f64 / 1e6 / f64::from(frames.max(1));
    let one = |way: usize, what: &str| {
        (frames[way] > 0).then(|| format!("{what}, {} frames: a job stood {:.2} times a frame, {:.3} ms a frame together", frames[way], f64::from(stood[way]) / f64::from(frames[way]), ms(long[way], frames[way])))
    };
    let ways: Vec<_> = [one(0, "with 64"), one(1, "with 128")].into_iter().flatten().collect();
    let mut who: Vec<_> = kinds.iter().enumerate().filter(|(_, ns)| **ns > 0).collect();
    who.sort_by_key(|(_, ns)| std::cmp::Reverse(**ns));
    let who: Vec<_> = who.iter().take(5).map(|(k, ns)| format!("{} {:.3}", if *k == KINDS - 1 { "others".into() } else { name(*k) }, ms(**ns, all))).collect();
    Some(format!(
        "asynchronous compute's places ({places}): {}; most of it, ms a frame: {}",
        ways.join("; "),
        if who.is_empty() { "nobody".into() } else { who.join(", ") }
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::{Barrier, Mutex, PoisonError, mpsc};

    use super::*;

    thread_local! {
        /// The test's thread's number among the events.
        pub(super) static ME: Cell<Option<usize>> = const { Cell::new(None) };
    }

    #[test]
    fn what_is_asked_for() {
        assert_eq!([None, Some("0"), Some("64"), Some("yes")].map(said), [Asked::Nothing; 4]);
        assert_eq!([Some("1"), Some(" 128 ")].map(said), [Asked::More; 2]);
        assert_eq!(said(Some("look")), Asked::Look);
        assert_eq!((count(), events_at(EVENTS_AT)), (BUILT, EVENTS_AT), "as the build has it unless it was put in");
    }

    #[test]
    fn what_comes_there_is_as_long_and_every_event_moves_as_far() {
        let word = |code: &[u8]| i32::from_le_bytes(code[code.len() - 4..].try_into().unwrap());
        for (rva, old, new) in &CHANGES {
            assert_eq!(old.len(), new.len(), "+{rva:#x}");
            if old.len() > 6 && old.len() < 9 {
                assert_eq!((word(new) - word(old), &new[..new.len() - 4]), (FURTHER as i32, &old[..old.len() - 4]), "+{rva:#x}");
            }
        }
        assert!(CHANGES.iter().enumerate().all(|(k, a)| CHANGES[..k].iter().all(|b| a.0 + a.1.len() <= b.0 || b.0 + b.1.len() <= a.0)));
        assert_eq!(CHANGES.iter().filter(|(_, old, _)| old.len() == 4).count(), 3);
        assert_eq!(PLACES_AT + BUILT as usize * 32, EVENTS_AT, "the events lie right behind the places");
        assert_eq!(PLACES_AT + MANY as usize * 32, EVENTS_AT + FURTHER);
    }

    #[repr(C, align(16))]
    struct Place(u128);

    #[test]
    fn who_waits_as_before_is_woken_when_the_turn_is_past() {
        // The way the engine passes a place on: the next number into it, and who was marked there is woken.
        let place = Box::leak(Box::new(Place(7 | 1 << 32)));
        let at = std::ptr::from_mut(place) as usize;
        let (woken, wakes) = mpsc::channel();
        let sleeper = std::thread::spawn(move || {
            // SAFETY: a place of the test's.
            unsafe { until(at, 7, 3, || wakes.recv().unwrap()) };
        });
        // SAFETY (all of it): as above.
        #[target_feature(enable = "cmpxchg16b")]
        unsafe fn pass(at: usize) -> u128 {
            unsafe {
                let mut seen = cmpxchg16b(at as *mut u128, 0, 0, SeqCst, SeqCst);
                while seen >> WAITS & 0xFF == 0 {
                    std::thread::yield_now();
                    seen = cmpxchg16b(at as *mut u128, 0, 0, SeqCst, SeqCst);
                }
                loop {
                    let now = cmpxchg16b(at as *mut u128, seen, 7 + 128, SeqCst, SeqCst);
                    if now == seen {
                        return seen;
                    }
                    seen = now;
                }
            }
        }
        let seen = unsafe { pass(at) };
        assert_eq!((seen >> WAITS & 0xFF, seen as u64 & 0xFFFF_FFFF_FFFF), (4, 7 | 1 << 32), "one more than its number, and nothing else changed");
        woken.send(()).unwrap();
        sleeper.join().unwrap();
        // One that is past already: nobody waits.
        unsafe { until(at, 7, 3, || unreachable!()) };
    }

    #[test]
    fn the_log_has_both_ways_and_who_stood() {
        let mut kinds = vec![0; KINDS];
        (kinds[1], kinds[KINDS - 1]) = (300_000_000, 100_000_000);
        let line = told(128, [100, 300], [200, 0], [400_000_000, 0], &kinds, |k| format!("job {k}")).unwrap();
        assert_eq!(
            line,
            "asynchronous compute's places (128): with 64, 100 frames: a job stood 2.00 times a frame, 4.000 ms a frame together; with 128, 300 frames: a job \
             stood 0.00 times a frame, 0.000 ms a frame together; most of it, ms a frame: job 1 0.750, others 0.250"
        );
        assert_eq!(told(64, [0, 0], [0, 0], [0, 0], &kinds, |_| String::new()), None);
    }

    /// The engine's own functions with 128 places, out of the program laid out in memory and changed as in the game: six threads, frames of 65 to 120 jobs, one of
    /// the first a long one. Only what goes to the card is ours.
    #[test]
    #[ignore = "needs the game's program (TEQUILA_TEST_PROGRAM)"]
    fn the_engine_sends_all_lists_in_order_and_nobody_stands() {
        use std::mem::transmute;
        const THREADS: usize = 6;
        const CHANNELS: usize = 4;
        const AT: u32 = 32;
        const CHANNEL: u32 = 40;
        static OUT: Mutex<Vec<u64>> = Mutex::new(Vec::new());
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateEventW(security: usize, manual: i32, set: i32, name: usize) -> usize;
            fn SetEvent(event: usize) -> i32;
            fn WaitForSingleObject(event: usize, ms: u32) -> u32;
        }
        extern "system" fn sends(_: usize, _: u32, used: u32, list: usize) {
            if used as u8 != 0 {
                OUT.lock().unwrap_or_else(PoisonError::into_inner).push(unsafe { ((list + 0x80) as *const u64).read() });
            }
        }
        #[target_feature(enable = "cmpxchg16b")]
        unsafe fn swap(place: *mut u128, old: u128, new: u128) -> u128 {
            unsafe { cmpxchg16b(place, old, new, SeqCst, SeqCst) }
        }
        let base = crate::engine::program_tests::lay_out().base;
        // SAFETY (all of it): the image is the test's own memory; the engine's functions get their arguments as they were read.
        unsafe {
            for (rva, old, _) in &CHANGES {
                assert_eq!(std::slice::from_raw_parts((base + rva) as *const u8, old.len()), *old, "+{rva:#x}");
            }
            assert!(change(base));
            BASE.store(base, Release);
            larp_loader::detour(base + PLACE, &PUSHES, &[], place as *const () as usize, &ENGINES).unwrap();
            assert_eq!(std::slice::from_raw_parts((base + WAIT) as *const u8, 7), WAIT_CODE);
            ((base + 0x679_3B20) as *mut usize).write(WaitForSingleObject as *const () as usize);
            ((base + 0x679_3B18) as *mut usize).write(SetEvent as *const () as usize);
            let mut jump = vec![0xFF, 0x25, 0, 0, 0, 0];
            jump.extend((sends as *const () as usize as u64).to_le_bytes());
            std::ptr::copy_nonoverlapping(jump.as_ptr(), (base + 0x13_3150) as *mut u8, jump.len());
        }
        let (slot, pass, resets, empty, enters, channel) = unsafe {
            (
                transmute::<usize, extern "system" fn(usize, u32) -> usize>(base + PLACE),
                transmute::<usize, extern "system" fn(usize, u32, u32)>(base + 0x4FD_FD70),
                transmute::<usize, extern "system" fn(usize)>(base + 0x55A_CD00),
                transmute::<usize, extern "system" fn(usize, u32, usize)>(base + 0x10_E170),
                [0x537_8C40, 0x4E3_9EB0].map(|at| transmute::<usize, extern "system" fn(usize, u32, usize)>(base + at)),
                transmute::<usize, extern "system" fn(usize) -> u32>(base + 0x4FD_FFD0),
            )
        };
        #[repr(C, align(64))]
        struct Object([u64; 0x280]);
        let mut object = Box::new(Object([0; 0x280]));
        for k in 0..THREADS {
            object.0[(EVENTS_AT + FURTHER) / 8 + k] = unsafe { CreateEventW(0, 0, 0, 0) } as u64;
        }
        let behind = object.0[(EVENTS_AT + FURTHER) / 8..].to_vec();
        let at = object.0.as_mut_ptr() as usize;
        let mut free = Box::new([0usize; 2 * CHANNELS + 4]);
        let mut counts = [0u32; CHANNELS];
        let mut seed = 521_288_629u64;
        let mut dice = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as usize % below
        };
        let mut stood = [0; 2];
        for round in 0..1_500 {
            let jobs = 65 + dice(56);
            let used: Vec<bool> = (0..jobs).map(|_| dice(3) == 0).collect();
            let spans: Vec<_> = (0..12)
                .map(|_| {
                    let from = dice(jobs);
                    (from, from + dice(jobs - from))
                })
                .collect();
            // Two go far ahead of their turn, the rest is mixed by eights; the third one is long. (No job goes far back: six threads could all stand for it
            // before anybody takes it, with 64 places in the engine as built just the same.)
            let mut order: Vec<usize> = (0..jobs).collect();
            order.chunks_mut(8).for_each(|eight| (0..eight.len()).for_each(|k| eight.swap(k, dice(eight.len()))));
            for _ in 0..2 {
                let late = order.remove(jobs - 1 - dice(30));
                order.insert(0, late);
            }
            for before in [true, false] {
                AS_BEFORE.store(before, SeqCst);
                let node = |k: usize| free.as_ptr() as usize + k * 16;
                let ring: Vec<usize> = (0..CHANNELS)
                    .flat_map(|k| [node(k + 1), if k == 0 { node(CHANNELS) } else { node(k - 1) }])
                    .chain([node(0), node(CHANNELS - 1), node(CHANNELS + 1), node(CHANNELS + 1)])
                    .collect();
                free.copy_from_slice(&ring);
                counts.fill(0);
                unsafe {
                    (at as *mut usize).write(free.as_ptr() as usize);
                    ((at + 8) as *mut u8).write(1);
                    ((at + 12) as *mut u32).write(CHANNELS as u32);
                    ((at + 16) as *mut usize).write(counts.as_mut_ptr() as usize);
                }
                resets(at);
                OUT.lock().unwrap_or_else(PoisonError::into_inner).clear();
                let mut lists: Vec<[u64; 32]> = (0..jobs as u64).map(|k| std::array::from_fn(|w| if w == 16 { k } else { 0 })).collect();
                let mut entries = vec![[!0u64; 16]; spans.len()];
                entries.iter_mut().for_each(|e| (e[7], e[8]) = (0, 0));
                let (lists_at, entries_at) = (lists.as_mut_ptr() as usize, entries.as_mut_ptr() as usize);
                let (taken, gate) = (AtomicUsize::new(0), Barrier::new(THREADS));
                std::thread::scope(|s| {
                    for me in 0..THREADS {
                        let (gate, taken, order, spans, used) = (&gate, &taken, &order, &spans, &used);
                        s.spawn(move || {
                            ME.set(Some(me));
                            gate.wait();
                            while let Some(&job) = order.get(taken.fetch_add(1, SeqCst)) {
                                if job == 2 && round % 8 == 0 {
                                    std::thread::sleep(std::time::Duration::from_millis(1));
                                }
                                let number = job as u32;
                                for (e, span) in spans.iter().enumerate() {
                                    for (k, of_job) in [span.0, span.1].into_iter().enumerate() {
                                        if of_job == job {
                                            enters[k](at, number, entries_at + e * 128);
                                        }
                                    }
                                }
                                let list = lists_at + job * 256;
                                if !used[job] {
                                    empty(at, number, list);
                                    continue;
                                }
                                // The last part of title+0x10E250.
                                unsafe {
                                    let slot = slot(at, number) as *mut u128;
                                    let mut seen = swap(slot, 0, 0);
                                    loop {
                                        if (seen >> AT) as u8 != 0 {
                                            ((list + 0x30) as *mut u64).write(0);
                                            let one = match (seen >> CHANNEL) as u32 & 0xFF {
                                                0xFF => channel(at) & 0xFF,
                                                one => one,
                                            };
                                            sends(at, one, 1, list);
                                            pass(at, number, one);
                                            break;
                                        }
                                        ((list + 0x30) as *mut u64).write((seen >> 64) as u64);
                                        let now = swap(slot, seen, seen as u64 as u128 | 2 << AT | (list as u128) << 64);
                                        if now == seen {
                                            break;
                                        }
                                        seen = now;
                                    }
                                }
                            }
                        });
                    }
                });
                let wanted: Vec<u64> = (0..jobs as u64).filter(|k| used[*k as usize]).collect();
                assert_eq!(*OUT.lock().unwrap_or_else(PoisonError::into_inner), wanted, "round {round}, as before: {before}");
                let place = |k: usize| unsafe { ((at + PLACES_AT + k * 32) as *const u64).read() };
                assert_eq!((place(jobs) as u32, (place(jobs) >> AT) as u8), (jobs as u32, 1), "the turn is behind the last job");
                assert!((0..jobs).all(|k| place(k) as u32 == k as u32 + MANY && (place(k) >> AT) as u8 == 0));
                assert!((0..CHANNELS).all(|k| free[2 * k] != 0), "the ring of channels is whole");
                let way = usize::from(!before);
                stood[way] += COUNTS.stood[way].swap(0, SeqCst);
            }
        }
        assert_eq!(object.0[(EVENTS_AT + FURTHER) / 8..], behind, "nothing was written behind the places");
        assert_eq!(stood[1], 0, "with 128 places nobody stands");
        assert!(stood[0] > 1_000, "with 64 they do: {stood:?}");
        println!("stood, 1,500 frames each: with 64 places {} times, with 128 {}", stood[0], stood[1]);
    }
}
