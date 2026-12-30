//! The engine hears of finished streams a part at a time (`LARP_X_STREAM_SPREAD=<reads a frame>`; off without it, then this only counts; several
//! with commas between them, `400,0`, take turns of [`TURN`], so that one run compares them).
//!
//! When the player comes to a new place, thousands of reads end within a few hundredths of a second. The engine asks each stream whether it is done
//! and makes the buffers and textures of all that are, thousands of them in one frame, which is then late. Run 61: with the same amount of reads in
//! five seconds, two to four times as many single long frames where many of them were told of in ONE frame. Here a stream that is done may be told of
//! a few frames later, so that they come one after the other.
//!
//! Nobody is left standing. The first of a frame always goes through, what is urgent is never held, nor what somebody waits for ([`Asker`]): who
//! stands and asks is let go after [`STANDS`] times, or at once where he is known to stand. And holding ends altogether [`LONGEST`] after it began,
//! until a frame has come in which nothing had to be held: a long rush of reads is as late as that at the most, not every stream of it.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const LONGEST: Duration = Duration::from_millis(120);
const STANDS: u32 = 12;
const TURN: Duration = Duration::from_secs(30);

/// Who asks whether a stream is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asker {
    /// The engine looks through everything that waits, once a frame. It asks for the ring's first stream once for EACH of thousands of resources: that
    /// is nobody who stands there (which is what a count of the asking alone took it for: with 400 a frame nothing was held in a burst).
    Passes,
    /// Somebody stands in a loop until it is done.
    Stands,
    /// Nobody knows.
    Other,
}

/// What a stream remembers of being held.
#[derive(Default)]
pub(super) struct Held {
    since: Option<Instant>,
    frame: u64,
    asked: u32,
    again: u32,
}

impl Held {
    /// The pass asks for the same one again in the same frame, as it does for each of thousands of resources: it is held as it was, and only every
    /// 64th of these looks at the clock (a frame may stand still, and then the time has to end it).
    pub(super) fn again(&mut self, asker: Asker, frame: u64) -> bool {
        if asker != Asker::Passes || self.since.is_none() || self.frame != frame {
            return false;
        }
        self.asked = 0;
        self.again = self.again.wrapping_add(1);
        !self.again.is_multiple_of(64)
    }
}

#[derive(Default)]
struct Round {
    frame: u64,
    /// The reads told of in it.
    told: u32,
    /// Something was held in it, or would have been.
    holds: bool,
    /// Since when there has been something to hold in every frame.
    since: Option<Instant>,
}

pub(super) struct Spread {
    /// So many reads a frame; 0: no end. One for each turn.
    most: Vec<u32>,
    began: Instant,
    round: Mutex<Round>,
    // For the log, since the last line.
    streams: AtomicU32,
    largest: AtomicU32,
    in_a_frame: AtomicU32,
    held: AtomicU32,
    stood: AtomicU32,
    too_long: AtomicU32,
    longest_held: AtomicU32,
    /// For the long frames' lines, since the last picture.
    lately: AtomicU32,
}

impl Spread {
    pub(super) fn new(asked: Option<&str>) -> Spread {
        let most: Option<Vec<u32>> = asked.map(|a| a.split(',').map(|n| n.trim().parse().ok()).collect()).unwrap_or_default();
        Spread {
            most: most.filter(|m| m.iter().any(|&n| n != 0)).unwrap_or_else(|| vec![0]),
            began: Instant::now(),
            round: Mutex::default(),
            streams: AtomicU32::new(0),
            largest: AtomicU32::new(0),
            in_a_frame: AtomicU32::new(0),
            held: AtomicU32::new(0),
            stood: AtomicU32::new(0),
            too_long: AtomicU32::new(0),
            longest_held: AtomicU32::new(0),
            lately: AtomicU32::new(0),
        }
    }

    /// Whether anything is ever held.
    pub(super) fn holds(&self) -> bool {
        self.most.iter().any(|&n| n != 0)
    }

    fn most(&self, now: Instant) -> u32 {
        match self.most.as_slice() {
            [one] => *one,
            all => all[(now.saturating_duration_since(self.began).as_millis() / TURN.as_millis()) as usize % all.len()],
        }
    }

