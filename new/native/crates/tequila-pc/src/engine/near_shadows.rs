//! The sun's near shadows out of the depth picture, followed to the end of their ray where the player asks for more of them.
//!
//! `directional_screen_space_shadow_quality` runs from 0 to 1 (+0x5ad0b50 cuts off what lies above) and says between two numbers of the game's own
//! data how long the ray is, how dark it makes and how many samples it takes. The programs never ask for the number of samples: they always take
//! twelve, the first four of them for a sixth of the ray. A flag of theirs (16 in the word at +0x84de780, which stands there as 0x18D6 for good) lets the
//! other eight count only what light shines through. So a car, a person or a wall gives a shadow that ends at a sixth of the ray, at once: not seen
//! while the ray is short, a cut edge once it is long. With the flag taken out all twelve count for everything, as the programs do it themselves
//! for what is far away.
//!
//! TAKEN BACK after run 72 (pictures of the real programs): the far eight take every solid thing for 2.25 % of its distance thick and smear
//! grey beside the shadows of wires, posts and kerbs, and the ray-traced or mapped shadow has those things anyway. So the flag stays the title's, and what
//! the level still does is its own: the length of the rays of people (0.035 to 0.17). `LARP_SUN_NEAR_SHADOWS=whole` takes the flag out as in patch 10,
//! while the level is above 0.
//! `LARP_SUN_NEAR_SHADOWS=0` leaves the title as it is, and the level held at 0 (`settings/held.rs`).
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

use larp_loader::callhook::{Regs, redirect_call};

/// The function that takes the level (`vmovss xmm1, [1.0] ; vxorps ; vminss ...`).
const LEVEL: (usize, [u8; 16]) = (0x5ad_0b50, [0xc5, 0xfa, 0x10, 0x0d, 0x80, 0x63, 0x4f, 0x00, 0xc5, 0xe8, 0x57, 0xd2, 0xc5, 0xf2, 0x5d, 0xc8]);
/// Its two calls: settings made current, and the numbers read from the game's data.
const CALLS: [(usize, [u8; 5]); 2] = [(0x5ad_0a6e, [0xe8, 0xdd, 0x00, 0x00, 0x00]), (0x15e_b1cf, [0xe8, 0x7c, 0x59, 0x4e, 0x04])];
/// A call in the function that fills the programs' block (+0xf66bb0), ahead of both places where it reads the word.
const BEFORE_READ: (usize, usize) = (0xf6_6dc0, 0x22_eca0);
/// Those two (`cmp byte [word], 0`, `mov eax, [word]`), and the two that write it (`mov dword [word], 18D6h`): no others in the program.
const READS: [(usize, &[u8]); 4] = [
    (0xf6_6dd8, &[0x80, 0x3d, 0xa1, 0x79, 0x57, 0x07, 0x00]),
    (0xf6_735a, &[0x8b, 0x05, 0x20, 0x74, 0x57, 0x07]),
    (0x5c4_2bdb, &[0xc7, 0x05, 0x9b, 0xbb, 0x89, 0x02, 0xd6, 0x18, 0x00, 0x00]),
    (0x5c4_2dcd, &[0xc7, 0x05, 0xa9, 0xb9, 0x89, 0x02, 0xd6, 0x18, 0x00, 0x00]),
];
const WORD: usize = 0x84d_e780;
/// Four groups (near, ray-traced far, far, people) of eleven numbers: samples, length and darkness (now, least, most each) and two cutoffs.
const NUMBERS: usize = 0x84d_e6b8;

const AS_THE_TITLE: u32 = 0x18d6;
const ALL_TWELVE: u32 = AS_THE_TITLE & !16;

static NOW: AtomicU32 = AtomicU32::new(0);
static TITLE_LEVEL: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
static WHOLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the word should be. None: as it is (also where it is neither of the two, so that nothing of another meaning is written over).
fn word(level: f32, is: u32, whole: bool) -> Option<u32> {
    let want = if whole && level > 0.0 { ALL_TWELVE } else { AS_THE_TITLE };
    (is != want && matches!(is, AS_THE_TITLE | ALL_TWELVE)).then_some(want)
}

