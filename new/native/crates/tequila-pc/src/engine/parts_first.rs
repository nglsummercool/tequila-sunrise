//! tequila-sunrise: `LARP_X_PARTS_FIRST=1` (or the row itself, `5` to `7`; `4` only counts): the parts of the people's thinking that go beside it are taken before the
//! usual jobs.
//!
//! The main thread stands 1.7 ms a tick for the third graph's phase in calm scenes and 2.8 in the shootouts of run 71, and most of what runs meanwhile that is
//! not the graph's own are tasks of one kind, +0x25705c0: 2.8 ms of threads' time there, 5.8 in the shootouts. What they are, by the program: the graph's job +0x7e6b70
//! starts the updates of all people and things that think (+0x3f588b0, eighteen lists by rank). Those run one behind the other on whichever thread has the word
//! (+0x4f23ad0), but each hands its dear part to a task (+0x47ecf0, from five places), and goes on when that is over. The last one of all
//! (+0x93660) lets the graph go on, whose job +0x3f6aff0 waits for just that. So the main thread waits for the longest chain of such parts.
//!
//! The engine puts them into row 4 of the workers' pools, one below the row every usual job stands in, and looks through the rows from the highest down
//! (+0x4d9d9f0): each part stands behind all usual work that is ready. It raises some itself, by a rank of whoever thinks: to row 5, and to 6 for the highest (+0x193010).
//! Here all of them go into row 6 at the place where the engine writes the number down, before the task is in any row.
//!
//! Only the row changes, as in [`super::tickfirst`]: which tasks there are, what each waits for and in which order the updates are begun stays the engine's. The order in which
//! parts are *over* was never fixed: they run on thirteen threads.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering::Relaxed};

/// Behind the row's number: `call +0x2570900`, which counts the task (`lock inc byte [rcx+0x10]`). rcx is what the task belongs to, rdx the task. Nothing the call
/// may change is read behind it before it is written anew.
const COUNTS: (usize, [u8; 5]) = (0x47_ED01, [0xE8, 0xFA, 0x1B, 0x0F, 0x02]);
const COUNTED: usize = 0x257_0900;
/// In front of it, so that it is this place and no other: `mov [rdx+0xc],al`, the row.
const ROW_WRITTEN: [u8; 3] = [0x88, 0x42, 0x0C];
/// In a task: its pool, its row.
const POOL: usize = 0xB;
const ROW: usize = 0xC;
/// The pools, and in one of them the number of its highest row (as in [`super::tickfirst`]).
const POOLS: usize = 0x71B_FD00;
const POOL_BYTES: usize = 0x40;
const TOP: usize = 0x18;

const HURRY: u8 = 6;
/// The row they have without this.
const USUAL: u8 = 4;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static TO: AtomicU8 = AtomicU8::new(USUAL);
/// Since the last line: how many the engine put into each row (the last place: any above), and how many of them were raised.
static ROWS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static RAISED: AtomicU64 = AtomicU64::new(0);

/// The row a task goes into: ours if that is a higher one and its pool has it.
fn row(was: u8, to: u8, top: i32) -> u8 {
    if was < to && i32::from(to) <= top { to } else { was }
}

/// The engine has written the row of a task that nobody else knows yet.
///
/// # Safety
/// `task` is a task of the engine's that is in no row yet, `base` its image.
unsafe fn raise(base: usize, task: usize) {
    // SAFETY: by contract; both bytes were written by this thread.
    let (pool, was) = unsafe { (((task + POOL) as *const u8).read(), ((task + ROW) as *const u8).read()) };
    ROWS[usize::from(was).min(ROWS.len() - 1)].fetch_add(1, Relaxed);
    if pool >= 4 {
        return;
    }
    // SAFETY: the pools stand in the image and are made before any task is.
    let top = unsafe { ((base + POOLS + usize::from(pool) * POOL_BYTES + TOP) as *const i32).read_volatile() };
    let now = row(was, TO.load(Relaxed), top);
    if now != was {
        // SAFETY: as above.
        unsafe { ((task + ROW) as *mut u8).write(now) };
        RAISED.fetch_add(1, Relaxed);
    }
}

/// What stands in place of the call.
extern "system" fn counts(whose: usize, task: usize) {
    let base = BASE.load(Relaxed);
    // SAFETY: what stood at the call, with the same word.
    let original: extern "system" fn(usize) = unsafe { std::mem::transmute(base + COUNTED) };
    original(whose);
    // SAFETY: the engine has just written its row, and puts it into one after this.
    unsafe { raise(base, task) };
}

