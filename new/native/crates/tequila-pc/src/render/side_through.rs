//! tequila-sunrise: the engine's wait at the end of frame N is for the graphics queue's word of N-1. Lists on its four compute queues that no graphics list
//! waits for are not covered by that word, and with three turns the place written next is the one of N-2. So what was begun before the end of N-2 is
//! looked for behind that wait, on every queue, and waited for if it is still there: as a rule nothing is, and it costs one look.
//! `LARP_PC_RENDER_SIDE_THROUGH`: `0` = off, `count` = looks and counts, waits for nothing.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Ends of frames looked back: N, N-1, N-2.
const BACK: usize = 3;
/// The longest a frame waits here. (A list that is recorded for longer than that is no reason to hold the game.)
const MOST: Duration = Duration::from_millis(3);
const STEP: Duration = Duration::from_micros(50);
/// Behind a wait in vain it only counts for so many frames.
const PAUSE: u64 = 100;
/// Where more than one frame in so many has some, it is how the game runs and no accident: then it only counts, too.
const RARE: u64 = 20;

static ENDS: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
static LOOKS: AtomicU64 = AtomicU64::new(0);
static LATE: AtomicU64 = AtomicU64::new(0);
static VAIN: AtomicU64 = AtomicU64::new(0);
static AGAIN: AtomicU64 = AtomicU64::new(0);
static MICROS: AtomicU64 = AtomicU64::new(0);
static LONGEST: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Off,
    Counts,
    Waits,
}

fn way() -> Way {
    static WAY: OnceLock<Way> = OnceLock::new();
    *WAY.get_or_init(|| match std::env::var("LARP_PC_RENDER_SIDE_THROUGH").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => Way::Off,
        "count" => Way::Counts,
        _ => Way::Waits,
    })
}

/// A frame ends now.
pub(super) fn ends() {
    let mut ends = ENDS.lock().unwrap_or_else(|e| e.into_inner());
    ends.push_back(Instant::now());
    while ends.len() > BACK {
        ends.pop_front();
    }
}

/// The engine's wait at the end of a frame is over.
pub(super) fn waited(through: impl Fn(Instant) -> bool) {
    let way = way();
    if way == Way::Off {
        return;
    }
    let when = {
        let ends = ENDS.lock().unwrap_or_else(|e| e.into_inner());
        if ends.len() < BACK {
            return;
        }
        ends[0]
    };
    let look = LOOKS.fetch_add(1, Relaxed) + 1;
    if through(when) {
        return;
    }
    let late = LATE.fetch_add(1, Relaxed) + 1;
    if way == Way::Counts || look < AGAIN.load(Relaxed) || look > 200 && late * RARE > look {
        return;
    }
    let began = Instant::now();
    let there = loop {
        std::thread::sleep(STEP);
        if through(when) {
            break true;
        }
        if began.elapsed() >= MOST {
            break false;
        }
    };
    let took = began.elapsed().as_micros() as u64;
    MICROS.fetch_add(took, Relaxed);
    LONGEST.fetch_max(took, Relaxed);
    if !there {
        VAIN.fetch_add(1, Relaxed);
        AGAIN.store(look + PAUSE, Relaxed);
    }
}

pub(super) fn line() -> String {
    format!(
        "lists of the frame before last behind the engine's wait: {} looks, {} times some were still there, {} us waited ({} us at the most), {} in vain",
        LOOKS.load(Relaxed),
        LATE.load(Relaxed),
        MICROS.load(Relaxed),
        LONGEST.load(Relaxed),
        VAIN.load(Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_at_the_frame_before_last_and_waits_for_a_little_at_the_most() {
        let n = |of: &AtomicU64| of.load(Relaxed);
        let first = Instant::now();
        ends();
        ends();
        waited(|_| panic!("too few frames"));
        ends();
        ends();
        // (The first of four is out.)
        waited(|when| {
            assert!(when > first);
            true
        });
        assert_eq!((n(&LOOKS), n(&LATE)), (1, 0));
        // There at the third look.
        let looked = AtomicU64::new(0);
        waited(|_| looked.fetch_add(1, Relaxed) == 2);
        assert_eq!((n(&looked), n(&LATE), n(&VAIN)), (3, 1, 0));
        // Never: it goes on, and does not wait again at once.
        waited(|_| false);
        assert_eq!((n(&LATE), n(&VAIN)), (2, 1));
        looked.store(0, Relaxed);
        waited(|_| looked.fetch_add(1, Relaxed) == 9);
        assert_eq!((n(&looked), n(&LATE), n(&VAIN)), (1, 3, 1));
    }
}
