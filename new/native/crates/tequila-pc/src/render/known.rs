//! `LARP_X_KNOWN=1` (tequila-sunrise; unset or `0`: off): programs with the player's settings written into them.
//!
//! The title's programs carry every branch of every setting, and the driver keeps registers for all of it. The folder has a form of some programs
//! (`<hash>.compute-known.dxil`) in which words of their constants are numbers: those that never change while nobody touches the settings. Beside it lies
//! `<hash>.known.txt`: which usual text it was made of, and each such word (the table's root parameter, the entry, the byte in the block, the value).
//!
//! It runs for the usual form alone, and for a dispatch whose block has each of these words, as the processor reads them when the dispatch is recorded.
//! Everything else in the block the program still reads itself.
//!
//! What is read then has to be what the card reads later. The engine promises that by itself (it writes a block, names it, and leaves it alone until the
//! card is through: copies of constants, [`super::kept`], and [`super::depth_copy`] live by that), but here a block that is filled only behind the look
//! would show what lay there a frame ago, which is nearly always the same settings. So nothing is taken on trust:
//! - Only blocks where the engine's processor side alone writes: the frames' own block. A buffer could be written by the card itself behind every look;
//!   `LARP_X_KNOWN=2` takes those too whose writes by the processor are counted ([`Space::stamp`]), for a trial. Never the title's memory shown in place.
//! - A look keeps whole lines of 64 bytes, with what changes from frame to frame in them (the camera). At the end of that frame they are read again.
//!   A program gets its form only after [`TRUSTED`] lines were the same then, [`ALIVE`] of each block with bytes that no look before had found (or in a
//!   buffer nobody wrote meanwhile): a block that is filled late would have shown itself in those. Until then the usual form runs. (A block none of whose
//!   lines with such words changes has one more in the file for that, with `?` for the value; and one that never changes at all has no words there.)
//! - They go on for the whole run, in one frame of [`TURN`]. One line that is not the same, and no program has such a form any more.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use super::super::desc::Stage;
use super::super::pack::KNOWN;
use super::super::space::Space;
use super::super::views::Views;
use super::{Pipe, Recorder};

const LINE: usize = 64;
type Words = [u32; LINE / 4];
/// Lines of a program that were the same at the second look before it gets its form, and how many of each block must have had bytes that were new.
const TRUSTED: u32 = 512;
const ALIVE: u32 = 32;
/// Lines that are kept for a second look in a frame, at most; and once a program is trusted, in which frames.
const AGAIN: usize = 1024;
const TURN: u32 = 8;
/// Bytes a block may be long. (A root view shows 64 KiB.)
const LONGEST: u32 = 1 << 16;

/// Some words of a line of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    slot: u8,
    entry: u32,
    /// Where it begins in the block.
    at: u32,
    /// Which of its words must be what [`Self::words`] has. (None: it is there to be looked at again.)
    which: u16,
    words: Words,
}

impl Line {
    /// The first word that is another one: its place in the line.
    #[inline]
    fn differs(&self, is: &Words) -> Option<usize> {
        (0..is.len()).find(|&i| self.which >> i & 1 != 0 && is[i] != self.words[i])
    }

    /// The bytes of the block that have to be there.
    fn end(&self) -> u32 {
        self.at + 4 * (16 - self.which.leading_zeros())
    }
}

/// A program's words, and how it stands with them.
struct Program {
    hash: u64,
    /// The usual text it was made of, and its own ([`sum`]).
    of: u64,
    is: u64,
    lines: Vec<Line>,
    /// Lines that were the same at the second look, and of each line how often its bytes were new then.
    clean: AtomicU32,
    alive: Vec<AtomicU32>,
    /// What the lines have been, by their number and [`sum`]. (Until the program is trusted.)
    seen: Mutex<HashSet<(usize, u64)>>,
    trusted: AtomicBool,
}

impl Program {
    /// Its lines were the same often enough, and each of its blocks was seen to change.
    fn trusted(&self) -> bool {
        if self.trusted.load(Relaxed) {
            return true;
        }
        let yes = self.clean.load(Relaxed) >= TRUSTED && self.lines.iter().all(|l| self.alive(l) >= ALIVE);
        if yes {
            self.trusted.store(true, Relaxed);
        }
        yes
    }

    /// How often the block of a line had new bytes.
    fn alive(&self, of: &Line) -> u32 {
        self.lines.iter().zip(&self.alive).filter(|(l, _)| (l.slot, l.entry) == (of.slot, of.entry)).map(|(_, a)| a.load(Relaxed)).sum()
    }
}