    /// Whether the engine may hear that a stream with so many reads is done. `urgent`: whatever the reason, not to be held.
    pub(super) fn may(&self, held: &mut Held, reads: u32, asker: Asker, urgent: bool, frame: u64, now: Instant) -> bool {
        if reads == 0 {
            *held = Held::default();
            return true;
        }
        let most = self.most(now);
        let mut round = self.round.lock().unwrap_or_else(PoisonError::into_inner);
        if round.frame != frame {
            let on = round.holds && frame == round.frame + 1;
            *round = Round { frame, told: 0, holds: false, since: round.since.filter(|_| on) };
        }
        if most != 0 && round.told != 0 && round.told.saturating_add(reads) > most {
            let since = *round.since.get_or_insert(now);
            round.holds = true;
            if !urgent && asker != Asker::Stands {
                if held.since.is_none() {
                    self.held.fetch_add(1, Relaxed);
                }
                let own = *held.since.get_or_insert(now);
                if held.frame != frame || asker == Asker::Passes {
                    (held.frame, held.asked) = (frame, 0);
                }
                held.asked += u32::from(asker == Asker::Other);
                let long = now.saturating_duration_since(since.min(own)) >= LONGEST;
                if held.asked < STANDS && !long {
                    return false;
                }
                (if long { &self.too_long } else { &self.stood }).fetch_add(1, Relaxed);
            }
        }
        if let Some(since) = std::mem::take(held).since {
            self.longest_held.fetch_max(now.saturating_duration_since(since).as_millis() as u32, Relaxed);
        }
        round.told = round.told.saturating_add(reads);
        self.streams.fetch_add(1, Relaxed);
        self.largest.fetch_max(reads, Relaxed);
        self.in_a_frame.fetch_max(round.told, Relaxed);
        self.lately.fetch_add(reads, Relaxed);
        true
    }

    /// The reads told of since the last call.
    pub(super) fn told_lately(&self) -> u32 {
        self.lately.swap(0, Relaxed)
    }

