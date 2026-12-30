//! Which of the title's passes go to a queue of the card that only computes (tequila-sunrise).
//!
//! A word of the title's has a bit for each pass that may, eleven of them. The thread that prepares a frame has a list of steps before it hands the frame
//! over to those that record. One step copies the word for them; later ones ask the word itself and keep the answer for the same frame. So the word may
//! only change between the last step and the hand-over ([`CALL`]): written right behind the copy, as upstream did for measuring, one frame at each change
//! would have the copy of one word and the kept answers of the other, and one pass picks its list by the one and what it waits for by the other.
//! What the passes are and what they cost beside the graphics queue: `docs/PC_RENDER.md`, "the title's asynchronous compute for some of its passes only".
//! That was measured at 4K on another card with an end of a frame beside the next one, which is not how it runs here. So the ways take turns in play
//! (`render::sides`, `LARP_X_SELF_TEST=async+early`), and the better one stays for that run:
//!
//! * `async`: the new way is none of them (all on the graphics queue).
//! * `early`: the new way is the two before the geometry, which lost nothing in any measurement; the old one what `async` came to.
//!
//! `LARP_X_SIDE_RR=<word>` (in hexadecimal; `dc4d`): while Ray Reconstruction at the end of a frame runs beside the next one, only these of the title's passes
//! go to a queue that computes, the others to the graphics queue. Beside 5.6 ms of Ray Reconstruction a culling program of 3.6 us took 1,501, sixteen lists
//! of culling 18.7 ms together, and the graphics queue stood 4.8 ms in one frame for what the first of them and the foam behind them were to say (run 68,
//! `key-7-card.txt`; the same lists on the graphics queue took 0.6 ms in run 69). `dc4d` leaves out just those two bits, `0x2` and `0x200`. The late passes
//! stay: at 2560x1440 the end of the last frame is through 2 ms before they begin. (At 4K on another card it was not, and they lost: the table in
//! `docs/PC_RENDER.md`.) A queue that stands is not all lost, for Ray Reconstruction is quicker meanwhile, so it is to be tested in
//! turns: `LARP_X_SELF_TEST=side`.
//!
//! Where nobody asks for any of this nothing of the title's is changed, neither code nor word. The picture is the same: the same programs run with the same data.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};

use larp_loader::callhook;

/// The hand-over: this call comes once a frame, when all steps are over (what follows is the next frame's).
const CALL: usize = 0x03d9_73c1;
const HAND_OVER: usize = 0x0051_1a40;
/// The function that copies the word:
/// `xor eax, eax; cmp byte [on], 0; je +6; mov eax, [word]; mov [copy], eax; ret`
const COPY: usize = 0x0262_9530;
const COPY_CODE: [u8; 24] =
    [0x31, 0xC0, 0x80, 0x3D, 0x20, 0xA4, 0x31, 0x08, 0x00, 0x74, 0x06, 0x8B, 0x05, 0x9F, 0xFA, 0x08, 0x05, 0x89, 0x05, 0x9D, 0xFA, 0x08, 0x05, 0xC3];
/// The word, and whether any pass goes there at all.
const WORD: usize = 0x076b_8fe0;
const IS_ON: usize = 0x0a94_3959;

/// The two before the geometry.
const EARLY: u32 = 0x808;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The title's own word, and what we wrote last.
static OWN: AtomicU32 = AtomicU32::new(0);
static WROTE: AtomicU32 = AtomicU32::new(0);
static TOUCHED: AtomicBool = AtomicBool::new(false);

/// The word for a frame, by whose turn it is, and else by what runs beside it (`rays`: the passes that may go to a computing queue then).
fn word(own: u32, off: Option<bool>, early: Option<bool>, rays: Option<u32>) -> u32 {
    match (early, off) {
        (Some(true), _) => own & EARLY,
        (_, Some(true)) => 0,
        _ => own & rays.unwrap_or(u32::MAX),
    }
}

/// `LARP_X_SIDE_RR`.
fn read_rays(said: Option<&str>) -> Option<u32> {
    let said = said?.trim();
    u32::from_str_radix(said.strip_prefix("0x").unwrap_or(said), 16).ok()
}

fn asked_for_rays() -> Option<u32> {
    static ASKED: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| read_rays(std::env::var("LARP_X_SIDE_RR").ok().as_deref()))
}

/// The passes that stay there in this frame, if that is not for the title to say.
fn beside_rays() -> Option<u32> {
    #[cfg(test)]
    if let Some(rays) = RAYS.get() {
        return rays;
    }
    asked_for_rays().filter(|_| crate::render::ends_with_rays() && !crate::render::takes_turns_as_before("side"))
}

