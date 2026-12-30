//! The lamps' ray-traced shadows (`rt_local_shadows` above Low) of both passes reach the light; `LARP_X_LAMP_SHADOWS_JOINED=0` leaves the title's way.
//!
//! Above Low the title traces and cleans twice (+0x14280c0): what is in the scene of rays, then hair and what is not in it. The second mask is bound to
//! slots of its own (+0x50d0b93), and none of the 240 programs of the tiled lighting we have reads those: the shadows of all that are missing. So behind the
//! last cleaning the recorder joins both masks (`render/lamps_join.rs`): the map goes over the second pass's, the texels go into the atlas that the title
//! uses only without ray-traced lamp shadows. Two places of the title's code are changed for it, and only if the setting is above Low in this run:
//!
//! - +0x14281b9, where the title asks whether the second pass can be traced (`RtLocalShadows_SceneReady`): we hear the answer. (It cleans the second mask
//!   whatever the answer was.)
//! - +0x50d09ad, where it picks the map and the atlas for the light: ours while [`JOINED`] says that the last masks were joined, else its own.
//!
//! The title's bytes at all places these addresses come from are compared first; another build is left alone.
//!
//! The places and what they mean are from PengVIn 0.3.1 (`crates/pengvin-game/src/rt_local_shadows.rs`, GPL-3.0-or-later), which has them from Hufflez's
//! Linux build (graphics.rt-local-shadows-unpack, -bind, -resolve). Changed here: nothing is called behind the cleaning (our recorder sees its dispatch),
//! the answer about the scene is heard and not asked for again, and the stub is shorter.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering::*};

/// In the title's image.
mod rva {
    /// `rt_local_shadows` is above Low (written once, at the start); the second pass runs; two tiles share a place of an atlas.
    pub const TRACED: usize = 0x8d5_9c29;
    pub const SECOND: usize = 0x8d7_aae0;
    pub const PAIRS: usize = 0x6b5_3208;
    /// Which of the two masks of the first pass this frame's is.
    pub const TURN: usize = 0x8d4_2238;
    /// The targets: the first pass's maps and atlases, the second's map and atlas, and the atlas of the way without rays.
    pub const FIRST_MAPS: usize = 0x8d4_20b0;
    pub const FIRST_ATLASES: usize = 0x8d4_2090;
    pub const SECOND_MAP: usize = 0x8d4_20d0;
    pub const SECOND_ATLAS: usize = 0x8d4_2080;
    pub const ATLAS: usize = 0x8d4_1ff0;
    pub const TLS_INDEX: usize = 0x6e0_8b2c;
    /// `RtLocalShadows_SceneReady`, and the call of it that decides about the second pass.
    pub const SCENE_READY: usize = 0x49_be10;
    pub const ASKS_SCENE: usize = 0x142_81b9;
    /// `cmovne r8, rax ; mov eax, [TLS_INDEX]`: behind the first the light's atlas is `[r8]`; its map is `r15`.
    pub const PICKS: usize = 0x50d_09ad;
}

const ASKS_SCENE: [u8; 5] = [0xe8, 0x52, 0x3c, 0x07, 0xff];
const PICKS: [u8; 10] = [0x4c, 0x0f, 0x45, 0xc0, 0x8b, 0x05, 0x75, 0x81, 0xd3, 0x01];

