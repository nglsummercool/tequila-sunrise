//! tequila-sunrise: large buffers go to the card's memory on a thread of ours, while the engine's goes on (`LARP_X_COPIES=1`, in turns as `copies`).
//!
//! The engine fills a dozen buffers of up to 2.6 MB in every frame, unlocks each, and at the unlock all of it went to the card's memory on the thread
//! that unlocked it: 21.6 MiB and 1.4 ms a frame (run 66). On the console the card reads the same memory, so behind the unlock nobody may write there
//! before the card is through with it, and the bytes may as well go a moment later. Whoever sends lists to the card sees to it that all of them are
//! there ([`over`], in [`super::mapper::Mapper::before`]), and takes part in what is left. So does whoever reads the card's memory ([`Space::read`]),
//! and the end of a buffer.
//!
//! Only buffers of the engine's that live as long as it does ([`known`]): their memory never goes away under a copy.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::space::Space;

/// How many and their stride: skinning (two a frame), what is drawn (three kinds), its boxes, its lists, lights, and the table of materials' numbers.
const KNOWN: [(u32, u16); 8] = [(0x28000, 0x10), (0x4000, 0x74), (0x5dc0, 0x40), (0x6000, 0x30), (0x1800, 0xb0), (0x200, 0x58c), (0x2000, 0x44), (0x34bc, 0x14)];

/// More of them (`LARP_X_COPIES_FIRST=1`, in turns as `firsts`). The first three are unlocked by the thread that draws in a frame's first phase
/// (+0x2246990: twice in +0x978220, once in +0xfefe90), and no recording job begins before that is over: 0.28 ms a frame (run 68). The others go in
/// recording jobs: the sister of the first, and the instances of the structures for rays. All are written and unlocked by one function on one thread, and
/// are the engine's for good or go through [`super::buffers::Buffers::released`], which waits.
const FIRST: [(u32, u16); 6] = [(0x87000, 4), (0x2000, 0x28), (0x10cc, 0x54), (0xf000, 4), (0x8000, 0x40), (0xc00, 0x40)];

/// Which of ours a buffer is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Known,
    First,
}

impl Kind {
    /// What it takes turns as.
    pub(super) fn name(self) -> &'static str {
        match self {
            Kind::Known => "copies",
            Kind::First => "firsts",
        }
    }
}

/// One of the engine's lasting buffers that only its processor writes and only the card reads, if somebody asked for its kind.
pub(super) fn kind(count: u32, stride: u16) -> Option<Kind> {
    of(count, stride, asked(), first_asked())
}

fn of(count: u32, stride: u16, known: bool, first: bool) -> Option<Kind> {
    let it = (count, stride & 0xfff);
    if known && KNOWN.contains(&it) {
        Some(Kind::Known)
    } else if first && FIRST.contains(&it) {
        Some(Kind::First)
    } else {
        None
    }
}

/// `LARP_X_COPIES_FIRST=1`.
pub(super) fn first_asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("LARP_X_COPIES_FIRST").is_ok_and(|v| v.trim() == "1") || cfg!(test))
}

/// One of [`FIRST`] went, with so many bytes.
pub(super) fn first_went(len: u64) {
    FIRSTS.fetch_add(1, Relaxed);
    FIRSTS_BYTES.fetch_add(len, Relaxed);
}

/// `LARP_X_COPIES=1`.
pub(super) fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("LARP_X_COPIES").is_ok_and(|v| v.trim() == "1") || cfg!(test))
}

struct Job {
    space: Arc<Space>,
    address: u64,
    from: usize,
    len: u64,
}

struct Jobs {
    waiting: VecDeque<Job>,
    /// Address and length of those somebody copies now.
    under_way: Vec<(u64, u64)>,
    /// The thread waits to be called.
    asleep: bool,
    /// It is there (`Some(false)`: it cannot be).
    there: Option<bool>,
}

static JOBS: Mutex<Jobs> = Mutex::new(Jobs { waiting: VecDeque::new(), under_way: Vec::new(), asleep: false, there: None });
static CALLED: Condvar = Condvar::new();
/// Those that wait and those under way.
static OPEN: AtomicUsize = AtomicUsize::new(0);

static GIVEN: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
/// Those of [`FIRST`] among them.
static FIRSTS: AtomicU64 = AtomicU64::new(0);
static FIRSTS_BYTES: AtomicU64 = AtomicU64::new(0);
/// Nanoseconds of the copies on our thread, on threads that needed them, and that those stood after that.
static BESIDE: AtomicU64 = AtomicU64::new(0);
static HELPED: AtomicU64 = AtomicU64::new(0);
static STOOD: AtomicU64 = AtomicU64::new(0);

fn jobs() -> MutexGuard<'static, Jobs> {
    JOBS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The bytes at `from` are to be at `address` before the card gets its next lists. `false`: they are not, and nobody sees to it.
