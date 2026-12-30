//! The net that moves the faces runs beside the graphics queue (tequila-sunrise, `LARP_X_PASSES=80`; off when missing).
//!
//! The title computes a small net for the faces near the camera: 184 to 637 jobs of a few microseconds, one behind the other, 0.16 to 0.35 ms at the
//! beginning of each frame in which the card is hardly filled (run 61, five marks). It has all it takes to send that to a queue that only computes: bit
//! 0x80 of its word of passes, a signal in front, one behind, and a wait of the graphics queue before the heads. The bit is not set in its word.
//!
//! **The word is left alone**, for setting the bit there could stop the card. The net's job ([`NET`]) asks for the bit and keeps the answer in a byte; the
//! heads' job ([`HEADS`]) looks at that byte and waits for the net's signal if it is 1. The two are recorded by different threads in any order, so the
//! heads may see the answer of the frame before, and a frame without the net's job would wait for a signal that nobody sends. (Jobs of the net's kind
//! come 1.83 times a frame in calm places and twice in busy ones, run 61; the other function of that kind is +0x4413b0.) So here the byte is what
//! counts: nought when a frame's first job is queued, while nobody records; what the frame is to have when the net's own job is queued, which is before
//! the heads' job is; and the title's question is answered with the byte. Then both jobs see the same in each frame, whatever was before.
//!
//! `LARP_X_SELF_TEST=passes,40` has it take turns with the title's own way in play.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering::*};

/// The functions of the two jobs, and where a job's record has its function. (The title's calling of it, +0x43c3890: `mov edx, [rcx + 0x18]; mov rax, [rcx + 8]`.
/// Those bytes cannot be looked at here: `order.rs` has compared them and put its own hook there by now. Without that hook nobody calls [`queued`].)
const NET: usize = 0x00d3_ac60;
const HEADS: usize = 0x00c0_2530;
const FUNCTION_AT: usize = 8;
/// Where the net's job asks for bit 0x80 (`call`), all that asks for it.
const ASKS: usize = 0x00d3_adc3;
const ASKS_CODE: [u8; 5] = [0xE8, 0x48, 0x6C, 0x25, 0x01];
/// The byte with the answer; where it is written (`mov [kept], cl`) and read (`cmp byte [kept], 1`).
const KEPT: usize = 0x0993_0500;
const WRITES: (usize, [u8; 6]) = (0x04e7_f425, [0x88, 0x0D, 0xD5, 0x10, 0xAB, 0x04]);
const READS: (usize, [u8; 7]) = (0x03ef_cb45, [0x80, 0x3D, 0xB4, 0x39, 0xA3, 0x05, 0x01]);
/// 1 while the title computes beside the graphics queue at all.
const IS_ON: usize = 0x0a94_3959;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The heads' job of this frame was queued. And: it once came before the net's, so nothing is done here any more.
static HEADS_CAME: AtomicBool = AtomicBool::new(false);
static GONE: AtomicBool = AtomicBool::new(false);
/// The net is beside the graphics queue in this frame.
static NOW: AtomicBool = AtomicBool::new(false);
/// Frames with the net beside the graphics queue, and frames in all, since the last line of the log.
static BESIDE: AtomicU32 = AtomicU32::new(0);
static FRAMES: AtomicU32 = AtomicU32::new(0);
const SAYS: u32 = 18_000;

fn kept(base: usize) -> &'static AtomicU8 {
    // SAFETY: a byte of the program's data, which is mapped for good.
    unsafe { &*((base + KEPT) as *const AtomicU8) }
}

/// The byte when a job with this function is queued: `None`, it stays.
fn step(net: bool, heads: bool, wants: bool, heads_came: &AtomicBool, gone: &AtomicBool) -> Option<bool> {
    if heads {
        heads_came.store(true, Relaxed);
    }
    if !net {
        return None;
    }
    if heads_came.load(Relaxed) {
        gone.store(true, Relaxed);
    }
    Some(wants && !gone.load(Relaxed))
}

/// A frame's first job is about to be queued, and nobody records.
pub(super) fn begins() {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    kept(base).store(0, Release);
    // (The frame before had the net's signal and no job that waits for it. It does no harm once; it is not known what it does each frame.)
    if NOW.swap(false, Relaxed) && !HEADS_CAME.load(Relaxed) && !GONE.swap(true, Relaxed) {
        tracing::warn!("the net for the faces: a frame had it and no job of the heads; the net stays on the graphics queue from now on");
    }
    HEADS_CAME.store(false, Relaxed);
    if FRAMES.fetch_add(1, Relaxed) + 1 == SAYS {
        FRAMES.store(0, Relaxed);
        tracing::info!("the net for the faces: beside the graphics queue in {} of {SAYS} frames", BESIDE.swap(0, Relaxed));
    }
}

