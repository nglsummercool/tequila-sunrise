//! `LARP_X_LIST_MAP=<folder>[,<frames>]` (tequila-sunrise): what every list of a frame reads and writes, and in which order the queues get them.
//!
//! Which work could run beside which is a question of data, and nobody had them: a trace has the times, the title's code the passes. So four frames of a
//! run ([`TURNS`], counted from the first one with a world in it) are written to files: every list of every queue as it is handed over, the words the
//! queues wait for and write between them, and all that each list said it touches ([`super::overlap::Touch`]), told apart by its draws and dispatches
//! ([`Stretch`]), with every call of barriers between them. A script reads it.
//! The same work runs in the same order. (With the end of a frame not beside the next, one program gets a view of our own of the same memory in the
//! frames that are watched: the one that writes the light's measure, `Recorder::measures`.) The thread that hands lists over only copies what they said;
//! a thread of its own makes the text.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::overlap::{By, Bytes, Touch};
use super::recorder::Open;

/// The frames that are written: so many times this many behind the first with a world. (At 70 a second: after 13 s, 50 s, 2.5 and 6.5 minutes.)
const EVERY: u64 = 900;
const TURNS: [u64; 4] = [1, 4, 12, 30];
/// Lists are recorded some frames before they are handed over: from so many before on they say what they touch.
const AHEAD: u64 = 8;

struct Asked {
    folder: std::path::PathBuf,
    every: u64,
}

fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED.get_or_init(|| read(&std::env::var("LARP_X_LIST_MAP").ok()?)).as_ref()
}

fn read(said: &str) -> Option<Asked> {
    let (folder, every) = said.rsplit_once(',').unwrap_or((said, ""));
    let folder = folder.trim();
    // (A folder, not "1": there is no place of its own for this.)
    folder.contains([':', '/', '\\']).then(|| Asked { folder: folder.into(), every: every.trim().parse().unwrap_or(EVERY).max(2 * AHEAD) })
}

/// Frames since the world is there.
static FRAME: AtomicU64 = AtomicU64::new(0);

/// The first of the frames the player wants written (F2, [`super::marker`]); 0: none. It is so many frames behind the key, as the one with a clock
/// ([`super::clock::keyed`]), and lists that were begun in that one are handed over in one of these.
static KEYED: AtomicU64 = AtomicU64::new(0);
pub(super) const BEHIND_KEY: u64 = 17;
const OF_KEY: u64 = 3;

/// The player pressed the key. Whether anything is written.
pub(super) fn keyed() -> bool {
    let on = asked().is_some() && super::frames::world_drawn();
    if on {
        KEYED.store(FRAME.load(Relaxed) + BEHIND_KEY, Relaxed);
        looks();
    }
    on
}

/// As [`turn`], for the frames of the key.
fn keys(frame: u64, first: u64) -> (bool, bool) {
    (first != 0 && frame + AHEAD >= first && frame < first + OF_KEY, first != 0 && (first..first + OF_KEY).contains(&frame))
}

/// Whether lists say what they touch in this frame, and whether it is written.
fn turn(frame: u64, every: u64) -> (bool, bool) {
    let left = TURNS.iter().map(|t| t * every - 1).find(|at| *at >= frame).map(|at| at - frame);
    (left.is_some_and(|l| l <= AHEAD), left == Some(0))
}

/// Lists are to say what they touch. (Asked several times for each draw: worked out once a frame, [`looks`].)
#[inline]
pub(super) fn watches() -> bool {
    WATCHES.load(Relaxed)
}

static WATCHES: AtomicBool = AtomicBool::new(false);

/// The frame is another one, or the key was pressed.
fn looks() {
    WATCHES.store(is_near(), Relaxed);
}

fn is_near() -> bool {
    asked().is_some_and(|a| turn(FRAME.load(Relaxed), a.every).0 || keys(FRAME.load(Relaxed), KEYED.load(Relaxed)).0)
}

