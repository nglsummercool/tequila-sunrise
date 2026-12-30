//! What is drawn only in front of glass is left out by the card itself when no pixel holds glass (`LARP_X_GLASS_SKIP=1`, off by itself).
//!
//! The title draws its see-through things a second time, over the glass (0.22-0.38 ms in run 58, nearly all of it vertices). They are tested against
//! a depth of their own, cleared to 1.0 and filled by one full-screen draw ([`RESOLVE`]) that throws a pixel away where there is no glass. Where it
//! lets nothing through, that depth is 1.0 everywhere and nothing behind it can pass. So the card asks whether that draw let a pixel through, and
//! passes over the draws that only test the same depth if it did not. The answer lies in one place: the card writes and reads it in the order of the
//! lists, so it does not matter which of them is recorded first.
//!
//! `LARP_X_GLASS_ANSWER=1` (tequila-sunrise, off by itself): a draw hangs on the answer only while the last one the processor has read was "no glass". Hanging is
//! not free: the card reads the answer before it goes on to the draw, and draws with long mesh programs no longer overlap (bench, 115 draws like
//! the see-through parts of cars: 40 us as they are, 137 hung one by one on a "yes"), and with glass in sight nothing is won by it. A draw that does not
//! hang is drawn as the title says, so an old answer costs time at most, never a pixel. Self-test: `glass`.
use std::mem::ManuallyDrop;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

use super::desc::Graphics;
use super::glass_seen::RESOLVE;
use crate::d3d::err;

/// So many fills of the depth to a line in the log.
const LINE: u64 = 3600;

struct Skip {
    heap: ID3D12QueryHeap,
    answer: ID3D12Resource,
    /// The number of the depth texture that was filled last (0: none yet).
    depth: Apart,
    fills: AtomicU64,
    unclean: AtomicU64,
    held: AtomicU64,
    /// The answer once more, where the processor can read it (`LARP_X_GLASS_ANSWER=1`), and in how many fills it was "glass" when it was looked at.
    told: Option<Told>,
    with_glass: AtomicU64,
}
/// (In a line of the processor's cache of its own: every draw looks at it, and [`Skip::held`] is written 150 to 280 times a frame.)
#[repr(align(128))]
struct Apart {
    number: AtomicU32,
    /// There was glass in the last answer that was read: nothing has to hang on the next one.
    glass: AtomicBool,
}

/// A buffer of eight bytes that the card writes and the processor reads, mapped as long as it lives.
struct Told {
    buffer: ID3D12Resource,
    at: *const AtomicU64,
}

impl Told {
    fn new(device: &ID3D12Device) -> Result<Told, String> {
        let back = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let desc = super::space::buffer_desc(8, D3D12_RESOURCE_FLAG_NONE);
        let mut buffer = None::<ID3D12Resource>;
        let mut at = std::ptr::null_mut();
        // SAFETY: a plain creation; the description lives for the call. Memory of this kind may stay mapped while the card writes it.
        let buffer = unsafe {
            device
                .CreateCommittedResource(&back, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer)
                .map_err(err("room for the answer about glass that the processor reads"))?;
            let buffer = buffer.ok_or("no room for the answer about glass that the processor reads")?;
            buffer.Map(0, None, Some(&mut at)).map_err(err("the answer about glass that the processor reads"))?;
            buffer
        };
        if at.is_null() {
            return Err("the answer about glass has no address".to_owned());
        }
        Ok(Told { buffer, at: at.cast() })
    }

    /// Whether the last answer that has arrived was "glass". (Of whichever frame: it decides only whether draws hang on the answer of theirs.)
    fn glass(&self) -> bool {
        // SAFETY: mapped as long as `self` lives, eight bytes on a border of eight; the card writes them whole.
        unsafe { &*self.at }.load(Relaxed) != 0
    }
}
// SAFETY: objects of D3D12 without a thread of their own.
unsafe impl Send for Skip {}
// SAFETY: as above.
unsafe impl Sync for Skip {}

static SKIP: OnceLock<Option<Skip>> = OnceLock::new();

