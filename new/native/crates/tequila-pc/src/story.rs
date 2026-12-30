//! The story watcher: it only LOOKS, twice a second and on a thread of its own, and says in a player's words when something in the story goes wrong.
//! `LARP_X_STORY_WATCH=<file>`: where it writes; missing: off, and nothing of this runs.
//!
//! No hook, no call into the title, no write to its memory, no file of the player's is opened. What is read is compared with the title's own code
//! for it first, part by part: a part whose code is not as known stays off and says so once.
//!
//! What it sees: who is played, the mission flag and the waiting stories, the words of the objective, the scripts that run (by number: the title has
//! no names for them), the training of both leads (strength, cardio, focus) in the scripts' own memory, and how often a script asked for something
//! that is not there (our own guards answer that: `larp_loader::script_slips`).
//! What it does not see: why a script ended, what a script waits for, and how a reward is worked out: that is in the scripts, not in the program.
//!
//! Insert, or the pad's `story_bug` combination: "this is a bug". The last two minutes go into the file.
use std::collections::{BTreeMap, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// The key is asked for this often, and every tenth time the title is looked at.
const KEY_EVERY: Duration = Duration::from_millis(50);
const LOOK_EVERY: u32 = 10;
/// `VK_INSERT`: neither the title nor anything else of ours has it. (F11 puts a message of ours away.)
const KEY: i32 = 0x2d;
/// What a mark takes along, in seconds, and lines at the most.
const KEPT: f64 = 120.0;
const KEPT_LINES: usize = 400;
/// A mission's step that lasts this long (played, not paused) while the player goes this far.
const LONG_STEP: f64 = 12.0 * 60.0;
const FAR: f32 = 300.0;
/// A script that is told to end, or was made, does so within a moment.
const LONG_END: f64 = 60.0;
/// A script that ran so long was an activity; so many without any training are worth a line.
const ACTIVITY: f64 = 45.0;
const FOR_NOTHING: u32 = 3;
/// What an activity gives may be booked a little after its script is gone.
const BOOKED_BY: f64 = 10.0;
/// So many scripts that go at once are a save being loaded, not activities that ended.
const LOADED: usize = 4;
/// A mission that ended so often at the same step within this time.
const AGAIN: usize = 4;
const AGAIN_WITHIN: f64 = 40.0 * 60.0;
/// Findings of one kind in one run at the most.
const MOST: u32 = 6;
/// And steps of the training that rose.
const MOST_RISES: u32 = 60;
/// The file is begun anew behind this size (the old one stays as `.old`).
const FULL: u64 = 1 << 20;
/// The training is looked for again after this long, and more seldom when it was not there so often. Also when it is there: the title tidies its
/// scripts' memory up, and an old copy may lie on where it was.
const SEARCH_EVERY: f64 = 15.0;
const SEARCH_SELDOM: f64 = 60.0;

const PLAYER: usize = 0xab5_6e38;
const KINDS: usize = 0xabb_eecc;
const NUMBERS: usize = 0xabb_eed8;
const PLACES: usize = 0xabb_eee8;
const CHARACTER: usize = 0x12;
const MISSION: usize = 0x9e4_0e38;
const RADIO: usize = 0xab5_cdf8;
const STORIES: usize = 0x88c;
const SCRIPTS: usize = 0x9df_7858;
const SCRIPT_COUNT: usize = 0x9df_7860;
const OBJECTIVE: usize = 0x9e2_4de8;
const TIMER: usize = 0xabb_ef40;
/// The scripts' memory: where it is, its pages of 64 KB, and the part for new things before them.
const HEAP: usize = 0xabc_e178;
const HEAP_PAGES: usize = 0xabc_e180;
const HEAP_NEW: usize = 0xabc_e198;
const HEAP_MOST: usize = 64 << 20;
const MAP_KIND: usize = 0xabc_4750;

/// The parts, each with the title's own code for what it reads.
const PARTS: [(&str, &[(usize, &str)]); 6] = [
    ("who is played", &[
        (0x3ea_4bc2, "48 8B 05 6F 22 CB 06 48 85 C0 74 33 8B 88 9C 00 00 00"),
        (0x4e5_9150, "89 C8 25 00 00 3E 00 3D 00 00 06 00 75 3A 81 E1 FF FF 01 00 0F AF 0D 61 5D D6 05 48 8B 05 66 5D D6 05 83 C1 12 0F B7 04 48 48 3D FF FF 00 00 74 17 48 8B 0D 60 5D D6 05 48 0F AF 81 28 01 00 00 48 03 81 20 01 00 00 C3"),
        // (An entity's place in the world: it is a person, its number, its place.)
        (0x35_0215, "80 79 30 03 48 89 CE 75 16 84 D2 75 12 8B 8E 9C 00 00 00"),
        (0x35_01cf, "C5 F8 29 06 48 89 FA C5 F8 28 40 70"),
    ]),
    ("missions", &[
        (0x3e9_5de0, "38 0D 52 B0 FA 05 74 06 88 0D 4A B0 FA 05 C3"),
        (0x17a_8bc0, "48 8B 05 31 42 3B 09"),
        (0x245_b62d, "8B 99 90 08 00 00 44 8B 91 88 08 00 00 8B 81 8C 08 00 00 4C 8B 89 98 08 00 00"),
    ]),
    ("the scripts that run", &[
        // (The title's own walk through them: list, count, number, state. Then the script's name as a number.)
        (0x1cd_35b0, "8B 0D 6A FF EE 05 0F B7 15 A3 42 12 08 31 C0 39 D1 7D 5A 48 8B 15 8E 42 12 08 89 C9 48 8B 0C CA 83 B9 48 03 00 00 00 75 17"),
        (0x1cd_35f0, "8A 91 44 03 00 00 80 FA 04 74 DE 8A 91 44 03 00 00 80 FA 05 74 D3"),
        (0x20f_36d9, "8B 80 B8 02 00 00"),
    ]),
    ("the objective's words", &[
        (0x580_9fc0, "48 8B 05 21 AE 61 04 C3"),
        (0x150_487b, "48 8D B9 30 01 00 00 48 89 CE 41 B8 00 02 00 00"),
        (0x150_48b0, "80 BE 35 05 00 00 01"),
    ]),
    ("the training of both leads", &[
        (0x1c_28f2, "48 8B 0D 7F B8 A0 0A"),
        (0x1c_2928, "48 8B 05 51 B8 A0 0A 48 C1 E0 10 48 01 C8 48 03 05 5B B8 A0 0A"),
        (0x7c_608a, "83 F8 01 48 8D 05 BC E6 3F 0A 48 0F 45 C1"),
    ]),
    ("the game's clock", &[(0x5f_2ef0, "8B 05 4A C0 5C 0A C3")]),
];
/// Places that a guard of ours may have changed by now (`engine/guards.rs`: the same read, behind a look whether there is anything to read).
const GUARDED: [(usize, &str); 1] = [(0x20f_36d9, "48 85 C0 74 06 8B 80 B8 02 00 00 48 83 C4 30 5E C3")];
const PEOPLE: usize = 0;
const MISSIONS: usize = 1;
const RUNNING: usize = 2;
const WORDS: usize = 3;
const TRAINING: usize = 4;
const CLOCK: usize = 5;

/// The two leads: their number in the title and the one their training is filed under.
const LEADS: [(&str, u32, u32); 2] = [("Jason", 0x072b_3ff4, 0x2535_0e5c), ("Lucia", 0xd058_819f, 0xb363_4b85)];
const SKILLS: [&str; 3] = ["Strength", "Cardio", "Focus"];
const FOCUS: usize = 2;
/// The highest level of Focus as it is kept (the game shows one more).
const TOP: i32 = 3;

/// One lead's training as the scripts keep it. (The layout is known from the community's work and is checked link by link; every number that is not
/// possible makes the whole of it "not seen".)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Training {
    level: [i32; 3],
    points: [i32; 3],
    /// Workouts done, of strength and cardio.
    workouts: [i32; 2],
    /// The last word of the record, which changes when something is booked.
    stamp: u32,
}

