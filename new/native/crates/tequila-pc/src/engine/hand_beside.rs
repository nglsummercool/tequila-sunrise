//! tequila-sunrise: `LARP_X_HAND_BESIDE=1`: the hand-over of a frame in its right order, and what a shorter one would need to know.
//!
//! At the end of a tick the main thread starts a graph of 112 jobs that copies the world for the thread that draws (+0x3d97300), and stands still until it is over:
//! 1.3 to 1.7 ms. In run 73 the next tick and its world began beside it, 1.13 ms sooner, and everything in the picture jumped and tore. By the program:
//!
//! * The list for the thread that draws (+0x511a40) ends with +0x511ad0: the number of the half that is written now turns over (+0xa210d10). It was handed over behind the
//!   world's start. 36 kinds of the copying jobs and nine of the world's reach a read of that number: the world's first ones could take the half that was handed over.
//! * 67 kinds of copying jobs touch what a job of the world's touches, one of the two writing (35 say so themselves: the title keeps such two from running at once, not
//!   which comes first). 37 jobs were still open when the world began: they could copy what had moved already.
//! * 41 kinds read what the tick's beginning writes on the main thread: the clock (+0x22264d0; the long job is one of about thirty), the view (+0x21b6d70).
//!
//! So 91 kinds have to be over before the next tick begins ([`BEFORE_THE_NEXT_TICK`]), and the number has to turn behind them and before the world. In 36 jobs nothing of the kind
//! was found, which is no proof (nobody followed the engine's calls through tables). The right order is the title's own, and this is it: nothing of the next tick begins before
//! the hand-over is whole. [`super::handsteps`] says in every run how much time lies behind the last of the 91: more no right order can bring.
//!
//! What would help is a shorter hand-over. The one step it hangs on in 99 of 100 (+0x229980, 0.29 ms) is a row of 29 calls on one thread: here each of them is timed, one
//! time in [`EVERY`], so that it can be cut where it is long. They are called as the title calls them, in its order.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};

use super::handsteps::now;

/// The long job's call of its body, and that body, which only calls: so the pieces below are the title's.
const LONG_JOB: (usize, [u8; 5], usize) = (0x22_998E, [0xE8, 0x1D, 0x00, 0x00, 0x00], 0x22_99B0);
const BODY_LEN: usize = 178;
/// FNV-1a of those bytes.
const BODY: u64 = 0x0a1d_8bbc_820e_568d;

fn hash_of(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

/// The hand-over's jobs (and their conditions, which never run as one) that touch what the next tick writes or that go by the number that turns over.
#[rustfmt::skip]
pub(super) const BEFORE_THE_NEXT_TICK: [usize; 91] = [
    0x1_9DB0, 0x16_4470, 0x19_3FD0, 0x1D_B7A0, 0x22_9980, 0x2A_8610, 0x30_BCC0, 0x3A_D960, 0x3A_D980, 0x43_6370, 0x44_5770, 0x44_B7E0,
    0x45_06D0, 0x49_F3F0, 0x4D_5760, 0x50_0740, 0x50_F6B0, 0x65_4C80, 0x66_9C00, 0x67_AA60, 0x7A_9F40, 0x7C_9EE0, 0x7D_ECB0, 0x7F_E850,
    0x8C_50A0, 0x8D_E420, 0x95_6CC0, 0xA0_4590, 0xA3_0530, 0xA3_1C00, 0xAC_B750, 0xB1_8F10, 0xB1_B150, 0xB3_9720, 0xC1_E8A0, 0xC6_3090,
    0xCD_83C0, 0xD6_1540, 0xDD_7EF0, 0xF1_8690, 0xF5_E240, 0xF6_AFB0, 0xF9_DC80, 0x12F_9610, 0x131_A300, 0x133_9D30, 0x135_4AA0, 0x35D_34D0,
    0x3D9_5DA0, 0x3D9_5DD0, 0x3D9_5DF0, 0x3D9_5E00, 0x3D9_5E10, 0x3D9_5E20, 0x3D9_5E30, 0x3D9_5E60, 0x3D9_5F00, 0x3D9_5F70, 0x3D9_5FB0, 0x3D9_6020,
    0x3D9_6050, 0x3D9_6080, 0x3D9_60E0, 0x3D9_6120, 0x3D9_6170, 0x3D9_6180, 0x3D9_61C0, 0x3D9_6230, 0x3D9_64B0, 0x3D9_6500, 0x3D9_6510, 0x3D9_6520,
    0x3D9_6550, 0x3D9_6570, 0x3D9_6580, 0x3D9_65F0, 0x3D9_6680, 0x3D9_66A0, 0x3D9_66C0, 0x3D9_6780, 0x3D9_67B0, 0x3D9_67E0, 0x3D9_67F0, 0x3D9_6810,
    0x3D9_6820, 0x3D9_6830, 0x3D9_6920, 0x3D9_6960, 0x3D9_69E0, 0x3D9_69F0, 0x3D9_6A20,
];

/// What a piece is given.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Given {
    Nothing,
    /// What the job was given itself: nothing in front of the first call has touched it.
    Own,
    /// The word at this place of the image.
    Word(usize),
    /// The byte so far behind where that word points.
    Byte(usize, usize),
}
use Given::{Byte, Nothing, Own, Word};

