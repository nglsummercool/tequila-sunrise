//! Faults of the title's own scripts, put right in the script's code each time the title loads it, before anything can run it.
//!
//! `LARP_X_SCRIPT_REPAIRS`: `1` all of them, or some by name with commas between: `stunt`, `lines`, `mixups`, `minigame`, `picks`, `stuck`. Off without it.
//!
//! * `stunt`: stunt jumps stay off after one mission if its car is left at the wrong moment.
//! * `lines`: spoken lines that never come, and a few that repeat without end.
//! * `mixups`: in missions an order meant for one person, car or lift goes to another.
//! * `minigame`: the arcade's twin-stick shooter does not aim or fire straight up and down.
//! * `picks`: the last one of a list is never picked at random (a line, a place, a move).
//! * `stuck`: trains that stand after one mission, and a partner who does not come when called.
//!
//! The title reads, decrypts and unpacks a script itself; one call (`+0x2994acf`) makes the program object of it. Behind that call the script's code is
//! looked at: only where its length, the whole function around a change (by its BLAKE3) and the bytes to go are the ones each row was written for, as
//! many new bytes go in. Nothing on the disk changes. THIS CHANGES HOW MISSIONS RUN, so what is saved after them can differ from what the title would
//! have saved: copy the saves first.
//!
//! After EngineHook 3.2 (`crates/enginehook-adapter/src/script_fixes`, `sites/script-fix-rows.toml`), GPL-3.0-or-later.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};

const LINKS: (usize, [u8; 5]) = (0x299_4ACF, [0xE8, 0xEC, 0x46, 0x47, 0x01]);
const CONSTRUCT: usize = 0x3E0_91C0;
/// In a script's program object: the hash of its name, its code, and the code's bytes.
const NAME: usize = 0x10;
const CODE: usize = 0xE8;
const CODE_BYTES: usize = 0xF8;
/// The largest script there is has 2.4 MB of code.
const MOST: usize = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    StuntJumps,
    LostLines,
    MissionMixups,
    MinigameControls,
    FullPicks,
    StuckMoments,
}
const KINDS: [(&str, Kind); 6] = [
    ("stunt", Kind::StuntJumps),
    ("lines", Kind::LostLines),
    ("mixups", Kind::MissionMixups),
    ("minigame", Kind::MinigameControls),
    ("picks", Kind::FullPicks),
    ("stuck", Kind::StuckMoments),
];

struct Row {
    kind: Kind,
    script: u32,
    code: usize,
    function: usize,
    len: usize,
    is: &'static str,
    /// Where, what is there, what goes there.
    edits: &'static [(usize, &'static [u8], &'static [u8])],
}

/// By the script's number.
const ROWS: &[Row] = include!("script_rows.in");

static TITLES: AtomicUsize = AtomicUsize::new(0);
static ON: OnceLock<Vec<Kind>> = OnceLock::new();
/// A bit for each row that has been told of (a script is loaded many times).
static TOLD: [AtomicU64; ROWS.len().div_ceil(64)] = [const { AtomicU64::new(0) }; ROWS.len().div_ceil(64)];

fn read(said: &str) -> Vec<Kind> {
    match said.trim() {
        "1" => KINDS.iter().map(|k| k.1).collect(),
        some => KINDS.iter().filter(|k| some.split(',').any(|s| s.trim() == k.0)).map(|k| k.1).collect(),
    }
}

/// # Safety
/// `base` is the mapped program and nothing of it runs yet.
pub(super) unsafe fn install(build: &str, base: usize) {
    let on = std::env::var("LARP_X_SCRIPT_REPAIRS").map(|v| read(&v)).unwrap_or_default();
    if on.is_empty() || build != super::image::BUILD {
        return;
    }
    let count = ROWS.iter().filter(|r| on.contains(&r.kind)).count();
    TITLES.store(base + CONSTRUCT, Release);
    _ = ON.set(on);
    // SAFETY: by contract; `call_site` compares the bytes and writes nothing if they are others; `linked` has the constructor's signature.
    match unsafe { larp_loader::call_site(base + LINKS.0, &LINKS.1, linked as *const () as usize) } {
        Ok(()) => tracing::info!("the scripts' own faults: {count} places are put right as their scripts are loaded: {:?}", ON.get()),
        Err(why) => tracing::warn!("the scripts' own faults: {why}; left as the title has them"),
    }
}

/// In place of `ptr construct(program, context)`.
extern "system" fn linked(program: usize, context: usize) -> usize {
    // SAFETY: the title's constructor, stored before this can be called.
    let construct: extern "system" fn(usize, usize) -> usize = unsafe { std::mem::transmute(TITLES.load(Acquire)) };
    let made = construct(program, context);
    // A mistake of ours must not end the title.
    // SAFETY: the object its constructor has just finished, which nobody else has yet.
    _ = std::panic::catch_unwind(|| unsafe { mend(program) });
    made
}