impl Training {
    fn full(&self) -> bool {
        self.level[FOCUS] >= TOP
    }

    /// Without the stamp.
    fn values(&self) -> ([i32; 3], [i32; 3], [i32; 2]) {
        (self.level, self.points, self.workouts)
    }

    fn rose(&self, before: &Training) -> [bool; 3] {
        std::array::from_fn(|i| (self.level[i], self.points[i]) > (before.level[i], before.points[i]) || i < 2 && self.workouts[i] > before.workouts[i])
    }

    fn says(&self) -> String {
        let one = |i: usize| format!("{} level {} ({} points)", SKILLS[i], self.level[i].saturating_add(1), self.points[i]);
        format!("{}, {}, {}{}", one(0), one(1), one(2), if self.full() { ", Focus is at its highest" } else { "" })
    }
}

/// A script that runs: its number in this run, its name's number, its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Script {
    id: u32,
    name: u32,
    state: u8,
}

/// All that one look saw. `None`: it could not be read.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    clock: Option<u32>,
    who: Option<u32>,
    at: Option<[f32; 3]>,
    mission: Option<bool>,
    stories: Option<u32>,
    words: Option<String>,
    scripts: Option<Vec<Script>>,
    training: [Option<Training>; 2],
    /// How often a script asked for something that is not there, and which was the last.
    slips: (u32, u32),
}

struct Title<R> {
    base: usize,
    read: R,
    on: [bool; PARTS.len()],
}

