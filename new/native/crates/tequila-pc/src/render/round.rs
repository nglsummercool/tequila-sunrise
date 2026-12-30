//! tequila-sunrise: the blocks of the ring of views, handed out only when the card is through with them.
//!
//! The views a draw names that do not lie beside each other are copied into a ring, and the card reads them there while it draws. A block used to go to
//! the next frame after four had ended, whatever the card had read by then, and was handed out all the same when there was none left. With everything
//! on high or ultra a frame takes 400 to 617 of the 1535 blocks: 5.6 million blocks went out too early in run 50. A list the card had not
//! drawn yet then saw another draw's views: another's bones or place, another's light, another's texture.
//!
//! Now a block is free when every list that may name it is over ([`super::recorder::Lists::through`]), which is a frame sooner as a rule. The title's
//! highest places, which it never used in any run, are lent to the ring. And where there still is none, whoever wants one waits a little.
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release, Ordering::SeqCst};
use std::time::{Duration, Instant};

/// So long all of a frame together waits for blocks at the most, in nanoseconds. (Longer, and it is handed out as it used to be.)
const MOST: u64 = 10_000_000;

pub(crate) struct Round {
    /// Blocks of ours, and those behind them that lie in the title's places.
    own: u64,
    lent: u64,
    /// The title wrote one of the places it had lent: none of them is handed out any more.
    called_back: AtomicBool,
    next: AtomicU64,
    /// Blocks before this one are free again.
    done: AtomicU64,
    /// Where the frame that goes on began. A list begun in it takes none from before ([`Round::edge`]).
    edge: AtomicU64,
    /// Where each frame ended that the card may not be through with, and when.
    ends: Mutex<VecDeque<(Instant, u64)>>,
    /// When the first of a frame began to wait ([`super::late::until`]).
    since: AtomicU64,
    /// Blocks handed out though a list may still read them.
    pub(crate) over: AtomicU64,
    /// The most of a frame, and the most that were not free at the end of one.
    pub(crate) most: AtomicU64,
    held: AtomicU64,
    /// Those that waited, and for how long: all of them, and the longest, in microseconds.
    waited: AtomicU64,
    waited_us: AtomicU64,
    longest: AtomicU64,
}

impl Round {
    pub(crate) fn new(own: u64, lent: u64) -> Round {
        let zero = || AtomicU64::new(0);
        Round {
            own,
            lent,
            called_back: AtomicBool::new(false),
            next: zero(),
            done: zero(),
            edge: zero(),
            ends: Mutex::new(VecDeque::new()),
            since: zero(),
            over: zero(),
            most: zero(),
            held: zero(),
            waited: zero(),
            waited_us: zero(),
            longest: zero(),
        }
    }

    pub(crate) fn count(&self) -> u64 {
        self.own + self.lent
    }

    /// A block nobody reads. `through`: whether the card is through with every list begun before a time.
    pub(crate) fn take(&self, through: impl Fn(Instant) -> bool) -> u64 {
        loop {
            let n = self.next.fetch_add(1, SeqCst);
            if !self.free(n) {
                self.wait(n, &through);
            }
            let block = n % self.count();
            if block < self.own || !self.called_back.load(Relaxed) {
                return block;
            }
        }
    }

    fn free(&self, n: u64) -> bool {
        n < self.done.load(Acquire) + self.count()
    }

    #[cold]
    fn wait(&self, n: u64, through: &impl Fn(Instant) -> bool) {
        self.look(through);
        if self.free(n) {
            return;
        }
        let began = Instant::now();
        self.waited.fetch_add(1, Relaxed);
        if let Some(until) = super::late::until(&self.since, super::late::now(), MOST) {
            while !self.free(n) && super::late::now() < until {
                std::thread::sleep(Duration::from_micros(100));
                self.look(through);
            }
        }
        let took = began.elapsed().as_micros() as u64;
        self.waited_us.fetch_add(took, Relaxed);
        self.longest.fetch_max(took, Relaxed);
        if !self.free(n) {
            self.over.fetch_add(1, Relaxed);
        }
    }

    /// Frees what lists named that are over.
    fn look(&self, through: &impl Fn(Instant) -> bool) {
        // (Somebody else looks already: that serves everybody.)
        let Ok(mut ends) = self.ends.try_lock() else { return };
        while let Some(&(when, end)) = ends.front() {
            if !through(when) {
                break;
            }
            self.done.fetch_max(end, Release);
            ends.pop_front();
        }
    }

    /// The engine ended a frame.
    pub(crate) fn frame(&self, through: impl Fn(Instant) -> bool) {
        {
            let mut ends = self.ends.lock().unwrap_or_else(|e| e.into_inner());
            // In this order: a list that begins behind `when` sees the new edge, so it names none of the blocks before that. One that began before is
            // waited for. (The exchange keeps the time from being taken before others can see the edge.)
            let end = self.next.load(SeqCst);
            let before = self.edge.swap(end, SeqCst);
            let when = Instant::now();
            ends.push_back((when, end));
            self.most.fetch_max(end - before, Relaxed);
        }
        self.look(&through);
        self.held.fetch_max(self.next.load(Relaxed).saturating_sub(self.done.load(Relaxed)), Relaxed);
    }

    /// A list that begins takes no block from before this, and nothing that was put into one: whoever keeps some lets go of them when it changes.
    /// (To be asked after the list was begun.)
    pub(crate) fn edge(&self) -> u64 {
        self.edge.load(SeqCst)
    }

    /// The title uses the places it lent itself.
    pub(crate) fn call_back(&self) {
        if !self.called_back.swap(true, Relaxed) {
            tracing::warn!("PC renderer: the title uses its highest places after all: the ring of views does without them");
        }
    }

