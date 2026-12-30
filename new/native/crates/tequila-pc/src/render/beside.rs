//! Buffers that processor and card both use, and whose memory cannot be shown to the card (tequila-sunrise).
//!
//! Such a buffer lies in the title's memory next to one of the card's alone, within the same 64 KiB, so the card has bytes of its own for it. They
//! were copied when it was made and at every unlock. But the engine writes into such memory without a word: the console's card sees it at once. The
//! card here went on reading what was there before. So a thread of ours looks at them once a frame, and copies what the processor changed: only that,
//! because a shader may have written the rest.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

/// A larger one is not looked at, nor are more than so many bytes in all.
const LARGE: usize = 1 << 20;
const MOST: usize = 48 << 20;
/// Changes are found in pieces of so many bytes.
const PIECE: usize = 64;

struct One {
    address: u64,
    /// What the card was given.
    last: Vec<u8>,
}

impl One {
    /// Which bytes of it these are.
    fn part(&self, address: u64, len: u64) -> std::ops::Range<usize> {
        let end = self.last.len() as u64;
        let from = address.saturating_sub(self.address).min(end);
        let to = (address + len).saturating_sub(self.address).min(end);
        from as usize..to as usize
    }
}

#[derive(Default)]
pub(super) struct Beside {
    all: Mutex<HashMap<usize, One>>,
    /// Threads of the engine's that wait for `all`.
    waiting: AtomicUsize,
    many: AtomicUsize,
    bytes: AtomicUsize,
    /// Rounds, buffers that had changed without a word, and the bytes of the changes.
    rounds: AtomicU64,
    changed: AtomicU64,
    copied: AtomicU64,
    left_out: AtomicU64,
    microseconds: AtomicU64,
}

/// The stretches in which `now` differs from `last`, in whole pieces.
fn changes(last: &[u8], now: &[u8]) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for (i, (a, b)) in last.chunks(PIECE).zip(now.chunks(PIECE)).enumerate() {
        if a != b {
            let (from, to) = (i * PIECE, i * PIECE + b.len());
            match all.last_mut() {
                Some(before) if before.1 == from => before.1 = to,
                _ => all.push((from, to)),
            }
        }
    }
    all
}