impl<R: Fn(usize, &mut [u8]) -> bool> Title<R> {
    fn new(base: usize, read: R) -> Title<R> {
        let mut title = Title { base, read, on: [false; PARTS.len()] };
        for (i, (_, code)) in PARTS.iter().enumerate() {
            let is = |at: usize, code: &str| code.split(' ').enumerate().all(|(i, byte)| title.bytes(base + at + i).is_some_and(|[b]| u8::from_str_radix(byte, 16) == Ok(b)));
            title.on[i] = code.iter().all(|&(at, code)| is(at, code) || GUARDED.iter().any(|&(guarded, code)| guarded == at && is(at, code)));
        }
        title
    }

    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        self.fill(at, &mut bytes).then_some(bytes)
    }

    fn fill(&self, at: usize, bytes: &mut [u8]) -> bool {
        at >= 0x1_0000 && at >> 47 == 0 && (self.read)(at, bytes)
    }

    fn u16(&self, at: usize) -> Option<usize> {
        self.bytes(at).map(|b| u16::from_le_bytes(b).into())
    }

    fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn u64(&self, at: usize) -> Option<u64> {
        self.bytes(at).map(u64::from_le_bytes)
    }

    fn place(&self, at: usize) -> Option<usize> {
        self.u64(at).map(|p| p as usize).filter(|p| *p >= 0x1_0000 && p >> 47 == 0 && p.is_multiple_of(4))
    }

    /// Who is played, and where he or she is.
    fn player(&self) -> (Option<u32>, Option<[f32; 3]>) {
        let Some(player) = self.place(self.base + PLAYER).filter(|_| self.on[PEOPLE]) else { return (None, None) };
        let who = self.u32(player + 0x9c).and_then(|person| self.part(person, CHARACTER)).and_then(|part| self.u32(self.place(part + 0x58)?));
        let at = self.bytes::<12>(player + 0x70).filter(|_| self.bytes(player + 0x30) == Some([3]));
        let at = at.map(|b| std::array::from_fn(|i| f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])));
        (who, at.filter(|at: &[f32; 3]| at.iter().all(|x| x.is_finite() && x.abs() < 1e5)))
    }

    /// A part of a person, as the title finds it (+0x4E59150).
    fn part(&self, person: u32, kind: usize) -> Option<usize> {
        let kinds = self.u32(self.base + KINDS).filter(|k| (kind as u32 + 1..=512).contains(k))? as usize;
        if person & 0x3e_0000 != 0x6_0000 {
            return None;
        }
        let number = self.u16(self.place(self.base + NUMBERS)? + 2 * ((person as usize & 0x1_ffff) * kinds + kind)).filter(|n| *n != 0xffff)?;
        let places = self.place(self.base + PLACES)? + 16 * kind;
        let size = self.u64(places + 8).filter(|s| (1..=0x4_0000).contains(s))? as usize;
        Some(self.place(places)? + number * size)
    }

    fn scripts(&self) -> Option<Vec<Script>> {
        let count = self.u16(self.base + SCRIPT_COUNT).filter(|n| *n <= 512)?;
        let list = self.place(self.base + SCRIPTS)?;
        let one = |i: usize| {
            let script = self.place(list + 8 * i)?;
            let (id, [state], name) = (self.u32(script + 0x348)?, self.bytes(script + 0x344)?, self.u32(script + 0x2b8)?);
            (id != 0 && state != 7).then_some(Script { id, name, state })
        };
        Some((0..count).filter_map(one).collect())
    }

    /// The words of the objective, without the title's marks for colours and pictures.
    fn words(&self) -> Option<String> {
        let place = self.place(self.base + OBJECTIVE)?;
        let text = self.bytes::<0x200>(place + 0x130)?;
        let text = String::from_utf8_lossy(&text[..text.iter().position(|b| *b == 0).unwrap_or(text.len())]).into_owned();
        // (`~r~` is a colour, `<b>` a kind of letters.)
        let mut plain = String::new();
        let mut rest = &*text;
        while let Some(at) = rest.find(['~', '<']) {
            let close = if rest[at..].starts_with('~') { '~' } else { '>' };
            plain.push_str(&rest[..at]);
            // (One that is not closed is only a sign, and goes alone.)
            rest = &rest[at + 1..];
            rest = rest.find(close).map_or(rest, |end| &rest[end + 1..]);
        }
        plain.push_str(rest);
        let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(plain.chars().filter(|c| !c.is_control()).take(160).collect())
    }

    /// The scripts' memory: its first byte and its size.
    fn heap(&self) -> Option<(usize, usize)> {
        let at = self.place(self.base + HEAP)?;
        let pages = self.u64(self.base + HEAP_PAGES).filter(|n| *n <= (HEAP_MOST >> 16) as u64)? as usize;
        let new = self.u64(self.base + HEAP_NEW).filter(|n| *n <= HEAP_MOST as u64)? as usize;
        let size = (pages << 16) + new;
        (at.is_multiple_of(8) && (4096..=HEAP_MOST).contains(&size)).then_some((at, size))
    }

    /// A lead's training through the entry at `entry` of a map in the scripts' memory, if every link of it is right.
    fn training(&self, (heap, size): (usize, usize), entry: usize, lead: usize) -> Option<(usize, Training)> {
        let inside = |at: usize, long: usize| at >= heap && at.checked_add(long).is_some_and(|end| end <= heap + size);
        let (_, number, scope) = LEADS[lead];
        if !inside(entry, 24) || self.u64(entry + 8)? != u64::from(number) {
            return None;
        }
        let owner = self.place(entry + 16).filter(|at| inside(*at, 0x58))?;
        if self.u32(owner + 12)? != number || self.u32(owner + 16)? != lead as u32 || self.u32(owner + 20)? != scope {
            return None;
        }
        let record = self.place(owner + 0x50).filter(|at| inside(*at, 64))? + 8;
        let b: [u8; 56] = self.bytes(record)?;
        let n: [i32; 14] = std::array::from_fn(|i| i32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]));
        let training = Training { level: [n[5], n[8], n[11]], points: [n[6], n[9], n[12]], workouts: [n[7], n[10]], stamp: n[13] as u32 };
        let fits = n[0] as u32 == number
            && (0..=64).contains(&n[1])
            && (0..=3).contains(&n[2])
            && training.level.iter().all(|l| (0..=8).contains(l))
            && training.level[FOCUS] <= TOP
            && training.points.iter().all(|p| (0..=10_000_000).contains(p))
            && training.workouts.iter().all(|w| (0..=16).contains(w));
        fits.then_some((record, training))
    }

    /// Looks through the whole of the scripts' memory for both leads' training. A lead of whom there are two is not believed.
    fn search(&self) -> [Option<usize>; 2] {
        let mut found: [Option<(usize, usize)>; 2] = [None; 2];
        let mut twice = [false; 2];
        let Some(heap) = self.heap() else { return [None; 2] };
        let kind = ((self.base + MAP_KIND) as u64).to_le_bytes();
        let mut part = vec![0u8; 0x4_0000];
        for from in (0..heap.1).step_by(part.len()) {
            let long = part.len().min(heap.1 - from);
            // (Some of it may not be there: that is left out.)
            if !self.fill(heap.0 + from, &mut part[..long]) {
                continue;
            }
            for at in part[..long].chunks_exact(8).enumerate().filter(|(_, word)| **word == kind).map(|(i, _)| heap.0 + from + 8 * i) {
                let Some(head) = self.bytes::<24>(at) else { continue };
                let [count, room, each] = [8, 12, 16].map(|i| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]) as usize);
                if count == 0 || count > room || room > 256 || each != 24 {
                    continue;
                }
                for entry in (0..room).map(|i| at + 40 + 24 * i) {
                    for lead in 0..2 {
                        let Some((record, _)) = self.training(heap, entry, lead) else { continue };
                        twice[lead] |= found[lead].is_some_and(|(_, other)| other != record);
                        found[lead] = Some((entry, record));
                    }
                }
            }
        }
        std::array::from_fn(|lead| found[lead].filter(|_| !twice[lead]).map(|(entry, _)| entry))
    }
}

