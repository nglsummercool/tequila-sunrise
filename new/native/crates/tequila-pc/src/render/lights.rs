//! `LARP_X_LIGHTS=1` (tequila-sunrise; unset: off): the card reads the distant lights in its own memory.
//!
//! The title draws the lights far away (`VS_DistantLights3d`, thousands of four-corner instances) from buffers of 96,864 bytes, one for each draw, two rings of
//! 30 that take turns from frame to frame. They lie in the title's memory, and the program reads four places of them for every corner: all of that came
//! over the bus. Bench with the title's program (72,300 corners, as in run 67's first mark): 110 us so, 29 with one copy in front of the
//! draws, 43 with one in front of each, 9 without any copy. Hardly a triangle of them touches a pixel: the reading is all they cost.
//!
//! So in front of the first such draw of a list the card copies the buffers of that list into memory of its own, and the draws read there. The copy stands in the
//! title's own list, so it sees what the draws would have seen: the title has written all of it before it gives the list away, and nobody needs to know
//! where in its code that is. Which buffers the list will want is what the last list that began with the same one wanted; one that was not foreseen is
//! copied in front of its draw. A buffer of another length, or one that is nowhere, is read where it lies, as before.
use std::sync::atomic::AtomicU32;
use std::sync::{MutexGuard, OnceLock};

use super::super::{hooks, sheet, sides};
use super::*;

/// `VS_DistantLights3d_bb09b021`.
pub(super) const LIGHTS: u64 = 0x8157_a974_7178_76a9;
/// The parameter's register in it: the lights' bytes, whose first words say where in them the places, colours and the rest lie.
const BYTES: u8 = 2;
/// Bytes of one buffer, and of a place for one.
const LEN: u64 = 0x1_7a60;
const EACH: u64 = 0x1_8000;
/// So many buffers have a place (the title has 60). One bit each in a word.
const PLACES: usize = 64;

/// `LARP_X_LIGHTS=1`.
#[inline]
pub(in crate::render) fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let asked = std::env::var("LARP_X_LIGHTS").is_ok_and(|v| v.trim() == "1");
        if asked {
            tracing::info!("PC renderer: LARP_X_LIGHTS=1: the card is to read the distant lights in its own memory");
        }
        asked
    })
}

static COPIED: AtomicU64 = AtomicU64::new(0);
static DRAWN: AtomicU64 = AtomicU64::new(0);
static TIMES: AtomicU64 = AtomicU64::new(0);
static NOT: AtomicU32 = AtomicU32::new(0);

pub(super) fn line() -> String {
    let n = |c: &AtomicU64| c.load(Relaxed);
    if n(&DRAWN) == 0 && NOT.load(Relaxed) == 0 {
        return String::new();
    }
    format!("; distant lights: {} draws read the card's own memory, {} buffers copied for them in {} goes, {} draws as before", n(&DRAWN), n(&COPIED), n(&TIMES), NOT.load(Relaxed))
}

/// Buffers of that length whose memory the engine gave up since somebody looked.
static GONE: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// More than that are not told apart: then all are forgotten. (Nobody may look for a long time.)
const MOST_GONE: usize = 1024;
static ANY_GONE: AtomicBool = AtomicBool::new(false);

/// The engine gives up a buffer that was shown where it lies: what lies there next may be anything.
pub(in crate::render) fn gone(address: u64, len: u64) {
    if len == LEN && asked() {
        let mut gone = GONE.lock().unwrap_or_else(|e| e.into_inner());
        if gone.len() < MOST_GONE && !gone.contains(&address) {
            gone.push(address);
        }
        drop(gone);
        ANY_GONE.store(true, Release);
    }
}

/// The card's memory for them, and whose place is which.
#[derive(Default)]
pub(crate) struct Near {
    memory: OnceLock<Option<(ID3D12Resource, u64)>>,
    /// Title addresses, by place (0: it was one's that is gone, and the next new one gets it).
    whose: Mutex<Vec<u64>>,
    /// Those that are something else, so that nobody looks for them at each draw.
    others: Mutex<Vec<u64>>,
    /// By the first of a list: those the last such list wanted.
    wanted: Mutex<HashMap<usize, u64>>,
    /// So many places went to another buffer: a list that began before copies anew what it reads. (Between lists there is nothing to keep: each copies all that
    /// it reads itself, behind everything that comes before.)
    again: AtomicU32,
}