/// The title's code that names all of the above.
const CODE: [(usize, &[u8]); 7] = [
    // `cmp byte [TRACED], 1 ; jne ; test byte [SECOND], 1 ; jne`: whether the second pass is traced.
    (0x142_80d9, &[0x80, 0x3d, 0x49, 0x1b, 0x93, 0x07, 0x01, 0x75, 0x0d, 0xf6, 0x05, 0xf7, 0x29, 0x95, 0x07, 0x01, 0x0f, 0x85, 0xca, 0x00, 0x00, 0x00]),
    // `call SCENE_READY ; test al, al ; je ; mov cl, 1 ; call (trace)`.
    (rva::ASKS_SCENE, &[0xe8, 0x52, 0x3c, 0x07, 0xff, 0x84, 0xc0, 0x0f, 0x84, 0x29, 0xff, 0xff, 0xff, 0xb1, 0x01, 0xe8, 0x43, 0x03, 0x00, 0x00]),
    (
        rva::SCENE_READY,
        &[
            0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x0d, 0x3d, 0x2c, 0x03, 0x08, 0x48, 0x85, 0xc9, 0x74, 0x14, 0x31, 0xd2, 0xe8, 0x49, 0xc7, 0xb3, 0x04, 0x84, 0xc0, 0x74, 0x09, 0x48,
            0x83, 0xc4, 0x28, 0xe9, 0x8c, 0xfb, 0xa0, 0x04, 0x31, 0xc0, 0x48, 0x83, 0xc4, 0x28, 0xc3,
        ],
    ),
    // `mov r13, [SECOND_MAP]`.
    (0x142_a4a2, &[0x4c, 0x8b, 0x2d, 0x27, 0x7c, 0x91, 0x07]),
    // Which program cleans: `movzx eax, byte [PAIRS] ; mov ecx, (how) ; ... ; mov edi, 10h ; ... ; test bpl, bpl ; ... ; lea eax, [rax + 2 rax] ;
    // lea eax, [rcx + rax + 10h] ; cmove edi, eax`: the second pass has the sixteenth, `CS_DenoiseShadowMaskLDS`.
    (
        0x142_b8d6,
        &[
            0x0f, 0xb6, 0x05, 0x2b, 0x79, 0x72, 0x05, 0x8b, 0x0d, 0xbd, 0x69, 0x91, 0x07, 0x0f, 0xb6, 0x15, 0xc3, 0x65, 0x91, 0x07, 0xbf, 0x10, 0x00, 0x00, 0x00, 0x41, 0xb8, 0x0f,
            0x09, 0x00, 0x00, 0x4d, 0x8b, 0x8b, 0x68, 0x0c, 0x00, 0x00, 0x83, 0xe0, 0x01, 0x40, 0x84, 0xed, 0x4d, 0x8b, 0x93, 0x70, 0x0c, 0x00, 0x00, 0x8d, 0x04, 0x40, 0x8d, 0x44,
            0x01, 0x10, 0x0f, 0x44, 0xf8,
        ],
    ),
    // `test bpl, bpl ; je ; lea rax, [SECOND_ATLAS]`: what the cleaning wrote is read from here on.
    (0x142_bedc, &[0x40, 0x84, 0xed, 0x74, 0x09, 0x48, 0x8d, 0x05, 0x98, 0x61, 0x91, 0x07]),
    // The pick for the light, from `mov eax, [TURN]` to `mov rax, [rdx + 8 rax]`.
    (
        0x50d_096d,
        &[
            0x8b, 0x05, 0xc5, 0x18, 0xc7, 0x03, 0x83, 0x3d, 0x26, 0x19, 0xc7, 0x03, 0x00, 0x89, 0xcb, 0x48, 0x8d, 0x0d, 0x2d, 0x17, 0xc7, 0x03, 0x4c, 0x8d, 0x05, 0x96, 0x17, 0xc7,
            0x03, 0x48, 0x8d, 0x15, 0xff, 0x16, 0xc7, 0x03, 0x49, 0x8b, 0x3c, 0xc0, 0x4c, 0x8b, 0x3c, 0xc1, 0x48, 0x8d, 0x04, 0xc2, 0x4c, 0x8d, 0x05, 0x4c, 0x16, 0xc7, 0x03, 0x65,
            0x48, 0x8b, 0x14, 0x25, 0x58, 0x00, 0x00, 0x00, 0x4c, 0x0f, 0x45, 0xc0, 0x8b, 0x05, 0x75, 0x81, 0xd3, 0x01, 0x4d, 0x8b, 0x30, 0x48, 0x8b, 0x04, 0xc2,
        ],
    ),
];

/// The image, once both places are changed. 0: nothing is.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Where [`rva::SCENE_READY`] is.
static SCENE: AtomicUsize = AtomicUsize::new(0);
/// The title was told that the second pass can be traced, and no cleaning was seen since.
static READY: AtomicU8 = AtomicU8::new(0);
/// How often that was so when it was told again, and when the log says it.
static UNSEEN: AtomicU32 = AtomicU32::new(0);
const OFTEN: u32 = 300;
/// The light takes the joined mask. Read by [`stub`].
static JOINED: AtomicU8 = AtomicU8::new(0);

/// `None`: it is off. `Some(true)`: of both passes the darker counts (`min`), not their product.
fn mode() -> Option<bool> {
    static MODE: OnceLock<Option<bool>> = OnceLock::new();
    *MODE.get_or_init(|| mode_of(std::env::var("LARP_X_LAMP_SHADOWS_JOINED").ok().as_deref()))
}

