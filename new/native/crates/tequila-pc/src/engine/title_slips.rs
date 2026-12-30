//! Six slips of the title's own that end the game or leave it standing, each put right where it is made.
//!
//! Each has a switch of its own and is on only with `=1`; nothing is written unless the code at the place, and at what it rests on, is the code we
//! know. A place that does not fit is said once and left as the title has it.
//!
//! * `LARP_X_EVENT_POOL`: a pool of 40 events for jobs (`+0x55d43a0`; the forty are made at `+0x1cd7b24`, and given back at `+0x5030cd0`, which only one
//!   kind of jobs does, the physics' by EngineHook's word). Which are free is a word of 64 bits, but the taker makes its mask in 32 and widens it with
//!   its sign: taking the 32nd throws the other eight away, and one from the 33rd on is not taken at all, so the next job gets the same event. With none
//!   left the taker answers with a place behind the pool.
//! * `LARP_X_NO_MODEL`: an object without a model has the key FFFFFFFh. The loader makes FFFFFFFFh of it and reads its table there, 16 GB on
//!   (`+0x4e68574`, `+0x4e685c1`, `+0x4e68581`). One of its callers does not look first.
//! * `LARP_X_NO_FILE_TYPE`: the type of a file is looked for in three tables of its archive (`+0x56ed70`). The third answer is read without a look.
//! * `LARP_X_SLOW_FRAMES`: a check that stops the game after several slow frames (`int3` at `+0x2279daa`; the code goes on behind it).
//! * `LARP_X_RESET_PASS`: a reset of the picture before the map's pass has its effect (`+0x577d44d`, read at `+0x577d480`).
//! * `LARP_X_BROKEN_HALVES`: a thing that breaks asks the half that stays for a bone it may not have any more (`+0x131a8fa`); the search
//!   (`+0x4da1090`) knows no end.
//!
//! After EngineHook 3.2 (`crates/enginehook-adapter/src/title_fixes`: install.rs, model_key.rs, file_type.rs, reset_pass.rs, broken_halves.rs),
//! GPL-3.0-or-later, which names as finders: Shiraz (event pool, reset pass, broken halves), Kelvaroq in Suspect 2.3.0 by way of Visix (no model),
//! Kestrel Next, and Polka by way of Suspect and Visix (file type), Darner (slow frames). The places were read again in our program for this file.
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering::*};

type Code = (usize, &'static [u8]);

/// `mov edx, -2; rol edx, cl; movsxd rdx, edx`.
const TAKES: Code = (0x55D_43AC, &[0xBA, 0xFE, 0xFF, 0xFF, 0xFF, 0xD3, 0xC2, 0x48, 0x63, 0xD2]);
/// `mov rdx, -2; rol rdx, cl`.
const TAKES_ANY: [u8; 10] = [0x48, 0xC7, 0xC2, 0xFE, 0xFF, 0xFF, 0xFF, 0x48, 0xD3, 0xC2];
/// In front of it `tzcnt rcx, rax`; behind it `and rdx, rax; lock cmpxchg`; and `cmp rdi, 28h`, where the pool is made.
const TAKES_AROUND: [Code; 3] = [
    (0x55D_43A7, &[0xF3, 0x48, 0x0F, 0xBC, 0xC8]),
    (0x55D_43B6, &[0x48, 0x21, 0xC2, 0xF0, 0x48, 0x0F, 0xB1, 0x15]),
    (0x1CD_7B3F, &[0x48, 0x83, 0xFF, 0x28]),
];

/// `test bl, 1; je; int3; jmp`.
const STOPS: Code = (0x227_9DA5, &[0xF6, 0xC3, 0x01, 0x74, 0x97, 0xCC, 0xEB, 0x94]);
const GOES_ON: [u8; 8] = [0xF6, 0xC3, 0x01, 0x74, 0x97, 0x90, 0xEB, 0x94];

/// A call in the title, and the function it names.
struct Call {
    at: usize,
    is: [u8; 5],
    to: usize,
}
const ASKS_LOADER: Call = Call { at: 0x266_A214, is: [0xE8, 0x47, 0xE3, 0x7F, 0x02], to: 0x4E6_8560 };
const THIRD_TABLE: Call = Call { at: 0x56_EDA6, is: [0xE8, 0x75, 0xE4, 0x35, 0x02], to: 0x28C_D220 };
const ASKS_BONE: Call = Call { at: 0x131_A8FA, is: [0xE8, 0x91, 0x67, 0xA8, 0x03], to: 0x4DA_1090 };

/// Makes the pass' pipelines anew: `push r14; push rsi; push rdi; push rbp; push rbx`.
const RESETS: Code = (0x577_D3C0, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53]);
/// The pointers to the target and to the effect it reads.
const NEEDS: [usize; 2] = [0x7B9_7610, 0x861_5FE8];

static BASE: AtomicUsize = AtomicUsize::new(0);
static RESET: AtomicUsize = AtomicUsize::new(0);