#[cfg(test)]
thread_local! {
    /// What a test has [`beside_rays`] say on its own thread.
    static RAYS: std::cell::Cell<Option<Option<u32>>> = const { std::cell::Cell::new(None) };
}

/// Whether some of these passes go to the graphics queue by it.
pub(crate) fn leaves(passes: u32) -> bool {
    asked_for_rays().is_some_and(|rays| rays & passes != passes)
}

/// Whether `LARP_X_SIDE_RR` is there ([`crate::render`]'s self-test asks).
pub(crate) fn goes_by_rays() -> bool {
    asked_for_rays().is_some()
}

/// What is to be written where `now` stands, and what the title's own word is.
fn turns(now: u32, own: u32, wrote: u32, touched: bool, off: Option<bool>, early: Option<bool>, rays: Option<u32>) -> (u32, u32) {
    // (Something else than we wrote: the title said it.)
    let own = if touched && now == wrote { own } else { now };
    (word(own, off, early, rays), own)
}

unsafe extern "C" fn before_hand_over(_: *mut callhook::Regs) {
    let base = BASE.load(Relaxed);
    if base != 0 {
        turn(base);
    }
}

fn turn(base: usize) {
    let (off, early, rays) = (crate::render::way("async"), crate::render::way("early"), beside_rays());
    let touched = TOUCHED.load(Relaxed);
    if !touched && off.is_none() && early.is_none() && rays.is_none() {
        return;
    }
    let at = (base + WORD) as *const AtomicU32;
    // SAFETY: an aligned word of the program's data, which is mapped for good; the title reads it whole.
    let at = unsafe { &*at };
    let now = at.load(Relaxed);
    let (to, own) = turns(now, OWN.load(Relaxed), WROTE.load(Relaxed), touched, off, early, rays);
    OWN.store(own, Relaxed);
    // (Not at each turn of a test: when Ray Reconstruction begins and ends.)
    static SAID: AtomicBool = AtomicBool::new(false);
    let with = goes_by_rays() && crate::render::ends_with_rays();
    if SAID.swap(with, Relaxed) != with {
        if with {
            let some = own & asked_for_rays().unwrap_or(u32::MAX);
            tracing::info!("side queue: the passes that go beside the graphics queue are {some:#x} of {own:#x} from here on: Ray Reconstruction runs beside the next frame");
        } else {
            tracing::info!("side queue: all of them again ({own:#x}), as the title has it");
        }
    }
    if to != now {
        at.store(to, Relaxed);
    }
    WROTE.store(to, Relaxed);
    TOUCHED.store(true, Relaxed);
}

/// Whether the ways can take turns: the call is ours, and the title computes beside the graphics queue at all.
pub(crate) fn takes_turns() -> bool {
    let base = BASE.load(Relaxed);
    // SAFETY: a byte of the program's data, as above.
    base != 0 && unsafe { ((base + IS_ON) as *const u8).read_volatile() } != 0
}

