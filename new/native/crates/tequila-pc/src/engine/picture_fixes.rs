//! Three mistakes of the title's own in the picture, put right where they are made. Each has a switch of its own and is on unless that says `0` or
//! `off`; nothing is written unless the code around the place is the code we know. No draw, no pass and no program more or less.
//!
//! * `LARP_FIRST_WAY`: the way a thing came since the last frame is kept for the filter of the ray-traced sun shadows. A thing just made has no old
//!   place, so its way is its whole place on the map; and what stands still is not written again. So the shadows of a fence or a palm that came into
//!   view go without the filter, as dots. The first way, and one of 64 metres or more in one frame, is none here.
//! * `LARP_WATER_GLASS`: glass is drawn again behind the water with a copy of the scene to show through it, and the title binds its black picture over
//!   that copy: windows are black with the camera under water. The test that decides reads the flag that this pass alone sets.
//! * `LARP_PHONE_EXPOSURE`: every look a script sets makes the brightness jump to its target for three frames. The phone's look no longer does.
//!
//! From Clancy 2.2.0 (`apps/clancy/src/picture_fixes.rs`, 64209480, by ka1qux), which has the first from mandy (MandyFR; 8f69786b5 by OreoFR) and the
//! other two from coroq (Coroq; 761f18cf, c8f3d200). All GPL-3.0-or-later. (Its fourth, fast turns of the camera, is `turn_limit` in [`super::small`].)

use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize, Ordering::*};

const WAY_SWITCH: &str = "LARP_FIRST_WAY";
const GLASS_SWITCH: &str = "LARP_WATER_GLASS";
const PHONE_SWITCH: &str = "LARP_PHONE_EXPOSURE";