fn wanted(name: &str) -> bool {
    cfg!(test) || std::env::var(name).is_ok_and(|v| v.trim() == "1")
}

/// Says once that a slip was met.
fn met(first: &Once, what: &str) {
    first.call_once(|| tracing::warn!("a slip of the title's own was met and put right: {what}"));
}

fn title(rva: usize) -> usize {
    BASE.load(Acquire) + rva
}

/// Whether the call is the one we know, by its bytes and by where it goes.
const fn goes_where_it_says(c: &Call) -> bool {
    let by = i32::from_le_bytes([c.is[1], c.is[2], c.is[3], c.is[4]]);
    c.is[0] == 0xE8 && (c.at + 5) as i64 + by as i64 == c.to as i64
}
const _: () = assert!(goes_where_it_says(&ASKS_LOADER) && goes_where_it_says(&THIRD_TABLE) && goes_where_it_says(&ASKS_BONE));

/// # Safety
/// `base` is the mapped program and nothing of it runs yet.
pub(super) unsafe fn install(build: &str, base: usize) {
    if build != super::image::BUILD {
        return;
    }
    BASE.store(base, Release);
    let done = |name: &str, what: &str, done: Result<(), String>| match done {
        Ok(()) => tracing::info!("the title's own slips: {what} ({name}=0 leaves it)"),
        Err(why) => tracing::warn!("the title's own slips: {what}: {why}; left as the title has it"),
    };
    let patch = |(at, is): Code, to: &[u8]| {
        // SAFETY: by contract; `patch` compares the bytes and writes nothing if they are others.
        unsafe { larp_loader::patch(base + at, is, to) }.map_err(|e| e.to_string())
    };
    let call = |c: &Call, ours: usize| {
        // SAFETY: as above; `ours` has the signature of the function the call names.
        unsafe { larp_loader::call_site(base + c.at, &c.is, ours) }.map_err(|e| e.to_string())
    };
    if wanted("LARP_X_EVENT_POOL") {
        let known = TAKES_AROUND.iter().all(|&(at, is)| super::image::matches(base, at, is));
        let r = if known { patch(TAKES, &TAKES_ANY) } else { Err("other code around it".into()) };
        done("LARP_X_EVENT_POOL", "all 40 events of the jobs' pool can be taken, each once", r);
    }
    if wanted("LARP_X_NO_MODEL") {
        done("LARP_X_NO_MODEL", "an object without a model is not looked up", call(&ASKS_LOADER, known as *const () as usize));
    }
    if wanted("LARP_X_NO_FILE_TYPE") {
        done("LARP_X_NO_FILE_TYPE", "a file in no table has no type", call(&THIRD_TABLE, in_third_table as *const () as usize));
    }
    if wanted("LARP_X_SLOW_FRAMES") {
        done("LARP_X_SLOW_FRAMES", "slow frames in a row do not stop the game", patch(STOPS, &GOES_ON));
    }
    if wanted("LARP_X_BROKEN_HALVES") {
        done("LARP_X_BROKEN_HALVES", "a bone the broken half has not is none", call(&ASKS_BONE, bone as *const () as usize));
    }
    if wanted("LARP_X_RESET_PASS") {
        // SAFETY: as above: five pushes, which no branch aims into; `resets` has the function's signature.
        let r = unsafe { larp_loader::detour(base + RESETS.0, RESETS.1, &[], resets as *const () as usize, &RESET) };
        done("LARP_X_RESET_PASS", "a reset in front of the map's own start leaves the map's pass alone", r.map_err(|e| e.to_string()));
    }
}

/// The part of a key that names the model.
const MODEL: u32 = 0x0FFF_FFFF;

/// In place of the title's `u8 known(u32 key)`, for the one caller that does not look first. "Not known" is an answer it has a way for: it marks the
/// object and takes the next.
extern "system" fn known(key: u32) -> u8 {
    if key & MODEL == MODEL {
        static FIRST: Once = Once::new();
        met(&FIRST, "an object without a model");
        return 0;
    }
    // SAFETY: the title's function, with its own argument.
    let known: extern "system" fn(u32) -> u8 = unsafe { std::mem::transmute(title(ASKS_LOADER.to)) };
    known(key)
}

/// The byte the title reads is at +0Eh. 255 is what it says elsewhere for "no type"; 0 is one.
static NO_TYPE: [u8; 16] = [0xFF; 16];

/// In place of the search in the third table, `ptr(archive, u32 file)`.
extern "system" fn in_third_table(archive: usize, file: u32) -> *const u8 {
    // SAFETY: the title's search, with its own arguments.
    let search: extern "system" fn(usize, u32) -> *const u8 = unsafe { std::mem::transmute(title(THIRD_TABLE.to)) };
    let found = search(archive, file);
    if found.is_null() {
        static FIRST: Once = Once::new();
        met(&FIRST, "a file in none of its archive's tables");
        return NO_TYPE.as_ptr();
    }
    found
}