pub(super) fn start(device: &ID3D12Device) {
    SKIP.get_or_init(|| {
        if !std::env::var("LARP_X_GLASS_SKIP").is_ok_and(|v| v.trim() == "1") {
            return None;
        }
        let answer = answer_asked();
        tracing::info!(answer, "PC renderer: what is drawn only in front of glass is left out where there is none (answer: only while the last frames had none)");
        Skip::new(device, answer).inspect_err(|why| tracing::warn!(why, "PC renderer: draws in front of glass are not left out")).ok()
    });
}

/// `LARP_X_GLASS_ANSWER=1`.
pub(super) fn answer_asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("LARP_X_GLASS_ANSWER").is_ok_and(|v| v.trim() == "1"))
}

/// Whether the draws can go by the last answer in this run (for the self-test `glass`).
pub(super) fn goes_by_answer() -> bool {
    get().is_some_and(|s| s.told.is_some())
}

fn get() -> Option<&'static Skip> {
    SKIP.get()?.as_ref()
}

impl Skip {
    fn new(device: &ID3D12Device, answer_too: bool) -> Result<Skip, String> {
        let on_card = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = super::space::buffer_desc(8, D3D12_RESOURCE_FLAG_NONE);
        let of = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_OCCLUSION, Count: 1, NodeMask: 0 };
        let (mut heap, mut answer) = (None::<ID3D12QueryHeap>, None::<ID3D12Resource>);
        // SAFETY: plain creations; the descriptions live for the calls.
        unsafe {
            device.CreateQueryHeap(&of, &mut heap).map_err(err("the question about glass"))?;
            device
                .CreateCommittedResource(&on_card, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut answer)
                .map_err(err("room for the answer about glass"))?;
        }
        // (Without it everything hangs on the answer, as before.)
        let told = answer_too.then(|| Told::new(device).inspect_err(|why| tracing::warn!(why, "PC renderer: draws hang on the answer about glass whatever it was"))).and_then(Result::ok);
        Ok(Skip {
            heap: heap.ok_or("no question about glass")?,
            answer: answer.ok_or("no room for the answer about glass")?,
            depth: Apart { number: AtomicU32::new(0), glass: AtomicBool::new(false) },
            fills: AtomicU64::new(0),
            unclean: AtomicU64::new(0),
            held: AtomicU64::new(0),
            told,
            with_glass: AtomicU64::new(0),
        })
    }
}

pub(super) fn on() -> bool {
    get().is_some()
}

/// The draw that is recorded next has this pixel program and this depth texture; `clean`: the texture this list cleared to 1.0 since the last fill.
/// If it is the one that fills the depth of the glass, the card is asked until [`ends`]; `false`: not asked, as the depth was not clean before.
///
/// # Safety
/// `list` is open, and one that draws; no query is under way in it.
pub(super) unsafe fn begins(list: &ID3D12GraphicsCommandList7, pixel: Option<u64>, depth: Option<u32>, clean: Option<u32>) -> Option<bool> {
    let s = get()?;
    if pixel != Some(RESOLVE) {
        return None;
    }
    let depth = depth?;
    s.depth.number.store(depth, Relaxed);
    let glass = s.told.as_ref().is_some_and(Told::glass);
    s.with_glass.fetch_add(u64::from(glass), Relaxed);
    s.depth.glass.store(glass && !super::sides::before("glass"), Relaxed);
    let asks = clean == Some(depth);
    let n = s.fills.fetch_add(1, Relaxed) + 1;
    let unclean = s.unclean.fetch_add(u64::from(!asks), Relaxed) + u64::from(!asks);
    if n % LINE == 0 {
        let held = s.held.swap(0, Relaxed);
        let there = if s.told.is_some() { format!(", glass in {} of them", s.with_glass.swap(0, Relaxed)) } else { String::new() };
        tracing::info!("PC renderer: glass: {n} fills of its depth, {unclean} of them not clean before; {held} draws hung on the answer in the last {LINE}{there}");
    }
    if asks {
        // SAFETY: the caller's list.
        unsafe { list.BeginQuery(&s.heap, D3D12_QUERY_TYPE_BINARY_OCCLUSION, 0) };
    }
    Some(asks)
}