/// FNV-1a of 64 bits.
pub(in crate::render) fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn asked() -> bool {
    std::env::var("LARP_X_KNOWN").is_ok_and(|v| matches!(v.trim(), "1" | "2"))
}

/// Blocks in buffers too, if the processor's writes there are counted.
fn buffers() -> bool {
    static ALSO: OnceLock<bool> = OnceLock::new();
    *ALSO.get_or_init(|| std::env::var("LARP_X_KNOWN").is_ok_and(|v| v.trim() == "2"))
}

/// Asked for, and the folder has some.
pub(in crate::render) fn there() -> bool {
    !all().is_empty()
}

/// Something was written behind a look: no program has its form any more in this run.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Some are there, and it is not the old way's turn (self-test `known`).
#[inline]
pub(super) fn on() -> bool {
    there() && !STOPPED.load(Relaxed) && !super::super::sides::before("known")
}

/// The pipelines it takes, by hash and form.
pub(in crate::render) fn wanted() -> Vec<(u64, u8)> {
    all().iter().map(|p| (p.hash, KNOWN)).collect()
}

/// Rising by hash.
fn all() -> &'static [Program] {
    static ALL: OnceLock<Vec<Program>> = OnceLock::new();
    ALL.get_or_init(|| {
        let folder = std::env::var_os("LARP_PC_RENDER_SWAP").filter(|f| asked() && !f.is_empty());
        folder.map(|f| of_folder(Path::new(&f), std::env::var("LARP_X_TUNE").is_ok_and(|v| v.trim() == "1"))).unwrap_or_default()
    })
}

#[inline]
fn program(hash: u64) -> Option<&'static Program> {
    let all = all();
    all.binary_search_by_key(&hash, |p| p.hash).ok().map(|i| &all[i])
}

/// The programs of a folder that have both files. (One the tuner tries has its own forms judged against the usual one: that one has to stay as it is.)
fn of_folder(folder: &Path, tune: bool) -> Vec<Program> {
    let names = |folder: &Path| -> Vec<String> { std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().to_ascii_lowercase()).collect() };
    let tries = if tune { names(&folder.join("tune")) } else { Vec::new() };
    let mut all = Vec::new();
    for name in names(folder) {
        let Some(hash) = name.strip_suffix(".known.txt").filter(|h| h.len() == 16).and_then(|h| u64::from_str_radix(h, 16).ok()) else { continue };
        if tries.iter().any(|t| t.starts_with(&format!("{hash:016x}."))) || !folder.join(format!("{hash:016x}.compute-known.dxil")).is_file() {
            continue;
        }
        match std::fs::read_to_string(folder.join(&name)).map_err(|e| e.to_string()).and_then(|text| read(hash, &text)) {
            Ok(program) => all.push(program),
            Err(why) => tracing::warn!("PC renderer: {name}: {why}: the usual form runs"),
        }
    }
    all.sort_by_key(|p: &Program| p.hash);
    tracing::info!("PC renderer: LARP_X_KNOWN=1: {} programs have a form with the settings in it, with {} lines of constants to look at", all.len(), all.iter().map(|p| p.lines.len()).sum::<usize>());
    all
}

