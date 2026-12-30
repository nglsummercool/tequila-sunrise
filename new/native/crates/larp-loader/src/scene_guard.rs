//! A scene that still lists a part the title has given back goes on without it.
//!
//! A scripted scene of the title (build 1.0.2.1) has 36 places for its parts and goes through them every frame, in
//! three loops. An empty place is passed over; whether a part is still there is not asked. A player's game ended so
//! (`0xc0000005, read 0x40` at `+0x4e5984b`) a second after a story moment and its save: the part's memory had been given
//! back, its first two words were 0 (what the title's heap writes there) and the rest was the part's as before.
//!
//! What has no class (its first word is 0) no loop can use. Here its place is emptied, as the title itself leaves a place
//! without a part, and the loop goes on with the next. That also keeps the scene from giving the part back once more.
//! With nothing wrong it costs nothing. `LARP_SCENE_GUARD=0` leaves the crash.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::crash::diagnostic_bytes;

/// The places of a scene's parts: where they begin, and how many there are.
const PLACES: (usize, u64) = (0x508, 0x24);

/// One loop's read of a part's class table: `mov rax, [part] ; <use of [rax + field]>`.
struct Loop {
    /// Of the first of the two instructions, and their bytes.
    at: usize,
    code: &'static [u8],
    /// What of the table is asked: the address of the fault, as the table is at 0.
    field: usize,
    /// Where the loop goes on with the next place: `inc <index>`, and its bytes.
    next: usize,
    step: [u8; 3],
    /// Part and index are in `rcx` and `rdi`, otherwise in `rbx` and `r14`. The scene is in `rsi`.
    low: bool,
}

const LOOPS: [Loop; 3] = [
    // Are all parts there?
    Loop { at: 0x4e5_9848, code: &[0x48, 0x8b, 0x01, 0x48, 0x8b, 0x40, 0x40], field: 0x40, next: 0x4e5_983d, step: [0x48, 0xff, 0xc7], low: true },
    // The scene has waited long enough: each part is told.
    Loop { at: 0x4e5_9789, code: &[0x48, 0x8b, 0x01, 0xff, 0x50, 0x18], field: 0x18, next: 0x4e5_977b, step: [0x48, 0xff, 0xc7], low: true },
    // Each part's step.
    Loop { at: 0x4e5_9ae1, code: &[0x48, 0x8b, 0x03, 0x48, 0x8b, 0x40, 0x48], field: 0x48, next: 0x4e5_9aa0, step: [0x49, 0xff, 0xc6], low: false },
];
/// The first instruction's length: the fault is at the second.
const READ: usize = 3;

static TITLE_BASE: AtomicUsize = AtomicUsize::new(0);
static SEEN: AtomicU32 = AtomicU32::new(0);

fn known(base: usize, l: &Loop) -> bool {
    let is = |at: usize, code: &[u8]| {
        let mut there = [0; 8];
        base.checked_add(at).is_some_and(|at| crate::crash::diagnostic_read(at, &mut there[..code.len()])) && &there[..code.len()] == code
    };
    is(l.at, l.code) && is(l.next, &l.step)
}

/// Turns the guard on for the title mapped at `base`, if all three loops are where they are known to be. Call before it runs.
pub fn enable_scene_guard(base: usize) -> bool {
    let on = base != 0 && LOOPS.iter().all(|l| known(base, l));
    TITLE_BASE.store(if on { base } else { 0 }, Relaxed);
    on
}

pub(crate) fn recover(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = TITLE_BASE.load(Relaxed);
    let Some((place, emptied)) = (base != 0).then(|| recover_for(base, fault, ctx)).flatten() else { return false };
    let n = SEEN.fetch_add(1, Relaxed).saturating_add(1);
    if n <= 16 || n.is_power_of_two() {
        let what = if emptied { "is gone: its place is emptied" } else { "came just now" };
        tracing::warn!("scene guard: part {place} of a scene {what}, and the title goes on ({n} so far; LARP_SCENE_GUARD)");
    }
    true
}