const PIECES: [(usize, Given); 29] = [
    (0x22_AD90, Own),
    (0x22_9AE0, Nothing),
    (0x22_9BD0, Nothing),
    (0x22_9B00, Nothing),
    (0x22_9A70, Nothing),
    (0x22_9D50, Nothing),
    (0x22_C070, Nothing),
    (0x22_A860, Nothing),
    (0x22_BD00, Nothing),
    (0x22_9AC0, Nothing),
    (0x22_CBA0, Nothing),
    (0x22_A3B0, Nothing),
    (0x22_AEE0, Nothing),
    (0x50E_D770, Nothing),
    (0x50E_CC40, Nothing),
    (0x22_9C20, Nothing),
    (0x22_9C60, Nothing),
    (0x22_B7A0, Nothing),
    (0x22_9AA0, Nothing),
    (0x22_9CF0, Nothing),
    (0x22_D310, Word(0x92D_7930)),
    (0x22_9E60, Nothing),
    (0x22_A2A0, Nothing),
    (0x22_9B90, Nothing),
    (0x22_9A80, Nothing),
    (0x50E_CFD0, Nothing),
    (0x22_A740, Byte(0x8FD_C570, 0x1C)),
    (0x22_9DC0, Word(0x8FD_C570)),
    (0x22_9B30, Nothing),
];

/// One of so many is timed piece by piece.
const EVERY: u32 = 8;
/// So many pieces are told of.
const TOLD: usize = 8;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static CAME: AtomicU32 = AtomicU32::new(0);
/// Since the last line: how many were timed, and each piece's time (ns).
static TIMED: AtomicU64 = AtomicU64::new(0);
static TOOK: [AtomicU64; PIECES.len()] = [const { AtomicU64::new(0) }; PIECES.len()];

/// # Safety
/// `base` is the image, whose body [`BODY`] was compared, and this is one of the title's threads in that job.
unsafe fn piece(base: usize, own: usize, (at, given): (usize, Given)) {
    // SAFETY: by contract; each word is read where the title's body reads it, right before its call.
    let given = unsafe {
        match given {
            Nothing => 0,
            Own => own,
            Word(w) => ((base + w) as *const usize).read_volatile(),
            Byte(w, behind) => usize::from(((((base + w) as *const usize).read_volatile()) as *const u8).add(behind).read_volatile()),
        }
    };
    // SAFETY: as above.
    let run: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + at) };
    run(given);
}

/// In place of the long job's body.
extern "system" fn long_job(own: usize) -> usize {
    let base = BASE.load(Relaxed);
    if !ON.load(Relaxed) || CAME.fetch_add(1, Relaxed) % EVERY != 0 {
        // SAFETY: what stood at the call.
        let body: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + LONG_JOB.2) };
        return body(own);
    }
    let mut from = now();
    for (one, took) in PIECES.iter().zip(&TOOK) {
        // SAFETY: the job the title is about to run, on its thread.
        unsafe { piece(base, own, *one) };
        let to = now();
        took.fetch_add((to - from) as u64, Relaxed);
        from = to;
    }
    TIMED.fetch_add(1, Relaxed);
    0
}

/// Since the last line.
pub(super) fn line() -> Option<String> {
    let timed = TIMED.swap(0, Relaxed);
    let took = TOOK.each_ref().map(|t| t.swap(0, Relaxed));
    if timed == 0 {
        return None;
    }
    let ms = |ns: u64| ns as f64 / 1e6 / timed as f64;
    let mut most: Vec<_> = PIECES.iter().zip(took).enumerate().collect();
    most.sort_by_key(|(n, (_, ns))| (std::cmp::Reverse(*ns), *n));
    let most: Vec<_> = most.iter().take(TOLD).map(|(n, ((at, _), ns))| format!("+{at:#x} (the {}.) {:.3}", n + 1, ms(*ns))).collect();
    Some(format!(
        "the hand-over in its right order (LARP_X_HAND_BESIDE=1): nothing of the next tick begins before it is whole. Its long step +0x229980, {timed} looked at: {:.3} ms in {} pieces, the longest (ms): {}",
        ms(took.iter().sum()),
        PIECES.len(),
        most.join(", ")
    ))
}

/// # Safety
/// The program of our build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    let Ok(value) = std::env::var("LARP_X_HAND_BESIDE") else { return };
    match value.trim() {
        "" | "0" => return,
        "1" => {}
        "2" | "3" => tracing::warn!("the engine: LARP_X_HAND_BESIDE={value} began the next tick beside the hand-over: that tore the picture (run 73) and is gone; the right order is taken, as with 1"),
        _ => {
            tracing::warn!("the engine: LARP_X_HAND_BESIDE={value} is neither 0 nor 1");
            return;
        }
    }
    // SAFETY: by contract: inside the program's code.
    if hash_of(&unsafe { ((base + LONG_JOB.2) as *const [u8; BODY_LEN]).read() }) != BODY {
        tracing::warn!("the engine: the hand-over's long step is not timed: another program");
        return;
    }
    BASE.store(base, Relaxed);
    now();
    // SAFETY: by contract; the loader compares the bytes first.
    match unsafe { larp_loader::call_site(base + LONG_JOB.0, &LONG_JOB.1, long_job as *const () as usize) } {
        Ok(()) => {
            ON.store(true, Relaxed);
            tracing::info!("the engine: the hand-over in its right order, before anything of the next tick; its long step is timed in {} pieces, one in {EVERY} (LARP_X_HAND_BESIDE=1)", PIECES.len());
        }
        Err(e) => tracing::warn!("the engine: the hand-over's long step is not timed: {e}"),
    }
}

#[cfg(test)]
mod tests;