/// The file beside a program: `of <sum of the usual text> known <its own>`, then a line a word: `<root parameter> <entry> <byte> <value in hex, or ?>`.
fn read(hash: u64, text: &str) -> Result<Program, String> {
    let mut rows = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let hex = |v: &str| u64::from_str_radix(v, 16).map_err(|_| format!("{v} is no number"));
    let [of, is] = match rows.next().unwrap_or("").split_whitespace().collect::<Vec<_>>()[..] {
        ["of", of, "known", is] => [hex(of)?, hex(is)?],
        _ => return Err("it does not say what it was made of".to_owned()),
    };
    let mut lines: Vec<Line> = Vec::new();
    for row in rows {
        let [slot, entry, at, value] = row.split_whitespace().collect::<Vec<_>>()[..] else { return Err(format!("no word: {row}")) };
        let number = |v: &str| v.parse::<u32>().map_err(|_| format!("no word: {row}"));
        let (slot, entry, at) = (u8::try_from(number(slot)?).map_err(|_| format!("no word: {row}"))?, number(entry)?, number(at)?);
        let value = if value == "?" { None } else { Some(u32::from_str_radix(value, 16).map_err(|_| format!("no word: {row}"))?) };
        if at % 4 != 0 || at >= LONGEST {
            return Err(format!("no word: {row}"));
        }
        let (begin, i) = (at & !(LINE as u32 - 1), (at as usize % LINE) / 4);
        let of = lines.iter().position(|l| (l.slot, l.entry, l.at) == (slot, entry, begin));
        let of = of.unwrap_or_else(|| {
            lines.push(Line { slot, entry, at: begin, which: 0, words: [0; LINE / 4] });
            lines.len() - 1
        });
        let (line, Some(value)) = (&mut lines[of], value) else { continue };
        if line.which >> i & 1 != 0 {
            return Err(format!("a word twice: {row}"));
        }
        line.which |= 1 << i;
        line.words[i] = value;
    }
    if lines.iter().all(|l| l.which == 0) {
        return Err("no words".to_owned());
    }
    // (All of one block together.)
    lines.sort_by_key(|l| (l.slot, l.entry, l.at));
    let alive = lines.iter().map(|_| AtomicU32::new(0)).collect();
    Ok(Program { hash, of, is, lines, clean: AtomicU32::new(0), alive, seen: Mutex::default(), trusted: AtomicBool::new(false) })
}

/// Whether `code` is the form made of the usual text `usual`, as the files say. (Another usual text may be there since: what was mended in it would be
/// broken again.)
pub(in crate::render) fn belongs(hash: u64, usual: &[u8], code: &[u8]) -> Result<(), String> {
    let program = program(hash).ok_or("nobody asked for it")?;
    if program.of != sum(usual) {
        return Err("it was made of another usual text".to_owned());
    }
    if program.is != sum(code) {
        return Err("the words beside it are another program's".to_owned());
    }
    Ok(())
}

/// A line that was looked at: read again when the frame ends.
struct Again {
    program: &'static Program,
    line: usize,
    address: u64,
    bytes: usize,
    /// Of its memory at the look ([`Space::stamp`]).
    stamp: Option<u64>,
    is: Words,
}

/// Those of this frame. (Nobody who records waits here: whoever finds it taken goes on, and does not count as looked at again.)
static LOOKED: Mutex<Vec<Again>> = Mutex::new(Vec::new());
static FRAME: AtomicU32 = AtomicU32::new(0);

/// The log's numbers: dispatches that went, that did not have the words, that came before the program was trusted, whose blocks were nowhere to be read, or in
/// a buffer the card may write; lines read, lines out of the list's own, second looks and those that were not the same; looks whose time was taken, and their nanoseconds.
#[derive(Default)]
struct Counts {
    went: AtomicU64,
    not: AtomicU64,
    early: AtomicU64,
    nowhere: AtomicU64,
    buffer: AtomicU64,
    read: AtomicU64,
    again: AtomicU64,
    second: AtomicU64,
    dirty: AtomicU64,
    timed: AtomicU64,
    ns: AtomicU64,
}
static COUNTS: OnceLock<Counts> = OnceLock::new();

fn counts() -> &'static Counts {
    COUNTS.get_or_init(Counts::default)
}

/// The first word that was another one, of each program once.
static FIRST: Mutex<Option<HashMap<u64, String>>> = Mutex::new(None);

/// Lines a list has read already, by their address. (The engine does not write what the list it is recording reads.)
pub(super) type Read = Vec<(u64, Words)>;

enum Look {
    Same,
    Not,
    Nowhere,
    /// In a buffer: the card may write there.
    Buffer,
}

impl Recorder {
    /// Whether the program's block has the words its other form was made with, for the dispatch that is being recorded. Its tables are known.
    ///
    /// # Safety
    /// As [`Self::dispatch`].
    pub(super) unsafe fn is_known(&mut self, pipe: Pipe, hash: u64) -> bool {
        let Some(program) = program(hash) else { return false };
        let c = counts();
        // (One look in 64 is timed.)
        let began = (c.went.load(Relaxed) + c.not.load(Relaxed) + c.early.load(Relaxed)).is_multiple_of(64).then(Instant::now);
        // SAFETY: the caller's.
        let look = unsafe { self.look_for(pipe, program) };
        if let Some(began) = began {
            c.timed.fetch_add(1, Relaxed);
            c.ns.fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        }
        match look {
            Look::Same if program.trusted() => return true,
            Look::Same => c.early.fetch_add(1, Relaxed),
            Look::Not => c.not.fetch_add(1, Relaxed),
            Look::Nowhere => c.nowhere.fetch_add(1, Relaxed),
            Look::Buffer => c.buffer.fetch_add(1, Relaxed),
        };
        false
    }

