//! How often the picture holds a pixel of glass at all (look only: `LARP_X_GLASS_COUNT=1`, off by itself).
//!
//! Behind the see-through things the title draws its glass and then the same see-through things again, over the glass (list 3: 0.23 ms in the busy
//! trace of run 47, 0.04 in the calm one, all of it vertices). They are tested against a depth of their own, which one full-screen draw fills
//! ([`RESOLVE`]): it throws a pixel away where there is no glass. So the pixels that draw lets through are the pixels of glass, and in a frame without
//! one everything behind it draws nothing. The card counts them here; whether it is worth leaving those draws out is seen from the line in the log.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

use crate::d3d::err;

/// `PS_AlphaTransmissionDepthResolve`.
pub(super) const RESOLVE: u64 = 0x4dd4_a3d6_9c1b_d8ca;
/// Questions under way, and how much later an answer is read: many more frames than the card is ever behind.
const PLACES: u32 = 64;
const LATER: u32 = 32;
/// So many frames to a line.
const LINE: usize = 600;

struct Seen {
    heap: ID3D12QueryHeap,
    answers: ID3D12Resource,
    at: usize,
    next: AtomicU32,
    pixels: Mutex<Vec<u64>>,
}
// SAFETY: objects of D3D12 without a thread of their own; the mapped answers are only read.
unsafe impl Send for Seen {}
// SAFETY: as above.
unsafe impl Sync for Seen {}

static SEEN: OnceLock<Option<Seen>> = OnceLock::new();

pub(super) fn start(device: &ID3D12Device) {
    SEEN.get_or_init(|| {
        if !std::env::var("LARP_X_GLASS_COUNT").is_ok_and(|v| v.trim() == "1") {
            return None;
        }
        tracing::info!("PC renderer: the pixels of glass are counted");
        Seen::new(device).inspect_err(|why| tracing::warn!(why, "PC renderer: the pixels of glass are not counted")).ok()
    });
}

impl Seen {
    fn new(device: &ID3D12Device) -> Result<Seen, String> {
        let back = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let desc = super::space::buffer_desc(u64::from(PLACES) * 8, D3D12_RESOURCE_FLAG_NONE);
        let of = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_OCCLUSION, Count: PLACES, NodeMask: 0 };
        let (mut heap, mut answers) = (None::<ID3D12QueryHeap>, None::<ID3D12Resource>);
        let mut at = std::ptr::null_mut();
        // SAFETY: plain creations; the descriptions live for the calls. The buffer stays mapped as long as it lives.
        unsafe {
            device.CreateQueryHeap(&of, &mut heap).map_err(err("questions about glass"))?;
            device
                .CreateCommittedResource(&back, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut answers)
                .map_err(err("room for answers about glass"))?;
            let (heap, answers) = (heap.ok_or("no questions about glass")?, answers.ok_or("no room for answers about glass")?);
            answers.Map(0, None, Some(&mut at)).map_err(err("answers about glass for the processor"))?;
            Ok(Seen { heap, answers, at: at as usize, next: AtomicU32::new(0), pixels: Mutex::default() })
        }
    }
}

/// The draw that is recorded next has this pixel program: if it is the one that fills the depth of the glass, the card counts its pixels until [`ends`].
///
/// # Safety
/// `list` is open, and one that draws; no query of the title's is under way in it.
pub(super) unsafe fn begins(list: &ID3D12GraphicsCommandList7, pixel: Option<u64>) -> Option<u32> {
    let s = SEEN.get()?.as_ref()?;
    if pixel != Some(RESOLVE) {
        return None;
    }
    let n = s.next.fetch_add(1, Relaxed);
    if n >= LATER {
        // SAFETY: inside the mapped buffer; the card wrote this place `LATER` frames ago.
        let pixels = unsafe { ((s.at as *const u64).add(((n - LATER) % PLACES) as usize)).read_volatile() };
        let mut all = s.pixels.lock().unwrap_or_else(|e| e.into_inner());
        all.push(pixels);
        if all.len() == LINE {
            tracing::info!("PC renderer: {}", line(&mut all));
            all.clear();
        }
    }
    // SAFETY: the caller's list; a place of its own.
    unsafe { list.BeginQuery(&s.heap, D3D12_QUERY_TYPE_OCCLUSION, n % PLACES) };
    Some(n % PLACES)
}

/// # Safety
/// The list of [`begins`], which gave `n`.
pub(super) unsafe fn ends(list: &ID3D12GraphicsCommandList7, n: u32) {
    if let Some(s) = SEEN.get().and_then(Option::as_ref) {
        // SAFETY: the caller's; the answers lie in the state they are written in for as long as they live.
        unsafe {
            list.EndQuery(&s.heap, D3D12_QUERY_TYPE_OCCLUSION, n);
            list.ResolveQueryData(&s.heap, D3D12_QUERY_TYPE_OCCLUSION, n, 1, &s.answers, u64::from(n) * 8);
        }
    }
}

fn line(all: &mut [u64]) -> String {
    all.sort_unstable();
    let under = |most: u64| all.partition_point(|&p| p < most);
    format!(
        "glass in the picture: of {} frames {} without a pixel of it, {} with fewer than 1,000, {} with fewer than 20,000; middle {}, most {}",
        all.len(),
        under(1),
        under(1000) - under(1),
        under(20_000) - under(1000),
        all[all.len() / 2],
        all[all.len() - 1]
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn frames_are_told_by_how_much_glass_they_hold() {
        let said = super::line(&mut [0, 5, 0, 30_000, 1000]);
        assert_eq!(said, "glass in the picture: of 5 frames 2 without a pixel of it, 1 with fewer than 1,000, 1 with fewer than 20,000; middle 5, most 30000");
    }
}