/// Where the training was found, and when it is looked for again.
#[derive(Default)]
struct Found {
    entries: [Option<usize>; 2],
    /// When it was looked for last.
    tried: Option<f64>,
    vain: u32,
}

impl Found {
    fn look<R: Fn(usize, &mut [u8]) -> bool>(&mut self, title: &Title<R>, now: f64, played: bool) -> [Option<Training>; 2] {
        let Some(heap) = title.heap().filter(|_| title.on[TRAINING] && played) else { return [None; 2] };
        let read = |entries: &[Option<usize>; 2]| std::array::from_fn(|lead| entries[lead].and_then(|entry| title.training(heap, entry, lead)).map(|(_, t)| t));
        let seen: [Option<Training>; 2] = read(&self.entries);
        let lost = (0..2).any(|lead| self.entries[lead].is_some() && seen[lead].is_none());
        let never = self.entries == [None; 2] && self.vain <= 20;
        let wait = if lost || never { SEARCH_EVERY } else { SEARCH_SELDOM };
        if self.tried.is_some_and(|at| now - at < wait) {
            return seen;
        }
        self.tried = Some(now);
        self.entries = title.search();
        let seen = read(&self.entries);
        self.vain = if seen.iter().any(Option::is_some) { 0 } else { self.vain.saturating_add(1) };
        seen
    }
}

/// An entry of the file.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    /// `BUG`: seen by itself. `MARK`: the player's. `NOTE`: only how things stand.
    kind: &'static str,
    sure: &'static str,
    who: String,
    place: String,
    happened: String,
    expected: String,
    /// What was seen before.
    before: Vec<String>,
}

impl Entry {
    fn text(&self, time: &str) -> String {
        let mut text = format!("[{time}] {} ({})\r\n  who: {}\r\n  where: {}\r\n  happened: {}\r\n  expected: {}\r\n", self.kind, self.sure, self.who, self.place, self.happened, self.expected);
        for line in &self.before {
            text.push_str("  before: ");
            text.push_str(line);
            text.push_str("\r\n");
        }
        text.push_str("\r\n");
        text
    }
}

/// A script that runs, as it was when it was first seen.
struct Run {
    name: u32,
    began: f64,
    /// It was there when the watcher began or a save was loaded: how long it runs is not known.
    whole: bool,
    training: [Option<Training>; 2],
    state: u8,
    since: f64,
    told: bool,
}

