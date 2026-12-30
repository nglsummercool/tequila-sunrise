//! The pages of the frame's memory a recording job may take, by the engine's own books: a job goes ahead of its turn only with pages of its own.
//!
//! By hand after Tequila's `command_pages.rs` (35d9c95a, recompdev, 2026-12-28, GPL-3.0-or-later), whose reading of the engine's books was compared with this title
//! word by word. Different here: how much is lent, and what stays in the pool.
//!
//! The engine hands the pages out in the order of the frame's jobs. Of the jobs that are not done each of the oldest, as many as there are recording
//! threads, has some kept for it; all others only get what is in a small pool. By the engine's own sum (+0x7d1550, 212 pages) that is 44, 35, 28, 23, 19
//! and 17 pages with six threads, and 46 in the pool. A job that has taken more than half of the largest share ends its list at the next draw, and waits there for its
//! turn. So a job with one page more than that half waits nowhere else before its turn.
//!
//! A job that is taken ahead of its turn has no share. With the pool empty it stands still in the middle of the function that wanted a page, with
//! whatever locks its callers hold, until all jobs before it are done. Should one of those want such a lock, neither goes on, and after 30 seconds the
//! engine's watchdog ends the game. So it gets what it needs before it begins ([`Pages::lend`]), out of the pool and booked as the engine books what a
//! job takes from there; is there not enough, it is not taken ahead. What it did not need goes back ([`Pages::give_back`]).
//!
//! What it needs: Tequila lends each that half and one, 23 here. The pool has two such loans and not a third one, which `LARP_X_ORDER_WIDE` would take. In no look at a
//! recording thread in runs 66 to 68 did one wait for a page, so they take far fewer. So a kind of job that was recorded [`KNOWN`] times is lent the most it ever had
//! where a list or the job ended and [`SPARE`] more, never more than Tequila's amount, and an unknown one that amount. And so much always stays in the pool as the
//! jobs of all recording threads could want beyond their shares ([`Pages::kept`]): whoever went ahead is the oldest later on, and those in turn have the last shares. Should a job want more than ever before, it takes it from the pool as it did until now.
//!
//! `LARP_X_ORDER_PAGES`: `1` that, `full` Tequila's amount for all, `0` none of it. Missing: `1` where `LARP_X_ORDER_WIDE` is asked for, else `0`.
use std::cell::Cell;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering::*};

use super::super::image;

/// How many pages are in the pool, and behind it the shares, the largest first.
const POOL: usize = 0x9C3_D7EC;
/// Where the build has the shares. With a sixth recording thread they are elsewhere (`threads.rs` moves the table and turns the code to it): [`shares`].
#[cfg(test)]
const SHARES: usize = 0x9C3_D7F0;
const MOST_SHARES: usize = 12;
/// The largest share, as the function that asks whether a list is to end reads it.
const LARGEST: usize = 0x6CE_E310;
/// The frame's jobs, one behind the other, how many there are, and how many of them are not done.
const JOBS: usize = 0x9C3_BE60;
const COUNT: usize = 0x9C3_D7E0;
const LEFT: usize = 0x9C3_D7D8;
/// Pages nobody has that only a job still to be queued gets.
const LATER: usize = 0x9C3_D7D4;

/// In a job: whether it is done, how many before it are not, its pages, its number.
const DONE: usize = 0x20;
const RANK: usize = 0x24;
const PAGES: usize = 0x28;
const NUMBER: usize = 0x2C;
const JOB: usize = 0x30;

/// So often a kind must have been recorded before what it took counts, and so much more than that it is lent.
const KNOWN: u32 = 30;
const SPARE: u32 = 4;