fn mode_of(value: Option<&str>) -> Option<bool> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "no" | "false") => None,
        value => Some(value == Some("min")),
    }
}

pub(crate) fn darker() -> bool {
    mode() == Some(true)
}

/// The setting is above Low in this run: chosen so, and not held down (`settings/held.rs`; the title's own is Low).
fn above_low() -> bool {
    crate::settings::given("rt_local_shadows", 0.0).is_some_and(|v| v > 0.0)
}

fn matches(base: usize, size: usize, at: usize, bytes: &[u8]) -> bool {
    // SAFETY: inside the mapped image (checked against its size).
    at.checked_add(bytes.len()).is_some_and(|end| end <= size) && unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } == bytes
}

/// Changes both places of the title image of `size` bytes at `base`. Call before the title runs.
pub(super) fn install(base: usize, size: usize) {
    // (At Low there is no second pass, and nothing is touched or said.)
    if !above_low() {
        return;
    }
    if mode().is_none() {
        tracing::info!("title patch: the lamps' ray-traced shadows of hair and what rays do not see stay out of the light (LARP_X_LAMP_SHADOWS_JOINED=0)");
        return;
    }
    match joins(base, size) {
        Ok(()) => tracing::info!("title patch: the lamps' ray-traced shadows of both passes are joined for the light (LARP_X_LAMP_SHADOWS_JOINED=0 leaves it out)"),
        Err(e) => tracing::warn!("title patch: the lamps' ray-traced shadows stay as the title has them: {e}"),
    }
}

fn joins(base: usize, size: usize) -> Result<(), String> {
    if let Some((at, _)) = CODE.iter().find(|(at, bytes)| !matches(base, size, *at, bytes)) {
        return Err(format!("the bytes at +{at:#x} are not the ones expected (another build?)"));
    }
    SCENE.store(base + rva::SCENE_READY, Release);
    let stub = stub(JOINED.as_ptr() as u64, (base + rva::TLS_INDEX) as u64);
    // SAFETY: the title's code, compared above, and nothing of it runs yet. The first is a direct call of a function without arguments, for which ours stands
    // in; the second are two whole instructions that nothing jumps into (the only ways in are from in front), which the stub does too: behind them the title
    // sets r14 and the flags anew, so it may use both.
    unsafe {
        larp_loader::call_site(base + rva::ASKS_SCENE, &ASKS_SCENE, scene_ready as *const () as usize).map_err(|e| format!("+{:#x}: {e}", rva::ASKS_SCENE))?;
        larp_loader::call_stub(base + rva::PICKS, &PICKS, &stub).map_err(|e| format!("+{:#x}: {e}", rva::PICKS))?;
    }
    BASE.store(base, Release);
    Ok(())
}

/// In the place of the title's question: its own answer, which we hear.
extern "system" fn scene_ready() -> u8 {
    // SAFETY: the title's function, compared in [`joins`] before anybody could come here; it takes nothing and gives a truth value.
    let said = unsafe { std::mem::transmute::<usize, extern "system" fn() -> u8>(SCENE.load(Acquire))() };
    hears(said);
    said
}

/// (Once a frame.)
fn hears(said: u8) {
    if READY.swap(said, AcqRel) == 0 {
        return;
    }
    // The last frame's second mask was traced, and nobody saw a program clean it: the light has the title's own mask.
    joined(false);
    if UNSEEN.fetch_add(1, Relaxed) == OFTEN {
        tracing::warn!("the lamps' ray-traced shadows of the second pass are traced, but the program that cleans them was not seen: they stay out of the light");
    }
}

/// What stands in for [`PICKS`]; it is called with the flags of the title's comparison. With the joined mask r8 stays at [`rva::ATLAS`], and r15, the map, is
/// what [`rva::SECOND_MAP`] holds now.
fn stub(joined: u64, tls_index: u64) -> Vec<u8> {
    let between = (rva::SECOND_MAP - rva::ATLAS) as u32;
    [
        &[0x4d, 0x89, 0xc6][..],       // mov r14, r8
        &[0x4c, 0x0f, 0x45, 0xc0],     // cmovne r8, rax
        &[0x48, 0xb8],                 // mov rax, joined
        &joined.to_le_bytes(),
        &[0x80, 0x38, 0x00],           // cmp byte [rax], 0
        &[0x74, 0x0a],                 // je +10
        &[0x4d, 0x89, 0xf0],           // mov r8, r14
        &[0x4d, 0x8b, 0xbe],           // mov r15, [r14 + between]
        &between.to_le_bytes(),
        &[0x48, 0xb8],                 // mov rax, tls_index
        &tls_index.to_le_bytes(),
        &[0x8b, 0x00],                 // mov eax, [rax]
        &[0xc3],                       // ret
    ]
    .concat()
}