    unsafe fn look_for(&mut self, pipe: Pipe, program: &'static Program) -> Look {
        // (What the tables say here is still the dispatch before, or the list before: [`Self::arguments`] brings them up to date, and that comes later. A look at
        // those is a look at another block, and the form ran for whatever this one has. Done here it is not done again there.)
        // SAFETY: the caller's.
        unsafe {
            let Some(roots) = pipe.roots(self.ctx) else { return Look::Nowhere };
            (0..4).for_each(|i| self.table(pipe, usize::from(pipe != Pipe::Graphics), i, &roots));
        }
        let space = &self.shared().space;
        let c = counts();
        let again = !program.trusted() || (FRAME.load(Relaxed) ^ program.hash as u32).is_multiple_of(TURN);
        let mut kept: Vec<Again> = Vec::new();
        let mut block = None;
        for (n, line) in program.lines.iter().enumerate() {
            // (A line without words of its own is there for the second look alone.)
            if line.which == 0 && !again {
                continue;
            }
            // The block, once for all its lines.
            let (address, size, stamp) = match block {
                Some((slot, entry, there)) if (slot, entry) == (line.slot, line.entry) => there,
                _ => {
                    // SAFETY: the caller's: tables the engine wrote.
                    let there = unsafe {
                        let Some((address, size)) = self.record_at(pipe, line.slot, line.entry).and_then(|record| Views::constants_at(record)) else { return Look::Nowhere };
                        let address = space.title_address(address);
                        let whole = u64::from(size.clamp(1, LONGEST));
                        let stamp = space.stamp(address, whole);
                        // (Constants the card takes from a copy begin elsewhere, but have the same bytes: [`super::super::kept`] goes by the same stamp.)
                        if address == 0 || address % 16 != 0 || stamp.is_none() && !space.frames_own(address, whole) {
                            return Look::Nowhere;
                        }
                        if stamp.is_some() && !buffers() {
                            return Look::Buffer;
                        }
                        (address, size, stamp)
                    };
                    block = Some((line.slot, line.entry, there));
                    there
                }
            };
            if line.end().max(line.at + 4) > size {
                return Look::Nowhere;
            }
            let from = address + u64::from(line.at);
            // (A block may end inside its last line: what lies behind that is somebody else's.)
            let bytes = (size - line.at).min(LINE as u32) as usize & !3;
            // (Asked before the bytes are read: what is written meanwhile makes it another one.)
            let stamp = stamp.and_then(|_| space.stamp(from, bytes as u64));
            let is = if let Some((_, words)) = self.known_lines.iter().find(|(at, _)| *at == from) {
                c.again.fetch_add(1, Relaxed);
                *words
            } else {
                let mut words: Words = [0; LINE / 4];
                // SAFETY: room for that many; the engine is through with a block it names.
                if !unsafe { space.read(from, words.as_mut_ptr().cast(), bytes as u64) } {
                    return Look::Nowhere;
                }
                c.read.fetch_add(1, Relaxed);
                if bytes == LINE {
                    self.known_lines.push((from, words));
                }
                words
            };
            if again {
                kept.push(Again { program, line: n, address: from, bytes, stamp, is: words_of(&is, bytes) });
            }
            if let Some(i) = line.differs(&is) {
                tells(program.hash, line, i, is[i]);
                return Look::Not;
            }
        }
        if !kept.is_empty()
            && let Ok(mut looked) = LOOKED.try_lock()
            && looked.len() + kept.len() <= AGAIN
        {
            looked.append(&mut kept);
        }
        Look::Same
    }
}

/// Of a line in part the rest counts as nought.
fn words_of(is: &Words, bytes: usize) -> Words {
    std::array::from_fn(|i| if 4 * i < bytes { is[i] } else { 0 })
}

#[cold]
fn tells(hash: u64, line: &Line, i: usize, is: u32) {
    // (Nobody waits for it.)
    if let Ok(mut first) = FIRST.try_lock() {
        first.get_or_insert_default().entry(hash).or_insert_with(|| format!("{hash:016x} {}.{} byte {}: {is:x} for {:x}", line.slot, line.entry, line.at as usize + 4 * i, line.words[i]));
    }
}

pub(super) fn went() {
    counts().went.fetch_add(1, Relaxed);
}