/// The decision: looks in, entries out. Times are seconds since the start; `played` runs only while the game does.
#[derive(Default)]
struct Watcher {
    last: Option<Look>,
    clock: Option<(u32, f64)>,
    played: f64,
    training: [Option<Training>; 2],
    unsettled: [Option<Training>; 2],
    running: BTreeMap<u32, Run>,
    /// Scripts that ended just now: when, which, and who was played.
    ended: Vec<(f64, Run, Option<usize>)>,
    words: String,
    /// The words are this mission's: those of the one before stay in the title's memory.
    fresh: bool,
    step_since: f64,
    step_told: bool,
    moved: f32,
    ends: Vec<(f64, String)>,
    for_nothing: BTreeMap<u32, u32>,
    told: BTreeMap<&'static str, u32>,
    seen: VecDeque<(f64, String)>,
    slips: u32,
    marks: u32,
    rises: u32,
}

fn lead_of(who: Option<u32>) -> Option<usize> {
    LEADS.iter().position(|lead| Some(lead.1) == who)
}

fn long(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s < 60 { format!("{s} s") } else { format!("{} min {} s", s / 60, s % 60) }
}

impl Watcher {
    fn notes(&mut self, now: f64, what: String) {
        self.seen.push_back((now, what));
        while self.seen.len() > KEPT_LINES || self.seen.front().is_some_and(|(at, _)| now - at > KEPT) {
            self.seen.pop_front();
        }
    }

    fn who(&self) -> String {
        match self.last.as_ref().and_then(|l| l.who) {
            Some(who) => lead_of(Some(who)).map_or_else(|| format!("someone else ({who:08x})"), |lead| LEADS[lead].0.into()),
            None => "not known".into(),
        }
    }

    fn place(&self) -> String {
        let look = self.last.as_ref();
        let mission = match look.and_then(|l| l.mission) {
            Some(true) => "in a mission",
            Some(false) => "in no mission",
            None => "mission not known",
        };
        let words = if self.words.is_empty() { "no objective on the screen".into() } else { format!("last objective: \"{}\"", self.words) };
        match look.and_then(|l| l.at) {
            Some([x, y, z]) => format!("{mission}; {words}; at {x:.0}, {y:.0}, {z:.0}"),
            None => format!("{mission}; {words}"),
        }
    }

    fn entry(&self, kind: &'static str, sure: &'static str, happened: String, expected: &str) -> Entry {
        Entry { kind, sure, who: self.who(), place: self.place(), happened, expected: expected.into(), before: Vec::new() }
    }

    /// Something went wrong. Of each sort only so many a run.
    fn finding(&mut self, sort: &'static str, sure: &'static str, happened: String, expected: &str, out: &mut Vec<Entry>) {
        let told = self.told.entry(sort).or_default();
        *told += 1;
        if *told > MOST {
            return;
        }
        let mut entry = self.entry("BUG", sure, happened, expected);
        entry.before = self.before();
        out.push(entry);
    }

    fn before(&self) -> Vec<String> {
        let now = self.seen.back().map_or(0.0, |(at, _)| *at);
        self.seen.iter().map(|(at, what)| format!("-{:.0} s: {what}", now - at)).collect()
    }

    fn see(&mut self, now: f64, look: Look) -> Vec<Entry> {
        let mut out = Vec::new();
        let last = self.last.replace(look.clone());
        let last = last.unwrap_or_default();
        // The game's own clock stands while it is paused. (One that cannot be read counts as running.)
        let went = match (look.clock, self.clock) {
            (Some(clock), Some((before, _))) => f64::from(clock.wrapping_sub(before)) / 1000.0,
            (None, Some((_, at))) => now - at,
            _ => 0.0,
        };
        self.clock = Some((look.clock.unwrap_or(0), now));
        // (A jump: a save was loaded, or time was skipped.)
        self.played += if (0.0..5.0).contains(&went) { went } else { 0.0 };
        if look.who != last.who && look.who.is_some() {
            let who = self.who();
            self.notes(now, format!("{who} is played"));
        }
        self.slipped(now, &look, &mut out);
        for lead in 0..2 {
            self.trained(now, lead, look.training[lead], &mut out);
        }
        self.mission(now, &look, &last, &mut out);
        if let Some(scripts) = &look.scripts {
            self.scripts(now, scripts, lead_of(look.who), &mut out);
        }
        out
    }

    fn slipped(&mut self, now: f64, look: &Look, out: &mut Vec<Entry>) {
        let (count, by) = look.slips;
        let new = count.wrapping_sub(std::mem::replace(&mut self.slips, count));
        if new == 0 {
            return;
        }
        // (Nought: it comes so often that its number is not looked up each time.)
        let who = if by == 0 { "whose number was not looked up".to_owned() } else { format!("{by:08x}") };
        self.notes(now, format!("script {who} asked for something that is not there ({new} times)"));
        let what = format!("The story's script {who} asked for something that is no longer there ({count} times in this run) and got \"nothing\" as an answer.");
        self.finding("slip", "certain that it happened, not what it changed", what, "A script finds what it asks for. After this a step, a person or a reward may be missing.", out);
    }

