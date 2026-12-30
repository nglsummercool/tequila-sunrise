//! Numbers for the log that every recording thread counts in thousands of times a frame (tequila-sunrise, `LARP_X_OWN_COUNTS=1`, off when missing).
//!
//! One word for all of them is one line of the processor's cache that goes from core to core with each count, and a locked instruction lets the thread
//! stand until all it wrote before has left it: descriptors and constants go to memory that is slow to take them. In run 61 the thread stood at five such
//! words in 2.5 % of the looks of a busy frame. With the switch each thread has a line of its own, which nobody else writes: no lock at all.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering, Ordering::Relaxed};

/// Threads with a line of their own. (The first line is for whoever comes after them: they count as ever.)
const LINES: usize = 64;

#[repr(align(128))]
#[derive(Default)]
struct Line(AtomicU64);

pub(crate) struct Spread {
    lines: Box<[Line]>,
    /// What [`Self::since`] said last.
    told: AtomicU64,
}

/// Whether each thread counts by itself; and whether other looks at words all threads share are saved ([`super::recorder`]'s inbox).
#[inline]
pub(crate) fn own_counts() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_OWN_COUNTS").map_or(cfg!(test), |v| v.trim() == "1"))
}

/// The line of this thread (0: that of all who have none).
#[inline]
fn mine() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    thread_local!(static MINE: Cell<usize> = const { Cell::new(usize::MAX) });
    MINE.with(|m| {
        if m.get() == usize::MAX {
            let n = NEXT.fetch_add(1, Relaxed);
            m.set(if n < LINES { n } else { 0 });
        }
        m.get()
    })
}

impl Default for Spread {
    fn default() -> Spread {
        Spread { lines: (0..LINES).map(|_| Line::default()).collect(), told: AtomicU64::new(0) }
    }
}

impl Spread {
    #[inline]
    pub(crate) fn fetch_add(&self, n: u64, _: Ordering) {
        let at = if own_counts() { mine() } else { 0 };
        let word = &self.lines[at].0;
        if at == 0 {
            word.fetch_add(n, Relaxed);
        } else {
            // (Nobody else writes it.)
            word.store(word.load(Relaxed).wrapping_add(n), Relaxed);
        }
    }

    pub(crate) fn load(&self, _: Ordering) -> u64 {
        self.lines.iter().fold(0, |all, l| all.wrapping_add(l.0.load(Relaxed)))
    }

    /// What was counted since this was last asked. (One thread asks.)
    pub(crate) fn since(&self) -> u64 {
        let now = self.load(Relaxed);
        now.wrapping_sub(self.told.swap(now, Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_lost_however_many_threads_count() {
        const ONE: u64 = 1 << 40;
        let s = Spread::default();
        for round in 1..=3 {
            // (More threads than there are lines.)
            std::thread::scope(|all| {
                for _ in 0..40 {
                    all.spawn(|| (0..5000).for_each(|_| s.fetch_add(ONE + 7, Relaxed)));
                }
            });
            assert_eq!(s.load(Relaxed), (ONE + 7).wrapping_mul(200_000 * round));
            assert_eq!(s.since(), (ONE + 7).wrapping_mul(200_000));
        }
        assert_eq!(s.since(), 0);
    }
}