/// The code those places were read from.
const CODE: [(usize, &[u8]); 7] = [
    // A page from the pool: `mov ecx, [pool]`, `test ecx, ecx`; then `lock add dword [rdi], 10001h`.
    (0x49ED, &[0x8B, 0x0D, 0xF9, 0x8D, 0xC3, 0x09, 0x85, 0xC9]),
    (0x4A26, &[0xF0, 0x81, 0x07, 0x01, 0x00, 0x01, 0x00]),
    // Whether a list is to end: the largest share, halved, against the pages taken.
    (0x4E8_8F77, &[0x8B, 0x05, 0x93, 0x53, 0xE6, 0x01, 0x8B, 0x12, 0xD1, 0xE8, 0x0F, 0xB6, 0xD6]),
    // The recording thread gives its context the job's pages: `lea r15, [rbx+28h]`.
    (0x43C_446C, &[0x4C, 0x8D, 0x7B, 0x28]),
    // Pages go back: `lock cmpxchg [rdx], r10d` and, behind it, `lock add [pool], r9d`.
    (0x5_7465, &[0xF0, 0x44, 0x0F, 0xB1, 0x12]),
    (0x5_7470, &[0xF0, 0x44, 0x01, 0x0D, 0x74, 0x63, 0xBE, 0x09]),
    // The end of a job goes through those behind it: the array and the count.
    (0x4DE_B5BA, &[0x48, 0x8D, 0x1D, 0x9F, 0x08, 0xE5, 0x04]),
];
/// The shares are laid out: `lea r15, [shares]`. The last four bytes say how far behind the instruction they are.
const LAYS_OUT: (usize, [u8; 3]) = (0x7D_169A, [0x4C, 0x8D, 0x3D]);

/// The first place whose code is not what this was read from.
fn differs(base: usize) -> Option<usize> {
    CODE.iter().map(|(rva, code)| (*rva, *code)).chain([(LAYS_OUT.0, &LAYS_OUT.1[..])]).find(|(rva, code)| !image::matches(base, *rva, code)).map(|(rva, _)| rva)
}

/// Where the engine lays the shares out: what its own code says now. (Until patch 8 the build's place was asked for, byte for byte. The sixth thread had moved
/// the table by then, so `LARP_X_ORDER_WIDE` was off for all of run 70, and most likely of run 69.)
fn shares(base: usize) -> Option<usize> {
    let mut far = [0; 4];
    let behind = base + LAYS_OUT.0 + LAYS_OUT.1.len();
    let at = image::read(behind, &mut far).then(|| (behind + far.len()).wrapping_add_signed(i32::from_le_bytes(far) as isize))?;
    let mut all = [0; 4 * MOST_SHARES];
    (at.is_multiple_of(4) && image::read(at, &mut all)).then_some(at)
}

/// A job's pages in one word: how many it may take, how many it has taken, and how many of the first came from the pool (eight bits each); its turn
/// (bit 25), in how many stretches it is that have to stay in one list (two bits), and who waits for one of those (four).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Books {
    may: u32,
    has: u32,
    pool: u32,
    turn: bool,
    whole: u32,
    waits: u32,
}

impl Books {
    fn of(word: u32) -> Books {
        Books { may: word & 0xFF, has: word >> 8 & 0xFF, pool: word >> 16 & 0xFF, turn: word >> 25 & 1 != 0, whole: word >> 26 & 3, waits: word >> 28 }
    }
}

/// One page more that a job may take, and one more from the pool.
const ONE: u32 = 0x1_0001;

thread_local! {
    /// The job this thread records (nought: none), and the most pages it had where a list ended: those are off its books behind that.
    static RECORDS: Cell<(usize, u32)> = const { Cell::new((0, 0)) };
}

/// This thread records the queued `job` from now on, until [`Pages::give_back`].
pub(super) fn begins(job: usize) {
    RECORDS.set((job, 0));
}

/// The engine is about to end a list on this thread and to take its pages off the job's books.
pub(super) fn list_ends() {
    let (job, most) = RECORDS.get();
    if job != 0 {
        // SAFETY: the job this thread records, which retires behind that.
        let books = Books::of(unsafe { AtomicU32::from_ptr((job + PAGES) as *mut u32) }.load(Acquire));
        RECORDS.set((job, most.max(books.has)));
    }
}

/// The engine's books, and what was seen of each kind of job: how often, and the most pages it had where a list or the job ended.
pub(super) struct Pages {
    pool: &'static AtomicU32,
    largest: &'static AtomicU32,
    shares: &'static [AtomicU32; MOST_SHARES],
    full: bool,
    seen: [AtomicU32; super::KINDS],
    took: [AtomicU32; super::KINDS],
    /// Since the last line in the log: loans, how many pages in them, how often there were not enough, the least there was in the pool.
    loans: AtomicU32,
    lent: AtomicU32,
    refused: AtomicU32,
    least: AtomicU32,
}

/// What a value of `LARP_X_ORDER_PAGES` asks for (whether all get the full amount), if the wider order was asked for or not.
pub(super) fn asked(value: Option<&str>, wide: bool) -> Option<bool> {
    match value.unwrap_or_default().trim() {
        "full" => Some(true),
        "1" => Some(false),
        "" => wide.then_some(false),
        _ => None,
    }
}