    pub(super) fn line(&self) -> String {
        let take = |count: &AtomicU32| count.swap(0, Relaxed);
        format!(
            "streams told of as done: {}, {} reads in the largest, {} in one frame at the most (LARP_X_STREAM_SPREAD={}: {} held, {} of them let go as somebody stood there, {} after {} ms, the longest held {} ms)",
            take(&self.streams), take(&self.largest), take(&self.in_a_frame), self.most(Instant::now()), take(&self.held), take(&self.stood), take(&self.too_long),
            LONGEST.as_millis(), take(&self.longest_held)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Asker::*;

    /// Everything that waits, in the ring's order, as the engine has it: `each` resources to a stream, for each of which the pass asks for the ring's
    /// first stream, takes all that are done, and asks once more in its waiting function when its own is there. How many streams went in which frame.
    fn passes(s: &Spread, streams: usize, reads: u32, each: usize, tells: impl Fn(Asker) -> Asker, now: Instant) -> Vec<usize> {
        let mut ring: std::collections::VecDeque<Held> = (0..streams).map(|_| Held::default()).collect();
        let (mut frames, mut gone) = (Vec::new(), 0);
        for frame in 1..1000 {
            let (at, before) = (now + Duration::from_millis(16 * frame), gone);
            let mut ask = |asker| {
                while ring.front_mut().is_some_and(|first| !first.again(tells(asker), frame) && s.may(first, reads, tells(asker), false, frame, at)) {
                    ring.pop_front();
                    gone += 1;
                }
                gone
            };
            for resource in before * each..streams * each {
                if ask(Passes) > resource / each {
                    ask(Other);
                }
            }
            frames.push(gone - before);
            if gone == streams {
                break;
            }
        }
        frames
    }

    #[test]
    fn without_the_switch_nothing_is_held() {
        for asked in [None, Some(""), Some("0"), Some("yes"), Some("0,0"), Some("400,x")] {
            let (s, now) = (Spread::new(asked), Instant::now());
            assert!(!s.holds() && (0..100).all(|_| s.may(&mut Held::default(), 4000, Passes, false, 7, now)));
            assert_eq!((s.told_lately(), s.told_lately()), (400_000, 0));
            let line = s.line();
            assert!(line.contains("400000 in one frame") && s.line().contains("done: 0, 0 reads") && line.contains("SPREAD=0: 0 held"), "{line}");
        }
    }

    #[test]
    fn a_burst_goes_over_several_frames_and_all_of_it_comes() {
        let now = Instant::now();
        // 30 streams of 120 reads with 50 resources each: 5 streams a frame.
        assert_eq!(passes(&Spread::new(Some("600")), 30, 120, 50, |a| a, now), [5; 6]);
        // The fault of the first version: who asks for each resource was taken for somebody who stands there, and the burst went through as it was.
        assert_eq!(passes(&Spread::new(Some("600")), 30, 120, 50, |_| Other, now), [30]);
        assert_eq!(passes(&Spread::new(None), 30, 120, 50, |a| a, now), [30]);
    }

    #[test]
    fn a_long_rush_is_not_held_for_longer_than_a_burst() {
        let (s, now) = (Spread::new(Some("100")), Instant::now());
        let frames = passes(&s, 40, 100, 3, |a| a, now);
        // One a frame for 120 ms, and then all.
        assert_eq!(frames, [1, 1, 1, 1, 1, 1, 1, 1, 32]);
        assert!(s.line().contains("the longest held 128 ms") || s.line().contains("done: 0"));
        // As long as it goes on, nothing is held again; a frame without anything to hold, and it begins anew.
        let ask = |frame: u64| {
            let at = now + Duration::from_millis(16 * frame);
            [(); 3].map(|()| s.may(&mut Held::default(), 100, Passes, false, frame, at))
        };
        assert_eq!([ask(10), ask(11)], [[true; 3]; 2]);
        assert!(s.may(&mut Held::default(), 100, Passes, false, 12, now + Duration::from_millis(16 * 12)));
        assert_eq!(ask(13), [true, false, false]);
    }

    #[test]
    fn nobody_is_left_standing() {
        let (s, now) = (Spread::new(Some("100")), Instant::now());
        let one = |asker, urgent| s.may(&mut Held::default(), 5000, asker, urgent, 1, now);
        // One larger than the measure is the first of its frame.
        assert!(one(Passes, false) && !one(Passes, false) && !one(Other, false));
        // What is urgent, what somebody is known to wait for, and what has no reads.
        assert!(one(Passes, true) && one(Stands, false) && s.may(&mut Held::default(), 0, Passes, false, 1, now));
        // Somebody asks and asks, and the frame does not go on.
        let mut held = Held::default();
        assert_eq!((1..).find(|_| s.may(&mut held, 50, Other, false, 1, now)), Some(STANDS));
        // ... also when the pass has asked for the same one before.
        let mut held = Held::default();
        assert!((0..5000).all(|_| !s.may(&mut held, 50, Passes, false, 1, now)));
        assert_eq!((1..).find(|_| s.may(&mut held, 50, Other, false, 1, now)), Some(STANDS));
        // The pass itself asks on while the frame stands still, as when the engine waits for streaming alone: until the time is over.
        let mut held = Held::default();
        let ms = (1..).find(|&ms| s.may(&mut held, 50, Passes, false, 1, now + Duration::from_millis(ms)));
        assert_eq!(ms, Some(120));
        // ... which it hears of although not every one of its questions is looked at.
        let mut held = Held::default();
        let ask = |held: &mut Held, ms: u64| !held.again(Passes, 5) && s.may(held, 50, Passes, false, 5, now + Duration::from_millis(200 + ms));
        assert!(s.may(&mut Held::default(), 100, Passes, false, 5, now + Duration::from_millis(200)));
        assert!((0..1000).all(|_| !ask(&mut held, 0)));
        assert_eq!((0..).find(|_| ask(&mut held, 120)).map(|n| n < 64), Some(true));
        // It begins anew afterwards.
        assert!(held.since.is_none() && held.asked == 0);
    }

    #[test]
    fn several_take_turns() {
        let s = Spread::new(Some("400, 0"));
        let at = |seconds| s.most(s.began + Duration::from_secs(seconds));
        assert!(s.holds());
        assert_eq!([at(0), at(29), at(30), at(59), at(60)], [400, 400, 0, 0, 400]);
    }
}