///
/// # Safety
/// `from` stays readable for `len` bytes until [`over`] has returned, whoever called it, and nobody writes there before the next lists have gone.
pub(super) unsafe fn give(space: &Arc<Space>, address: u64, from: usize, len: u64) -> bool {
    // (All of it has memory: else the space would have to ask for some, and whoever waits here may hold its lock.)
    if !space.backed(address, len) || space.is_shown(address) {
        return false;
    }
    let mut j = jobs();
    if !*j.there.get_or_insert_with(|| std::thread::Builder::new().name("pc-copies".into()).spawn(works).is_ok()) {
        return false;
    }
    // (The same bytes twice: the later ones have to be the last.)
    let touches = |a: u64, l: u64| a < address + len && address < a + l;
    while j.waiting.iter().any(|w| touches(w.address, w.len)) || j.under_way.iter().any(|&(a, l)| touches(a, l)) {
        drop(j);
        over();
        j = jobs();
    }
    OPEN.fetch_add(1, AcqRel);
    j.waiting.push_back(Job { space: space.clone(), address, from, len });
    let call = std::mem::take(&mut j.asleep);
    drop(j);
    if call {
        CALLED.notify_one();
    }
    GIVEN.fetch_add(1, Relaxed);
    BYTES.fetch_add(len, Relaxed);
    true
}

/// A copy under way. It is over when this goes, however that comes about: somebody may wait for it.
struct UnderWay(u64, u64);

impl Drop for UnderWay {
    fn drop(&mut self) {
        let mut j = jobs();
        if let Some(n) = j.under_way.iter().position(|&a| a == (self.0, self.1)) {
            j.under_way.swap_remove(n);
        }
        drop(j);
        OPEN.fetch_sub(1, AcqRel);
    }
}

/// Copies the one that has waited longest. `false`: there is none.
fn one(mut j: MutexGuard<'_, Jobs>, time: &AtomicU64) -> bool {
    let Some(job) = j.waiting.pop_front() else { return false };
    j.under_way.push((job.address, job.len));
    drop(j);
    let under_way = UnderWay(job.address, job.len);
    let began = Instant::now();
    // SAFETY: whoever gave it says so ([`give`]).
    let done = unsafe { job.space.write(job.address, job.from as *const u8, job.len) };
    // (Memory of the card's is written combined: it goes out before anybody is told.)
    // SAFETY: every processor of this kind has it.
    unsafe { std::arch::x86_64::_mm_sfence() };
    time.fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
    drop(job);
    drop(under_way);
    if let Err(why) = done {
        tracing::warn!("PC renderer: a copy to the card's memory: {why}");
    }
    true
}

fn works() {
    loop {
        let mut j = jobs();
        while j.waiting.is_empty() {
            j.asleep = true;
            j = CALLED.wait(j).unwrap_or_else(|e| e.into_inner());
        }
        one(j, &BESIDE);
    }
}

/// When this returns all that was given before is in the card's memory.
#[inline]
pub(super) fn over() {
    if OPEN.load(Acquire) != 0 {
        finish();
    }
}

/// The same for what lies in these bytes only: who reads some numbers need not wait for large lists that have nothing to do with them.
#[inline]
pub(super) fn over_for(address: u64, len: u64) {
    if OPEN.load(Acquire) != 0 {
        finish_for(address, len);
    }
}

#[cold]
fn finish_for(address: u64, len: u64) {
    let touches = |a: u64, l: u64| a < address + len && address < a + l;
    let j = jobs();
    let any = j.waiting.iter().any(|w| touches(w.address, w.len)) || j.under_way.iter().any(|&(a, l)| touches(a, l));
    drop(j);
    if any {
        finish();
    }
}

#[cold]
fn finish() {
    while one(jobs(), &HELPED) {}
    let began = Instant::now();
    while OPEN.load(Acquire) != 0 {
        // (Somebody is at the last of them, for 0.2 ms at the most. One that came in the meantime is done here: nobody else may be there to do it.)
        if began.elapsed() < Duration::from_micros(300) {
            std::hint::spin_loop()
        } else if !one(jobs(), &HELPED) {
            std::thread::yield_now()
        }
    }
    STOOD.fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}

