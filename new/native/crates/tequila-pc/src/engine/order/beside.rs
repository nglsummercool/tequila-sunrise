//! Which job a recording thread may take while some of the threads have no context for asynchronous compute (`LARP_X_MORE_RECORDERS`, `threads.rs`).
//!
//! The ring holds a frame's jobs in order, and behind them one end mark for each thread, which sends the thread that takes it to sleep until the next
//! frame. A semaphore counts what is in the ring, so whoever holds the ring's lock to take something is sure of one entry. The engine's thread puts all
//! jobs and all end marks in without waiting for anybody, and starts the next batch only when every job is done and every thread sleeps.
//!
//! - A thread WITH a context takes what the engine's order (or `order.rs`) says.
//! - One WITHOUT takes the same out of the jobs that never use such a context, but none behind a short job that does and still waits ([`Uses::First`]):
//!   the engine itself hardly ever began one before that was done. Are only others left, it takes an end mark ahead of them. Is none there yet, or does
//!   a short one bar the way, it lets go of the lock and looks again: marks and jobs come from the engine's thread, which waits for nobody then, and
//!   the short one goes to a thread with a context.
//!
//! No frame can stand still. Of the jobs that are not done take the oldest. If a thread is in it, it can go on: the memory for commands is handed out in
//! the jobs' order, and a job waits for older ones only. If it is still in the ring, look at the threads with a context that keep the order (at least one
//! always does: [`most_ahead`]): each took the oldest there was, so they were only ever in jobs older than this one, all of which are done. So such a
//! thread is free and takes it. And it is not kept from the ring: once all is in, there is an end mark for each thread that does not sleep yet, so even if
//! all the others are sure of an entry and look again, there is one left for it, and a job besides.

/// What a thread does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    /// Takes the entry at this place (nought: the oldest), a job or, if the place is behind all jobs, an end mark.
    At(usize),
    /// Lets go and looks again.
    Later,
}

/// Whether a job may use a context for asynchronous compute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Uses {
    No,
    Yes,
    /// Yes, and no thread without one takes a job behind it while it waits.
    First,
}

/// For a thread without a context: `waits` says of each waiting job, the oldest first, whether it may use one; `ends`: whether an end mark stands behind
/// them; `rests`: the thread is to take no job at all. `choose` gets the places of those it may take and says which of them.
pub(super) fn pick(waits: &[Uses], ends: bool, rests: bool, choose: impl FnOnce(&[usize]) -> usize) -> Pick {
    let mut may = [0usize; super::MOST];
    let mut n = 0;
    let mut barred = false;
    if !rests {
        for (k, uses) in waits.iter().enumerate().take(super::MOST) {
            match uses {
                Uses::No => {
                    may[n] = k;
                    n += 1;
                }
                Uses::Yes => {}
                Uses::First => {
                    // (With nothing for it behind that one either it need not wait.)
                    barred = waits[k..].contains(&Uses::No);
                    break;
                }
            }
        }
    }
    if n > 0 {
        return Pick::At(may[choose(&may[..n]).min(n - 1)]);
    }
    if ends && !barred { Pick::At(waits.len()) } else { Pick::Later }
}

/// How many of so many threads may be in a job they took ahead of its turn: half, and never the last one of those the others count on.
pub(super) fn most_ahead(threads: u32) -> u32 {
    threads / 2
}