/// The masks as objects of the title's API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Masks {
    pub(crate) first_map: usize,
    pub(crate) first_atlas: usize,
    pub(crate) second_atlas: usize,
    /// Read, and the joined map written over it.
    pub(crate) second_map: usize,
    /// What is written.
    pub(crate) atlas: usize,
}

/// Whether both places are changed: else there is nothing to join in this run.
#[inline]
pub(crate) fn armed() -> bool {
    BASE.load(Relaxed) != 0
}

/// Behind a dispatch of the program that cleans the second pass's mask, on the thread that recorded it: what there is to join. `None`: nothing this time
/// (that program ran for something else, or the title could not trace the second pass).
pub(crate) fn asks() -> Option<Result<Masks, &'static str>> {
    let base = BASE.load(Acquire);
    let ready = READY.swap(0, AcqRel);
    // SAFETY: the title's own places ([`CODE`] names them), which it reads in the function that has just recorded the dispatch.
    unsafe {
        let byte = |at: usize| ((base + at) as *const u8).read_volatile();
        if base == 0 || byte(rva::TRACED) != 1 || byte(rva::SECOND) & 1 == 0 || ready == 0 {
            return None;
        }
        if byte(rva::PAIRS) & 1 != 0 {
            return Some(Err("two tiles share a place"));
        }
        let turn = ((base + rva::TURN) as *const u32).read_volatile() as usize;
        if turn > 1 {
            return Some(Err("the first pass has more than two masks"));
        }
        let of = |at: usize| object(((base + at) as *const usize).read_volatile());
        let all = Masks {
            first_map: of(rva::FIRST_MAPS + 8 * turn),
            first_atlas: of(rva::FIRST_ATLASES + 8 * turn),
            second_atlas: of(rva::SECOND_ATLAS),
            second_map: of(rva::SECOND_MAP),
            atlas: of(rva::ATLAS),
        };
        let there = [all.first_map, all.first_atlas, all.second_atlas, all.second_map, all.atlas].iter().all(|&o| o != 0);
        Some(if there { Ok(all) } else { Err("a mask is not there") })
    }
}

/// A target of the title's: its texture at +8, and of that the API's object at +0x20. 0: there is none.
///
/// # Safety
/// `target` is nought or one of the title's targets.
unsafe fn object(target: usize) -> usize {
    // SAFETY: the caller's.
    unsafe {
        let texture = if target == 0 { 0 } else { ((target + 8) as *const usize).read_volatile() };
        if texture == 0 { 0 } else { ((texture + 0x20) as *const usize).read_volatile() }
    }
}