/// # Safety
/// `program` is a finished program object that nobody uses yet.
unsafe fn mend(program: usize) {
    let Some(on) = ON.get() else { return };
    if program == 0 {
        return;
    }
    // SAFETY: by contract: the code is one run of bytes.
    let (script, at, bytes) = unsafe {
        (
            ((program + NAME) as *const u32).read_volatile(),
            ((program + CODE) as *const usize).read_volatile(),
            ((program + CODE_BYTES) as *const u32).read_volatile() as usize,
        )
    };
    let first = ROWS.partition_point(|r| r.script < script);
    let rows = ROWS[first..].iter().take_while(|r| r.script == script).count();
    if rows == 0 || at == 0 || bytes > MOST {
        return;
    }
    // SAFETY: as above.
    let code = unsafe { std::slice::from_raw_parts_mut(at as *mut u8, bytes) };
    for (n, done) in apply(&ROWS[first..first + rows], on, code) {
        let n = first + n;
        if TOLD[n / 64].fetch_or(1 << (n % 64), Relaxed) >> (n % 64) & 1 != 0 {
            continue;
        }
        let (kind, function) = (ROWS[n].kind, ROWS[n].function);
        if done {
            tracing::info!("the scripts' own faults: {kind:?} put right in script {script:#010x} at {function:#x}");
        } else {
            tracing::warn!("the scripts' own faults: script {script:#010x} is another version at {function:#x}; it stays ({kind:?})");
        }
    }
}

/// Puts those rows in that are on and fit; all are compared before the first is written. Which rows, and whether they went in.
fn apply(rows: &[Row], on: &[Kind], code: &mut [u8]) -> Vec<(usize, bool)> {
    let fits = |r: &Row, code: &[u8]| {
        code.len() == r.code
            && code.get(r.function..r.function + r.len).is_some_and(|f| blake3::hash(f).to_hex().as_str() == r.is)
            && r.edits.iter().all(|&(at, from, to)| from.len() == to.len() && code.get(at..at + from.len()) == Some(from))
    };
    let wanted: Vec<(usize, bool)> = rows.iter().enumerate().filter(|(_, r)| on.contains(&r.kind)).map(|(n, r)| (n, fits(r, code))).collect();
    for &(n, fits) in &wanted {
        if fits {
            for &(at, _, to) in rows[n].edits {
                code[at..at + to.len()].copy_from_slice(to);
            }
        }
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_in_order_and_no_two_changes_meet() {
        assert!(ROWS.is_sorted_by_key(|r| r.script));
        let mut all: Vec<_> = ROWS.iter().flat_map(|r| r.edits.iter().map(move |e| (r.script, e.0, e.0 + e.1.len(), r))).collect();
        all.sort_by_key(|e| (e.0, e.1));
        for (script, from, to, r) in &all {
            assert!(*from >= r.function && *to <= r.function + r.len && r.function + r.len <= r.code, "{script:#x} {from:#x}");
        }
        assert!(all.windows(2).all(|w| w[0].0 != w[1].0 || w[0].2 <= w[1].1));
        assert!(ROWS.iter().all(|r| r.is.len() == 64 && r.edits.iter().all(|e| e.1.len() == e.2.len() && e.1 != e.2)));
    }

    #[test]
    fn another_script_stays_as_it_is() {
        let hash: &'static str = Box::leak(blake3::hash(&[1, 2, 3, 4]).to_hex().to_string().into_boxed_str());
        let row = |is| Row { kind: Kind::LostLines, script: 1, code: 6, function: 1, len: 4, is, edits: &[(2, &[2, 3], &[9, 8])] };
        let own = [0u8, 1, 2, 3, 4, 5];
        let mut code = own;
        assert_eq!(apply(&[row(hash)], &[Kind::LostLines], &mut code), [(0, true)]);
        assert_eq!(code, [0, 1, 9, 8, 4, 5]);
        // The second time, another version, one byte more, or not asked for: nothing is written.
        assert_eq!(apply(&[row(hash)], &[Kind::LostLines], &mut code), [(0, false)]);
        let mut other = [0u8, 1, 2, 3, 7, 5];
        assert_eq!((apply(&[row(hash)], &[Kind::LostLines], &mut other), other[2]), (vec![(0, false)], 2));
        let mut longer = [0u8, 1, 2, 3, 4, 5, 6];
        assert_eq!((apply(&[row(hash)], &[Kind::LostLines], &mut longer), longer[2]), (vec![(0, false)], 2));
        let mut code = own;
        assert!(apply(&[row(hash)], &[Kind::StuntJumps], &mut code).is_empty() && code == own);
    }

    #[test]
    fn the_kinds_are_asked_for_by_name() {
        assert_eq!(read("1").len(), KINDS.len());
        assert_eq!(read("lines, stuck"), [Kind::LostLines, Kind::StuckMoments]);
        assert!(read("0").is_empty() && read("").is_empty());
    }
}