/// # Safety
/// The list of [`begins`], which gave `asked`.
pub(super) unsafe fn ends(list: &ID3D12GraphicsCommandList7, asked: bool) {
    let Some(s) = get() else { return };
    // SAFETY: the caller's list. The buffer falls back to COMMON at the end of the lists that are sent together, and rises to COPY_DEST by itself; the
    // barrier borrows it for the call.
    unsafe {
        if asked {
            list.EndQuery(&s.heap, D3D12_QUERY_TYPE_BINARY_OCCLUSION, 0);
            list.ResolveQueryData(&s.heap, D3D12_QUERY_TYPE_BINARY_OCCLUSION, 0, 1, &s.answer, 0);
            if let Some(told) = &s.told {
                list.ResolveQueryData(&s.heap, D3D12_QUERY_TYPE_BINARY_OCCLUSION, 0, 1, &told.buffer, 0);
            }
        } else {
            let one = D3D12_WRITEBUFFERIMMEDIATE_PARAMETER { Dest: s.answer.GetGPUVirtualAddress(), Value: 1 };
            list.WriteBufferImmediate(1, &one, None);
        }
        let change = D3D12_RESOURCE_TRANSITION_BARRIER {
            pResource: std::mem::transmute_copy(&s.answer),
            Subresource: 0,
            StateBefore: D3D12_RESOURCE_STATE_COPY_DEST,
            StateAfter: D3D12_RESOURCE_STATE_PREDICATION,
        };
        list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: ManuallyDrop::new(change) },
            ..Default::default()
        }]);
    }
}

/// Whether a draw can be left out without glass: it only tests the depth of the glass (the same or nearer passes), and nothing is kept of it otherwise.
pub(super) fn hangs(depth: Option<u32>, made: &Graphics) -> bool {
    let Some(s) = get() else { return false };
    let d = &made.depth;
    depth.is_some_and(|d| d == s.depth.number.load(Relaxed))
        && !s.depth.glass.load(Relaxed)
        && d.DepthEnable.as_bool()
        && d.DepthWriteMask == D3D12_DEPTH_WRITE_MASK_ZERO
        && matches!(d.DepthFunc, D3D12_COMPARISON_FUNC_GREATER | D3D12_COMPARISON_FUNC_GREATER_EQUAL | D3D12_COMPARISON_FUNC_EQUAL)
        && !d.StencilEnable.as_bool()
        && made.rasterizer.DepthClipEnable.as_bool()
}

/// The one draw that `draw` records hangs on the answer if `hangs`.
///
/// # Safety
/// `list` is open, and one that draws; `draw` records nothing else.
pub(super) unsafe fn around(list: &ID3D12GraphicsCommandList7, hangs: bool, draw: impl FnOnce()) {
    let Some(s) = get().filter(|_| hangs) else { return draw() };
    s.held.fetch_add(1, Relaxed);
    // SAFETY: the caller's list; the buffer lives as long as the renderer.
    unsafe {
        list.SetPredication(&s.answer, 0, D3D12_PREDICATION_OP_EQUAL_ZERO);
        draw();
        list.SetPredication(None::<&ID3D12Resource>, 0, D3D12_PREDICATION_OP_EQUAL_ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer is read as the card writes it: nought is "no glass", anything else is glass, and an answer that has not come yet is "no glass" (then draws
    /// hang on their own frame's answer, as they always did).
    #[test]
    fn the_last_answer_is_read_as_written() {
        let word = AtomicU64::new(0);
        let reads = |v: u64| {
            word.store(v, Relaxed);
            // SAFETY: `word` outlives the look.
            unsafe { &*std::ptr::from_ref(&word) }.load(Relaxed) != 0
        };
        assert!(!reads(0) && reads(1) && reads(u64::MAX));
        assert_eq!((size_of::<Apart>(), align_of::<Apart>()), (128, 128));
    }

    #[test]
    fn off_when_nobody_asks() {
        assert!(!answer_asked() && !goes_by_answer() && !on());
    }
}