impl Pages {
    /// `None`: the program's code is not what this was read from.
    ///
    /// # Safety
    /// The exact image is mapped at `base` for good.
    pub(super) unsafe fn find(base: usize, full: bool) -> Option<Pages> {
        if let Some(rva) = differs(base) {
            tracing::warn!("recording: unexpected bytes at +{rva:#x}, where recording jobs take their pages");
            return None;
        }
        let Some(shares) = shares(base) else {
            tracing::warn!("recording: the recording jobs' shares of the pages are not where the engine's code says");
            return None;
        };
        // SAFETY: aligned variables of the engine's, which it changes with locked instructions or while no job is queued.
        let at = |rva: usize| unsafe { AtomicU32::from_ptr((base + rva) as *mut u32) };
        // SAFETY: the same, twelve in a row (+0x7d1692), and sixteen where the table was moved to (`threads.rs`, `elements`), which stays for good.
        Some(Pages::over(at(POOL), at(LARGEST), unsafe { &*(shares as *const [AtomicU32; MOST_SHARES]) }, full))
    }

    fn over(pool: &'static AtomicU32, largest: &'static AtomicU32, shares: &'static [AtomicU32; MOST_SHARES], full: bool) -> Pages {
        Pages {
            pool,
            largest,
            shares,
            full,
            seen: [const { AtomicU32::new(0) }; super::KINDS],
            took: [const { AtomicU32::new(0) }; super::KINDS],
            loans: AtomicU32::new(0),
            lent: AtomicU32::new(0),
            refused: AtomicU32::new(0),
            least: AtomicU32::new(u32::MAX),
        }
    }

    /// With so many a job waits nowhere but at a draw before its turn (nought: the shares make no sense).
    fn whole(&self) -> u32 {
        let largest = self.largest.load(Relaxed);
        if (1..=0xFF).contains(&largest) { largest / 2 + 1 } else { 0 }
    }

    /// How many a job of this kind is to have before it begins.
    fn needs(&self, kind: usize) -> u32 {
        let whole = self.whole();
        if self.full || self.seen[kind].load(Relaxed) < KNOWN { whole } else { (self.took[kind].load(Relaxed) + SPARE).min(whole) }
    }

    /// What so many threads' jobs lack at the most when each has its share.
    fn kept(&self, threads: u32) -> u32 {
        let whole = self.whole();
        self.shares.iter().take(threads as usize).map(|share| whole.saturating_sub(share.load(Relaxed))).sum()
    }

    /// The job about to be taken gets as many pages as it needs; so many `threads` record. How many it was lent, or `None`: the pool has not enough.
    ///
    /// # Safety
    /// `job` is a queued one that has not begun, under the lock of the engine's ring.
    pub(super) unsafe fn lend(&self, job: usize, kind: usize, threads: u32) -> Option<u32> {
        let needs = self.needs(kind);
        if needs == 0 {
            return None;
        }
        // SAFETY: the caller's.
        let word = unsafe { AtomicU32::from_ptr((job + PAGES) as *mut u32) };
        let books = Books::of(word.load(Acquire));
        let more = needs.saturating_sub(books.may.saturating_sub(books.has));
        if more == 0 {
            return Some(0);
        }
        let kept = self.kept(threads);
        // (An older job's end may give this one more meanwhile, but no job has more than the largest share by that.)
        let pays = |pool: u32| pool.checked_sub(more).filter(|left| *left >= kept);
        if self.largest.load(Relaxed) + books.may + more > 0xFF || self.pool.fetch_update(AcqRel, Acquire, pays).is_err() {
            self.refused.fetch_add(1, Relaxed);
            return None;
        }
        word.fetch_add(more * ONE, AcqRel);
        self.loans.fetch_add(1, Relaxed);
        self.lent.fetch_add(more, Relaxed);
        self.least.fetch_min(self.pool.load(Relaxed), Relaxed);
        Some(more)
    }