/// In place of the function that takes the level.
unsafe extern "C" fn level(level: f32) {
    // SAFETY: the function this call named, with its own argument.
    unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(f32)>(TITLE_LEVEL.load(Acquire))(level) };
    NOW.store(level.to_bits(), Release);
    if level > 0.0 {
        say(level);
    }
}

/// The numbers the game's data holds, which no file here shows: told when they are others than before, a few times at most.
fn say(level: f32) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    static TIMES: AtomicU32 = AtomicU32::new(0);
    let at = BASE.load(Acquire) + NUMBERS;
    // SAFETY: 44 numbers of the title's own data, mapped for good and lying on multiples of four.
    let n: [f32; 44] = std::array::from_fn(|i| f32::from_bits(unsafe { AtomicU32::from_ptr((at + 4 * i) as *mut u32) }.load(Relaxed)));
    let mark = n.iter().fold(level.to_bits() | 1, |h, v| (h ^ v.to_bits()).wrapping_mul(0x0100_0193).rotate_left(5)) | 1;
    if LAST.swap(mark, Relaxed) == mark || TIMES.fetch_add(1, Relaxed) >= 4 {
        return;
    }
    for (name, g) in ["near", "ray-traced far", "far", "people"].iter().zip(n.chunks_exact(11)) {
        tracing::info!(
            "sun near shadows: level {level}: {name}: length {} ({} to {}), darkness {} ({} to {}), samples {} ({} to {}, not used), cutoffs {} {}",
            g[3], g[4], g[5], g[6], g[7], g[8], g[0], g[1], g[2], g[9], g[10]
        );
    }
}

/// Before the block of the programs is filled.
unsafe extern "C" fn before_read(_: *mut Regs) {
    // SAFETY: the word, of the title's own data, mapped for good and lying on a multiple of four.
    let at = unsafe { AtomicU32::from_ptr((BASE.load(Acquire) + WORD) as *mut u32) };
    if let Some(want) = word(f32::from_bits(NOW.load(Acquire)), at.load(Relaxed), WHOLE.load(Relaxed)) {
        at.store(want, Relaxed);
    }
}