/// The part's place, and whether it was emptied; `None`: another fault.
fn recover_for(base: usize, fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> Option<(u64, bool)> {
    let at = (ctx.Rip as usize).checked_sub(base)?;
    let l = LOOPS.iter().find(|l| l.at + READ == at)?;
    let (part, index) = if l.low { (ctx.Rcx, ctx.Rdi) } else { (ctx.Rbx, ctx.R14) };
    if fault.ExceptionCode != EXCEPTION_ACCESS_VIOLATION
        || fault.NumberParameters < 2
        || fault.ExceptionInformation[..2] != [0, l.field]
        || ctx.Rax != 0
        || part == 0
        || index >= PLACES.1
        || !known(base, l)
    {
        return None;
    }
    let place = (ctx.Rsi as usize).checked_add(PLACES.0 + index as usize * 8)?;
    if diagnostic_bytes(place).map(u64::from_le_bytes)? != part {
        return None;
    }
    // Another thread was still making it, and is through by now: looked at again.
    if diagnostic_bytes(part as usize).map(u64::from_le_bytes)? != 0 {
        ctx.Rip = (base + l.at) as u64;
        return Some((index, false));
    }
    let (none, mut wrote) = (0u64, 0);
    // SAFETY: the kernel checks the place, which was read just now and holds the part the title is at.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), place as *const _, (&raw const none).cast(), 8, &mut wrote) };
    if ok == 0 || wrote != 8 {
        return None;
    }
    ctx.Rip = (base + l.next) as u64;
    Some((index, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: usize = 0x4e5_9000;

    fn image() -> Vec<u8> {
        let mut image = vec![0x90u8; 0x1000];
        for l in &LOOPS {
            image[l.at - FROM..][..l.code.len()].copy_from_slice(l.code);
            image[l.next - FROM..][..3].copy_from_slice(&l.step);
        }
        image
    }

    fn at(base: usize, l: &Loop, scene: &[u64], part: u64, index: u64) -> (EXCEPTION_RECORD, CONTEXT) {
        // SAFETY: the Windows structures contain integers, pointers and byte arrays.
        let (mut fault, mut ctx): (EXCEPTION_RECORD, CONTEXT) = unsafe { std::mem::zeroed() };
        fault.ExceptionCode = EXCEPTION_ACCESS_VIOLATION;
        fault.NumberParameters = 2;
        fault.ExceptionInformation[1] = l.field;
        ctx.Rip = (base + l.at + READ) as u64;
        ctx.Rsi = scene.as_ptr() as u64;
        if l.low { (ctx.Rcx, ctx.Rdi) = (part, index) } else { (ctx.Rbx, ctx.R14) = (part, index) }
        (fault, ctx)
    }

    #[test]
    fn a_part_that_is_gone_leaves_its_place_and_no_other() {
        let image = image();
        let base = image.as_ptr() as usize - FROM;
        let (gone, there) = ([0u64; 4], [7u64; 4]);
        for l in &LOOPS {
            for index in [0, 5, PLACES.1 - 1] {
                let mut scene = vec![there.as_ptr() as u64; PLACES.0 / 8 + PLACES.1 as usize + 1];
                let place = PLACES.0 / 8 + index as usize;
                scene[place] = gone.as_ptr() as u64;
                let (fault, mut ctx) = at(base, l, &scene, scene[place], index);
                assert_eq!(recover_for(base, &fault, &mut ctx), Some((index, true)));
                assert_eq!(ctx.Rip as usize, base + l.next);
                let scene = std::hint::black_box(&scene);
                assert!(scene.iter().enumerate().all(|(i, &v)| v == if i == place { 0 } else { there.as_ptr() as u64 }));
            }
        }
    }

    #[test]
    fn a_part_that_came_meanwhile_is_looked_at_again() {
        let image = image();
        let base = image.as_ptr() as usize - FROM;
        let there = [7u64; 4];
        for l in &LOOPS {
            let scene = vec![there.as_ptr() as u64; PLACES.0 / 8 + PLACES.1 as usize];
            let (fault, mut ctx) = at(base, l, &scene, scene[0], 3);
            assert_eq!(recover_for(base, &fault, &mut ctx), Some((3, false)));
            assert_eq!(ctx.Rip as usize, base + l.at);
            assert!(std::hint::black_box(&scene).iter().all(|&v| v == there.as_ptr() as u64));
        }
    }

    #[test]
    fn any_other_fault_stays_one() {
        let mut image = image();
        let base = image.as_ptr() as usize - FROM;
        let gone = [0u64; 4];
        let scene = vec![gone.as_ptr() as u64; PLACES.0 / 8 + PLACES.1 as usize];
        let part = scene[0];
        for l in &LOOPS {
            let none = |change: &dyn Fn(&mut EXCEPTION_RECORD, &mut CONTEXT)| {
                let (mut fault, mut ctx) = at(base, l, &scene, part, 2);
                change(&mut fault, &mut ctx);
                let before = ctx.Rip;
                assert_eq!(recover_for(base, &fault, &mut ctx), None);
                assert_eq!(ctx.Rip, before);
            };
            none(&|f, _| f.ExceptionCode = 0);
            none(&|f, _| f.ExceptionInformation[0] = 1);
            none(&|f, _| f.ExceptionInformation[1] += 8);
            none(&|_, c| c.Rip += 1);
            none(&|_, c| c.Rax = 0x10);
            none(&|_, c| c.Rsi = 0x10);
            none(&|_, c| if l.low { c.Rdi = PLACES.1 } else { c.R14 = PLACES.1 });
            none(&|_, c| if l.low { c.Rcx += 8 } else { c.Rbx += 8 });
        }
        assert!(std::hint::black_box(&scene).iter().all(|&v| v == part));
        assert!(enable_scene_guard(base) && !enable_scene_guard(0));
        image[LOOPS[0].at - FROM] = 0x90;
        assert!(!enable_scene_guard(base));
        let (fault, mut ctx) = at(base, &LOOPS[0], &scene, part, 2);
        assert_eq!(recover_for(base, &fault, &mut ctx), None);
    }
}