pub(super) fn line() -> String {
    let n = |v: &AtomicU64| v.load(Relaxed);
    if n(&GIVEN) == 0 {
        return String::new();
    }
    let ms = |v: &AtomicU64| n(v) as f64 / 1e6;
    let first = if n(&FIRSTS) == 0 { String::new() } else { format!(" ({} of the frame's beginning and the rays' instances, {} MiB)", n(&FIRSTS), n(&FIRSTS_BYTES) >> 20) };
    format!(
        "; {} large ones with {} MiB{first} went beside the engine's threads: {:.1} ms there, {:.1} ms on threads that needed them, which stood {:.1} ms more",
        n(&GIVEN),
        n(&BYTES) >> 20,
        ms(&BESIDE),
        ms(&HELPED),
        ms(&STOOD)
    )
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::Gpu;
    use super::*;

    #[test]
    fn a_kind_goes_beside_only_where_its_own_switch_is_set() {
        // (Bits above the twelve of the stride are not part of it.)
        assert_eq!([(0x4000, 0x74), (0x4000, 0xf074), (0x87000, 4), (0x2000, 0x28), (0x2000, 0x44), (0x10cc, 0x54)].map(|(c, s)| of(c, s, true, true)), {
            use Kind::*;
            [Some(Known), Some(Known), Some(First), Some(First), Some(Known), Some(First)]
        });
        for (count, stride) in KNOWN {
            assert_eq!([(false, true), (true, false)].map(|(k, f)| of(count, stride, k, f)), [None, Some(Kind::Known)]);
        }
        for (count, stride) in FIRST {
            assert_eq!([(false, true), (true, false), (false, false)].map(|(k, f)| of(count, stride, k, f)), [Some(Kind::First), None, None]);
            assert!(!KNOWN.contains(&(count, stride)));
        }
        // The sizes the census of run 68 has.
        assert_eq!(FIRST.map(|(c, s)| c * u32::from(s)), [2_211_840, 327_680, 361_200, 245_760, 2_097_152, 196_608]);
        assert_eq!([(0x87000, 8), (0x86fff, 4), (4, 0), (0x1b40, 0xa4)].map(|(c, s)| of(c, s, true, true)), [None; 4]);
        assert_eq!([Kind::Known, Kind::First].map(Kind::name), ["copies", "firsts"]);
    }

    #[test]
    fn large_buffers_are_there_when_all_is_over_and_the_last_word_counts() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("the space"));
        const LEN: usize = 0x280000;
        // Four of them beside each other, as the engine's lie: they begin in the middle of 64 KiB.
        let first = 0x3_0000_2100u64;
        let at = |n: u64| first + n * LEN as u64;
        (0..4).for_each(|n| assert!(space.hold(at(n), LEN as u64).is_ok()));
        let mut here: Vec<Vec<u32>> = (0..4).map(|_| vec![0; LEN / 4]).collect();
        let is = |n: u64, word: u32| {
            let mut there = vec![0u32; LEN / 4];
            // SAFETY: as long as what is read.
            assert!(unsafe { space.read(at(n), there.as_mut_ptr().cast(), LEN as u64) });
            there.iter().enumerate().all(|(i, &w)| w == word.wrapping_add(i as u32))
        };
        for round in 0..40u32 {
            for n in 0..4u64 {
                here[n as usize].iter_mut().enumerate().for_each(|(i, w)| *w = (round * 1000 + n as u32).wrapping_add(i as u32));
                // SAFETY: it lives to the end of the test, and is written again only when all is over.
                assert!(unsafe { give(&space, at(n), here[n as usize].as_ptr() as usize, LEN as u64) });
            }
            if round % 4 == 3 {
                // Once more right away: the first copy may have had either, the second has this.
                over();
                here[1].iter_mut().for_each(|w| *w = w.wrapping_add(7));
                // SAFETY: as above.
                assert!(unsafe { give(&space, at(1), here[1].as_ptr() as usize, LEN as u64) && give(&space, at(1), here[1].as_ptr() as usize, LEN as u64) });
            }
            over();
            {
                let j = jobs();
                assert_eq!((j.waiting.len(), j.under_way.len()), (0, 0));
            }
            let extra = if round % 4 == 3 { 7 } else { 0 };
            assert!((0..4u64).all(|n| is(n, round * 1000 + n as u32 + if n == 1 { extra } else { 0 })), "round {round}");
        }
        // The card finds them behind the wait of its queue, without anybody else's.
        here[2].fill(5);
        // SAFETY: as above.
        assert!(unsafe { give(&space, at(2), here[2].as_ptr() as usize, LEN as u64) });
        let (from, place) = space.place(at(2) + LEN as u64 - 4).expect("a place");
        assert_eq!(u32::from_le_bytes(gpu.read_buffer(from, place, 4).try_into().unwrap()), 5);
        // Where there is no memory of the card's nobody takes it.
        // SAFETY: nothing is read.
        assert!(!unsafe { give(&space, 0x5_0000_0000, here[0].as_ptr() as usize, LEN as u64) });
        assert!(line().contains("went beside the engine's threads"), "{}", line());
        assert!(gpu.complaints().is_empty());
    }

    #[test]
    fn many_threads_may_give_and_wait() {
        let Some(gpu) = Gpu::get() else { return };
        let space = Arc::new(Space::new(&gpu.device).expect("the space"));
        const LEN: usize = 0x40000;
        std::thread::scope(|s| {
            for t in 0..6u64 {
                let space = &space;
                s.spawn(move || {
                    let at = 0x3_4000_0040 + t * 0x10_0000;
                    space.hold(at, LEN as u64).expect("memory");
                    let mut here = vec![0u32; LEN / 4];
                    for round in 1..200u32 {
                        here.fill(round * 10 + t as u32);
                        // SAFETY: written again only when all is over.
                        assert!(unsafe { give(space, at, here.as_ptr() as usize, LEN as u64) });
                        over();
                        let mut there = [0u32; 2];
                        // SAFETY: eight bytes.
                        assert!(unsafe { space.read(at + LEN as u64 - 8, there.as_mut_ptr().cast(), 8) });
                        assert_eq!(there, [round * 10 + t as u32; 2]);
                    }
                });
            }
        });
        assert!(gpu.complaints().is_empty());
    }
}