/// Code of the title's at an offset.
type Code = (usize, &'static [u8]);

/// The end of the packing of the way in `eax`, and its store at +0F4h of the thing in `rdi`.
const WAY: Code = (0x8_FBCB, &[0x45, 0x09, 0xD3, 0x41, 0x81, 0xE3, 0x00, 0xFC, 0xFB, 0xFF, 0x44, 0x09, 0xD8, 0x89, 0x87, 0xF4, 0x00, 0x00, 0x00, 0xEB, 0x05]);
const WAY_STORE: Code = (0x8_FBD8, &[0x89, 0x87, 0xF4, 0x00, 0x00, 0x00]);
/// Where the way begins to be 64 metres: the top five bits are its exponent, over 24, and its largest part has nine bits.
const FAR: u32 = 22 << 27;
/// Called in place of the store: `eax` the way, `rdi` the thing, `rsi` its old matrix, whose place in whole metres is three numbers from +30h. No
/// register and no flag changes.
#[rustfmt::skip]
const STORE: [u8; 46] = {
    let far = FAR.to_le_bytes();
    [
        0x9C,                                 // pushfq
        0x3D, far[0], far[1], far[2], far[3], // cmp eax, FAR
        0x73, 0x12,                           // jae still
        0x83, 0x7E, 0x30, 0x00, 0x75, 0x18,   // cmp dword [rsi+30h], 0; jne moved
        0x83, 0x7E, 0x34, 0x00, 0x75, 0x12,   // cmp dword [rsi+34h], 0; jne moved
        0x83, 0x7E, 0x38, 0x00, 0x75, 0x0C,   // cmp dword [rsi+38h], 0; jne moved
        // still:
        0xC7, 0x87, 0xF4, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // mov dword [rdi+0F4h], 0
        0x9D, 0xC3,                           // popfq; ret
        // moved:
        0x89, 0x87, 0xF4, 0x00, 0x00, 0x00,   // mov [rdi+0F4h], eax
        0x9D, 0xC3,                           // popfq; ret
    ]
};

/// `pass | 20h == 2Bh`: glass, or glass in a mirror, gets the black picture (`esi` the pass, `edi` whether it is the one behind the water).
const BLACK_BEHIND: Code = (0x20_5046, &[0x89, 0xF0, 0x83, 0xC8, 0x20, 0x83, 0xF8, 0x2B]);
/// `lea eax, [rsi-0Bh]; and al, 0DFh; or al, dil`: as before, and not behind the water.
const SCENE_BEHIND: [u8; 8] = [0x8D, 0x46, 0xF5, 0x24, 0xDF, 0x40, 0x08, 0xF8];
const GLASS_AROUND: [Code; 4] = [
    (0x20_4CC0, &[0x89, 0xD6]),
    (0x20_4CD8, &[0x44, 0x89, 0xCF, 0x44, 0x89, 0xC5]),
    BLACK_BEHIND,
    (0x20_504E, &[0x0F, 0x84, 0xEA, 0x02, 0x00, 0x00, 0x89, 0xE9, 0x89, 0xFA, 0x41, 0x89, 0xD8]),
];

/// A script's look set by name, one cleared, and the brightness asked to jump, each whole.
#[rustfmt::skip]
const SET: Code = (0x3C2_3680, &[
    0x48, 0x83, 0xEC, 0x28, 0x89, 0xCA, 0x48, 0x8D, 0x0D, 0x33, 0x32, 0xF2, 0x06, 0xE8, 0xAE, 0xE9, 0xA5, 0xFC, 0x89, 0x05, 0x6C, 0x84, 0xF2, 0x06,
    0xC7, 0x05, 0x6A, 0x84, 0xF2, 0x06, 0xFF, 0xFF, 0xFF, 0xFF, 0xB9, 0x03, 0x00, 0x00, 0x00, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0x40, 0xA2, 0xF5, 0x01,
]);
const SET_ENTRY: usize = 6;
#[rustfmt::skip]
const CLEAR: Code = (0x3C3_5F40, &[
    0x48, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x80, 0x3F, 0xB9, 0x03, 0x00, 0x00, 0x00, 0x48, 0x89, 0x05, 0xAE, 0x5B, 0xF1, 0x06,
    0xC7, 0x05, 0xAC, 0x5B, 0xF1, 0x06, 0xFF, 0xFF, 0xFF, 0xFF, 0xC6, 0x05, 0xB1, 0x5B, 0xF1, 0x06, 0x00, 0xE9, 0x84, 0x79, 0xF4, 0x01,
]);
const CLEAR_ENTRY: usize = 10;
const ASK: Code = (0x5B7_D8F0, &[0x89, 0x0D, 0x0A, 0xBF, 0xAD, 0x01, 0xC3]);
/// The frames the brightness still jumps for, and the look in place (-1: none).
const AT_ONCE: usize = 0x765_9800;
const LOOK: usize = 0xAB4_BB04;
/// The frames asked for, and the name of the phone's look.
const ASKED: u32 = 3;
const PHONES: u32 = 0x89FC_4A95;
const NO_LOOK: i32 = -1;

static BASE: AtomicUsize = AtomicUsize::new(0);
static TITLE_SET: AtomicUsize = AtomicUsize::new(0);
static TITLE_CLEAR: AtomicUsize = AtomicUsize::new(0);
static PHONE_LOOK: AtomicI32 = AtomicI32::new(NO_LOOK);

/// Runs `title`; where the look is the phone's, the count it asked for goes back to what it was.
fn eased<R>(at_once: &AtomicU32, phone: bool, title: impl FnOnce() -> R) -> R {
    let before = at_once.load(Relaxed);
    let result = title();
    if phone {
        _ = at_once.compare_exchange(ASKED, before, Relaxed, Relaxed);
    }
    result
}

fn is_phone(look: i32, phone: i32) -> bool {
    look != NO_LOOK && look == phone
}

fn at_once() -> &'static AtomicU32 {
    // SAFETY: an aligned number of the program's data, which is mapped for good.
    unsafe { AtomicU32::from_ptr((BASE.load(Relaxed) + AT_ONCE) as *mut u32) }
}

fn look() -> i32 {
    // SAFETY: as in [`at_once`].
    unsafe { ((BASE.load(Relaxed) + LOOK) as *const i32).read_volatile() }
}

extern "system" fn set(name: u32) -> u64 {
    // SAFETY: the title's own function, kept as this was put before it.
    let title: extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute(TITLE_SET.load(Acquire)) };
    let phone = name == PHONES;
    let result = eased(at_once(), phone, || title(name));
    if phone {
        PHONE_LOOK.store(look(), Relaxed);
    }
    result
}