/// The job with this record is about to be queued; the thread that queues them.
///
/// # Safety
/// The title's record of a job.
pub(super) unsafe fn queued(record: usize) {
    let base = BASE.load(Relaxed);
    if base == 0 || record == 0 {
        return;
    }
    // SAFETY: by contract; and the byte is the program's.
    let (function, on) = unsafe { (((record + FUNCTION_AT) as *const usize).read(), ((base + IS_ON) as *const u8).read_volatile() == 1) };
    let was_gone = GONE.load(Relaxed);
    let wants = on && crate::render::way("passes").unwrap_or(true);
    let Some(now) = step(function == base + NET, function == base + HEADS, wants, &HEADS_CAME, &GONE) else { return };
    kept(base).store(now.into(), Release);
    NOW.store(now, Relaxed);
    if now {
        BESIDE.fetch_add(1, Relaxed);
    }
    if !was_gone && GONE.load(Relaxed) {
        tracing::warn!("the net for the faces: the heads' job is queued before the net's; the net stays on the graphics queue from now on");
    }
}

/// In place of the title's question for bit 0x80.
extern "system" fn asks() -> u32 {
    let base = BASE.load(Relaxed);
    u32::from(base != 0 && kept(base).load(Acquire) == 1)
}

/// Whether the ways can take turns.
pub(crate) fn takes_turns() -> bool {
    let base = BASE.load(Relaxed);
    // SAFETY: a byte of the program's data.
    base != 0 && !GONE.load(Relaxed) && unsafe { ((base + IS_ON) as *const u8).read_volatile() } == 1
}

/// What `LARP_X_PASSES` asks for: whether the net is among it, and bits that are not served here.
fn read(said: &str) -> Option<(bool, u32)> {
    let word = u32::from_str_radix(said.trim().trim_start_matches("0x"), 16).ok()?;
    Some((word & 0x80 != 0, word & !0x80))
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize) {
    let Some(said) = std::env::var("LARP_X_PASSES").ok().filter(|v| !v.trim().is_empty()) else { return };
    let Some((net, others)) = read(&said) else {
        tracing::warn!("LARP_X_PASSES={said}: not a hexadecimal number; nothing is changed");
        return;
    };
    if others != 0 {
        tracing::warn!("LARP_X_PASSES: only 80 (the net for the faces) can be added; {others:#x} is left out");
    }
    if !net {
        return;
    }
    // SAFETY: the program of this build is mapped at `base` and does not run yet.
    let is = |at: usize, code: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    if !(is(ASKS, &ASKS_CODE) && is(WRITES.0, &WRITES.1) && is(READS.0, &READS.1)) {
        tracing::warn!("the net for the faces: other code where the title asks for its pass; it stays as it is");
        return;
    }
    // SAFETY: by contract; the call is compared, and `asks` stands in for a function without arguments that answers in `al`.
    match unsafe { larp_loader::call_site(base + ASKS, &ASKS_CODE, asks as *const () as usize) } {
        Ok(()) => {
            BASE.store(base, Release);
            tracing::info!("the net for the faces runs beside the graphics queue (LARP_X_PASSES=80)");
        }
        Err(why) => tracing::warn!("the net for the faces: {why}; it stays as it is"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame as its jobs are queued: what the byte is behind each of them.
    fn frame(jobs: &str, wants: bool, gone: &AtomicBool) -> Vec<u8> {
        let (mut byte, came) = (0u8, AtomicBool::new(false));
        jobs.chars()
            .map(|c| {
                if let Some(now) = step(c == 'n', c == 'h', wants, &came, gone) {
                    byte = now.into();
                }
                byte
            })
            .collect()
    }

    #[test]
    fn the_heads_wait_only_where_the_net_s_job_is_there_and_beside() {
        let gone = AtomicBool::new(false);
        assert_eq!(frame("oonoh", true, &gone), [0, 0, 1, 1, 1]);
        // A frame without the net's job, behind one that had it: nobody signals, nobody waits.
        assert_eq!(frame("oooh", true, &gone), [0; 4]);
        assert_eq!(frame("oonoh", false, &gone), [0; 5]);
        assert_eq!(frame("nh", true, &gone), [1, 1]);
        assert!(!gone.load(Relaxed));
        // The heads first: not in that frame, and never again.
        assert_eq!(frame("ohn", true, &gone), [0; 3]);
        assert!(gone.load(Relaxed));
        assert_eq!(frame("nh", true, &gone), [0; 2]);
    }

    #[test]
    fn only_the_net_can_be_asked_for() {
        assert_eq!(read("80"), Some((true, 0)));
        assert_eq!(read(" 0xa0 "), Some((true, 0x20)));
        assert_eq!(read("de4f"), Some((false, 0xde4f)));
        assert_eq!(read("faces"), None);
    }

    #[test]
    fn the_code_reads_and_writes_the_byte_we_do() {
        let rel = |code: &[u8]| i32::from_le_bytes(code[..4].try_into().unwrap()) as i64;
        assert_eq!(WRITES.0 as i64 + 6 + rel(&WRITES.1[2..]), KEPT as i64);
        assert_eq!(READS.0 as i64 + 7 + rel(&READS.1[2..]), KEPT as i64);
        assert_eq!(ASKS as i64 + 5 + rel(&ASKS_CODE[1..]), 0x01f9_1a10);
    }
}