    /// The job is recorded: what it took is remembered, and if it was `lent` some, what it may still take goes back to the pool, but for one page its thread
    /// may need to end the list. (As the engine does it where a list ends. Whoever waits for the pool is woken right behind this, where the job retires.)
    ///
    /// # Safety
    /// The calling thread has just recorded `job`, which has not retired.
    pub(super) unsafe fn give_back(&self, job: usize, kind: usize, lent: bool) {
        // SAFETY: the caller's.
        let word = unsafe { AtomicU32::from_ptr((job + PAGES) as *mut u32) };
        let (of, most) = RECORDS.replace((0, 0));
        let most = if of == job { most } else { 0 };
        self.took[kind].fetch_max(Books::of(word.load(Acquire)).has.max(most), Relaxed);
        if self.seen[kind].load(Relaxed) < KNOWN {
            self.seen[kind].fetch_add(1, Relaxed);
        }
        self.least.fetch_min(self.pool.load(Relaxed), Relaxed);
        if !lent {
            return;
        }
        let spare = |word: u32| {
            let books = Books::of(word);
            books.pool.min(books.may.saturating_sub(books.has + 1))
        };
        if let Ok(before) = word.fetch_update(AcqRel, Acquire, |word| Some(word - spare(word) * ONE)) {
            self.pool.fetch_add(spare(before), AcqRel);
        }
    }

    /// For the log, since the last time. `name`: a kind's.
    pub(super) fn line(&self, name: impl Fn(usize) -> String) -> Option<String> {
        let take = |of: &AtomicU32| of.swap(0, Relaxed);
        let (loans, lent, refused, least) = (take(&self.loans), take(&self.lent), take(&self.refused), self.least.swap(u32::MAX, Relaxed));
        if least == u32::MAX {
            return None;
        }
        let mut most: Vec<_> = self.took.iter().map(|k| k.load(Relaxed)).enumerate().filter(|(_, n)| *n > 0).collect();
        most.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let most: Vec<_> = most.iter().take(6).map(|(k, n)| format!("{} {n}", name(*k))).collect();
        Some(format!(
            "recording jobs' pages ({}): {loans} jobs had {lent} lent to go ahead, {refused} times there were not enough; the least in the pool {least}; the most a \
             job had: {} (a list ends behind {})",
            if self.full { "each the full amount" } else { "as much as its kind took" },
            most.join(", "),
            self.whole().saturating_sub(1)
        ))
    }
}

/// What the recording jobs that are not done wait for, for the log of a game that stands still. None: all are done. Everything is read through the kernel.
pub(crate) fn stalled(base: usize) -> Option<String> {
    let word = |at: usize| {
        let mut word = [0; 4];
        image::read(at, &mut word).then(|| u32::from_le_bytes(word))
    };
    if differs(base).is_some() {
        return None;
    }
    told([POOL, LATER, COUNT, LEFT, LARGEST].map(|at| word(base + at)), |job, at| word(base + JOBS + job * JOB + at))
}