/// # Safety
/// The program of this build is mapped at `base`, for good, and nothing of it runs yet.
pub(super) unsafe fn install(hash: &str, base: usize) {
    if std::env::var("LARP_SUN_NEAR_SHADOWS").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        return tracing::info!("title patch: sun near shadows left as the title has them, and at 0 (LARP_SUN_NEAR_SHADOWS=0)");
    }
    if !crate::title::BUILD.eq_ignore_ascii_case(hash) {
        return tracing::warn!("title patch: sun near shadows left out, and held at 0: another build of the game");
    }
    // SAFETY: by contract; all of these lie inside the program of this build.
    let is = |at: usize, bytes: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) == bytes };
    if !is(LEVEL.0, &LEVEL.1) || !CALLS.iter().all(|(at, b)| is(*at, b)) || !READS.iter().all(|(at, b)| is(*at, b)) {
        return tracing::warn!("title patch: sun near shadows left out, and held at 0: the title's bytes are not the ones expected");
    }
    let whole = std::env::var("LARP_SUN_NEAR_SHADOWS").is_ok_and(|v| v.trim() == "whole");
    WHOLE.store(whole, Relaxed);
    BASE.store(base, Release);
    TITLE_LEVEL.store(base + LEVEL.0, Release);
    // SAFETY: by contract; it compares the call itself.
    if let Err(e) = unsafe { redirect_call(base + BEFORE_READ.0, base + BEFORE_READ.1, before_read) } {
        return tracing::warn!("title patch: sun near shadows left out, and held at 0: {e}");
    }
    for (at, bytes) in &CALLS {
        // SAFETY: a direct call of this image, compared above; ours has the called function's signature.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, bytes, level as *const () as usize) } {
            // (The level stays held at 0, where neither of the parts already in does anything.)
            return tracing::warn!("title patch: sun near shadows held at 0: title+{at:#x} not patched: {e}");
        }
    }
    crate::settings::mended("directional_screen_space_shadow_quality");
    let how = if whole { "follow cars, people and walls along the whole ray" } else { "run as the title has them" };
    tracing::info!("title patch: sun near shadows above 0 {how} (LARP_SUN_NEAR_SHADOWS: 0 holds them at 0, whole = the whole ray)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_nothing_the_word_is_never_written() {
        for level in [0.0, -0.0, -1.0, f32::NAN] {
            assert_eq!(word(level, AS_THE_TITLE, true), None);
            assert_eq!(word(level, ALL_TWELVE, true), Some(AS_THE_TITLE), "back when the player turns it down");
        }
        for level in [0.25, 1.0, 3.0] {
            assert_eq!(word(level, AS_THE_TITLE, true), Some(0x18c6));
            assert_eq!(word(level, ALL_TWELVE, true), None);
            assert_eq!(word(level, AS_THE_TITLE, false), None, "as the title has it, whatever the level");
        }
        for other in [0, 0x18d7, 0x10d6] {
            assert_eq!((word(0.0, other, true), word(1.0, other, true), word(1.0, other, false)), (None, None, None));
        }
    }

    #[test]
    fn the_calls_and_the_reads_name_what_is_meant() {
        for (at, b) in CALLS {
            assert_eq!(at as i64 + 5 + i64::from(i32::from_le_bytes(b[1..].try_into().unwrap())), LEVEL.0 as i64);
        }
        for ((at, b), disp) in READS.iter().zip([2, 2, 2, 2]) {
            assert_eq!(at + b.len() + i32::from_le_bytes(b[disp..disp + 4].try_into().unwrap()) as usize, WORD);
        }
        assert_eq!(WORD - NUMBERS, 4 * 50);
    }

    /// The title's own function for the level and the first call of the one that fills the block run here, with made-up numbers.
    #[test]
    #[ignore = "wants the game's program: TEQUILA_TEST_PROGRAM"]
    fn in_the_title_s_program_the_level_turns_the_flag() {
        let base = crate::engine::program_tests::lay_out().base;
        // SAFETY: memory of the test's own, all of it writable and runnable; whole instructions, called with the stack as the title has it there.
        unsafe {
            let put = |at: usize, b: &[u8]| std::ptr::copy_nonoverlapping(b.as_ptr(), (base + at) as *mut u8, b.len());
            // `sub rsp, 8` ahead of the call, `add rsp, 8 ; ret` after it.
            for at in [CALLS[0].0, CALLS[1].0, BEFORE_READ.0] {
                put(at - 4, &[0x48, 0x83, 0xec, 0x08]);
                put(at + 5, &[0x48, 0x83, 0xc4, 0x08, 0xc3]);
            }
            put(BEFORE_READ.1, &[0xc3]);
            let word = AtomicU32::from_ptr((base + WORD) as *mut u32);
            word.store(AS_THE_TITLE, Relaxed);
            let numbers = (base + NUMBERS) as *mut f32;
            for g in 0..4 {
                for (i, v) in [0.0, 4.0, 12.0, 0.0, 0.1, 0.5, 0.0, 0.2, 0.8, 0.02, 0.03].into_iter().enumerate() {
                    numbers.add(11 * g + i).write(v);
                }
            }
            install(crate::title::BUILD, base);
            WHOLE.store(true, Relaxed);
            let fill = || std::mem::transmute::<usize, unsafe extern "C" fn()>(base + BEFORE_READ.0 - 4)();
            for (from, _) in CALLS {
                let set = |v: f32| std::mem::transmute::<usize, unsafe extern "C" fn(f32)>(base + from - 4)(v);
                for (level, length, is) in [(0.0, 0.1, 0x18d6), (1.0, 0.5, 0x18c6), (3.0, 0.5, 0x18c6), (0.5, 0.3, 0x18c6), (0.0, 0.1, 0x18d6)] {
                    set(level);
                    fill();
                    assert_eq!(word.load(Relaxed), is, "level {level}");
                    for g in 0..4 {
                        assert!((numbers.add(11 * g + 3).read() - length).abs() < 1e-6, "level {level}, group {g}: the title's own reckoning");
                    }
                }
            }
        }
        assert_eq!(crate::settings::held_for_test("directional_screen_space_shadow_quality", 1.0), Some(1.0));
    }
}