extern "system" fn clear() -> u64 {
    // SAFETY: as in [`set`].
    let title: extern "system" fn() -> u64 = unsafe { std::mem::transmute(TITLE_CLEAR.load(Acquire)) };
    eased(at_once(), is_phone(look(), PHONE_LOOK.load(Relaxed)), || title())
}

fn wanted(said: Option<&str>) -> bool {
    !said.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Whether the switch is on and the title's code at `base` is that of `codes`.
///
/// # Safety
/// As [`install`].
unsafe fn may(switch: &str, base: usize, codes: &[Code]) -> bool {
    if !wanted(std::env::var(switch).ok().as_deref()) {
        tracing::info!("the picture: left as the title has it ({switch})");
        return false;
    }
    // SAFETY: by contract.
    let same = codes.iter().all(|&(at, code)| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code);
    if !same {
        tracing::warn!("the picture: other code than the one we know; it stays as it is ({switch})");
    }
    same
}

/// Puts the three in place.
///
/// # Safety
/// The program of this build is mapped at `base`, for good, and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    let said = |switch: &str, done: Result<(), larp_loader::DetourError>| match done {
        Ok(()) => tracing::info!("the picture: put right ({switch})"),
        Err(why) => tracing::warn!("the picture: it stays as it is ({switch}): {why}"),
    };
    // SAFETY: by contract; the code around each place is compared here, and that at the place once more by the loader. The stub stands for one whole
    // store and changes nothing else; the glass's test is as long as the one it stands for and ends in the flag the next jump reads; `set` and `clear`
    // have the signatures of the functions they stand before.
    unsafe {
        if may(WAY_SWITCH, base, &[WAY]) {
            said(WAY_SWITCH, larp_loader::call_stub(base + WAY_STORE.0, WAY_STORE.1, &STORE));
        }
        if may(GLASS_SWITCH, base, &GLASS_AROUND) {
            said(GLASS_SWITCH, larp_loader::patch(base + BLACK_BEHIND.0, BLACK_BEHIND.1, &SCENE_BEHIND));
        }
        if may(PHONE_SWITCH, base, &[SET, CLEAR, ASK]) {
            BASE.store(base, Relaxed);
            let first = larp_loader::detour(base + CLEAR.0, &CLEAR.1[..CLEAR_ENTRY], &[], clear as *const () as usize, &TITLE_CLEAR);
            let both = first.and_then(|()| larp_loader::detour(base + SET.0, &SET.1[..SET_ENTRY], &[], set as *const () as usize, &TITLE_SET));
            said(PHONE_SWITCH, both);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn VirtualAlloc(at: *const u8, len: usize, how: u32, protect: u32) -> *mut u8;
    }

    /// `code` in a page of its own, kept.
    fn page_of(code: &[u8]) -> usize {
        // SAFETY: a page (commit and reserve, all rights) longer than the code.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), 0x1000, 0x3000, 0x40);
            assert!(!page.is_null());
            std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
            page as usize
        }
    }

    #[test]
    fn the_code_goes_where_the_table_says() {
        let to = |(at, code): Code, i: usize, end: usize| (at + end).wrapping_add_signed(i32::from_le_bytes(code[i..i + 4].try_into().unwrap()) as isize);
        assert_eq!(&WAY.1[WAY_STORE.0 - WAY.0..][..6], WAY_STORE.1);
        assert_eq!((to(SET, 20, 24), to(SET, 44, 48)), (LOOK, ASK.0));
        assert_eq!((to(CLEAR, 18, 22), to(CLEAR, 40, 44)), (LOOK, ASK.0));
        assert_eq!(to(ASK, 2, 6), AT_ONCE);
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" Off ")) && !wanted(Some("0")));
    }

    #[test]
    fn the_phone_leaves_the_brightness_as_it_was_and_nothing_else_does() {
        for (phone, before, title, after) in [(true, 0, ASKED, 0), (true, 2, ASKED, 2), (false, 0, ASKED, ASKED), (true, 0, 2, 2)] {
            let count = AtomicU32::new(before);
            eased(&count, phone, || count.store(title, Relaxed));
            assert_eq!(count.load(Relaxed), after, "{phone} {before} {title}");
        }
        assert!(is_phone(3553, 3553) && !is_phone(63, 3553) && !is_phone(NO_LOOK, NO_LOOK));
    }

    #[test]
    fn only_glass_behind_the_water_keeps_the_scene_behind_it() {
        let run = |test: &[u8], pass: u32, after: bool| {
            // push rsi; push rdi; mov esi, ecx; mov edi, edx; the test; sete al; movzx eax, al; pop rdi; pop rsi; ret
            let code = [&[0x56, 0x57, 0x89, 0xCE, 0x89, 0xD7], test, &[0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0, 0x5F, 0x5E, 0xC3]].concat();
            // SAFETY: the code above.
            let f: extern "system" fn(u32, u32) -> u32 = unsafe { std::mem::transmute(page_of(&code)) };
            f(pass, 0xA5A5_A500 | u32::from(after)) != 0
        };
        for pass in [0x0C, 0x0E, 0x0B, 0x2B] {
            let glass = pass == 0x0B || pass == 0x2B;
            for after in [false, true] {
                assert_eq!(run(BLACK_BEHIND.1, pass, after), glass);
                assert_eq!(run(&SCENE_BEHIND, pass, after), glass && !after, "{pass:#x} {after}");
            }
        }
    }

    /// The title's packing: a sign and eight bits for each part, one exponent for the three.
    fn pack(way: [f32; 3]) -> u32 {
        let most = way.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let exponent = if most == 0.0 { 0 } else { (most.log2().floor() as i32 + 16).clamp(0, 31) };
        way.iter().enumerate().fold((exponent as u32) << 27, |word, (i, v)| {
            let part = (v.abs() / 2f32.powi(exponent - 24)) as u32 & 0x1FE;
            word | (part | u32::from(*v < 0.0)) << (9 * i)
        })
    }

    #[test]
    fn a_first_place_is_no_way_and_real_ways_stay() {
        let code = page_of(&STORE);
        let stored = |old: [i32; 3], way: u32| {
            let mut matrix = [0i32; 16];
            matrix[12..15].copy_from_slice(&old);
            matrix[15] = 0x1234;
            let mut thing = [0xAAAA_AAAAu32; 0x40];
            for flags in [0x202u64, 0x202 | 0x8D5] {
                let (mut a, mut after) = (u64::from(way) | 0x55 << 32, flags);
                // SAFETY: the stub reads the matrix, writes the thing and returns.
                unsafe {
                    std::arch::asm!(
                        "push {flags}", "popfq", "call {code}", "pushfq", "pop {flags}",
                        code = in(reg) code, flags = inout(reg) after,
                        inout("rax") a, in("rsi") matrix.as_ptr(), in("rdi") thing.as_mut_ptr(),
                    );
                }
                assert_eq!((a, after & 0x8D5), (u64::from(way) | 0x55 << 32, flags & 0x8D5));
            }
            assert!(thing.iter().enumerate().all(|(i, v)| i == 0xF4 / 4 || *v == 0xAAAA_AAAA));
            thing[0xF4 / 4]
        };
        assert!(pack([0.0, -63.9, 1.0]) < FAR && pack([0.0, -64.0, 1.0]) >= FAR);
        let made = pack([-5332.0, 3505.0, 66.0]);
        assert_eq!([stored([0; 3], made), stored([0; 3], pack([12.0, -30.0, 5.0])), stored([-5332, 3505, 66], made)], [0; 3]);
        for way in [[0.0f32; 3], [0.024, -0.05, 0.0], [1.5, 0.2, -0.01], [-10.0, 12.0, 3.0], [0.0, 63.0, -63.0]] {
            for old in [[-5332, 3505, 66], [7, 0, 0], [0, -7, 0], [0, 0, 7]] {
                assert_eq!(stored(old, pack(way)), pack(way), "{way:?} from {old:?}");
            }
        }
    }
}