impl Beside {
    fn all(&self) -> MutexGuard<'_, HashMap<usize, One>> {
        self.waiting.fetch_add(1, Relaxed);
        let all = self.all.lock().unwrap_or_else(|e| e.into_inner());
        self.waiting.fetch_sub(1, Relaxed);
        all
    }

    pub(super) fn any(&self) -> bool {
        self.many.load(Relaxed) != 0
    }

    /// The buffer `object` is one of them. `give` gives the card its bytes. (`read` as in [`Self::look`].)
    pub(super) fn begins(&self, object: usize, address: u64, len: u64, read: impl Fn(u64, &mut [u8]) -> bool, give: impl FnOnce()) {
        self.ends(object);
        let len = len as usize;
        if len == 0 || len > LARGE || self.bytes.load(Relaxed) + len > MOST {
            self.left_out.fetch_add(1, Relaxed);
            give();
            return;
        }
        let mut all = self.all();
        // (Read before it is given: what is written in between is another change.)
        let mut last = vec![0; len];
        let there = read(address, &mut last);
        give();
        if there && all.insert(object, One { address, last }).is_none() {
            self.many.fetch_add(1, Relaxed);
            self.bytes.fetch_add(len, Relaxed);
        }
    }

    /// The processor said that it wrote `len` bytes of it at `address`: `give` gives them to the card, and nobody gives it older ones meanwhile.
    pub(super) fn given(&self, object: usize, address: u64, len: u64, read: impl Fn(u64, &mut [u8]) -> bool, give: impl FnOnce()) {
        if !self.any() {
            return give();
        }
        let mut all = self.all();
        match all.get_mut(&object) {
            Some(one) => {
                let part = one.part(address, len);
                read(one.address + part.start as u64, &mut one.last[part]);
                give();
            }
            None => {
                drop(all);
                give();
            }
        }
    }

    pub(super) fn ends(&self, object: usize) {
        if self.any()
            && let Some(one) = self.all().remove(&object)
        {
            self.many.fetch_sub(1, Relaxed);
            self.bytes.fetch_sub(one.last.len(), Relaxed);
        }
    }

    /// Looks at each of them: `read` copies the title's memory (`false`: it is not there any more), `put` gives the card bytes at an address.
    pub(super) fn look(&self, read: impl Fn(u64, &mut [u8]) -> bool, put: impl Fn(u64, &[u8])) {
        let began = std::time::Instant::now();
        let objects: Vec<usize> = self.all().keys().copied().collect();
        let mut now = Vec::new();
        for object in objects {
            // (One at a time: a thread of the engine's that lets one go does not wait for all the others. And it comes first: the lock knows no order.)
            for _ in 0..2000 {
                if self.waiting.load(Relaxed) == 0 {
                    break;
                }
                std::hint::spin_loop();
            }
            let mut all = self.all();
            let Some(one) = all.get_mut(&object) else { continue };
            now.resize(one.last.len(), 0);
            if !read(one.address, &mut now) || now == one.last {
                continue;
            }
            for (from, to) in changes(&one.last, &now) {
                put(one.address + from as u64, &now[from..to]);
                self.copied.fetch_add((to - from) as u64, Relaxed);
            }
            one.last.copy_from_slice(&now);
            self.changed.fetch_add(1, Relaxed);
        }
        self.rounds.fetch_add(1, Relaxed);
        self.microseconds.fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    }

    /// Buffers that had changed without a word, since the start.
    pub(super) fn changed(&self) -> u64 {
        self.changed.load(Relaxed)
    }

    pub(super) fn line(&self) -> String {
        let n = |v: &AtomicU64| v.load(Relaxed);
        format!(
            "; {} beside are looked at each frame ({} KiB, {} left out): {} rounds, {:.1} ms, {} had changed without a word, {} KiB copied",
            self.many.load(Relaxed),
            self.bytes.load(Relaxed) >> 10,
            n(&self.left_out),
            n(&self.rounds),
            n(&self.microseconds) as f64 / 1000.0,
            n(&self.changed),
            n(&self.copied) >> 10,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_processor_changed_is_copied() {
        // The title's memory, and the card's: at the same addresses.
        let (title, card) = (Mutex::new(vec![1u8; 1000]), Mutex::new(vec![0u8; 1000]));
        let read = |at: u64, to: &mut [u8]| {
            let t = title.lock().unwrap();
            let Some(from) = t.get(at as usize..at as usize + to.len()) else { return false };
            to.copy_from_slice(from);
            true
        };
        let put = |at: u64, bytes: &[u8]| card.lock().unwrap()[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
        let whole = || put(100, &title.lock().unwrap()[100..500]);
        // (A lock taken twice in one line waits for itself.)
        let of = |at: usize| card.lock().unwrap()[at];
        let b = Beside::default();
        assert!(!b.any());
        b.begins(7, 100, 400, read, whole);
        assert!(b.any() && (100..500).all(|at| of(at) == 1) && of(500) == 0);
        // The card wrote something, and the processor something else, without a word.
        card.lock().unwrap()[110] = 9;
        title.lock().unwrap()[300] = 5;
        b.look(read, put);
        assert_eq!((of(110), of(300), b.changed.load(Relaxed), b.copied.load(Relaxed)), (9, 5, 1, 64));
        b.look(read, put);
        assert_eq!(b.changed.load(Relaxed), 1);
        // With a word all of it goes, and it is not a change after that.
        title.lock().unwrap()[499] = 6;
        b.given(7, 100, 400, read, whole);
        b.look(read, put);
        assert_eq!((of(110), of(499), b.changed.load(Relaxed)), (1, 6, 1));
        // With a word about a part, what changed elsewhere is found as before.
        title.lock().unwrap()[120] = 7;
        title.lock().unwrap()[450] = 8;
        b.given(7, 440, 20, read, || put(440, &title.lock().unwrap()[440..460]));
        assert_eq!((of(120), of(450)), (1, 8));
        b.look(read, put);
        assert_eq!((of(120), of(450), b.changed.load(Relaxed), b.waiting.load(Relaxed)), (7, 8, 2, 0));
        // Memory that is gone is left alone, and so is a buffer that is.
        b.begins(8, 990, 100, read, || ());
        b.look(read, put);
        b.ends(7);
        title.lock().unwrap()[300] = 1;
        b.look(read, put);
        assert_eq!((b.any(), of(300), b.bytes.load(Relaxed)), (false, 5, 0));
        assert_eq!(changes(&[0; 200], &[[0; 100].as_slice(), &[1; 100]].concat()), [(64, 200)]);
    }
}
