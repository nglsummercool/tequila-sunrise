//! Where in the next frame's work the engine's own picture is shown, when generated pictures are made on the engine's own queue.
//!
//! A clock cannot say when: what is presented on a queue is shown once the card has come to it, and a card that is the limit has a frame or two of work
//! before it. By the clock both pictures of a frame lie one behind the other in the queue and come to the screen as a pair. So the engine's own goes in
//! between two submissions of the next frame, at the one that the card came to half way through the last: then the card itself is what paces them.
//!
//! [`marks`]: a frame's generated picture is on the queue, behind the submission of this number. [`sent`]: the engine's queue got another one. [`landed`]:
//! the card came to one.
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// After so long the engine's own is shown wherever the next frame is: one that loads or stands still has nothing behind which it could be.
const LATEST: Duration = Duration::from_millis(50);
/// Of a frame's submissions, and of two frames, no more than this is kept.
const KEPT: usize = 4096;

#[derive(Default)]
pub(super) struct Place {
    /// When the card came to each, in microseconds.
    came: VecDeque<(u64, i64)>,
    /// The submissions behind which the last frames' pictures were.
    marks: VecDeque<u64>,
    /// So many submissions behind it is half way.
    half: Option<u64>,
    last: u64,
    /// The engine's own is shown once this one is on the queue.
    due: Option<u64>,
    marked: Option<Instant>,
    /// Shown so late that the next frame was there already, and frames in all.
    missed: u64,
    all: u64,
}

impl Place {
    /// `follows`: the frame before had one as well, else there may be more than a frame between the two. False: nobody knows yet where half way is.
    pub(super) fn marks(&mut self, follows: bool) -> bool {
        let number = self.last;
        if !follows {
            self.marks.clear();
        }
        self.marks.push_back(number);
        if self.marks.len() > 8 {
            self.marks.pop_front();
        }
        self.due = self.half.map(|half| number + half);
        self.marked = Some(Instant::now());
        self.all += u64::from(self.due.is_some());
        self.due.is_some()
    }

    /// True: with this one it is time.
    pub(super) fn sent(&mut self, number: u64) -> bool {
        let was = self.is_due();
        self.last = self.last.max(number);
        !was && self.is_due()
    }

    fn is_due(&self) -> bool {
        self.due.is_some_and(|due| due <= self.last)
    }

    pub(super) fn landed(&mut self, number: u64, at: i64) {
        if self.marks.is_empty() {
            return;
        }
        if self.came.len() == KEPT {
            self.came.pop_front();
        }
        self.came.push_back((number, at));
        // (The frame between two marks is through.)
        while let (Some(&from), Some(&to)) = (self.marks.front(), self.marks.get(1)) {
            if to > number {
                return;
            }
            self.marks.pop_front();
            let when = |n: u64| self.came.iter().find(|c| c.0 >= n).map(|c| c.1);
            if let (Some(begins), Some(ends)) = (when(from), when(to)) {
                let middle = begins + (ends - begins) / 2;
                let of_frame = || self.came.iter().filter(|c| c.0 > from && c.0 < to);
                if let Some(nearest) = of_frame().map(|c| c.1.abs_diff(middle)).min() {
                    // (Several that were heard of at once came at the same time, as far as is known: the one in the middle of them.)
                    let same: Vec<u64> = of_frame().filter(|c| c.1.abs_diff(middle) == nearest).map(|c| c.0).collect();
                    let n = same[same.len() / 2] - from;
                    // (One frame with a hitch in it moves it by a quarter.)
                    self.half = Some(self.half.map_or(n, |half| (half * 3 + n + 2) / 4).max(1));
                }
            }
            while self.came.front().is_some_and(|c| c.0 < to) {
                self.came.pop_front();
            }
        }
    }
}

static PLACE: Mutex<Option<Place>> = Mutex::new(None);
static WAKES: Condvar = Condvar::new();

fn place() -> MutexGuard<'static, Option<Place>> {
    PLACE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// See [`Place::marks`].
pub(super) fn marks(follows: bool) -> bool {
    place().get_or_insert_default().marks(follows)
}

pub(super) fn sent(number: u64) {
    if super::screen::generates_in_line() && place().get_or_insert_default().sent(number) {
        WAKES.notify_one();
    }
}

pub(super) fn landed(number: u64, at: i64) {
    if let Some(p) = place().as_mut() {
        p.landed(number, at);
    }
}

/// The next frame came before it was time.
pub(super) fn missed(placed: bool) {
    if placed && let Some(p) = place().as_mut() {
        p.missed += 1;
    }
}

/// For the log, once there is anything to say.
pub(super) fn line() -> Option<String> {
    let p = place();
    let p = p.as_ref().filter(|p| p.all > 0)?;
    let half = p.half.unwrap_or(0);
    Some(format!("generated pictures in line: {} frames, the engine's own shown behind submission {half} of the next; {} times the next frame was there first", p.all, p.missed))
}

/// Waits until it is time for the engine's own picture, but no longer than `most`. True: it is.
pub(super) fn comes(most: Duration) -> bool {
    let not_yet = |p: &mut Option<Place>| !p.as_ref().is_some_and(Place::is_due);
    let (p, _) = WAKES.wait_timeout_while(place(), most, not_yet).unwrap_or_else(PoisonError::into_inner);
    p.as_ref().is_some_and(|p| p.is_due() || p.marked.is_none_or(|at| at.elapsed() > LATEST))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten submissions a frame, the first of them three times as long as the others: half way is behind the fourth of the ten.
    #[test]
    fn the_engines_own_goes_where_half_of_the_work_is_done() {
        let (mut p, mut at) = (Place::default(), 0i64);
        for frame in 0..6u64 {
            let first = frame * 10;
            p.sent(first + 1);
            let knows = p.marks(true);
            assert_eq!(knows, frame > 1, "frame {frame}");
            for n in first + 2..=first + 10 {
                assert_eq!(p.sent(n), knows && n == first + 1 + 4, "submission {n}");
            }
            for n in first + 1..=first + 10 {
                at += if n == first + 2 { 3000 } else { 1000 };
                p.landed(n, at);
            }
        }
        assert_eq!(p.half, Some(4));
        // (Three frames of which nothing was made, with a hitch: they say nothing.)
        for n in 61..=95 {
            at += 5000;
            p.sent(n);
            p.landed(n, at);
        }
        p.marks(false);
        p.sent(96);
        p.landed(96, at + 1000);
        assert_eq!(p.half, Some(4));
    }
}