/// The row a value names (`None`: nothing is to be done).
fn asked(value: &str) -> Option<u8> {
    match value.trim() {
        "1" => Some(HURRY),
        n => n.parse().ok().filter(|n| (USUAL..=7).contains(n)),
    }
}

/// How many there were since the last line, by the row the engine gave them.
pub(super) fn line() -> Option<String> {
    if !ON.load(Relaxed) {
        return None;
    }
    let rows = ROWS.each_ref().map(|n| n.swap(0, Relaxed));
    let raised = RAISED.swap(0, Relaxed);
    let all: u64 = rows.iter().sum();
    let by: Vec<_> = rows.iter().enumerate().filter(|(_, n)| **n != 0).map(|(row, n)| format!("{n} into row {row}")).collect();
    (all != 0).then(|| format!("the parts of the people's thinking: {all} since the last line, by the engine {}; {raised} of them went into row {} instead (LARP_X_PARTS_FIRST)", by.join(", "), TO.load(Relaxed)))
}

/// # Safety
/// The program of our build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    let Ok(value) = std::env::var("LARP_X_PARTS_FIRST") else { return };
    if matches!(value.trim(), "" | "0") {
        return;
    }
    let Some(to) = asked(&value) else {
        tracing::warn!("the engine: LARP_X_PARTS_FIRST={value} is neither 0, 1 nor a row from 4 to 7");
        return;
    };
    // SAFETY: by contract: inside the program's code.
    if unsafe { ((base + COUNTS.0 - ROW_WRITTEN.len()) as *const [u8; 3]).read() } != ROW_WRITTEN {
        tracing::warn!("the engine: the parts of the people's thinking stay where they are: another program");
        return;
    }
    BASE.store(base, Relaxed);
    TO.store(to, Relaxed);
    // SAFETY: by contract; the loader compares the bytes first.
    match unsafe { larp_loader::call_site(base + COUNTS.0, &COUNTS.1, counts as *const () as usize) } {
        Ok(()) => {
            ON.store(true, Relaxed);
            tracing::info!("the engine: the parts of the people's thinking go into row {to} of the workers' pools, the engine's own are 4 to 6 (LARP_X_PARTS_FIRST={})", value.trim());
        }
        Err(e) => tracing::warn!("the engine: the parts of the people's thinking stay where they are: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lower_row_is_raised_and_only_where_the_pool_has_ours() {
        assert_eq!([0, 2, 4, 5, 6, 7].map(|was| row(was, 6, 7)), [6, 6, 6, 6, 6, 7]);
        assert_eq!([4, 5, 6].map(|was| row(was, 6, 5)), [4, 5, 6], "a pool without that row");
        assert_eq!([4, 5, 6].map(|was| row(was, USUAL, 7)), [4, 5, 6], "it only counts");
        assert_eq!(["1", " 6 ", "5", "4", "7", "3", "8", "x", "-1", ""].map(asked), [Some(6), Some(6), Some(5), Some(4), Some(7), None, None, None, None, None]);
    }

    #[test]
    fn the_call_is_the_one_of_the_title() {
        let to = COUNTED as i64 - COUNTS.0 as i64 - 5;
        assert_eq!(COUNTS.1[1..], (to as i32).to_le_bytes());
    }

    #[test]
    fn a_task_gets_its_row_and_nothing_else_of_it_is_touched() {
        let mut image = vec![0u8; POOLS + 4 * POOL_BYTES];
        for (pool, top) in [7i32, 7, 7, 5].into_iter().enumerate() {
            image[POOLS + pool * POOL_BYTES + TOP..][..4].copy_from_slice(&top.to_le_bytes());
        }
        let base = image.as_ptr() as usize;
        assert!(line().is_none(), "it is off");
        TO.store(HURRY, Relaxed);
        ON.store(true, Relaxed);
        // Pool, the engine's row, and what it is behind it. The last pool has no such row, and there is no tenth.
        for (pool, was, is) in [(0u8, 4u8, 6u8), (1, 5, 6), (2, 6, 6), (0, 7, 7), (3, 4, 4), (9, 4, 4)] {
            let mut task = [0xA5u8; 0x20];
            (task[POOL], task[ROW]) = (pool, was);
            let mut wanted = task;
            wanted[ROW] = is;
            // SAFETY: a task and an image as the engine has them, and nobody else has them.
            unsafe { raise(base, task.as_mut_ptr() as usize) };
            assert_eq!(task, wanted, "pool {pool}, row {was}");
        }
        let said = line().unwrap();
        assert!(said.contains("6 since the last line, by the engine 3 into row 4, 1 into row 5, 1 into row 6, 1 into row 7; 2 of them went into row 6 instead"), "{said}");
        assert!(line().is_none(), "nothing came since");
        ON.store(false, Relaxed);
    }
}
