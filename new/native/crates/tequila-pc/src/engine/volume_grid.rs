//! The picture in which the title marches through fog and light shafts, made so that its thirds come out even.
//!
//! The picture is 3/8 of the drawn one, or with `volumetrics_raymarch_resolution_unclamped` half of it (+0x1eed8f0). Half of that is marched each
//! frame, and three by three pixels of it share one cell of a volume. Its programs write cell = pixel / 3 but look the cells up by their place in
//! the whole picture. The two agree only if the half is three times the volume, to the pixel. On the console it is (2560 x 1440 drawn: 960 x 540, 480 x 270,
//! 160 x 90). Drawn at 2560 x 1440 with the half it is not (1280, 640, 214): light and what stands before it part towards the right edge, by eight drawn
//! pixels at the end. The title rounds up to 4; here the half is rounded up to 12 (1284, 642, 214), which 4 leaves as it is.
//!
//! Only the two calls that ask for the drawn size in the branch of the setting are taken: with the setting off not one of them runs.
//! `LARP_VOLUME_GRID=0` leaves the title as it is, and the setting held off (`settings/held.rs`).
use std::sync::atomic::{AtomicUsize, Ordering::*};

/// `cmp byte [rbx+198h], 1 ; jne ; mov rcx, rbx ; call width ; mov rcx, rbx ; mov esi, eax ; call height ; vmovd xmm0, eax ; vpinsrd xmm0, xmm0, esi, 1 ;
/// vpsrld ; vpaddd ; vpsrad xmm0, xmm0, 1` : the branch of the setting, from its question to its half.
const BRANCH: (usize, [u8; 51]) = (
    0x1ee_d98a,
    [
        0x80, 0xbb, 0x98, 0x01, 0x00, 0x00, 0x01, 0x75, 0x2c, 0x48, 0x89, 0xd9, 0xe8, 0x25, 0x74, 0x8c, 0xfe, 0x48, 0x89, 0xd9, 0x89, 0xc6, 0xe8, 0xdb, 0x73, 0x8c,
        0xfe, 0xc5, 0xf9, 0x6e, 0xc0, 0xc4, 0xe3, 0x79, 0x22, 0xc6, 0x01, 0xc5, 0xf1, 0x72, 0xd0, 0x1f, 0xc5, 0xf9, 0xfe, 0xc1, 0xc5, 0xf9, 0x72, 0xe0, 0x01,
    ],
);
const WIDTH: (usize, [u8; 16]) = (0x7b_4dc0, [0x56, 0x48, 0x83, 0xec, 0x50, 0x4c, 0x8d, 0x44, 0x24, 0x3c, 0x48, 0x8d, 0x54, 0x24, 0x40, 0x48]);
const HEIGHT: (usize, [u8; 16]) = (0x7b_4d80, [0x56, 0x48, 0x83, 0xec, 0x50, 0x48, 0x8d, 0x54, 0x24, 0x3c, 0x48, 0x8d, 0x44, 0x24, 0x38, 0x48]);
/// Where in [`BRANCH`] the two calls lie.
const CALLS: [usize; 2] = [12, 22];

type Size = unsafe extern "C" fn(usize) -> i32;
static TITLE: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// The drawn size the title is to halve: its half is the next multiple of 12.
fn even(drawn: i32) -> i32 {
    if (1..=1 << 16).contains(&drawn) { ((drawn / 2 + 11) / 12).max(1) * 24 } else { drawn }
}

unsafe extern "C" fn width(this: usize) -> i32 {
    // SAFETY: the function this call named, with its own argument.
    even(unsafe { std::mem::transmute::<usize, Size>(TITLE[0].load(Acquire))(this) })
}

unsafe extern "C" fn height(this: usize) -> i32 {
    // SAFETY: as above.
    even(unsafe { std::mem::transmute::<usize, Size>(TITLE[1].load(Acquire))(this) })
}