    pub(crate) fn line(&self) -> String {
        let n = |v: &AtomicU64| v.load(Relaxed);
        format!(
            "ring: at most {} of {} blocks in a frame, {} too many; at most {} were not free at the end of one; {} waited, {:.1} ms in all, the longest {:.1}",
            n(&self.most),
            self.count(),
            n(&self.over),
            n(&self.held),
            n(&self.waited),
            n(&self.waited_us) as f64 / 1000.0,
            n(&self.longest) as f64 / 1000.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_block_is_free_when_its_lists_are_over() {
        let r = Round::new(3, 1);
        let never = |_: Instant| false;
        assert_eq!([(); 3].map(|()| r.take(never)), [0, 1, 2]);
        r.frame(never);
        assert_eq!((r.take(never), r.edge(), r.over.load(Relaxed)), (3, 3, 0));
        // The card is through with the first frame: its blocks go round, the fourth's stays with the frame that goes on.
        assert_eq!([(); 3].map(|()| r.take(|_| true)), [0, 1, 2]);
        assert_eq!((r.over.load(Relaxed), r.waited.load(Relaxed)), (0, 0));
    }

    #[test]
    fn whoever_finds_none_waits_until_the_card_is_through() {
        let r = Round::new(2, 0);
        assert_eq!([(); 2].map(|()| r.take(|_| false)), [0, 1]);
        r.frame(|_| false);
        let asked = Cell::new(0);
        let third = |_: Instant| asked.replace(asked.get() + 1) == 3;
        assert_eq!((r.take(third), r.over.load(Relaxed), r.waited.load(Relaxed)), (0, 0, 1));
        assert_eq!(asked.get(), 4);
    }

    /// A list that never ends does not hold everybody for good.
    #[test]
    fn nobody_waits_for_ever() {
        let r = Round::new(1, 0);
        assert_eq!(r.take(|_| false), 0);
        r.frame(|_| false);
        let began = Instant::now();
        assert_eq!((r.take(|_| false), r.over.load(Relaxed)), (0, 1));
        let took = began.elapsed();
        assert!(took >= Duration::from_nanos(MOST) && took < Duration::from_millis(500), "{took:?}");
        // The frame's time is used up.
        assert_eq!((r.take(|_| false), r.over.load(Relaxed)), (0, 2));
        assert!(began.elapsed() < took + Duration::from_millis(5));
    }

    #[test]
    fn what_was_lent_is_left_alone_when_it_is_called_back() {
        let r = Round::new(2, 2);
        assert_eq!([(); 4].map(|()| r.take(|_| true)), [0, 1, 2, 3]);
        r.frame(|_| true);
        r.call_back();
        assert_eq!([(); 3].map(|()| r.take(|_| true)), [0, 1, 0]);
    }

    /// Lists begin and end on many threads while frames end: none ever gets a block that a list names which is not over.
    #[test]
    fn no_two_lists_share_a_block() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicU32;
        const THREADS: usize = 8;
        let ring = Arc::new(Round::new(96, 32));
        let users: Arc<Vec<AtomicU32>> = Arc::new((0..ring.count()).map(|_| AtomicU32::new(0)).collect());
        let begun: Arc<Mutex<Vec<Option<Instant>>>> = Arc::new(Mutex::new(Vec::new()));
        let bad = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        std::thread::scope(|s| {
            for t in 0..THREADS {
                let (ring, users, begun, bad, stop) = (ring.clone(), users.clone(), begun.clone(), bad.clone(), stop.clone());
                s.spawn(move || {
                    let through = |when: Instant| begun.lock().unwrap().iter().flatten().all(|since| *since > when);
                    // What the recorder does: a block goes on into its next list as long as the edge stays.
                    let (mut edge, mut kept): (u64, Vec<u64>) = (u64::MAX, Vec::new());
                    // Lists the card still has, each with its blocks.
                    let mut running: VecDeque<(usize, Vec<u64>)> = VecDeque::new();
                    let mut round = t as u64;
                    while !stop.load(Relaxed) {
                        round += 1;
                        let list = {
                            let mut b = begun.lock().unwrap();
                            b.push(Some(Instant::now()));
                            b.len() - 1
                        };
                        let now = ring.edge();
                        if now != edge {
                            (edge, kept) = (now, Vec::new());
                        }
                        if kept.is_empty() || round % 3 == 0 {
                            let over = ring.over.load(Relaxed);
                            let block = ring.take(through);
                            // (One handed out too early says so.)
                            if users[block as usize].load(SeqCst) != 0 && ring.over.load(Relaxed) == over {
                                bad.fetch_add(1, Relaxed);
                            }
                            kept.push(block);
                        }
                        for &b in &kept {
                            users[b as usize].fetch_add(1, SeqCst);
                        }
                        running.push_back((list, kept.clone()));
                        while running.len() > 1 + (round % 3) as usize {
                            let (list, blocks) = running.pop_front().unwrap();
                            for b in blocks {
                                users[b as usize].fetch_sub(1, SeqCst);
                            }
                            begun.lock().unwrap()[list] = None;
                        }
                        std::thread::sleep(Duration::from_micros(50));
                    }
                    for (list, blocks) in running {
                        for b in blocks {
                            users[b as usize].fetch_sub(1, SeqCst);
                        }
                        begun.lock().unwrap()[list] = None;
                    }
                });
            }
            let through = |when: Instant| begun.lock().unwrap().iter().flatten().all(|since| *since > when);
            for _ in 0..300 {
                std::thread::sleep(Duration::from_millis(1));
                ring.frame(through);
            }
            stop.store(true, Relaxed);
        });
        assert_eq!(bad.load(Relaxed), 0, "{}", ring.line());
        assert!(ring.next.load(Relaxed) > 3 * ring.count(), "{}", ring.line());
    }
}