    fn trained(&mut self, now: f64, lead: usize, seen: Option<Training>, out: &mut Vec<Entry>) {
        let Some(new) = seen else { return };
        // (Read while a script writes, half of it may be old: it counts once it was the same twice.)
        if self.unsettled[lead].replace(new) != Some(new) || self.training[lead] == Some(new) {
            return;
        }
        let name = LEADS[lead].0;
        let Some(old) = self.training[lead].replace(new) else {
            let mut note = self.entry("NOTE", "certain", format!("{name}'s training at the beginning: {}.", new.says()), "Nothing: this is how it stands, to compare with later.");
            note.who = name.into();
            if new.full() {
                note.expected = "A shooting range gives +0 Focus from here on: it cannot get higher.".into();
            }
            self.notes(now, note.happened.clone());
            out.push(note);
            return;
        };
        let rose = new.rose(&old);
        if rose.contains(&true) {
            self.rises += 1;
            for skill in (0..3).filter(|i| rose[*i]) {
                let rise = format!("{name}: {} rose: level {} ({} points) -> level {} ({} points)", SKILLS[skill], old.level[skill] + 1, old.points[skill], new.level[skill] + 1, new.points[skill]);
                self.notes(now, rise.clone());
                // (The player asked why a shooting range says "+0": now the file has each step, and what ran before it.)
                let told = self.told.entry("rose").or_default();
                *told += 1;
                if *told <= MOST_RISES {
                    let mut note = self.entry("NOTE", "certain", rise, "Nothing: this is how it should be.");
                    note.who = name.into();
                    note.before = self.before();
                    out.push(note);
                }
            }
        } else if new.values() != old.values() {
            self.notes(now, format!("{name}: the training went down: {} -> {}", old.says(), new.says()));
        } else {
            // (No finding of its own: in run 70 it came once a minute for both leads at once, whatever they did, while Focus rose all the same.)
            self.notes(now, format!("{name}: something was booked for the training, and nothing of it rose: {}", new.says()));
        }
    }

    fn mission(&mut self, now: f64, look: &Look, last: &Look, out: &mut Vec<Entry>) {
        if let (Some([x, y, z]), Some([a, b, c])) = (look.at, last.at) {
            let step = ((x - a).powi(2) + (y - b).powi(2) + (z - c).powi(2)).sqrt();
            // (Farther in half a second than any plane: put somewhere else.)
            self.moved += if step < 100.0 { step } else { 0.0 };
        }
        let words = look.words.clone().unwrap_or_default();
        let new_words = !words.is_empty() && words != self.words;
        if new_words {
            self.notes(now, format!("objective: \"{words}\""));
        }
        let turned = look.mission.is_some() && last.mission.is_some() && look.mission != last.mission;
        if turned || new_words {
            (self.step_since, self.step_told, self.moved) = (self.played, false, 0.0);
        }
        self.fresh = new_words || self.fresh && !(turned && look.mission == Some(true));
        if turned && look.mission == Some(true) {
            let left = look.stories.map_or(String::new(), |n| format!(" ({n} stories wait)"));
            self.notes(now, format!("a mission began{left}"));
        } else if turned {
            self.notes(now, format!("the mission ended{}", look.stories.map_or(String::new(), |n| format!(" ({n} stories wait)"))));
            let step = self.words.clone();
            self.ends.retain(|(at, _)| self.played - at < AGAIN_WITHIN);
            if !self.fresh {
                return;
            }
            self.ends.push((self.played, step.clone()));
            let same = self.ends.iter().filter(|(_, other)| *other == step).count();
            if same >= AGAIN {
                self.ends.clear();
                let what = format!("A mission ended {same} times at the same step: \"{step}\".");
                self.finding("again", "maybe: it can also simply be hard, or begun again by hand", what, "After a try or two the mission goes on past this step.", out);
            }
        }
        if new_words {
            self.words = words;
        }
        let stands = self.played - self.step_since;
        if look.mission == Some(true) && stands > LONG_STEP && self.moved > FAR && !self.step_told {
            self.step_told = true;
            let what = format!("The mission has been at the same step for {} while you moved about {:.0} m.", long(stands), self.moved);
            self.finding("stands", "maybe: you may have done something else meanwhile", what, "The mission goes on to its next step once what it asks for is done.", out);
        }
    }