/// In place of `void()`.
extern "system" fn resets() {
    // SAFETY: two pointers of the program's data.
    if NEEDS.iter().any(|&at| unsafe { (title(at) as *const usize).read_volatile() } == 0) {
        static FIRST: Once = Once::new();
        return met(&FIRST, "a reset in front of the pass' own start");
    }
    // SAFETY: stored by the detour before the first call can come here.
    let resets: extern "system" fn() = unsafe { std::mem::transmute(RESET.load(Acquire)) };
    resets();
}

/// In a skeleton: how many pieces, and their addresses; in a piece: how many bones.
const PIECES: usize = 0x14;
const PIECE: usize = 0x18;
const BONES: usize = 0x6C;
/// A bone whose name (+1Ch) is 0: what the title itself takes there for a thing fixed to no bone.
static NO_BONE: [u32; 20] = [0; 20];

/// In place of `bone(skeleton, i32 number, &mut u32)`, where a thing breaks in two.
extern "system" fn bone(skeleton: usize, number: i32, whole: *mut u32) -> *const u8 {
    // SAFETY: the skeleton the title is about to ask, on its own thread.
    if !unsafe { has_bone(skeleton, number) } {
        static FIRST: Once = Once::new();
        met(&FIRST, "a bone the broken half does not have");
        // SAFETY: the title's own variable; its function clears it first of all.
        unsafe { whole.write(0) };
        return NO_BONE.as_ptr().cast();
    }
    // SAFETY: the title's function, with its own arguments.
    let bone: extern "system" fn(usize, i32, *mut u32) -> *const u8 = unsafe { std::mem::transmute(title(ASKS_BONE.to)) };
    bone(skeleton, number, whole)
}

/// # Safety
/// `skeleton` is null or a skeleton with as many pieces as it says.
unsafe fn has_bone(skeleton: usize, number: i32) -> bool {
    let Ok(mut left) = u32::try_from(number) else { return false };
    if skeleton == 0 {
        return false;
    }
    // SAFETY: by contract.
    unsafe {
        let pieces = ((skeleton + PIECES) as *const i32).read_volatile().max(0) as usize;
        for n in 0..pieces {
            let piece = ((skeleton + PIECE + 8 * n) as *const usize).read_volatile();
            if piece == 0 {
                return false;
            }
            let bones = u32::from(((piece + BONES) as *const u16).read_volatile());
            if left < bones {
                return true;
            }
            left -= bones;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

    /// What is free after `free`'s first event was taken, by these ten bytes.
    fn taker(bytes: &[u8]) -> extern "system" fn(u64) -> u64 {
        // mov rax, rcx; tzcnt rcx, rax; <bytes>; and rdx, rax; mov rax, rdx; ret
        let mut code = vec![0x48, 0x89, 0xC8, 0xF3, 0x48, 0x0F, 0xBC, 0xC8];
        code.extend(bytes);
        code.extend([0x48, 0x21, 0xC2, 0x48, 0x89, 0xD0, 0xC3]);
        // SAFETY: a page of our own, kept for good, with the code above.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), code.len(), MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
            assert!(!page.is_null());
            page.cast::<u8>().copy_from_nonoverlapping(code.as_ptr(), code.len());
            std::mem::transmute(page)
        }
    }

    #[test]
    fn all_forty_events_are_taken_and_each_once() {
        const ALL: u64 = (1 << 40) - 1;
        let handed = |bytes: &[u8], mut free: u64| -> Vec<u32> {
            let take = taker(bytes);
            (0..40).map_while(|_| (free != 0).then(|| (free.trailing_zeros(), free = take(free)).0)).collect()
        };
        assert_eq!(handed(&TAKES_ANY, ALL), (0..40).collect::<Vec<_>>());
        // The title's: the last eight are lost, and with 32 to 39 free one goes to everybody.
        assert_eq!(handed(TAKES.1, ALL), (0..32).collect::<Vec<_>>());
        assert_eq!(handed(TAKES.1, ALL & !((1 << 33) - 1)), vec![33; 40]);
    }

    #[test]
    fn a_bone_is_there_up_to_the_last_piece() {
        let piece = |bones: u16| {
            let mut p = vec![0u16; 64];
            p[BONES / 2] = bones;
            p
        };
        let pieces = [piece(3), piece(2)];
        let mut skeleton = [0usize; 8];
        skeleton[PIECES / 8] = 2 << 32;
        for (to, p) in skeleton[PIECE / 8..].iter_mut().zip(&pieces) {
            *to = p.as_ptr() as usize;
        }
        // SAFETY: the skeleton made here.
        let has = |n| unsafe { has_bone(skeleton.as_ptr() as usize, n) };
        assert!((0..5).all(has) && !has(5) && !has(-1) && !has(i32::MAX));
        // SAFETY: null is answered without a look.
        assert!(!unsafe { has_bone(0, 0) });
    }

    #[test]
    fn a_key_of_no_model_is_not_asked_for() {
        assert_eq!((known(MODEL), known(u32::MAX), known(0x3FFF_FFFF)), (0, 0, 0));
    }
}