/// # Safety
/// The program of this build is mapped at `base`, for good, and nothing of it runs yet.
pub(super) unsafe fn install(hash: &str, base: usize) {
    if std::env::var("LARP_VOLUME_GRID").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        return tracing::info!("title patch: volumetric full resolution left as the title has it, and off (LARP_VOLUME_GRID=0)");
    }
    if !crate::title::BUILD.eq_ignore_ascii_case(hash) {
        return tracing::warn!("title patch: volumetric full resolution left out, and held off: another build of the game");
    }
    // SAFETY: by contract; all of these lie inside the program of this build.
    let is = |at: usize, bytes: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) == bytes };
    if !is(BRANCH.0, &BRANCH.1) || !is(WIDTH.0, &WIDTH.1) || !is(HEIGHT.0, &HEIGHT.1) {
        return tracing::warn!("title patch: volumetric full resolution left out, and held off: the title's bytes are not the ones expected");
    }
    TITLE[0].store(base + WIDTH.0, Release);
    TITLE[1].store(base + HEIGHT.0, Release);
    for (at, ours) in CALLS.into_iter().zip([width as *const () as usize, height as *const () as usize]) {
        let bytes: [u8; 5] = BRANCH.1[at..at + 5].try_into().unwrap();
        // SAFETY: a direct call of this image, compared above; ours has the called function's signature.
        if let Err(e) = unsafe { larp_loader::call_site(base + BRANCH.0 + at, &bytes, ours) } {
            return tracing::warn!("title patch: volumetric full resolution held off: title+{:#x} not patched: {e}", BRANCH.0 + at);
        }
    }
    crate::settings::mended("volumetrics_raymarch_resolution_unclamped");
    tracing::info!("title patch: volumetric full resolution with even thirds (LARP_VOLUME_GRID=0 leaves it out)");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the title makes of a drawn size with the setting on: marched picture, half, volume (+0x1eed9af and on).
    fn made(drawn: i32) -> [i32; 3] {
        let march = (drawn / 2 + 3) & !3;
        [march, march / 2, (march / 2 + 2) / 3]
    }

    #[test]
    fn the_thirds_come_out_even_at_every_size() {
        for drawn in 24..=7680 {
            let [march, half, third] = made(even(drawn));
            assert_eq!(half, 3 * third, "{drawn}");
            assert!((0..12).contains(&(march - drawn / 2)), "{drawn}: no smaller than half, less than 12 more");
            if made(drawn)[1] == 3 * made(drawn)[2] {
                assert_eq!(made(drawn), [march, half, third], "{drawn}: what was right stays");
            }
        }
    }

    #[test]
    fn the_sizes_drawn_here() {
        assert_eq!([1968, 1104].map(|v| made(even(v))), [[984, 492, 164], [552, 276, 92]]);
        assert_eq!([1968, 1104].map(made), [1968, 1104].map(|v| made(even(v))), "nothing to mend there");
        assert_eq!([2560, 1440].map(made), [[1280, 640, 214], [720, 360, 120]]);
        assert_eq!([2560, 1440].map(|v| made(even(v))), [[1284, 642, 214], [720, 360, 120]]);
        assert_eq!([0, -4, i32::MAX].map(even), [0, -4, i32::MAX]);
    }

    #[test]
    fn the_calls_ask_for_width_and_height() {
        for (at, to) in CALLS.into_iter().zip([WIDTH.0, HEIGHT.0]) {
            assert_eq!(BRANCH.1[at], 0xe8);
            let by = i32::from_le_bytes(BRANCH.1[at + 1..at + 5].try_into().unwrap());
            assert_eq!((BRANCH.0 + at + 5) as i64 + i64::from(by), to as i64);
        }
    }

    /// The title's own instructions from the question for the setting to the half run here, over drawn sizes of the test's.
    #[test]
    #[ignore = "wants the game's program: TEQUILA_TEST_PROGRAM"]
    fn in_the_title_s_program_only_the_setting_s_branch_changes() {
        let base = crate::engine::program_tests::lay_out().base;
        const SIZES: usize = 0x7b_4e10;
        const ENTRY: usize = 0x7b_4f00;
        // SAFETY: memory of the test's own, all of it writable and runnable; the stack stands as the title has it at those calls.
        unsafe {
            let put = |at: usize, b: &[u8]| std::ptr::copy_nonoverlapping(b.as_ptr(), (base + at) as *mut u8, b.len());
            // In place of the function both sizes come from: the fourth argument gets the width, the fifth the height.
            // `mov eax, [rcx] ; mov [r9], eax ; mov eax, [rcx+4] ; mov r10, [rsp+28h] ; mov [r10], eax ; ret`
            put(SIZES, &[0x8b, 0x01, 0x41, 0x89, 0x01, 0x8b, 0x41, 0x04, 0x4c, 0x8b, 0x54, 0x24, 0x28, 0x41, 0x89, 0x02, 0xc3]);
            // `push rbx ; push rsi ; mov rbx, rcx ; call the branch ; vmovq rax, xmm0 ; pop rsi ; pop rbx ; ret`
            let mut entry = vec![0x53, 0x56, 0x48, 0x89, 0xcb, 0xe8];
            entry.extend((BRANCH.0 as i32 - (ENTRY as i32 + 10)).to_le_bytes());
            entry.extend([0xc4, 0xe1, 0xf9, 0x7e, 0xc0, 0x5e, 0x5b, 0xc3]);
            put(ENTRY, &entry);
            put(BRANCH.0 + BRANCH.1.len(), &[0xc3]);
            // The other branch: `mov eax, -1 ; vmovd xmm0, eax ; ret`.
            put(0x1ee_d9bf, &[0xb8, 0xff, 0xff, 0xff, 0xff, 0xc5, 0xf9, 0x6e, 0xc0, 0xc3]);
            install(crate::title::BUILD, base);
            let halves = |w: i32, h: i32, on: bool| {
                let mut asked = [0u32; 128];
                (asked[0], asked[1], asked[0x198 / 4]) = (w as u32, h as u32, on.into());
                let v = std::mem::transmute::<usize, unsafe extern "C" fn(*const u32) -> u64>(base + ENTRY)(asked.as_ptr());
                [(v >> 32) as i32, v as i32]
            };
            assert_eq!(halves(1968, 1104, true), [984, 552]);
            assert_eq!(halves(2560, 1440, true), [1284, 720]);
            assert_eq!(halves(1706, 960, true), [864, 480]);
            assert_eq!(halves(3840, 2160, true), [1920, 1080]);
            assert_eq!(halves(2560, 1440, false), [0, -1], "the other branch is reached as before");
        }
        assert_eq!(crate::settings::held_for_test("volumetrics_raymarch_resolution_unclamped", 1.0), Some(1.0));
    }
}