#[inline]
fn writes() -> bool {
    asked().is_some_and(|a| turn(FRAME.load(Relaxed), a.every).1 || keys(FRAME.load(Relaxed), KEYED.load(Relaxed)).1)
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------
// While a list is recorded
// ---------------------------------------------------------------------------

/// What one draw, clear or dispatch of a list did. (Copies belong to what is in front of them.)
#[derive(Default, Clone)]
struct Stretch {
    computes: bool,
    /// The number of the next call of barriers: its own, if there is one in front of it.
    call: u64,
    /// How many there were in front of it: textures read and written, bytes read and written.
    from: [usize; 4],
    /// Its programs, and how often each ran.
    programs: Vec<(u64, u32)>,
    /// What it drew into (`true`), or tested against.
    targets: Vec<(u32, bool)>,
}

#[derive(Default, Clone)]
pub(super) struct Stretches {
    all: Vec<Stretch>,
    /// From here on the tracker's word for the whole list: textures read and written.
    rest: Option<[usize; 2]>,
    /// The calls of barriers, with their numbers ([`super::layouts::Tracker::calls`]).
    calls: Vec<String>,
}

/// What comes next in the list computes, or draws.
pub(super) fn turns(touch: &mut Touch, computes: bool, call: u64) {
    let from = [touch.reads.len(), touch.writes.len(), touch.bytes_read.len(), touch.bytes_written.len()];
    touch.stretches.all.push(Stretch { computes, call, from, ..Default::default() });
}

/// These programs run there now (of a clear: none), and these are its targets.
pub(super) fn runs(touch: &mut Touch, [compute, vertex, pixel]: [Option<u64>; 3], targets: impl Iterator<Item = (u32, bool)>) {
    let Some(s) = touch.stretches.all.last_mut() else { return };
    if let Some(program) = compute.or(pixel).or(vertex) {
        match s.programs.iter_mut().rev().find(|p| p.0 == program) {
            Some(p) => p.1 += 1,
            None => s.programs.push((program, 1)),
        }
    }
    for t in targets {
        if !s.targets.contains(&t) {
            s.targets.push(t);
        }
    }
}

/// The list is over; what is said of it from here on is of the whole.
pub(super) fn rests(touch: &mut Touch, calls: Vec<String>) {
    touch.stretches.calls = calls;
    if !touch.stretches.all.is_empty() {
        touch.stretches.rest = Some([touch.reads.len(), touch.writes.len()]);
    }
}

// ---------------------------------------------------------------------------
// While the frame is handed over
// ---------------------------------------------------------------------------

/// What a list said, for later.
struct Kept {
    flags: [(&'static str, bool); 6],
    reads: Vec<(u32, By)>,
    writes: Vec<u32>,
    bytes_read: Vec<Bytes>,
    bytes_written: Vec<Bytes>,
    /// Of the frame's own data, and constants: what it read ([`super::early`]: lists of the compute queues alone) and wrote.
    own: [Vec<Bytes>; 2],
    /// Textures whose copies it was given.
    instead: Vec<(u32, By)>,
    stretches: Stretches,
}

impl Kept {
    fn of(t: &Touch) -> Kept {
        Kept {
            flags: [("ours", t.ours), ("looks_up", t.looks_up), ("wrote_own", t.wrote_own), ("copied_own", t.copied_own), ("heaps", t.heaps), ("asks", t.asks)],
            reads: t.reads.clone(),
            writes: t.writes.clone(),
            bytes_read: t.bytes_read.clone(),
            bytes_written: t.bytes_written.clone(),
            own: [t.own_read.clone(), t.own_written.clone()],
            instead: t.instead.iter().map(|i| (i.tex.id, By::View(i.program))).chain(t.taken.iter().map(|t| (t.0.id, By::Taken))).collect(),
            stretches: t.stretches.clone(),
        }
    }
}

enum Row {
    List { which: usize, how: &'static str, name: u64, behind: u64, traces: bool, kept: Option<Kept> },
    Word { which: usize, how: &'static str, address: u64, value: u64 },
}

static ROWS: Mutex<Vec<Row>> = Mutex::new(Vec::new());
/// A frame that is whole, and wants the textures' sizes still.
static WHOLE: Mutex<Option<(u64, Vec<Row>)>> = Mutex::new(None);
static IS_WHOLE: AtomicBool = AtomicBool::new(false);

/// A queue is given a list.
#[inline]
pub(super) fn list(which: usize, how: &'static str, open: &Open) {
    if writes() {
        let kept = open.touch.as_deref().map(Kept::of);
        held(&ROWS).push(Row::List { which, how, name: open.name, behind: open.behind, traces: open.traces, kept });
    }
}

/// A queue waits for a word, or writes it.
#[inline]
pub(super) fn word(which: usize, how: &'static str, address: u64, value: u64) {
    if writes() {
        held(&ROWS).push(Row::Word { which, how, address, value });
    }
}

/// The window is about to show a frame: what comes next is the next one's.
#[inline]
pub(super) fn frame() {
    // (The first world frame of run 52 was number 3,274: what is in front of it is the menu and loading.)
    if asked().is_none() || !super::frames::world_drawn() {
        return;
    }
    if writes() {
        *held(&WHOLE) = Some((FRAME.load(Relaxed), std::mem::take(&mut *held(&ROWS))));
        IS_WHOLE.store(true, Relaxed);
    }
    FRAME.fetch_add(1, Relaxed);
    looks();
}

/// Has the file written, by a thread that knows the textures: `says` has a line for one of these numbers.
#[inline]
pub(super) fn settles(says: impl Fn(u32) -> Option<String>) {
    if IS_WHOLE.load(Relaxed) && IS_WHOLE.swap(false, Relaxed) {
        let Some((frame, rows)) = held(&WHOLE).take() else { return };
        let names = textures(&rows).into_iter().filter_map(says).collect();
        let made = std::thread::Builder::new().name("list map".into()).spawn(move || puts(frame, &rows, names));
        if let Err(why) = made {
            tracing::warn!("PC renderer: what the lists of a frame touch: no thread to write it: {why}");
        }
    }
}

// ---------------------------------------------------------------------------
// The file
// ---------------------------------------------------------------------------

fn textures(rows: &[Row]) -> BTreeSet<u32> {
    let mut ids = BTreeSet::new();
    for row in rows {
        if let Row::List { kept: Some(k), .. } = row {
            ids.extend(k.reads.iter().chain(&k.instead).map(|r| r.0));
            ids.extend(&k.writes);
            ids.extend(k.stretches.all.iter().flat_map(|s| &s.targets).map(|t| t.0));
        }
    }
    ids
}

#[cold]
fn puts(frame: u64, rows: &[Row], names: Vec<String>) {
    let Some(asked) = asked() else { return };
    let mut text = String::new();
    rows.iter().for_each(|row| says(&mut text, row));
    names.iter().for_each(|l| _ = writeln!(text, "{l}"));
    let of_key = keys(frame, KEYED.load(Relaxed)).1;
    let to = asked.folder.join(format!("{}-{frame}.txt", if of_key { "key" } else { "listmap" }));
    match std::fs::create_dir_all(&asked.folder).and_then(|()| std::fs::write(&to, text)) {
        Ok(()) => tracing::info!("PC renderer: what the lists of a frame touch: {}", to.display()),
        Err(why) => tracing::warn!("PC renderer: what the lists of a frame touch: {}: {why}", to.display()),
    }
}

fn says(text: &mut String, row: &Row) {
    let (which, how, name, behind, traces, kept) = match row {
        Row::Word { which, how, address, value } => {
            let _ = writeln!(text, "O {which} {how} {address:x} {value}");
            return;
        }
        Row::List { which, how, name, behind, traces, kept } => (which, how, name, behind, traces, kept),
    };
    let _ = writeln!(text, "L {which} {how} {name} traces {} said {} behind {behind}", u8::from(*traces), u8::from(kept.is_some()));
    let Some(k) = kept else { return };
    let flags: Vec<_> = k.flags.iter().map(|(n, on)| format!("{n} {}", u8::from(*on))).collect();
    let _ = writeln!(text, "F {}", flags.join(" "));
    for (how, all) in ["D R", "D W"].iter().zip(&k.own) {
        let all: BTreeSet<_> = all.iter().collect();
        all.iter().for_each(|[a, b, by]| _ = writeln!(text, "{how} {a:x} {:x} {by:016x}", b - a));
    }
    let ends = [k.reads.len(), k.writes.len(), k.bytes_read.len(), k.bytes_written.len()];
    let first = k.stretches.all.first().map_or(ends, |s| s.from);
    let [reads, writes] = k.stretches.rest.unwrap_or([ends[0], ends[1]]);
    // (What holds for all of it: copies it was given, and layouts for writing that no stretch owned up to.)
    let known: BTreeSet<u32> = k.writes[first[1]..writes].iter().copied().chain(k.stretches.all.iter().flat_map(|s| &s.targets).filter(|t| t.1).map(|t| t.0)).collect();
    let tested: BTreeSet<u32> = k.stretches.all.iter().flat_map(|s| &s.targets).filter(|t| !t.1).map(|t| t.0).collect();
    let mut whole = BTreeSet::new();
    whole.extend(k.instead.iter().map(reads_line));
    whole.extend(k.reads[reads..].iter().filter(|r| !tested.contains(&r.0)).map(reads_line));
    whole.extend(k.writes[writes..].iter().filter(|t| !known.contains(t)).map(|t| format!("W T {t}")));
    if !whole.is_empty() {
        let _ = writeln!(text, "S A");
        whole.iter().for_each(|l| _ = writeln!(text, "{l}"));
    }
    let part = |text: &mut String, from: [usize; 4], to: [usize; 4], targets: &[(u32, bool)]| {
        // (Draws in a row say the same over and over.)
        let mut lines = BTreeSet::new();
        lines.extend(k.reads[from[0]..to[0]].iter().map(reads_line));
        lines.extend(k.writes[from[1]..to[1]].iter().map(|t| format!("W T {t}")));
        lines.extend(k.bytes_read[from[2]..to[2]].iter().map(|[a, b, by]| format!("R B {a:x} {:x} {by:016x}", b - a)));
        lines.extend(k.bytes_written[from[3]..to[3]].iter().map(|[a, b, by]| format!("W B {a:x} {:x} {by:016x}", b - a)));
        lines.extend(targets.iter().map(|(t, written)| if *written { format!("W T {t} target") } else { reads_line(&(*t, By::Test)) }));
        lines.iter().for_each(|l| _ = writeln!(text, "{l}"));
    };
    let end = [reads, writes, ends[2], ends[3]];
    let first = if k.stretches.all.is_empty() { end } else { first };
    if first != [0; 4] {
        let _ = writeln!(text, "S O");
        part(text, [0; 4], first, &[]);
    }
    for (i, s) in k.stretches.all.iter().enumerate() {
        let programs: Vec<_> = s.programs.iter().map(|(p, n)| format!("{p:016x}*{n}")).collect();
        let _ = writeln!(text, "S {} {} @{}", if s.computes { 'C' } else { 'D' }, programs.join(" "), s.call);
        part(text, s.from, k.stretches.all.get(i + 1).map_or(end, |n| n.from), &s.targets);
    }
    k.stretches.calls.iter().for_each(|c| _ = writeln!(text, "B {c}"));
}

fn reads_line((id, by): &(u32, By)) -> String {
    match by {
        By::View(p) | By::Word(p) | By::Half(p) => format!("R T {id} {} {p:016x}", if matches!(by, By::Half(_)) { "half" } else { "view" }),
        other => format!("R T {id} {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_frames_are_written_and_those_before_say_what_they_touch() {
        assert!(read("1").is_none());
        let a = read(r"C:\maps, 100").unwrap();
        assert_eq!((a.folder, a.every), (r"C:\maps".into(), 100));
        assert_eq!(read(r"C:\maps").unwrap().every, EVERY);
        let all: Vec<_> = (0..4000).map(|f| turn(f, 100)).collect();
        assert_eq!((0..4000).filter(|f| all[*f].1).collect::<Vec<_>>(), [99, 399, 1199, 2999]);
        assert_eq!(all.iter().filter(|t| t.0).count() as u64, 4 * (AHEAD + 1));
        assert!(all[91].0 && !all[90].0 && !all[100].0);
    }

    #[test]
    fn the_key_has_three_frames_written_and_those_before_say_what_they_touch() {
        assert!((0..100).all(|f| keys(f, 0) == (false, false)));
        let all: Vec<_> = (0..100).map(|f| keys(f, 40)).collect();
        assert_eq!((0..100).filter(|f| all[*f].1).collect::<Vec<_>>(), [40, 41, 42]);
        assert_eq!((0..100).filter(|f| all[*f].0).collect::<Vec<_>>(), (32..43).collect::<Vec<_>>());
    }

    fn text(touch: Touch) -> Vec<String> {
        let mut text = String::new();
        says(&mut text, &Row::List { which: 0, how: "run", name: 5, behind: 4, traces: true, kept: Some(Kept::of(&touch)) });
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn a_list_says_each_thing_once() {
        let mut t = Touch::default();
        t.reads = vec![(7, By::View(0xab)); 3];
        t.writes = vec![9, 9];
        t.bytes_written = vec![[0x100, 0x140, 0xcd]; 2];
        let all = text(t);
        assert_eq!(all[0], "L 0 run 5 traces 1 said 1 behind 4");
        assert_eq!(all[2..], ["S O", "R T 7 view 00000000000000ab", "W B 100 40 00000000000000cd", "W T 9"]);
    }

    /// Copies, a draw, a dispatch, the same draw again: each has its own, and what the tracker says at the end is for all, unless somebody owned up to it.
    #[test]
    fn stretches_are_told_apart() {
        let mut t = Touch::default();
        t.reads.push((1, By::Copy));
        turns(&mut t, false, 1);
        runs(&mut t, [None, Some(0xa), Some(0xb)], [(57, true)].into_iter());
        t.reads.push((2, By::View(0xb)));
        turns(&mut t, true, 2);
        runs(&mut t, [Some(0xc), None, None], [].into_iter());
        t.writes.push(3);
        turns(&mut t, true, 3);
        runs(&mut t, [Some(0xc), None, None], [].into_iter());
        turns(&mut t, false, 3);
        runs(&mut t, [None, Some(0xa), Some(0xb)], [(57, false)].into_iter());
        rests(&mut t, vec!["2 all".into()]);
        t.writes.extend([57, 3, 8]);
        t.reads.push((57, By::Test));
        let all = text(t);
        assert_eq!(
            all[2..],
            [
                "S A", "W T 8", "S O", "R T 1 Copy", "S D 000000000000000b*1 @1", "R T 2 view 000000000000000b", "W T 57 target", "S C 000000000000000c*1 @2",
                "W T 3", "S C 000000000000000c*1 @3", "S D 000000000000000b*1 @3", "R T 57 Test", "B 2 all",
            ]
        );
    }
}