fn told(all: [Option<u32>; 5], job: impl Fn(usize, usize) -> Option<u32>) -> Option<String> {
    /// The ring of jobs has as many places, and the log so many words.
    const MOST: u32 = 128;
    const SAID: usize = 24;
    let [pool, later, count, left, largest] = all;
    let (pool, later, count, left, largest) = (pool?, later?, count?.min(MOST), left.filter(|n| *n > 0)?, largest?);
    let mut line = format!("recording: {left} of {count} jobs are not done; {pool} pages in the pool, {later} for later jobs, {largest} the largest share");
    let open = (0..count as usize).filter(|&k| job(k, DONE).is_some_and(|done| done & 0xFF == 0));
    for k in open.take(SAID) {
        let (rank, books) = (job(k, RANK)?, Books::of(job(k, PAGES)?));
        let _ = write!(line, "; job {} (place {rank}) has {} of {} pages, {} from the pool", job(k, NUMBER)?, books.has, books.may, books.pool);
        if books.turn {
            line.push_str(", its turn");
        }
        if books.whole != 0 {
            line.push_str(", cannot end its list");
        }
        if books.waits != 0 {
            let _ = write!(line, ", thread {} waits", books.waits - 1);
        }
    }
    Some(line)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The books of an engine with so many threads, by its own sum.
    pub(in crate::engine::order) fn pages(pool: u32, shares: &[u32], full: bool) -> Pages {
        let mut all = [const { AtomicU32::new(0) }; MOST_SHARES];
        shares.iter().zip(&mut all).for_each(|(share, at)| *at.get_mut() = *share);
        let new = |n| -> &'static AtomicU32 { Box::leak(Box::new(AtomicU32::new(n))) };
        Pages::over(new(pool), new(shares[0]), Box::leak(Box::new(all)), full)
    }

    pub(in crate::engine::order) const SIX: [u32; 6] = [44, 35, 28, 23, 19, 17];
    const FIVE: [u32; 5] = [46, 38, 32, 28, 24];

    pub(in crate::engine::order) fn pool(pages: &Pages) -> u32 {
        pages.pool.load(SeqCst)
    }

    /// So often jobs of a kind were recorded that had so many pages at their end.
    pub(in crate::engine::order) fn learnt(pages: &Pages, kind: usize, took: u32) {
        let one = job(took << 8 | took);
        // SAFETY: a job of the test's.
        (0..KNOWN).for_each(|_| unsafe { pages.give_back(at(&one), kind, false) });
    }

    fn job(word: u32) -> Box<[AtomicU32; JOB / 4]> {
        let job: Box<[AtomicU32; JOB / 4]> = Box::default();
        job[PAGES / 4].store(word, SeqCst);
        job
    }

    fn at(job: &[AtomicU32; JOB / 4]) -> usize {
        job.as_ptr() as usize
    }

    fn books(job: &[AtomicU32; JOB / 4]) -> [u32; 3] {
        let b = Books::of(job[PAGES / 4].load(SeqCst));
        [b.may, b.has, b.pool]
    }

    #[test]
    fn what_is_asked_for() {
        assert_eq!([None, Some("1"), Some("full"), Some("0")].map(|v| asked(v, false)), [None, Some(false), Some(true), None]);
        assert_eq!([None, Some(""), Some("0")].map(|v| asked(v, true)), [Some(false), Some(false), None], "on by itself with the wider order");
    }

    #[test]
    fn an_unknown_job_gets_enough_to_come_to_a_draw_where_it_can_wait() {
        // Five threads: 46 pages at the most, a list ends behind the 23rd, and 24 for the fifth job: Tequila's case, to the page.
        let p = pages(44, &FIVE, false);
        let (first, second, own) = (job(0), job(0), job(28));
        // SAFETY (all of it): jobs of the test's.
        unsafe {
            assert_eq!(p.lend(at(&first), 1, 4), Some(24));
            assert_eq!((books(&first), pool(&p)), ([24, 0, 24], 20));
            assert_eq!(p.lend(at(&second), 1, 3), None, "not a page less than that");
            assert_eq!((books(&second), pool(&p)), ([0, 0, 0], 20));
            assert_eq!(p.lend(at(&own), 1, 3), Some(0), "it has enough of its own");
            assert_eq!((books(&own), pool(&p)), ([28, 0, 0], 20));
            // It took nine; one stays for the end of its list.
            first[PAGES / 4].fetch_add(9 << 8, SeqCst);
            p.give_back(at(&first), 1, true);
            assert_eq!((books(&first), pool(&p)), ([10, 9, 10], 34));
            p.give_back(at(&first), 1, true);
            assert_eq!((books(&first), pool(&p)), ([10, 9, 10], 34));
            assert_eq!(p.lend(at(&second), 1, 4), Some(24), "and the next one can go ahead");
        }
    }

    #[test]
    fn with_six_threads_known_ones_go_ahead_and_those_in_turn_keep_what_they_may_want() {
        let p = pages(46, &SIX, false);
        assert_eq!((p.whole(), [6, 5, 4, 3].map(|n| p.kept(n))), (23, [10, 4, 0, 0]));
        [(1, 14), (78, 9), (11, 11)].iter().for_each(|&(kind, took)| learnt(&p, kind, took));
        assert_eq!([1, 78, 11, 5].map(|kind| p.needs(kind)), [18, 13, 15, 23]);
        let jobs = [job(0), job(0), job(0)];
        // SAFETY (both): jobs of the test's.
        let lend = |kind, job| unsafe { p.lend(at(job), kind, 6) };
        assert_eq!([lend(1, &jobs[0]), lend(78, &jobs[1]), lend(11, &jobs[2])], [Some(18), Some(13), None]);
        assert_eq!(pool(&p), 15, "ten of them are for those in turn");
        // The first is done and took ten: seven are back, and the third can go.
        jobs[0][PAGES / 4].fetch_add(10 << 8, SeqCst);
        unsafe { p.give_back(at(&jobs[0]), 1, true) };
        assert_eq!((pool(&p), lend(11, &jobs[2]), pool(&p)), (22, None, 22));
        jobs[1][PAGES / 4].fetch_add(1 << 8, SeqCst);
        unsafe { p.give_back(at(&jobs[1]), 78, true) };
        assert_eq!((pool(&p), lend(11, &jobs[2]), pool(&p)), (33, Some(15), 18));
        // Each the full amount: one, and what is left is kept.
        let p = pages(46, &SIX, true);
        let jobs = [job(0), job(0)];
        assert_eq!([0, 1].map(|n: usize| unsafe { p.lend(at(&jobs[n]), 1, 6) }), [Some(23), None]);
        // What the fifth and sixth of the oldest lack is never lent.
        let p = pages(28, &SIX, true);
        assert_eq!([6, 5].map(|others| unsafe { p.lend(at(&job(0)), 1, others) }), [None, Some(23)]);
    }

    #[test]
    fn a_job_that_ends_a_list_on_its_way_is_known_by_the_most_it_had() {
        let p = pages(46, &SIX, false);
        let one = job(23);
        begins(at(&one));
        // It takes 22, the engine ends the list and takes them off; two more, and it is done.
        one[PAGES / 4].fetch_add(22 << 8, SeqCst);
        list_ends();
        one[PAGES / 4].store(1, SeqCst);
        one[PAGES / 4].fetch_add(2 << 8, SeqCst);
        list_ends();
        // SAFETY: a job of the test's.
        unsafe { p.give_back(at(&one), 1, false) };
        assert_eq!((p.took[1].load(SeqCst), RECORDS.get()), (22, (0, 0)));
        // A list that ends while no job is recorded, and a job that ended none.
        list_ends();
        // SAFETY: as above.
        unsafe { p.give_back(at(&job(3 << 8 | 23)), 2, false) };
        assert_eq!(p.took[2].load(SeqCst), 3);
        learnt(&p, 1, 1);
        assert_eq!(p.needs(1), 23, "and gets the full amount from then on");
    }

    #[test]
    fn turn_waiter_and_own_share_stay_as_the_engine_has_them() {
        let p = pages(40, &FIVE, true);
        let word = 0x3200_0000 | 6 << 8 | 10;
        let one = job(word);
        // SAFETY (both): a job of the test's.
        unsafe { assert_eq!(p.lend(at(&one), 1, 4), Some(20)) };
        assert_eq!((one[PAGES / 4].load(SeqCst), pool(&p)), (word + 20 * ONE, 20));
        unsafe { p.give_back(at(&one), 1, true) };
        assert_eq!((one[PAGES / 4].load(SeqCst), pool(&p)), (word, 40), "only what came from the pool");
    }

    #[test]
    fn nothing_is_lent_while_the_shares_make_no_sense() {
        for (pool_has, largest) in [(44, 0), (44, 256), (0, 46), (23, 46)] {
            let (p, one) = (pages(pool_has, &[largest], false), job(0));
            // SAFETY: a job of the test's.
            assert_eq!(unsafe { p.lend(at(&one), 1, 0) }, None);
            assert_eq!((books(&one), pool(&p)), ([0; 3], pool_has));
        }
    }

    #[test]
    fn no_page_is_lost_or_made_whoever_else_changes_the_books() {
        for full in [false, true] {
            let p = pages(46, &SIX, full);
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        for round in 0..20_000u32 {
                            let one = job(0);
                            // SAFETY (both): a job of this thread's.
                            let Some(lent) = (unsafe { p.lend(at(&one), 1, 3) }) else { continue };
                            let taken = round % lent;
                            one[PAGES / 4].fetch_add(taken << 8, SeqCst);
                            unsafe { p.give_back(at(&one), 1, true) };
                            let [may, has, from_pool] = books(&one);
                            assert!(has == taken && may == from_pool && may == taken + 1);
                            p.pool.fetch_add(from_pool, SeqCst);
                        }
                    });
                }
            });
            assert_eq!(pool(&p), 46);
        }
    }

    #[test]
    fn the_log_says_who_waits_for_pages() {
        let jobs = [[1, 0, 0, 0], [0, 0, 0x0200_0000 | 46 << 8 | 46, 1], [0, 1, 0x4400_0000 | 3 << 16 | 3 << 8 | 3, 40]];
        let job = |k: usize, at: usize| Some(jobs[k][(at - DONE) / 4]);
        assert_eq!(
            told([Some(0), Some(7), Some(3), Some(2), Some(46)], job).unwrap(),
            "recording: 2 of 3 jobs are not done; 0 pages in the pool, 7 for later jobs, 46 the largest share; job 1 (place 0) has 46 of 46 pages, 0 from \
             the pool, its turn; job 40 (place 1) has 3 of 3 pages, 3 from the pool, cannot end its list, thread 3 waits"
        );
        assert_eq!(told([Some(44), Some(0), Some(3), Some(0), Some(46)], job), None, "all are done");
        assert_eq!((told([None; 5], job), stalled(0)), (None, None));
    }

    /// The engine's own sum of the shares, run as it is, and the places of its books in its code.
    #[test]
    #[ignore = "needs the game's program (TEQUILA_TEST_PROGRAM)"]
    fn the_program_keeps_its_books_there() {
        let base = crate::engine::program_tests::lay_out().base;
        // SAFETY: the image was laid out for good; the one function that runs here only writes its table.
        let pages = unsafe { Pages::find(base, false) }.unwrap();
        // SAFETY: as above; its arguments are how many pages there are and how many threads.
        let shares = unsafe { std::mem::transmute::<usize, extern "system" fn(u32, u32)>(base + 0x7D_1550) };
        for (threads, wanted, in_pool) in [(5, &FIVE[..], 44), (6, &SIX[..], 46)] {
            shares(212, threads);
            let table: Vec<_> = pages.shares.iter().take(threads as usize).map(|s| s.load(SeqCst)).collect();
            assert_eq!((&table[..], pool(&pages)), (wanted, in_pool), "{threads} threads");
        }
        let at = |rva: usize, back: usize| {
            let mut to = [0; 4];
            assert!(image::read(base + rva, &mut to));
            (rva + back).wrapping_add_signed(i32::from_le_bytes(to) as isize)
        };
        assert_eq!([at(0x49EF, 4), at(0x4E8_8F79, 4), at(0x5_7474, 4), at(0x4DE_B5BD, 4), at(0x7D_169D, 4)], [POOL, LARGEST, POOL, JOBS, SHARES]);
        assert_eq!([at(0x4DE_B5DC, 4), at(0x4DE_B623, 4), at(0x4DE_B629, 4)], [COUNT, LATER, LEFT]);
        // (Behind that the engine keeps the first as the largest one, +0x43c3a4a.)
        assert_eq!([at(0x43C_3A4C, 4), at(0x43C_3A52, 4)], [SHARES, LARGEST]);
        // With a sixth thread the table is moved, as here, and all of the code turned to it (`threads.rs`): the books go along.
        let hooks = larp_game::hooks::hooks(crate::title::BUILD).unwrap();
        let table = hooks.subrender.unwrap().tables.iter().find(|t| t.rva == SHARES).expect("one of those that are moved");
        let moved = larp_loader::Moved { rva: table.rva as u32, len: table.len as u32, room: 64, sites: table.sites, extra: table.extra, fields: table.fields };
        // SAFETY: the test's own image, and nothing of it runs meanwhile.
        let home = unsafe { larp_loader::move_data(base, &[moved]) }.unwrap()[0];
        assert!(home != base + SHARES && super::shares(base) == Some(home));
        // SAFETY: as above.
        let pages = unsafe { Pages::find(base, false) }.expect("a moved table is no other program");
        shares(212, 6);
        let table: Vec<_> = pages.shares.iter().take(6).map(|s| s.load(SeqCst)).collect();
        assert_eq!((&table[..], pool(&pages)), (&SIX[..], 46));
        pages.largest.store(table[0], SeqCst);
        assert_eq!((pages.whole(), pages.kept(6)), (23, 4 + 6));
        // A place nobody has, or another instruction there: nothing is lent.
        let code = (base + LAYS_OUT.0) as *mut u8;
        // SAFETY: as above; the image can be written to (`program_tests`).
        unsafe {
            let mut was = 0u32;
            windows_sys::Win32::System::Memory::VirtualProtect(code.cast(), 8, windows_sys::Win32::System::Memory::PAGE_EXECUTE_READWRITE, &mut was);
            let far = code.add(3).cast::<i32>();
            let there = far.read_unaligned();
            far.write_unaligned(there + 1);
            assert!(super::shares(base).is_none() && Pages::find(base, false).is_none());
            far.write_unaligned(there);
            assert!(Pages::find(base, false).is_some());
            code.write(0x48);
        }
        assert_eq!((differs(base), stalled(base)), (Some(LAYS_OUT.0), None));
    }
}