/// # Safety
/// As [`super::install`].
pub(super) unsafe fn install(base: usize) {
    if !cfg!(test) && !goes_by_rays() && !["async", "early"].iter().any(|name| crate::render::takes_turns(name)) {
        return;
    }
    // SAFETY: the program of this build is mapped at `base`.
    let found = unsafe { std::slice::from_raw_parts((base + COPY) as *const u8, COPY_CODE.len()) };
    if found != COPY_CODE {
        tracing::warn!("side queue: other code where the title says which passes go there; it stays as it is");
        return;
    }
    // SAFETY: by contract; the call is compared.
    let put = unsafe { callhook::redirect_call(base + CALL, base + HAND_OVER, before_hand_over) };
    match put {
        Ok(()) => BASE.store(base, Relaxed),
        Err(why) => tracing::warn!("side queue: {why}; it stays as it is"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_s_word_comes_back_when_its_turn_does() {
        const ALL: u32 = 0xDE4F;
        let (mut at, mut own, mut wrote, mut touched) = (ALL, 0, 0, false);
        let mut rays = None;
        let mut one = |at: &mut u32, off, early| {
            let (to, is) = turns(*at, own, wrote, touched, off, early, rays);
            (*at, own, wrote, touched) = (to, is, to, true);
            to
        };
        assert_eq!(one(&mut at, Some(true), None), 0);
        assert_eq!(one(&mut at, Some(false), None), ALL);
        assert_eq!(one(&mut at, Some(true), None), 0);
        // (Then the other test, on top of what the first one came to.)
        assert_eq!(one(&mut at, Some(true), Some(true)), 0x808);
        assert_eq!(one(&mut at, Some(true), Some(false)), 0);
        assert_eq!(one(&mut at, Some(false), Some(true)), 0x808);
        assert_eq!(one(&mut at, None, None), ALL);
        // The title says something else: that counts from then on.
        at = 0x1808;
        assert_eq!(one(&mut at, Some(false), None), 0x1808);
        assert_eq!(one(&mut at, Some(true), None), 0);
        assert_eq!(one(&mut at, Some(false), None), 0x1808);
        // Beside Ray Reconstruction some passes stay, of those the title has; its own word comes back when that is switched off.
        rays = Some(0x808);
        let mut one = |at: &mut u32, rays| {
            let (to, is) = turns(*at, own, wrote, touched, None, None, rays);
            (*at, own, wrote, touched) = (to, is, to, true);
            to
        };
        assert_eq!([rays, rays, None, None, Some(0), rays, None].map(|r| one(&mut at, r)), [0x808, 0x808, 0x1808, 0x1808, 0, 0x808, 0x1808]);
        at = ALL;
        assert_eq!([rays, None, Some(0x2_0000)].map(|r| one(&mut at, r)), [0x808, ALL, 0]);
        assert_eq!(["808", " 0x808 ", "0", "", "x"].map(|s| read_rays(Some(s))), [Some(0x808), Some(0x808), Some(0), None, None]);
        assert_eq!(read_rays(None), None);
    }

    /// The title's own copy, and our thunk at the hand-over, really run here.
    #[test]
    #[ignore = "needs the game's program (TEQUILA_TEST_PROGRAM)"]
    fn a_frame_has_one_word_for_all_its_steps() {
        let base = crate::engine::program_tests::lay_out().base;
        // SAFETY: the test's own copy of the program. The title's hand-over is left out (it returns at once); the copy needs nothing else of the title's.
        let (copies, hands_over, word, copy) = unsafe {
            install(base);
            callhook::patch_bytes(base + HAND_OVER, &[0x48], &[0xC3]).unwrap();
            ((base + IS_ON) as *mut u8).write(1);
            let at = |rva: usize| &*((base + rva) as *const AtomicU32);
            let to = ((base + CALL + 1) as *const i32).read_unaligned();
            let thunk = (base + CALL + 5).wrapping_add_signed(to as isize);
            assert_ne!(thunk, base + HAND_OVER, "the call is ours");
            let run = |at: usize| std::mem::transmute::<usize, extern "C" fn()>(at);
            (run(base + COPY), run(thunk), at(WORD), at(WORD + 4))
        };
        assert_eq!(BASE.load(Relaxed), base);
        assert!(takes_turns());
        word.store(0xDE4F, Relaxed);
        // By what a frame was prepared and is recorded. (What a later step keeps is the word as it is then.)
        let frame = |name: &str, new: Option<bool>| {
            crate::render::has_turn(name, new);
            copies();
            let kept = word.load(Relaxed);
            hands_over();
            assert_eq!(copy.load(Relaxed), kept, "one frame, two words");
            kept
        };
        assert_eq!(frame("async", None), 0xDE4F);
        assert_eq!(frame("async", Some(true)), 0xDE4F);
        assert_eq!(frame("async", Some(true)), 0);
        assert_eq!(frame("async", Some(false)), 0);
        assert_eq!(frame("early", Some(true)), 0xDE4F);
        assert_eq!(frame("early", None), 0x808);
        for _ in 0..1000 {
            assert_eq!(frame("async", None), 0xDE4F);
        }
        // (The player switches Ray Reconstruction on in one frame and off in another: each is of one word.)
        RAYS.set(Some(Some(0x808)));
        assert_eq!([(); 3].map(|()| frame("async", None)), [0xDE4F, 0x808, 0x808]);
        RAYS.set(Some(None));
        assert_eq!([(); 3].map(|()| frame("async", None)), [0x808, 0xDE4F, 0xDE4F]);
        RAYS.set(None);
        crate::render::has_turn("async", None);
    }

    #[test]
    fn the_code_reads_the_word_we_write() {
        let rel = |at: usize| i32::from_le_bytes(COPY_CODE[at..at + 4].try_into().unwrap()) as i64;
        assert_eq!(COPY as i64 + 9 + rel(4), IS_ON as i64);
        assert_eq!(COPY as i64 + 17 + rel(13), WORD as i64);
        assert_eq!(COPY as i64 + 23 + rel(19), WORD as i64 + 4);
        assert!(!takes_turns() || BASE.load(Relaxed) != 0);
    }
}