/// The same with `LARP_X_ORDER_WIDE=ahead`: one more than half, and never the last one either, which is all that the proof above needs.
pub(super) fn more_ahead(threads: u32) -> u32 {
    (threads / 2 + 1).min(threads.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::Uses::*;
    use super::*;

    #[test]
    fn it_does_not_pass_a_short_one() {
        let last = |may: &[usize]| may.len() - 1;
        assert_eq!(pick(&[No, Yes, No, First, No], true, false, last), Pick::At(2));
        assert_eq!(pick(&[Yes, First, No], true, false, last), Pick::Later, "there is work for it behind that one: it stays awake");
        assert_eq!(pick(&[Yes, First, Yes], true, false, last), Pick::At(3), "there is none");
    }

    #[test]
    fn a_thread_without_a_context_never_gets_a_job_that_uses_one() {
        let first = |_: &[usize]| 0;
        assert_eq!(pick(&[No, Yes], false, false, first), Pick::At(0));
        assert_eq!(pick(&[Yes, Yes, No, No], false, false, first), Pick::At(2));
        assert_eq!(pick(&[Yes, No, Yes, No], true, false, |may| may.iter().position(|&k| k == 3).unwrap()), Pick::At(3));
        assert_eq!(pick(&[No], false, false, |_| 99), Pick::At(0), "a choice that cannot be");
    }

    #[test]
    fn with_none_for_it_a_thread_goes_to_sleep_or_looks_again() {
        let never = |_: &[usize]| unreachable!();
        assert_eq!(pick(&[Yes, Yes], true, false, never), Pick::At(2), "the first end mark");
        assert_eq!(pick(&[Yes, Yes], false, false, never), Pick::Later);
        assert_eq!(pick(&[], true, false, never), Pick::At(0));
        assert_eq!(pick(&[], false, false, never), Pick::Later, "it cannot be, and harms nobody");
        // One that rests.
        assert_eq!(pick(&[No, First, No], true, true, never), Pick::At(3));
        assert_eq!(pick(&[No], false, true, never), Pick::Later);
    }

    #[test]
    fn somebody_always_keeps_the_order() {
        assert!((1..=8).all(|n| most_ahead(n) < n));
        assert_eq!([5, 8].map(most_ahead), [2, 4], "as it was for all threads");
        assert!((1..=8).all(|n| more_ahead(n) < n && more_ahead(n) >= most_ahead(n).min(n - 1)));
        assert_eq!([3, 4, 5].map(more_ahead), [2, 3, 3]);
    }

    struct Dice(u64);

    impl Dice {
        fn next(&mut self, below: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) % below
        }
    }

    #[derive(Clone)]
    struct Job {
        uses: Uses,
        /// Pieces of work, each of which needs a block of the memory for commands.
        pieces: u32,
        /// Older jobs it waits for before its first piece.
        after: Vec<usize>,
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Does {
        /// Before the semaphore, and behind it without an entry yet.
        Comes,
        Holds,
        Job { job: usize, left: u32, ahead: bool },
        Sleeps,
    }

    #[derive(Debug, PartialEq)]
    enum End {
        Done { steps: u32 },
        Stuck,
    }

    /// One batch, a step at a time in random turns. The entries come in while threads work already. Memory: `blocks`, which a job keeps until it is done;
    /// only the oldest job that is not done gets one beyond them. `keep`: how many threads with a context may be ahead.
    fn batch(dice: &mut Dice, jobs: &[Job], threads: usize, with: usize, blocks: u32, keep: u32) -> End {
        let mut ring: Vec<Option<usize>> = Vec::new();
        let mut to_come: std::collections::VecDeque<Option<usize>> = (0..jobs.len()).map(Some).chain((0..threads).map(|_| None)).collect();
        let mut sure = 0usize;
        let mut at = vec![Does::Comes; threads];
        let mut done = vec![false; jobs.len()];
        let mut used = vec![0u32; jobs.len()];
        let mut still = 0;
        let resting = dice.next(3);
        for steps in 0..1_000_000u32 {
            if at.iter().all(|a| *a == Does::Sleeps) {
                assert!(done.iter().all(|d| *d), "all sleep and a job is not done");
                assert!(ring.is_empty() && to_come.is_empty() && sure == 0, "each thread took exactly one end mark");
                return End::Done { steps };
            }
            if still > 4_000 {
                return End::Stuck;
            }
            still += 1;
            let who = dice.next(threads as u64 + 1) as usize;
            if who == threads {
                if let Some(entry) = to_come.pop_front() {
                    ring.push(entry);
                    sure += 1;
                    still = 0;
                }
                continue;
            }
            let has = who < with;
            let rests = match resting {
                0 => false,
                1 => true,
                _ => steps / 64 % 2 == 0,
            };
            match at[who] {
                Does::Sleeps => {}
                Does::Comes => {
                    if sure > 0 {
                        sure -= 1;
                        at[who] = Does::Holds;
                        still = 0;
                    }
                }
                Does::Holds => {
                    assert!(!ring.is_empty(), "whoever got through is sure of an entry");
                    let n = ring.iter().position(Option::is_none).unwrap_or(ring.len());
                    let ends = n < ring.len();
                    let waits: Vec<Uses> = ring[..n].iter().map(|j| jobs[j.unwrap()].uses).collect();
                    let ahead = |has: bool| at.iter().enumerate().filter(|(i, a)| (*i < with) == has && matches!(a, Does::Job { ahead: true, .. })).count() as u32;
                    // Any choice will do here: the order must hold for the worst one.
                    let (k, jumps) = if has {
                        let k = if n > 0 && ahead(true) < keep { dice.next(n as u64) as usize } else { 0 };
                        (k, k > 0)
                    } else {
                        let mut jumps = false;
                        match pick(&waits, ends, rests, |may| {
                            let k = dice.next(may.len() as u64) as usize;
                            jumps = k > 0;
                            k
                        }) {
                            Pick::At(k) => (k, jumps),
                            Pick::Later => continue,
                        }
                    };
                    still = 0;
                    at[who] = match ring.remove(k) {
                        None => Does::Sleeps,
                        Some(job) => {
                            assert!(has || jobs[job].uses == No, "a thread without a context got job {job}");
                            Does::Job { job, left: jobs[job].pieces, ahead: jumps }
                        }
                    };
                }
                Does::Job { job, left, ahead } => {
                    if left == 0 {
                        assert!(!std::mem::replace(&mut done[job], true), "done twice");
                        used[job] = 0;
                        at[who] = Does::Comes;
                        still = 0;
                        continue;
                    }
                    let oldest = done.iter().position(|d| !d) == Some(job);
                    if jobs[job].after.iter().all(|&j| done[j]) && (oldest || used.iter().sum::<u32>() < blocks) {
                        used[job] += 1;
                        at[who] = Does::Job { job, left: left - 1, ahead };
                        still = 0;
                    }
                }
            }
        }
        End::Stuck
    }

    fn some_jobs(dice: &mut Dice) -> Vec<Job> {
        let n = 1 + dice.next(60) as usize;
        let share = dice.next(101);
        (0..n)
            .map(|j| Job {
                uses: if dice.next(100) >= share { No } else if dice.next(2) == 0 { Yes } else { First },
                pieces: if dice.next(10) == 0 { 30 + dice.next(60) as u32 } else { 1 + dice.next(8) as u32 },
                after: if j > 0 && dice.next(3) == 0 { (0..1 + dice.next(3)).map(|_| dice.next(j as u64) as usize).collect() } else { Vec::new() },
            })
            .collect()
    }

    #[test]
    fn no_batch_stands_still() {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        for round in 0..6_000 {
            let jobs = some_jobs(&mut dice);
            let (threads, with) = [(5, 5), (6, 5), (7, 4), (8, 3), (7, 1), (8, 1), (6, 2)][round % 7];
            let blocks = dice.next(40) as u32;
            let end = batch(&mut dice, &jobs, threads, with, blocks, most_ahead(with as u32));
            assert!(matches!(end, End::Done { .. }), "round {round}: {threads} threads, {with} with a context, {blocks} blocks");
        }
    }

    #[test]
    fn the_test_sees_a_batch_that_stands_still() {
        // Were every thread with a context allowed ahead, all could be in jobs that wait for one nobody takes.
        let mut dice = Dice(7);
        let stuck = (0..600)
            .filter(|_| {
                let jobs = some_jobs(&mut dice);
                batch(&mut dice, &jobs, 7, 4, 3, 4) == End::Stuck
            })
            .count();
        assert!(stuck > 0, "it has to be able to fail");
    }
}
