//! Lists with one entry a slot that are asked together (tequila-sunrise, `LARP_X_ROWS=1`, off when missing).
//!
//! To look one entry of a table up, seven lists were asked at the same number: who names the slot, whose slot it is, its address, its short address, its
//! shift, whether it is on its way, its texture. Each lies in memory of its own, so that is up to seven lines (and pages) that are not in the processor's
//! cache, 170,000 times a busy frame. With the switch the entries of one slot lie in one row of 32 bytes: one line. What is in them, who writes them and in
//! what order stays as it was; only where they lie is another place.

use std::alloc::{Layout, alloc_zeroed, dealloc, handle_alloc_error};
use std::ops::Index;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64};
use std::sync::{Arc, OnceLock};

/// Bytes of a row.
const ROW: usize = 32;

/// Whether entries of one slot lie together.
pub(crate) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_ROWS").map_or(cfg!(test), |v| v.trim() == "1"))
}

struct Memory {
    at: NonNull<u8>,
    layout: Layout,
}

// SAFETY: memory, and nothing else; who reads and writes in it does so by atomics ([`Nought`]).
unsafe impl Send for Memory {}
// SAFETY: as above.
unsafe impl Sync for Memory {}

impl Memory {
    fn new(bytes: usize) -> Arc<Memory> {
        let layout = Layout::from_size_align(bytes.max(1), 64).expect("a list's size");
        // SAFETY: not of no bytes.
        let at = unsafe { alloc_zeroed(layout) };
        Arc::new(Memory { at: NonNull::new(at).unwrap_or_else(|| handle_alloc_error(layout)), layout })
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: it came from there with this layout.
        unsafe { dealloc(self.at.as_ptr(), self.layout) };
    }
}

/// # Safety
/// All bits nought is a value of it, any thread may use it, and it needs no drop.
pub(crate) unsafe trait Nought: Sync + Send {}
// SAFETY: an atomic number.
unsafe impl Nought for AtomicU8 {}
// SAFETY: an atomic number.
unsafe impl Nought for AtomicU32 {}
// SAFETY: an atomic number.
unsafe impl Nought for AtomicU64 {}

/// One of the lists.
pub(crate) struct Column<T> {
    first: NonNull<T>,
    step: usize,
    len: usize,
    _memory: Arc<Memory>,
}

// SAFETY: it gives out nothing but `&T`, and those may be anywhere ([`Nought`]).
unsafe impl<T: Nought> Send for Column<T> {}
// SAFETY: as above.
unsafe impl<T: Nought> Sync for Column<T> {}

impl<T: Nought> Column<T> {
    #[inline]
    pub(crate) fn get(&self, i: usize) -> Option<&T> {
        // SAFETY: inside the memory, which lives as long as this, and aligned; it was nought in the beginning.
        (i < self.len).then(|| unsafe { self.first.byte_add(i * self.step).as_ref() })
    }

    /// Entry `i` is asked for soon.
    #[inline]
    pub(crate) fn soon(&self, i: usize) {
        if i < self.len {
            use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
            // SAFETY: inside; and it is only a word to the processor.
            unsafe { _mm_prefetch::<_MM_HINT_T0>(self.first.as_ptr().byte_add(i * self.step).cast()) };
        }
    }
}

impl<T: Nought> Index<usize> for Column<T> {
    type Output = T;
    #[inline]
    #[track_caller]
    fn index(&self, i: usize) -> &T {
        match self.get(i) {
            Some(t) => t,
            None => beyond(i, self.len),
        }
    }
}

#[cold]
#[inline(never)]
#[track_caller]
fn beyond(i: usize, len: usize) -> ! {
    panic!("slot {i} of {len}")
}

/// Where such lists come from: rows for `len` slots, or memory of its own for each.
pub(crate) struct Rows {
    memory: Option<Arc<Memory>>,
    len: usize,
    used: usize,
}

impl Rows {
    pub(crate) fn new(len: usize, together: bool) -> Rows {
        Rows { memory: together.then(|| Memory::new(len * ROW)), len, used: 0 }
    }

    /// A list with `len` entries, all nought.
    pub(crate) fn column<T: Nought>(&mut self, len: usize) -> Column<T> {
        let size = size_of::<T>();
        if let Some(memory) = &self.memory {
            assert!(len <= self.len && self.used.is_multiple_of(size) && self.used + size <= ROW, "a list that does not fit into the rows");
            // SAFETY: inside the first row.
            let first = unsafe { memory.at.add(self.used) }.cast();
            self.used += size;
            return Column { first, step: ROW, len, _memory: memory.clone() };
        }
        let memory = Memory::new(len * size);
        Column { first: memory.at.cast(), step: size, len, _memory: memory }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn lists_in_rows_say_what_lists_by_themselves_say() {
        const N: usize = 1000;
        let all = [false, true].map(|together| {
            let mut rows = Rows::new(N, together);
            let lists = (rows.column::<AtomicU64>(N), rows.column::<AtomicU32>(N), rows.column::<AtomicU32>(N - 100), rows.column::<AtomicU8>(N), rows.column::<AtomicU8>(N - 100));
            drop(rows);
            lists
        });
        let mut x = 88_172_645_463_325_252u64;
        let mut any = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..100_000 {
            let (i, v, which) = (any() as usize % N, any(), any() % 5);
            for (a, b, c, d, e) in &all {
                match which {
                    0 => a[i].store(v, Relaxed),
                    1 => b[i].store(v as u32, Relaxed),
                    2 => _ = c.get(i).map(|c| c.store(v as u32, Relaxed)),
                    3 => d[i].store(v as u8, Relaxed),
                    _ => _ = e.get(i).map(|e| e.store(v as u8, Relaxed)),
                }
                a.soon(i);
            }
        }
        let says = |(a, b, c, d, e): &(Column<AtomicU64>, Column<AtomicU32>, Column<AtomicU32>, Column<AtomicU8>, Column<AtomicU8>)| {
            (0..N).map(|i| (a[i].load(Relaxed), b[i].load(Relaxed), c.get(i).map(|c| c.load(Relaxed)), d[i].load(Relaxed), e.get(i).map(|e| e.load(Relaxed)))).collect::<Vec<_>>()
        };
        assert!(says(&all[0]) == says(&all[1]) && all[1].2.get(N - 100).is_none());
        all[1].0.soon(N + 5);
        assert!(std::panic::catch_unwind(|| all[1].2[N - 100].load(Relaxed)).is_err(), "past its end");
    }
}