    fn scripts(&mut self, now: f64, scripts: &[Script], lead: Option<usize>, out: &mut Vec<Entry>) {
        let first = self.running.is_empty();
        let gone: Vec<u32> = self.running.keys().filter(|id| !scripts.iter().any(|s| s.id == **id)).copied().collect();
        let loaded = gone.len() >= LOADED || gone.len() == self.running.len() && gone.len() > 1;
        if loaded {
            self.notes(now, format!("{} scripts ended at once (a save was loaded, or the character changed)", gone.len()));
            self.ended.clear();
        }
        for id in gone {
            let Some(run) = self.running.remove(&id) else { continue };
            if !loaded {
                let ran = if run.whole { long(self.played - run.began) } else { "an unknown time".into() };
                self.notes(now, format!("script {:08x} ended after {ran}", run.name));
                self.ended.push((self.played, run, lead));
            }
        }
        while self.ended.first().is_some_and(|(at, _, _)| self.played - at >= BOOKED_BY) {
            let (at, run, was) = self.ended.remove(0);
            if was == lead {
                self.gave(now, at, &run, lead, out);
            }
        }
        for script in scripts {
            let Some(run) = self.running.get_mut(&script.id) else {
                let whole = !first && !loaded;
                if whole {
                    self.notes(now, format!("script {:08x} began", script.name));
                }
                let run = Run { name: script.name, began: self.played, whole, training: self.training, state: script.state, since: self.played, told: false };
                self.running.insert(script.id, run);
                continue;
            };
            // (2 and 3: it waits for its next turn, or has it.)
            let kind = |state: u8| if state == 3 { 2 } else { state };
            if kind(run.state) != kind(script.state) {
                (run.state, run.since) = (script.state, self.played);
            }
            let stands = self.played - run.since;
            if stands > LONG_END && !run.told && matches!(run.state, 1 | 4..=6) {
                run.told = true;
                let (state, name) = (run.state, run.name);
                let what = if state == 1 {
                    format!("The story's script {name:08x} was made {} ago and never began.", long(stands))
                } else {
                    format!("The story's script {name:08x} was told to end {} ago and is still there.", long(stands))
                };
                self.finding("hangs", "likely", what, "A script begins and ends within a moment. What waits for this one may wait for ever.", out);
            }
        }
    }

    /// What an activity that ended at `at` gave the one who is played.
    fn gave(&mut self, now: f64, at: f64, run: &Run, lead: Option<usize>, out: &mut Vec<Entry>) {
        let Some((lead, new, old)) = lead.and_then(|lead| Some((lead, self.training[lead]?, run.training[lead]?))) else { return };
        if !run.whole || at - run.began < ACTIVITY {
            return;
        }
        let rose: Vec<&str> = (0..3).filter(|i| new.rose(&old)[*i]).map(|i| SKILLS[i]).collect();
        if !rose.is_empty() {
            self.for_nothing.remove(&run.name);
            self.notes(now, format!("script {:08x} is over, and {} of {}'s rose meanwhile", run.name, rose.join(" and "), LEADS[lead].0));
            return;
        }
        self.notes(now, format!("script {:08x} is over, and {} got no training from it (Focus level {}, {} points)", run.name, LEADS[lead].0, new.level[FOCUS] + 1, new.points[FOCUS]));
        if new.full() || new.level[FOCUS] < old.level[FOCUS] {
            return;
        }
        let times = self.for_nothing.entry(run.name).or_default();
        *times += 1;
        if *times == FOR_NOTHING {
            let what = format!("The same activity (script {:08x}) ended {FOR_NOTHING} times without anything for {}'s training. It stands at: {}.", run.name, LEADS[lead].0, new.says());
            self.finding("nothing", "maybe: right only if this was a shooting range, a gym or the like", what, "Each round at a shooting range gives about 4 to 5 % of a Focus level, up to level 4.", out);
        }
    }

    /// The player says that something is wrong.
    fn mark(&mut self, now: f64) -> Entry {
        self.marks += 1;
        self.notes(now, "marked by the player".into());
        let mut entry = self.entry("MARK", "yours", format!("You marked this moment (number {} of this run).", self.marks), "Not known to the watcher: what you saw is what counts.");
        entry.before = self.before();
        for lead in 0..2 {
            if let Some(training) = self.training[lead] {
                entry.before.push(format!("now: {}: {}", LEADS[lead].0, training.says()));
            }
        }
        for (id, run) in &self.running {
            let ran = if run.whole { long(self.played - run.began) } else { "from the beginning".into() };
            entry.before.push(format!("now: script {:08x} (number {id}, state {}) runs: {ran}", run.name, run.state));
        }
        entry
    }
}

/// How the watcher stands, for the line at the end: on, findings, marks, rises of training, looks, the longest look in microseconds, and whose
/// training was seen (a bit each).
static ON: AtomicBool = AtomicBool::new(false);
static FINDINGS: AtomicU32 = AtomicU32::new(0);
static MARKS: AtomicU32 = AtomicU32::new(0);
static RISES: AtomicU32 = AtomicU32::new(0);
static LOOKS: AtomicU32 = AtomicU32::new(0);
static LONGEST: AtomicU32 = AtomicU32::new(0);
static TRAINED: AtomicU32 = AtomicU32::new(0);
/// The pad's combination was pressed.
static MARKED: AtomicBool = AtomicBool::new(false);

