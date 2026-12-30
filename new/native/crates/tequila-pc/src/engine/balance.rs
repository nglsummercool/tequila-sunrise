//! tequila-sunrise: `LARP_X_BALANCE=1`: while the main thread is the later one, the engine's workers stand above its recording threads, as the engine has it on the console.
//!
//! [`super::placement`] turns the engine's own ranks round: whoever draws stands highest and the workers as everybody else, so that no worker pushes a recording
//! thread aside in the middle of a list. That is right while recording holds the frame up. In the shootouts of run 70 it did not: the thread that
//! draws stood 2.6 to 2.9 ms a frame for the main thread, which does next to nothing itself but waits for some 6,500 jobs of the workers. Thirteen workers,
//! six recording threads, the main thread and the one that draws share sixteen processors, so a worker that is woken, or was pushed aside in the middle of
//! a job others wait for, stands until one is free (up 10 us after the call with 2,000 draws, 30 with 10,000).
//!
//! A model of it (thirteen workers and six recorders on eight cores, 14 rounds): the tick 0.7 to 0.9 ms shorter (+-0.2), recording 1.4 to 2.4 longer. With
//! eight of the thirteen above it gained 0.05, with all on one rank 0.10. So it is all of them or none, and only while there is more than that between the two.
//!
//! Both stand one step lower than they would by the engine's own ranks, the workers at [`THREAD_PRIORITY_ABOVE_NORMAL`] and the recording threads below them: the
//! thread that draws, ours that follows the card's queues and ours that makes lists ready stay in front of all nineteen. (Review.)
//! who records a long job goes before all as before (`order.rs`, `raise`). Every
//! thread sets its own rank, a worker when it finds nothing to do and a recording thread when it takes a job. Which jobs there are and who runs them stays the engine's.
//!
//! It goes by what [`super::gap`] stands beside (`LARP_X_GAP=1`): without those two calls nothing is ever changed.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL,
};

/// By so much the main thread has to be the later one before the workers go up, and by so much it may be the earlier one before they go down again
/// (microseconds, the middle of [`OVER`] frames). Between the two lies more than the change itself moves them, or it would go to and fro.
const COMES: i64 = 2_500;
const LEAVES: i64 = -800;
const OVER: u32 = 120;
/// Frames that do not count behind a change, and what is no frame but a hitch or a load.
const SETTLES: u32 = 10;
const ODD: i64 = 20_000;

static ON: AtomicBool = AtomicBool::new(false);
/// The workers stand above the recording threads.
static ABOVE: AtomicBool = AtomicBool::new(false);
/// It is wanted, whoever's turn it is.
static WANTED: AtomicBool = AtomicBool::new(false);
/// How long the main thread waited for the thread that draws (microseconds).
static ROOM: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<State> = Mutex::new(State::NEW);
/// Threads whose rank was ever changed, and those that were left alone.
static CHANGED: AtomicU32 = AtomicU32::new(0);
static LEFT: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// The rank the calling thread gave itself last.
    static MINE: Cell<Option<i32>> = const { Cell::new(None) };
    /// It had another one than its kind has, so the engine meant something by it, and it keeps that.
    static OTHER: Cell<bool> = const { Cell::new(false) };
}

struct State {
    wanted: bool,
    /// The turn is the old way's ([`crate::render::takes_turns_as_before`]).
    before: bool,
    /// Frames since a change.
    seen: u32,
    sum: i64,
    frames: u32,
    /// For the log: frames, those with the workers above, changes, and by how much the main thread was the later one in all of them.
    said: (u32, u32, u32, i64),
}

impl State {
    const NEW: State = State { wanted: false, before: false, seen: 0, sum: 0, frames: 0, said: (0, 0, 0, 0) };