impl Near {
    fn whose(&self) -> MutexGuard<'_, Vec<u64>> {
        self.whose.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wanted(&self) -> MutexGuard<'_, HashMap<usize, u64>> {
        self.wanted.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The buffer and its address on the card.
    fn memory(&self, device: &ID3D12Device) -> Option<&(ID3D12Resource, u64)> {
        let made = || match sheet::buffer(device, EACH * PLACES as u64, D3D12_HEAP_TYPE_DEFAULT) {
            Ok(buffer) => {
                // SAFETY: a plain query.
                let va = unsafe { buffer.GetGPUVirtualAddress() };
                Some((buffer, va))
            }
            Err(why) => {
                tracing::warn!("PC renderer: distant lights: no memory of the card's for them, they are read where they lie: {why}");
                None
            }
        };
        self.memory.get_or_init(made).as_ref()
    }

    #[cold]
    fn forget_gone(&self) {
        // (Whoever sees already that there is nothing to forget waits for the places, and finds the old address no more. The other lock is held for the moment of
        // the taking only: who gives buffers up may hold what somebody waits for who holds one of ours.)
        let mut whose = self.whose();
        ANY_GONE.store(false, Release);
        let gone = std::mem::take(&mut *GONE.lock().unwrap_or_else(|e| e.into_inner()));
        whose.iter_mut().filter(|a| gone.len() >= MOST_GONE || gone.contains(a)).for_each(|a| *a = 0);
        self.others.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// The place of the buffer at a title address; the first time it is asked whether it is one of them.
    fn place(&self, address: u64) -> Option<usize> {
        if address == 0 {
            return None; // (No buffer at all, and what a free place is called.)
        }
        if let Some(n) = self.whose().iter().position(|&a| a == address) {
            return Some(n);
        }
        let mut others = self.others.lock().unwrap_or_else(|e| e.into_inner());
        if others.len() >= PLACES || others.contains(&address) {
            return None;
        }
        // (The tests have no title that made its buffers known.)
        let len = if cfg!(test) { Some(LEN) } else { hooks::shown_len(address) };
        if len != Some(LEN) {
            tracing::warn!("PC renderer: distant lights: {address:#x} is no buffer of {LEN} bytes that is shown where it lies: read there as before");
            others.push(address);
            return None;
        }
        drop(others);
        let mut whose = self.whose();
        if let Some(n) = whose.iter().position(|&a| a == address) {
            return Some(n);
        }
        if let Some(free) = whose.iter().position(|&a| a == 0) {
            whose[free] = address;
            self.again.fetch_add(1, Release);
            return Some(free);
        }
        if whose.len() == PLACES {
            // (Else its length would be looked for at each draw.)
            let mut others = self.others.lock().unwrap_or_else(|e| e.into_inner());
            if others.len() < PLACES && !others.contains(&address) {
                others.push(address);
            }
            return None;
        }
        whose.push(address);
        if whose.len() == 1 {
            tracing::info!("PC renderer: distant lights: the first buffer has a place in the card's memory, title address {address:#x}");
        }
        Some(whose.len() - 1)
    }
}

/// What this list has of them.
#[derive(Clone, Copy, Default)]
pub(super) struct There {
    list: u64,
    first: usize,
    copied: u64,
    drawn: u64,
    /// [`Near::again`] as it was when the list's first was copied.
    again: u32,
}

impl Recorder {
    /// Behind [`Recorder::arguments`] of a draw of distant lights, in front of the draw: they are in the card's memory, and the program is told so.
    ///
    /// # Safety
    /// As [`Recorder::draw`].
    pub(super) unsafe fn lights_near(&mut self, list: &ID3D12GraphicsCommandList7, made: &Made) {
        if !sides::held("lights").unwrap_or(true) {
            return;
        }
        // SAFETY: the caller's.
        if unsafe { self.lights_told(list, made) }.is_none() {
            NOT.fetch_add(1, Relaxed);
        }
    }