/// The player says "this is a bug" (the pad's `story_bug`). Whether anybody listens.
pub(crate) fn mark() -> bool {
    let on = ON.load(Relaxed);
    MARKED.store(on, Relaxed);
    on
}

/// The run is over: one line. (No lock and no wait: this is asked for when the game crashed too.)
pub(crate) fn ends() {
    if ON.load(Relaxed) {
        let [findings, marks, rises, looks, longest] = [&FINDINGS, &MARKS, &RISES, &LOOKS, &LONGEST].map(|n| n.load(Relaxed));
        let trained = ["nobody's", "Jason's", "Lucia's", "both leads'"][TRAINED.load(Relaxed) as usize & 3];
        tracing::info!("story watch: {findings} things that look wrong, {marks} marks of yours; {trained} training was seen and rose {rises} times; {looks} looks, the longest {longest} us");
    }
}

fn local_time() -> String {
    // SAFETY: plain numbers, and a call that fills them.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// The key is down and the window in front is ours.
fn key_down() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: a question about a key.
    if unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(KEY) } >= 0 {
        return false;
    }
    let mut process = 0;
    // SAFETY: plain questions about a window; `process` is there for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

fn begin_file(file: &Path) {
    if std::fs::metadata(file).is_ok_and(|m| m.len() > FULL) {
        let _ = std::fs::rename(file, file.with_extension("old"));
    }
}

fn write(file: &Path, text: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text.as_bytes())
}

/// Begins to watch, if `LARP_X_STORY_WATCH` names a file.
pub(crate) fn start(base: usize, read: impl Fn(usize, &mut [u8]) -> bool + Send + 'static) {
    let Some(file) = std::env::var_os("LARP_X_STORY_WATCH").filter(|f| !f.is_empty()).map(PathBuf::from) else { return };
    if std::thread::Builder::new().name("story-watch".into()).spawn(move || watch(base, read, &file)).is_err() {
        tracing::warn!("story watch: off, Windows gives no thread for it");
    }
}

fn watch(base: usize, read: impl Fn(usize, &mut [u8]) -> bool, file: &Path) {
    let title = Title::new(base, read);
    for (i, (what, _)) in PARTS.iter().enumerate().filter(|(i, _)| !title.on[*i]) {
        tracing::warn!("story watch: {what} (part {i}): off, the title's code for it is not as it is known");
    }
    if !title.on.contains(&true) {
        return;
    }
    tracing::info!("story watch: looking only, nothing is changed; Insert marks a moment; what it finds: {}", file.display());
    begin_file(file);
    ON.store(true, Relaxed);
    let start = Instant::now();
    let (mut watcher, mut found) = (Watcher::default(), Found::default());
    let (mut turn, mut down, mut said) = (0u32, false, false);
    loop {
        std::thread::sleep(KEY_EVERY);
        turn = turn.wrapping_add(1);
        let now = start.elapsed().as_secs_f64();
        let mut entries = Vec::new();
        if turn.is_multiple_of(LOOK_EVERY) {
            let began = Instant::now();
            let look = look(&title, &mut found, now);
            TRAINED.fetch_or((0..2).filter(|lead| look.training[*lead].is_some()).map(|lead| 1 << lead).sum(), Relaxed);
            entries = watcher.see(now, look);
            LOOKS.fetch_add(1, Relaxed);
            LONGEST.fetch_max(began.elapsed().as_micros() as u32, Relaxed);
            RISES.store(watcher.rises, Relaxed);
        }
        let was = std::mem::replace(&mut down, key_down());
        if MARKED.swap(false, Relaxed) || down && !was {
            entries.push(watcher.mark(now));
            MARKS.store(watcher.marks, Relaxed);
            crate::panels::brief("Story bug noted, with the last two minutes");
        }
        for entry in entries {
            FINDINGS.fetch_add(u32::from(entry.kind == "BUG"), Relaxed);
            tracing::info!("story watch: {} ({}): {}", entry.kind, entry.sure, entry.happened);
            if let Err(error) = write(file, &entry.text(&local_time()))
                && !std::mem::replace(&mut said, true)
            {
                tracing::warn!("story watch: {} cannot be written: {error}", file.display());
            }
        }
    }
}

fn look<R: Fn(usize, &mut [u8]) -> bool>(title: &Title<R>, found: &mut Found, now: f64) -> Look {
    let (who, at) = title.player();
    let slips = larp_loader::script_slips();
    Look {
        clock: title.u32(title.base + TIMER).filter(|_| title.on[CLOCK]),
        who,
        at,
        mission: title.bytes(title.base + MISSION).filter(|_| title.on[MISSIONS]).map(|[b]| b != 0),
        stories: title.place(title.base + RADIO).filter(|_| title.on[MISSIONS]).and_then(|r| title.u32(r + STORIES)).filter(|n| *n < 1000),
        words: if title.on[WORDS] { title.words() } else { None },
        scripts: if title.on[RUNNING] { title.scripts() } else { None },
        training: found.look(title, now, who.is_some()),
        slips,
    }
}

#[cfg(test)]
#[path = "story_tests.rs"]
mod tests;