/// The engine's frame ends: what was looked at in it is read again. (Its blocks are still those of this frame: [`Views`] looks at its copies here too.)
pub(in crate::render) fn frame(space: &Space) {
    if !there() {
        return;
    }
    FRAME.fetch_add(1, Relaxed);
    let looked = std::mem::take(&mut *LOOKED.lock().unwrap_or_else(|e| e.into_inner()));
    let c = counts();
    for a in looked {
        let mut now: Words = [0; LINE / 4];
        // SAFETY: room for that many.
        let there = unsafe { space.read(a.address, now.as_mut_ptr().cast(), a.bytes as u64) };
        c.second.fetch_add(1, Relaxed);
        let stamp = space.stamp(a.address, a.bytes as u64);
        if there && now == a.is {
            clean(&a, a.stamp.is_some() && stamp == a.stamp);
        } else if a.stamp.is_some() && stamp.is_none() {
            // (The buffer went meanwhile, and its place with it: that says nothing.)
        } else {
            c.dirty.fetch_add(1, Relaxed);
            dirty(&a, there, &now);
        }
    }
}

/// `unwritten`: nobody has written there since the look, as those who write say.
fn clean(a: &Again, unwritten: bool) {
    let program = a.program;
    if program.trusted.load(Relaxed) {
        return;
    }
    // SAFETY: plain words as bytes.
    let of = sum(unsafe { std::slice::from_raw_parts(a.is.as_ptr().cast(), LINE) });
    if program.seen.lock().unwrap_or_else(|e| e.into_inner()).insert((a.line, of)) || unwritten {
        program.alive[a.line].fetch_add(1, Relaxed);
    }
    program.clean.fetch_add(1, Relaxed);
}

#[cold]
fn dirty(a: &Again, there: bool, now: &Words) {
    if !STOPPED.swap(true, Relaxed) {
        let i = (0..now.len()).find(|&i| now[i] != a.is[i]).unwrap_or(0);
        tracing::warn!(
            "PC renderer: LARP_X_KNOWN: a block of {:016x} was written behind the look at it ({:#x}, {}): word {i} {:x} was {:x}. The usual forms run from here on",
            a.program.hash, a.address, if there { "still there" } else { "no longer there" }, now[i], a.is[i],
        );
    }
}

/// For the log.
pub(super) fn line() -> String {
    if !there() {
        return String::new();
    }
    let c = counts();
    let n = |v: &AtomicU64| v.load(Relaxed);
    let waits = all().iter().filter(|p| !p.trusted()).filter_map(|p| {
        let least = p.lines.iter().min_by_key(|l| p.alive(l))?;
        Some(format!("{:016x} ({} the same, block {}.{} new {} times)", p.hash, p.clean.load(Relaxed), least.slot, least.entry, p.alive(least)))
    });
    let waits = waits.collect::<Vec<_>>().join(", ");
    let first = FIRST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f.values().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default();
    format!(
        "; known: {} dispatches with the settings in the program, {} not the same{}{first}{}, {} before their program was trusted ({} of {} are{}{waits}), {} with a block that is nowhere to be read, {} with one in a buffer; {} lines read and {} had been in the same list, {} looked at again, {} not the same{}; {:.1} us a look",
        n(&c.went), n(&c.not), if first.is_empty() { "" } else { " (first: " }, if first.is_empty() { "" } else { ")" }, n(&c.early), all().iter().filter(|p| p.trusted()).count(), all().len(), if waits.is_empty() { "" } else { "; not: " },
        n(&c.nowhere), n(&c.buffer), n(&c.read), n(&c.again), n(&c.second), n(&c.dirty), if STOPPED.load(Relaxed) { ": STOPPED" } else { "" }, n(&c.ns) as f64 / 1e3 / n(&c.timed).max(1) as f64
    )
}

/// Blocks a program does not bind but finds by a word of a table, for [`super::super::consts`]: hash, root parameter, entry.
pub(super) const HIDDEN: [(u64, u8, u32); 4] = [(0x03e3_e267_83a5_799b, 0, 129), (0x1127_6d0c_8bbe_180a, 0, 129), (0x7168_dd78_1ca7_efb9, 0, 129), (0xa64f_464c_720e_baed, 0, 101)];

