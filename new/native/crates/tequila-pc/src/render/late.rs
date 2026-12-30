//! tequila-sunrise: a draw whose pipeline object a job of the engine's is still making.
//!
//! The engine asks for a pipeline as it records a draw. One it never had is made by a job of its own, and until then the draw is left out: a part of
//! somebody or something is missing for a frame. (On run 48: 437 draws, up to 75 in five seconds.) Making one takes 3 ms from disk, so
//! the draw waits, but all of a frame together no longer than [`most`]; what is not there by then is left out as before.
//! `LARP_X_LATE_PIPELINE_MS=0`: nothing waits.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

/// From the first wait on, in nanoseconds.
const MOST_MS: f64 = 4.0;
/// So long after the first wait nobody begins another time of waiting: about a frame.
const APART: u64 = 12_000_000;

/// When the first of a frame began to wait. 0: nobody did yet.
static SINCE: AtomicU64 = AtomicU64::new(0);
/// Those that were waited for in vain last: perhaps nobody makes them, and each frame would wait for them again.
static IN_VAIN: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn most() -> u64 {
    static MOST: OnceLock<u64> = OnceLock::new();
    *MOST.get_or_init(|| {
        let asked = std::env::var("LARP_X_LATE_PIPELINE_MS").ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        (asked.unwrap_or(MOST_MS).clamp(0.0, 10.0) * 1e6) as u64
    })
}

pub(super) fn now() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1
}

/// Until when somebody who comes `now` may wait. `None`: this frame's time is used up.
pub(super) fn until(since: &AtomicU64, now: u64, most: u64) -> Option<u64> {
    if most == 0 {
        return None;
    }
    let mut first = since.load(Relaxed);
    loop {
        if first != 0 && now < first + most {
            return Some(first + most);
        }
        if first != 0 && now < first + APART {
            return None;
        }
        match since.compare_exchange(first, now, Relaxed, Relaxed) {
            Ok(_) => return Some(now + most),
            Err(other) => first = other,
        }
    }
}

/// Waits until `object` is `made`, if there is time for it and it was not waited for in vain before. Whether it is.
#[cold]
pub(super) fn wait(object: usize, made: impl Fn() -> bool) -> bool {
    if made() {
        return true;
    }
    if IN_VAIN.iter().any(|v| v.load(Relaxed) == object) {
        return false;
    }
    let began = now();
    let Some(until) = until(&SINCE, began, most()) else { return false };
    while now() < until {
        std::thread::yield_now();
        if made() {
            return true;
        }
    }
    let made = made();
    // (Who came when the time was nearly over did not wait for it.)
    if !made && until - began >= most() / 2 {
        IN_VAIN[NEXT.fetch_add(1, Relaxed) % IN_VAIN.len()].store(object, Relaxed);
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_waits_no_longer_than_it_may() {
        let since = AtomicU64::new(0);
        // The first begins the time, others share it, and behind it nobody waits until the next frame.
        assert_eq!(until(&since, 100, 4_000_000), Some(4_000_100));
        assert_eq!(until(&since, 3_000_000, 4_000_000), Some(4_000_100));
        assert_eq!(until(&since, 4_000_100, 4_000_000), None);
        assert_eq!(until(&since, APART + 99, 4_000_000), None);
        assert_eq!(until(&since, APART + 100, 4_000_000), Some(APART + 4_000_100));
        assert_eq!(until(&AtomicU64::new(0), 100, 0), None);
    }

    #[test]
    fn what_is_made_meanwhile_is_seen_and_what_never_is_does_not_hold_the_frame() {
        let began = Instant::now();
        assert!(wait(1, || began.elapsed().as_micros() > 500));
        let began = Instant::now();
        assert!(!wait(2, || false));
        assert!(began.elapsed().as_millis() < 200);
        // It is not waited for again, but seen when it is there.
        std::thread::sleep(std::time::Duration::from_nanos(APART));
        let began = Instant::now();
        assert!(!wait(2, || false) && began.elapsed().as_micros() < 1000);
        assert!(wait(2, || true));
    }
}