    /// Another frame, in which the main thread was the later one by so many microseconds. Whether the workers stand above from here on.
    fn one(&mut self, later: i64, before: bool) -> bool {
        if before != self.before {
            (self.before, self.seen) = (before, 0);
        }
        self.seen += 1;
        if later.abs() < ODD {
            self.said.0 += 1;
            self.said.1 += u32::from(self.wanted && !before);
            self.said.3 += later;
            // (While it is done the old way nothing is learned of the new one.)
            if self.seen > SETTLES && !before {
                self.sum += later;
                self.frames += 1;
            }
        }
        if self.frames == OVER {
            let middle = self.sum / i64::from(OVER);
            (self.sum, self.frames) = (0, 0);
            let wanted = if self.wanted { middle > LEAVES } else { middle >= COMES };
            if wanted != self.wanted {
                (self.wanted, self.seen) = (wanted, 0);
                self.said.2 += 1;
            }
        }
        self.wanted && !before
    }
}

/// On both sides of a wait. (None: nobody asked.)
pub(super) fn begins() -> Option<Instant> {
    ON.load(Relaxed).then(Instant::now)
}

/// On the main thread: the thread that draws is through with its frame.
pub(super) fn main_waited(began: Option<Instant>) {
    if let Some(began) = began {
        ROOM.store(began.elapsed().as_micros() as u64, Relaxed);
    }
}

/// On the thread that draws, once a frame: the main thread has come.
pub(super) fn main_came(began: Option<Instant>) {
    if let Some(began) = began {
        let later = began.elapsed().as_micros() as i64 - ROOM.swap(0, Relaxed) as i64;
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        ABOVE.store(state.one(later, crate::render::takes_turns_as_before("balance")), Relaxed);
        WANTED.store(state.wanted, Relaxed);
    }
}

/// The calling thread is a worker and has nothing to do.
#[inline]
pub(super) fn works() {
    if ON.load(Relaxed) {
        ranks(if ABOVE.load(Relaxed) { THREAD_PRIORITY_ABOVE_NORMAL } else { THREAD_PRIORITY_NORMAL }, THREAD_PRIORITY_NORMAL, crate::system::lowered);
    }
}

/// The calling thread records and is about to take a job.
#[inline]
pub(super) fn records() {
    if ON.load(Relaxed) {
        ranks(if ABOVE.load(Relaxed) { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_HIGHEST }, THREAD_PRIORITY_HIGHEST, || true);
    }
}

/// `first`: what it has as long as nothing was changed ([`super::placement::rank`]). Who has another one then, or was not given it by us (`ours`), is left alone for good.
fn ranks(wanted: i32, first: i32, ours: impl Fn() -> bool) {
    if MINE.get().unwrap_or(first) != wanted && !OTHER.get() {
        // SAFETY: the calling thread's own.
        if MINE.get().is_none() && (unsafe { GetThreadPriority(GetCurrentThread()) } != first || !ours()) {
            OTHER.set(true);
            LEFT.fetch_add(1, Relaxed);
            return;
        }
        if MINE.replace(Some(wanted)).is_none() {
            CHANGED.fetch_add(1, Relaxed);
        }
        // SAFETY: the calling thread's own.
        if unsafe { SetThreadPriority(GetCurrentThread(), wanted) } == 0 {
            static SAID: AtomicU32 = AtomicU32::new(0);
            if SAID.fetch_add(1, Relaxed) == 0 {
                tracing::warn!("the engine: a thread keeps the rank it has: {}", std::io::Error::last_os_error());
            }
        }
    }
}

pub(super) fn asked() -> bool {
    ON.load(Relaxed)
}

pub(super) fn wanted() -> bool {
    WANTED.load(Relaxed)
}

/// What came of it since the last line.
pub(super) fn line() -> Option<String> {
    let (frames, above, changes, later) = std::mem::take(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner).said);
    (frames != 0).then(|| {
        format!(
            "the balance of ranks: the workers stood above the recording threads in {above} of {frames} frames, {changes} changes; the main thread was the later one by {:.2} ms on average; {} threads changed their rank, {} keep theirs",
            later as f64 / 1000.0 / f64::from(frames),
            CHANGED.load(Relaxed),
            LEFT.load(Relaxed)
        )
    })
}