pub(super) fn hidden(stage: Stage, hash: Option<u64>) -> Option<(u8, u32)> {
    HIDDEN.iter().find(|h| stage == Stage::Compute && Some(h.0) == hash).map(|h| (h.1, h.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "of 00000000000000aa known 00000000000000bb\n0 129 4 3f800000\n0 129 0 45200000\n1 18 68 2\n0 129 128 ?\n";

    #[test]
    fn a_file_is_read_line_by_line_of_the_blocks() {
        let p = read(7, FILE).unwrap();
        assert_eq!((p.hash, p.of, p.is, p.lines.len(), p.alive.len()), (7, 0xaa, 0xbb, 3, 3));
        let places: Vec<_> = p.lines.iter().map(|l| (l.slot, l.entry, l.at, l.which, l.end())).collect();
        assert_eq!(places, [(0, 129, 0, 0b11, 8), (0, 129, 128, 0, 128), (1, 18, 64, 0b10, 72)]);
        assert_eq!((p.lines[0].words[0], p.lines[0].words[1], p.lines[2].words[1]), (0x4520_0000, 0x3f80_0000, 2));
        for bad in ["", "0 1 4 0", "of 1 known 2\n", "of 1 known 2\n0 1 6 0", "of 1 known 2\n0 1 4", "of 1 known 2\n256 1 4 0", "of 1 known 2\n0 1 4 0\n0 1 4 1", "of 1 known 2\n0 1 65536 0", "of 1 known 2\n0 1 4 x", "of 1 known 2\n0 1 4 ?"] {
            assert!(read(7, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_the_words_the_program_was_made_with_count() {
        let p = read(7, FILE).unwrap();
        let mut is: Words = [9; 16];
        assert_eq!(p.lines[1].differs(&is), None);
        assert_eq!(p.lines[2].differs(&is), Some(1));
        is[1] = 2;
        assert_eq!(p.lines[2].differs(&is), None);
        is[1] = 3;
        assert_eq!(p.lines[2].differs(&is), Some(1));
    }

    #[test]
    fn a_program_is_trusted_only_when_its_lines_were_seen_to_change() {
        let p: &'static Program = Box::leak(Box::new(read(7, FILE).unwrap()));
        let look = |line: usize, word: u32, unwritten: bool| clean(&Again { program: p, line, address: 0, bytes: LINE, stamp: None, is: [word; 16] }, unwritten);
        for _ in 0..TRUSTED {
            (0..4).for_each(|word| look(0, word, false));
            look(1, 2, false);
        }
        assert!(!p.trusted(), "the same few blocks every time say nothing");
        (0..=ALIVE).for_each(|n| look(1, n + 3, false));
        assert!(!p.trusted(), "the other block was never seen to change");
        (0..=ALIVE).for_each(|n| look(2, n + 3, false));
        assert!(p.trusted());
        let q: &'static Program = Box::leak(Box::new(read(8, FILE).unwrap()));
        (0..TRUSTED).for_each(|n| clean(&Again { program: q, line: if n % 2 == 0 { 0 } else { 2 }, address: 0, bytes: LINE, stamp: Some(1), is: [1; 16] }, true));
        assert!(q.trusted(), "nobody wrote there");
    }

    #[test]
    fn a_folder_needs_both_files_and_the_tuner_goes_first() {
        let folder = std::env::temp_dir().join(format!("pc-known-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("tune")).unwrap();
        for (name, text) in [("00000000000000a1.known.txt", FILE), ("00000000000000a1.compute-known.dxil", "x"), ("00000000000000a2.known.txt", FILE), ("00000000000000a0.known.txt", FILE), ("00000000000000a0.compute-known.dxil", "x"), ("00000000000000a3.known.txt", "of"), ("00000000000000a3.compute-known.dxil", "x"), ("tune/00000000000000a1.a.dxil", "x")] {
            std::fs::write(folder.join(name), text).unwrap();
        }
        let of = |tune| of_folder(&folder, tune).iter().map(|p| p.hash).collect::<Vec<_>>();
        assert_eq!((of(false), of(true)), (vec![0xa0, 0xa1], vec![0xa0]));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_sum_is_the_one_the_files_have() {
        assert_eq!((sum(b""), sum(b"a"), sum(b"foobar")), (0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c, 0x8594_4171_f739_67e8));
        assert!(HIDDEN.is_sorted_by(|a, b| a.0 < b.0));
        assert_eq!((hidden(Stage::Compute, Some(HIDDEN[3].0)), hidden(Stage::Pixel, Some(HIDDEN[3].0)), hidden(Stage::Compute, None)), (Some((0, 101)), None, None));
    }
}
