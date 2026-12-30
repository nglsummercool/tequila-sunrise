//! tequila-sunrise: `LARP_X_ENDS_BESIDE=1` (off when missing): two pieces of our own work at the end of a frame go to a thread of ours. The thread that draws did
//! them while nobody records and the main thread waits for it, so every microsecond of them was one of the frame (0.2 of our 0.3 ms):
//!
//! 1. slots are looked through for one that shows a texture it does not keep ([`super::views::Views::looks_beside`]). That is a net, takes the same
//!    locks as whoever writes a slot, and other threads have always written slots beside it;
//! 2. textures and views given up some frames ago are let go of: Direct3D frees their memory, a call into the system each.
//!
//! Nothing waits for that thread. Should it ever fall behind by [`MOST`] pieces, or not be there, the caller does its piece itself as before.
use std::any::Any;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

const MOST: usize = 256;
/// Textures with so many bytes and more are let go of by the caller as before: whoever makes new ones next is to find their room (settings changed).
pub(super) const MUCH: u64 = 64 << 20;

enum Piece {
    Goes(Box<dyn Any + Send>),
    Does(Box<dyn FnOnce() + Send>),
}

/// Pieces done by the thread, and those the callers did themselves although it is on.
static DONE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

pub(super) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_ENDS_BESIDE").is_ok_and(|v| v.trim() == "1"))
}

/// Now: with the self-test `gap` in turns.
pub(crate) fn on() -> bool {
    asked() && !super::sides::before("gap")
}

fn thread(name: &str) -> Option<SyncSender<Piece>> {
    let (to, from) = sync_channel::<Piece>(MOST);
    let works = move || {
        while let Ok(piece) = from.recv() {
            // (A piece that panics takes only itself with it.)
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match piece {
                Piece::Goes(things) => drop(things),
                Piece::Does(f) => f(),
            }));
            DONE[0].fetch_add(1, Relaxed);
        }
    };
    std::thread::Builder::new().name(name.into()).spawn(works).ok().map(|_| to)
}

/// To the thread, or done here.
fn give(to: Option<&SyncSender<Piece>>, piece: Piece) {
    let back = match to {
        Some(to) => match to.try_send(piece) {
            Ok(()) => return,
            Err(TrySendError::Full(piece) | TrySendError::Disconnected(piece)) => piece,
        },
        None => piece,
    };
    DONE[1].fetch_add(1, Relaxed);
    match back {
        Piece::Goes(things) => drop(things),
        Piece::Does(f) => f(),
    }
}

fn ours() -> Option<&'static SyncSender<Piece>> {
    static THREAD: OnceLock<Option<SyncSender<Piece>>> = OnceLock::new();
    THREAD.get_or_init(|| thread("vodka ends")).as_ref()
}

/// These are let go of, beside the caller if that is asked for.
pub(crate) fn lets_go<T: Send + 'static>(things: Vec<T>) {
    if on() && !things.is_empty() {
        give(ours(), Piece::Goes(Box::new(things)));
    }
}

/// `f` runs, beside the caller if that is asked for.
pub(crate) fn does(f: impl FnOnce() + Send + 'static) {
    if on() { give(ours(), Piece::Does(Box::new(f))) } else { f() }
}

/// For tests that ask right behind a frame what is still there: all that was given so far is done.
#[cfg(test)]
pub(super) fn all_done() {
    if on() {
        let (to, from) = sync_channel::<()>(1);
        does(move || drop(to));
        let _ = from.recv();
    }
}

/// For the log.
pub(crate) fn line() -> Option<String> {
    let [beside, here] = DONE.each_ref().map(|n| n.load(Relaxed));
    on().then(|| format!("the end of a frame: {beside} pieces of ours done beside the thread that draws, {here} by itself as the other was behind"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn all_is_done_once_beside_or_here() {
        let to = thread("test ends");
        assert!(to.is_some());
        let (n, held) = (Arc::new(AtomicU64::new(0)), Arc::new(()));
        let gate = Arc::new(Mutex::new(()));
        let shut = gate.lock().unwrap();
        {
            let gate = gate.clone();
            give(to.as_ref(), Piece::Does(Box::new(move || drop(gate.lock()))));
        }
        // (It stands at the first; more than it can hold are given to it: the rest is done here, and nothing is lost or waited for.)
        for _ in 0..2 * MOST {
            let n = n.clone();
            give(to.as_ref(), Piece::Does(Box::new(move || { n.fetch_add(1, Relaxed); })));
            give(to.as_ref(), Piece::Goes(Box::new(vec![held.clone()])));
        }
        let here = n.load(Relaxed);
        assert!(here >= 2 * MOST as u64 - MOST as u64 && here < 2 * MOST as u64, "{here}");
        drop(shut);
        let through = |all: u64| {
            let began = std::time::Instant::now();
            while (n.load(Relaxed) < all || Arc::strong_count(&held) > 1) && began.elapsed().as_secs() < 10 {
                std::thread::yield_now();
            }
            assert_eq!((n.load(Relaxed), Arc::strong_count(&held)), (all, 1));
        };
        through(2 * MOST as u64);
        // (The thread has room now, so a piece that fails does so there, and it goes on with the next.)
        give(to.as_ref(), Piece::Does(Box::new(|| panic!("a piece that fails"))));
        let more = n.clone();
        give(to.as_ref(), Piece::Does(Box::new(move || { more.fetch_add(1, Relaxed); })));
        through(2 * MOST as u64 + 1);
        // Without a thread it is as it was.
        give(None, Piece::Goes(Box::new(vec![held.clone()])));
        assert_eq!(Arc::strong_count(&held), 1);
    }
}