pub(super) fn install() {
    if !std::env::var("LARP_X_BALANCE").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    // (Where the ranks are the engine's own or have another ceiling, there is nothing to turn round.)
    let other = std::env::var("LARP_RECORD_SIDE").is_ok_and(|v| v.trim() == "0") || std::env::var_os("LARP_TITLE_PRIORITY_MAX").is_some();
    if other || super::placement::frame_threads() <= 12 {
        tracing::info!("the engine: its workers stay where they are beside the recording threads (LARP_X_BALANCE needs the usual ranks and more than twelve processors)");
        return;
    }
    ON.store(true, Relaxed);
    tracing::info!("the engine: its workers go before the recording threads while the main thread is the later one (LARP_X_BALANCE)");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(state: &mut State, later: i64, before: bool, n: u32) -> bool {
        (0..n).map(|_| state.one(later, before)).last().unwrap()
    }

    #[test]
    fn they_go_up_when_the_main_thread_is_much_the_later_one_and_stay_while_it_is_not_the_earlier_one() {
        let mut s = State::NEW;
        assert!(!frames(&mut s, COMES - 1, false, 5 * OVER + SETTLES));
        assert!(!frames(&mut s, COMES * 2, false, OVER / 2) && frames(&mut s, COMES * 2, false, 2 * OVER));
        // What the change itself does to the two (2.1 to 3.0 ms in the model) does not bring them down again.
        assert!(frames(&mut s, COMES - 3_030, false, 10 * OVER) && s.said.2 == 1);
        assert!(!frames(&mut s, LEAVES - 1, false, 3 * OVER) && s.said.2 == 2);
    }

    #[test]
    fn a_turn_of_the_old_way_takes_them_down_and_teaches_nothing() {
        let mut s = State::NEW;
        assert!(frames(&mut s, 3_000, false, 2 * OVER));
        for _ in 0..20 {
            assert!(!frames(&mut s, -5_000, true, 40));
            assert!(frames(&mut s, 1_000, false, 40));
        }
        assert_eq!((s.wanted, s.said.2), (true, 1));
    }

    #[test]
    fn a_hitch_counts_for_nothing() {
        let mut s = State::NEW;
        assert!(!frames(&mut s, 300_000, false, 10 * OVER));
        assert_eq!(s.said, (0, 0, 0, 0));
    }

    #[test]
    fn a_thread_gives_itself_a_rank_only_when_that_is_another() {
        // SAFETY: the calling thread's own.
        let rank = || unsafe { GetThreadPriority(GetCurrentThread()) };
        std::thread::spawn(move || {
            ranks(THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_NORMAL, || true);
            assert!(MINE.get().is_none());
            ranks(THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL, || true);
            assert_eq!(rank(), THREAD_PRIORITY_HIGHEST);
            ranks(THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_NORMAL, || false);
            assert_eq!((rank(), MINE.get()), (THREAD_PRIORITY_NORMAL, Some(THREAD_PRIORITY_NORMAL)));
        })
        .join()
        .unwrap();
        // One that has the usual rank by the engine's own wish keeps it.
        std::thread::spawn(move || {
            ranks(THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL, || false);
            ranks(THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL, || true);
            assert_eq!((rank(), MINE.get()), (THREAD_PRIORITY_NORMAL, None));
        })
        .join()
        .unwrap();
        // One the engine put lower stays there, whatever is wanted.
        std::thread::spawn(move || {
            use windows_sys::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL;
            // SAFETY: the calling thread's own.
            assert!(unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } != 0);
            for wanted in [THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_HIGHEST] {
                ranks(wanted, THREAD_PRIORITY_NORMAL, || true);
                assert_eq!((rank(), MINE.get()), (THREAD_PRIORITY_BELOW_NORMAL, None));
            }
        })
        .join()
        .unwrap();
    }
}