    unsafe fn lights_told(&mut self, list: &ID3D12GraphicsCommandList7, made: &Made) -> Option<()> {
        let r = self.shared();
        // SAFETY: the caller's.
        let roots = unsafe { Pipe::Graphics.roots(self.ctx) }?;
        let (_, _, shader, _) = Pipe::Graphics.values();
        // (The pixel program has none under that number; if it had, it would be the same address and may stay where it is.)
        let view = made.plan.stages.iter().flat_map(|s| &s.root_srvs).find(|v| v.slot == BYTES)?;
        let (slot, param) = (view.slot, view.param);
        let i = slot.wrapping_sub(roots.shader.0);
        if i >= roots.shader.1 {
            return None;
        }
        let address = r.space.title_address(ctx!(self, shader + 8 * usize::from(i)));
        let near = &r.lights;
        if ANY_GONE.load(Acquire) {
            near.forget_gone();
        }
        let n = near.place(address)?;
        let (memory, va) = near.memory(&r.device)?;
        let bit = 1u64 << n;
        let mut want = bit;
        let again = near.again.load(Acquire);
        if self.lights.list != self.number || self.lights.drawn == 0 || self.lights.again != again {
            self.lights = There { list: self.number, first: n, copied: 0, drawn: 0, again };
            want |= near.wanted().get(&n).copied().unwrap_or(0);
        }
        if self.lights.copied & bit == 0 {
            let whose = near.whose().clone();
            if whose.get(n) != Some(&address) {
                return None; // (It went to another one just now.)
            }
            // Where each lies: in one piece of memory that is shown, or it is left out.
            let lies = |k: usize| {
                let from = *whose.get(k).filter(|a| **a != 0)?;
                if !r.space.backed(from, LEN) || r.space.run(from, LEN) < LEN {
                    return None;
                }
                r.space.place(from).map(|(buffer, at)| (k, buffer, at))
            };
            let all: Vec<_> = (0..whose.len()).filter(|&k| want & !self.lights.copied & 1 << k != 0).filter_map(lies).collect();
            if !all.iter().any(|&(k, ..)| k == n) {
                return None;
            }
            // (Whoever read the place before is through: the same buffer may have been drawn in another list of this frame. And whoever may have written the
            // bytes: the title's processor does, as far as is known; one wait for all of them a list is cheap beside what it saves.)
            wait(list, false);
            for &(k, buffer, at) in &all {
                // SAFETY: both are as long; the list is open.
                unsafe { list.CopyBufferRegion(memory, EACH * k as u64, buffer, at, LEN) };
                self.lights.copied |= 1 << k;
            }
            wait(list, true);
            COPIED.fetch_add(all.len() as u64, Relaxed);
            TIMES.fetch_add(1, Relaxed);
        }
        if self.lights.drawn & bit == 0 {
            self.lights.drawn |= bit;
            near.wanted().insert(self.lights.first, self.lights.drawn);
        }
        self.set(list, 0, param, Kind::Shader, va + EACH * n as u64);
        DRAWN.fetch_add(1, Relaxed);
        Some(())
    }
}

/// The copies wait for all that comes before (`false`), or corners for the copies (`true`).
fn wait(list: &ID3D12GraphicsCommandList7, behind: bool) {
    let copy = (D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_ACCESS_COPY_DEST);
    let read = (D3D12_BARRIER_SYNC_VERTEX_SHADING, D3D12_BARRIER_ACCESS_SHADER_RESOURCE);
    let all_before = (D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_ACCESS_COMMON);
    let (from, to) = if behind { (copy, read) } else { (all_before, (D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_ACCESS_COMMON)) };
    let all = D3D12_GLOBAL_BARRIER { SyncBefore: from.0, SyncAfter: to.0, AccessBefore: from.1, AccessAfter: to.1 };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &all } };
    // SAFETY: a list of the caller's; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_of_a_buffer_that_is_gone_goes_to_the_next_one() {
        let near = Near::default();
        let of = |n: usize| 0x10_0000 * (n as u64 + 1);
        assert!((0..PLACES).all(|n| near.place(of(n)) == Some(n) && near.place(of(n)) == Some(n)));
        // No place left: those stay where they are, and there are never more of them noted than places.
        assert!((PLACES..3 * PLACES).all(|n| near.place(of(n)).is_none()));
        assert_eq!(near.others.lock().unwrap().len(), PLACES);
        assert_eq!(near.again.load(Relaxed), 0);
        GONE.lock().unwrap().push(of(5));
        near.forget_gone();
        assert!(near.others.lock().unwrap().is_empty() && near.whose()[5] == 0);
        // No address is no buffer, also while a place is free.
        assert!(near.place(0).is_none() && near.others.lock().unwrap().is_empty() && near.whose()[5] == 0);
        // The same address again, or another: it gets the place, and lists that began before are told.
        assert_eq!((near.place(of(100)), near.place(of(100)), near.place(of(5))), (Some(5), Some(5), None));
        assert_eq!(near.again.load(Relaxed), 1);
    }
}