/// Whether the light takes the joined mask from here on.
pub(crate) fn joined(is: bool) {
    JOINED.store(is.into(), Release);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// (What is written down here is the program's: one test at a time.)
    pub(crate) static ALONE: Mutex<()> = Mutex::new(());

    const SIZE: usize = 0x8d8_0000;

    /// Nought for an image, with the title's code and targets in it.
    pub(crate) struct Image {
        bytes: Vec<u8>,
        _objects: Vec<Box<[usize; 5]>>,
        _alone: MutexGuard<'static, ()>,
    }

    impl Image {
        /// `masks`: as in [`Masks`], in its order.
        pub(crate) fn new(masks: [usize; 5]) -> Image {
            let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
            let mut bytes = vec![0u8; SIZE];
            for (at, code) in CODE {
                bytes[at..at + code.len()].copy_from_slice(code);
            }
            let mut objects = Vec::new();
            for (at, api) in [rva::FIRST_MAPS + 8, rva::FIRST_ATLASES + 8, rva::SECOND_ATLAS, rva::SECOND_MAP, rva::ATLAS].into_iter().zip(masks) {
                // A target whose texture is itself, but for the first word.
                let mut o = Box::new([0usize, 0, 0, 0, api]);
                o[1] = o.as_ptr() as usize;
                bytes[at..at + 8].copy_from_slice(&(o.as_ptr() as usize).to_le_bytes());
                objects.push(o);
            }
            let mut image = Image { bytes, _objects: objects, _alone };
            [(rva::TRACED, 1), (rva::SECOND, 1), (rva::TURN, 1)].into_iter().for_each(|(at, v)| image.put(at, v));
            image
        }
        pub(crate) fn put(&mut self, at: usize, value: u8) {
            self.bytes[at] = value;
        }
        /// As behind [`install`], and the title was told that the scene is ready.
        pub(crate) fn arm(&self, ready: bool) {
            BASE.store(self.bytes.as_ptr() as usize, Release);
            READY.store(ready.into(), Release);
        }
        pub(crate) fn takes_joined(&self) -> bool {
            JOINED.load(Acquire) != 0
        }
    }

    impl Drop for Image {
        fn drop(&mut self) {
            BASE.store(0, Release);
            READY.store(0, Release);
            JOINED.store(0, Release);
        }
    }

    pub(crate) const TRACED: usize = rva::TRACED;
    pub(crate) const SECOND: usize = rva::SECOND;
    pub(crate) const PAIRS: usize = rva::PAIRS;

    fn code(at: usize) -> &'static [u8] {
        CODE.iter().find(|c| c.0 == at).unwrap().1
    }

    #[test]
    fn the_code_compared_names_the_places_used() {
        // (Block, where in it the instruction begins, where in that the number is, how long the instruction is.)
        let names = |at: usize, begins: usize, number: usize, len: usize| {
            let bytes = &code(at)[begins + number..][..4];
            (at + begins + len) as i64 + i64::from(i32::from_le_bytes(bytes.try_into().unwrap()))
        };
        let all = [
            (names(0x142_80d9, 0, 2, 7), rva::TRACED),
            (names(0x142_80d9, 9, 2, 7), rva::SECOND),
            (names(rva::ASKS_SCENE, 0, 1, 5), rva::SCENE_READY),
            (names(0x142_a4a2, 0, 3, 7), rva::SECOND_MAP),
            (names(0x142_b8d6, 0, 3, 7), rva::PAIRS),
            (names(0x142_bedc, 5, 3, 7), rva::SECOND_ATLAS),
            (names(0x50d_096d, 0, 2, 6), rva::TURN),
            (names(0x50d_096d, 15, 3, 7), rva::FIRST_MAPS),
            (names(0x50d_096d, 29, 3, 7), rva::FIRST_ATLASES),
            (names(0x50d_096d, 48, 3, 7), rva::ATLAS),
            (names(0x50d_096d, 68, 2, 6), rva::TLS_INDEX),
        ];
        all.into_iter().enumerate().for_each(|(i, (is, wanted))| assert_eq!(is, wanted as i64, "{i}"));
        assert_eq!(&code(rva::ASKS_SCENE)[..5], ASKS_SCENE);
        assert_eq!(&code(0x50d_096d)[rva::PICKS - 0x50d_096d..][..PICKS.len()], PICKS);
    }

    /// Runs the stub as the title would come to it: the comparison's flags, r8, rax and r15 in place. What r8, r15 and rax are behind it.
    #[cfg(target_arch = "x86_64")]
    fn runs(stub: &[u8], differs: bool, r8: usize, rax: usize, r15: usize) -> (usize, usize, usize) {
        use windows::Win32::System::Memory::*;
        // SAFETY: a page of our own for the code, which touches the registers named and what they point to.
        unsafe {
            let page = VirtualAlloc(None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
            std::ptr::copy_nonoverlapping(stub.as_ptr(), page.cast::<u8>(), stub.len());
            let (mut r8, mut rax, mut r15) = (r8, rax, r15);
            std::arch::asm!(
                "push r15", "push r14", "mov r15, r11", "cmp r10d, 0", "call r9", "mov r11, r15", "pop r14", "pop r15",
                inout("r11") r15, in("r10") u32::from(differs), in("r9") page, inout("r8") r8, inout("rax") rax, out("rcx") _, out("rdx") _,
            );
            VirtualFree(page, 0, MEM_RELEASE).unwrap();
            (r8, r15, rax)
        }
    }

    #[test]
    fn the_stub_picks_as_the_title_does_and_the_joined_mask_when_told() {
        let (tls, mut joined) = (0x1234u32, 0u8);
        // The title's places: the atlas, and as far behind it as in the image the second pass's map.
        let mut places = [0usize; 32];
        places[(rva::SECOND_MAP - rva::ATLAS) / 8] = 0x5555;
        let atlas = places.as_ptr() as usize;
        for how in [0u8, 1, 0] {
            joined = how;
            let code = stub(&raw const joined as u64, &raw const tls as u64);
            assert!(code.len() <= 48, "a stub has 48 bytes of room");
            for differs in [false, true] {
                let (r8, r15, rax) = runs(&code, differs, atlas, 0x7777, 0x9999);
                assert_eq!(rax as u32, tls);
                let its_own = if differs { 0x7777 } else { atlas };
                assert_eq!((r8, r15), if how == 1 { (atlas, 0x5555) } else { (its_own, 0x9999) }, "{how} {differs}");
            }
        }
        assert_eq!(joined, 0);
    }

    #[test]
    fn other_code_is_left_alone() {
        let mut image = Image::new([1, 2, 3, 4, 5]);
        for (at, bytes) in CODE {
            for i in [0, bytes.len() - 1] {
                image.put(at + i, !bytes[i]);
                let before = image.bytes[at..at + bytes.len()].to_vec();
                let said = joins(image.bytes.as_ptr() as usize, SIZE).unwrap_err();
                assert!(said.contains(&format!("{at:#x}")), "{said}");
                assert!(!armed() && image.bytes[at..at + bytes.len()] == before);
                image.put(at + i, bytes[i]);
            }
        }
        assert!(joins(image.bytes.as_ptr() as usize, 0x100_0000).is_err() && !armed(), "a shorter image");
    }

    #[test]
    fn both_places_are_changed_and_nothing_else() {
        let image = Image::new([1, 2, 3, 4, 5]);
        let before = image.bytes.clone();
        joins(image.bytes.as_ptr() as usize, SIZE).unwrap();
        assert!(armed() && !image.takes_joined());
        let changed: Vec<usize> = (0..SIZE).filter(|&i| image.bytes[i] != before[i]).collect();
        let inside = |i: &usize| (rva::ASKS_SCENE..rva::ASKS_SCENE + 5).contains(i) || (rva::PICKS..rva::PICKS + PICKS.len()).contains(i);
        assert!(changed.iter().all(inside) && changed.len() > 8, "{changed:x?}");
        assert_eq!([rva::ASKS_SCENE, rva::PICKS].map(|at| image.bytes[at]), [0xe8; 2]);
        assert_eq!(image.bytes[rva::PICKS + 5..rva::PICKS + 10], [0x90; 5]);
    }

    #[test]
    fn it_asks_only_for_what_the_title_has_ready() {
        let mut image = Image::new([1, 2, 3, 4, 5]);
        let all = Masks { first_map: 1, first_atlas: 2, second_atlas: 3, second_map: 4, atlas: 5 };
        assert_eq!(asks(), None, "not installed");
        image.arm(true);
        assert_eq!(asks(), Some(Ok(all)));
        assert_eq!(asks(), None, "an answer about the scene counts once");
        image.arm(false);
        assert_eq!(asks(), None, "the scene is not ready");
        for (at, value, said) in [(TRACED, 0, None), (SECOND, 0, None), (PAIRS, 1, Some(Err("two tiles share a place"))), (rva::TURN, 2, Some(Err("the first pass has more than two masks")))] {
            let was = image.bytes[at];
            image.put(at, value);
            image.arm(true);
            assert_eq!(asks(), said, "{at:#x}");
            image.put(at, was);
        }
        (0..8).for_each(|i| image.put(rva::ATLAS + i, 0));
        image.arm(true);
        assert_eq!(asks(), Some(Err("a mask is not there")));
    }

    #[test]
    fn a_mask_nobody_was_seen_to_clean_is_not_taken() {
        let image = Image::new([1, 2, 3, 4, 5]);
        image.arm(false);
        hears(1);
        assert!(matches!(asks(), Some(Ok(_))));
        joined(true);
        hears(1);
        assert!(image.takes_joined(), "seen in the frame before");
        hears(1);
        assert!(!image.takes_joined(), "not seen");
        assert!(asks().is_some());
        hears(0);
        assert!(asks().is_none(), "the title cannot trace it now");
    }

    #[test]
    fn the_switch() {
        assert_eq!([None, Some("1"), Some(" MIN "), Some("0"), Some("Off")].map(mode_of), [Some(false), Some(false), Some(true), None, None]);
    }
}
