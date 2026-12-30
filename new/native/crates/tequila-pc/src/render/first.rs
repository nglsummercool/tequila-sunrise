//! `LARP_X_FIRST=<most groups' bytes a frame, in MB; 1: 64>` (tequila-sunrise): the long reading of a mesh program is done by a compute program in front of the list.
//!
//! A mesh program that hands on 40 to 60 values a corner leaves the card room for one to three of its groups at a time, however short they are, and the
//! dear ones of the title are not short: they walk from one read to the next for microseconds. So the room stands full of groups that wait (marks of run
//! 66: 2.6 and 1.7 ms of a frame go to programs with room for three groups or less). What waits belongs where thousands fit. So such a program is cut in
//! two: `<hash>.front.dxil`, a compute program with the same threads that does all the reading and reckoning and
//! writes the finished corners into a buffer of ours, and `<hash>.back.dxil`, a mesh program that copies them out. The pixel program stays as it is.
//!
//! * The front halves of a list's draws go into a list of their own right in front of it, all of them together with one wait before and one behind
//!   them. That holds as long as the list has not said yet that something is to be over which it does itself: from there on its draws are drawn as before.
//! * Only draws whose number of groups the processor knows.
//! * The third form, before the other where there is one: `<hash>.list.dxil`, a compute program that writes which corners make a triangle and
//!   nothing else (12 bytes each), and `<hash>.vert.dxil`, a VERTEX program that reckons a corner by the very lines of the mesh program. Vertices have no
//!   groups that have to find room as a whole, and one many triangles share is reckoned once. (Real programs, few pixels: 0.08-0.22 of the mesh program's
//!   time; corners by compute 0.27-0.69.)
//! * A VERTEX program without indices (the skinned effect buffer: every corner of every triangle reckoned anew) goes the third way as well
//!   (`LARP_X_LEAD=1`): `<hash>.leadlist.dxil`, a compute program that writes for each corner which corner's
//!   run it takes (4 bytes; the first corner of a triangle always its own: it carries the triangle's number), `<hash>.lead.dxil`, the program itself without
//!   the place in the triangle, and `<pixel hash>.lead.dxil`, which takes that from the hardware (the same bits, measured). `<hash>.leads` as below, for both.
//! * `<hash>.first` and `<hash>.lists` say of which code the halves were made (its digest), so that they never stand beside another form of the program.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_UINT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};

use super::pipelines::Made;
use super::programs::Program;
use super::recorder::{Open, Renderer};

/// The forms of a pipeline: a front half, a back half with its pixel program, and the same of programs whose 16-bit values are packed.
pub(super) const FRONT: u8 = 100;
pub(super) const FRONT_PACKED: u8 = 101;
pub(super) const BACK: u8 = 102;
pub(super) const BACK_PACKED: u8 = 103;
/// The third form: the triangles' list by compute, the corners by a vertex program.
pub(super) const LIST: u8 = 104;
pub(super) const LIST_PACKED: u8 = 105;
pub(super) const VERT: u8 = 106;
pub(super) const VERT_PACKED: u8 = 107;
/// The corners of a vertex program: which run each takes, and the program and its pixel program that go with that.
pub(super) const LEAD_LIST: u8 = 108;
pub(super) const LEAD: u8 = 109;
/// Corners a group of [`LEAD_LIST`].
pub(super) const LEAD_CORNERS: u32 = 96;
/// In front of a draw's list of triangles: a place for what is none.
pub(super) const ASIDE: u32 = 16;
/// The space of what is ours in both halves: `b0` the first byte and the bytes a group, `t0` or `u0` the buffer.
pub(super) const SPACE: u32 = 7;

/// The buffer: handed out round and round, and none of it again before every list is over that was begun when it was ([`super::recorder::Lists::through`],
/// as [`super::round`] has it). None left, or more than a fifth in one frame: the draw is drawn whole.
const RING: u64 = 320 << 20;
/// Under so much memory of the card's half of it has to do: 320 MiB are a twenty-fifth of all that a card with 8 GB has.
const SMALL: u64 = 9 << 30;

fn ring_for(memory: u64) -> u64 {
    if memory < SMALL { RING / 2 } else { RING }
}

/// The buffer's size for this card.
fn ring() -> u64 {
    static HERE: OnceLock<u64> = OnceLock::new();
    *HERE.get_or_init(|| ring_for(super::card::get().map_or(u64::MAX, |card| card.memory)))
}
/// The most groups of one draw.
pub(super) const MOST_GROUPS: u32 = 4096;

/// Megabytes a frame (0: off).
fn megabytes() -> u64 {
    static ASKED: OnceLock<u64> = OnceLock::new();
    *ASKED.get_or_init(|| match std::env::var("LARP_X_FIRST").ok().and_then(|v| v.trim().parse::<u64>().ok()) {
        None | Some(0) => 0,
        Some(1) => 64,
        Some(n) => n.min(64),
    })
}

/// `LARP_X_LEAD=1`: vertex programs too ([`Way::Leads`]).
pub(super) fn leads() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_LEAD").is_ok_and(|v| v.trim() == "1"))
}

pub(super) fn asked() -> bool {
    (megabytes() != 0 || leads()) && !cut().is_empty()
}

/// Whether a list that begins now has front halves.
pub(super) fn goes() -> bool {
    asked() && GROUPS.iter().any(|g| stays(g)) && FAILED.load(Relaxed) == 0
}

/// Whether draws of this group are cut now.
fn stays(group: &str) -> bool {
    (group != "lead" || leads()) && super::sides::held(group) != Some(false)
}

/// Whether a list ends where a draw comes that gains much by its first half and something in the list so far has to be over before it: it goes on as another
/// one, with room for first halves between the two (`LARP_X_FIRST_CUTS=1`). At the places looked at 19 to 22 cuts a frame reach all such draws.
pub(super) fn cuts() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_FIRST_CUTS").is_ok_and(|v| v.trim() == "1"))
}

/// So often one of the title's lists is ended for it at the most.
pub(super) const MOST_CUTS: u32 = 6;

/// The card refused a list of front halves: none any more.
static FAILED: AtomicU64 = AtomicU64::new(0);

pub(super) fn fails() {
    FAILED.fetch_add(1, Relaxed);
}

fn folder() -> Option<PathBuf> {
    std::env::var_os("LARP_PC_RENDER_SWAP").map(PathBuf::from)
}

/// What stands between the halves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// So many triangles a group, three numbers of 32 bits each.
    Lists(u32),
    /// Finished corners: so many bytes a group.
    Corners(u32),
    /// Of a vertex program: the corner whose run each corner takes, [`LEAD_CORNERS`] a group.
    Leads,
}

impl Way {
    /// Bytes a group.
    pub(super) fn stride(self) -> u32 {
        match self {
            Self::Lists(triangles) => triangles * 12,
            Self::Corners(bytes) => bytes,
            Self::Leads => LEAD_CORNERS * 4,
        }
    }

    /// Bytes of a draw.
    pub(super) fn bytes(self, groups: u32) -> u64 {
        u64::from(groups) * u64::from(self.stride()) + if let Self::Lists(_) = self { u64::from(ASIDE) } else { 0 }
    }

    /// The forms of the two halves.
    pub(super) fn forms(self, packed: bool) -> (u8, u8) {
        match (self, packed) {
            (Self::Lists(_), false) => (LIST, VERT),
            (Self::Lists(_), true) => (LIST_PACKED, VERT_PACKED),
            (Self::Corners(_), false) => (FRONT, BACK),
            (Self::Corners(_), true) => (FRONT_PACKED, BACK_PACKED),
            (Self::Leads, _) => (LEAD_LIST, LEAD),
        }
    }
}

/// A mesh program that is cut, as its file says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cut {
    /// The digest of the code it was made of, and whether that is the packed one.
    digest: u128,
    pub(super) packed: bool,
    pub(super) way: Way,
    /// The fewest groups of a draw that pay: what two pipelines and a wait cost a draw is the same for one group and for a thousand.
    pub(super) least: u32,
    /// Which of [`GROUPS`] it is judged with.
    pub(super) group: usize,
    /// Its first half reads no textures: it may run in the middle of a list too, where textures are not at home.
    pub(super) plain: bool,
    /// The fewest groups of a draw that a list is ended for ([`cuts`]); `u32::MAX`: none is worth that.
    pub(super) cuts: u32,
    /// So many groups in the frame before, however few a draw had: a list that begins with this program has its first halves from the beginning on, and for
    /// [`THICK`] times as many one list a frame is ended in its middle. `u32::MAX`: it goes by the draws alone. (Grass, run 76: 38 draws of 16 groups each and
    /// up to 2.5 ms a frame, 34 of the 46 lists looked at began with it, and not one of its draws ever had a first half: each was too small to ask for one.)
    pub(super) starts: u32,
}

/// What a list that ends in its middle costs (about 91 us) against one list more in front of it (7 to 18 us).
const THICK: u32 = 5;

/// How many groups the draws of a program had: the frame's number above, the groups below, of the newest frame and of the one before it. (Several threads
/// record a frame. Where two of them turn it over at once a draw may be lost, which does not matter here.)
#[derive(Default)]
pub(super) struct Seen {
    now: AtomicU64,
    before: AtomicU64,
    /// The last frame that a list was ended in for them.
    ended: AtomicU64,
}

impl Seen {
    /// One more draw; the groups of the frame before.
    fn adds(&self, frame: u64, groups: u32) -> u32 {
        let of = |word: u64| (word >> 32) as u32;
        let frame = frame as u32;
        let mut now = self.now.load(Relaxed);
        while of(now) == frame || frame.wrapping_sub(of(now)) < 1 << 31 {
            let same = of(now) == frame;
            let next = if same { now + u64::from(groups) } else { u64::from(frame) << 32 | u64::from(groups) };
            match self.now.compare_exchange_weak(now, next, Relaxed, Relaxed) {
                Ok(_) if same => break,
                Ok(_) => {
                    self.before.store(now, Relaxed);
                    break;
                }
                Err(newer) => now = newer,
            }
        }
        let before = self.before.load(Relaxed);
        if of(before).wrapping_add(1) == frame { before as u32 } else { 0 }
    }

    /// Whether this frame has not ended a list for them yet. It has from here on.
    pub(super) fn ends_one(&self, frame: u64) -> bool {
        self.ended.swap(frame, Relaxed) != frame
    }
}

impl Halves {
    /// A draw of so many groups comes: whether the frame before had enough of them for a list to have first halves from its beginning on, and for one to be
    /// ended.
    pub(super) fn thick(&self, frame: u64, groups: u32) -> [bool; 2] {
        if self.cut.starts == u32::MAX {
            return [false; 2];
        }
        let before = self.seen.adds(frame, groups);
        [before >= self.cut.starts, before / THICK >= self.cut.starts && groups >= self.cut.least]
    }
}

/// The programs are judged in three groups, each for itself (`sides`): dear geometry with few pixels, geometry with many pixels (there the time of the groups
/// may hide behind that of the pixels, and what goes in front does not), and the many light ones.
/// (The fourth: vertex programs, [`Way::Leads`].)
pub(super) const GROUPS: [&str; 4] = ["first", "land", "wide", "lead"];

fn cut() -> &'static HashMap<u64, Vec<Cut>> {
    static CUT: OnceLock<HashMap<u64, Vec<Cut>>> = OnceLock::new();
    CUT.get_or_init(|| {
        let all = folder().map(|f| read(&f)).unwrap_or_default();
        if leads() {
            // (`after-run.ps1` looks for these words.)
            let n = all.values().filter(|cuts| cuts.iter().any(|c| c.way == Way::Leads)).count();
            tracing::info!("corners of effects share their runs: {n} programs");
        }
        all
    })
}

/// Draws of the fourth form ([`Way::Leads`]).
pub(super) static LED: AtomicU64 = AtomicU64::new(0);

fn read(folder: &Path) -> HashMap<u64, Vec<Cut>> {
    let mut all: HashMap<u64, Vec<Cut>> = HashMap::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some((hash, kind)) = name.to_str().and_then(|n| n.split_once('.')).and_then(|(h, k)| Some((u64::from_str_radix(h, 16).ok()?, k))) else { continue };
        let lists = match kind {
            "lists" => true,
            "first" => false,
            // (A program without this file, or of another text, is drawn whole.)
            "leads" if leads() => {
                let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
                let digests = text.lines().filter_map(|l| u128::from_str_radix(l.split_whitespace().next()?, 16).ok());
                all.entry(hash).or_default().extend(digests.map(|digest| Cut { digest, packed: false, way: Way::Leads, least: 4, group: 3, plain: true, cuts: u32::MAX, starts: u32::MAX }));
                continue;
            }
            _ => continue,
        };
        if megabytes() == 0 && !cfg!(test) {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
        let line = |l: &str| {
            let mut w = l.split_whitespace();
            let digest = u128::from_str_radix(w.next()?, 16).ok()?;
            let packed = w.next()? == "packed";
            let n: u32 = w.next()?.parse().ok()?;
            let fits = if lists { (1..=128).contains(&n) } else { n != 0 && n % 4 == 0 && n <= 1 << 16 };
            let least = w.next().map_or(Some(1), |l| l.parse().ok())?;
            let mut cut = Cut { digest, packed, way: if lists { Way::Lists(n) } else { Way::Corners(n) }, least, group: 0, plain: false, cuts: u32::MAX, starts: u32::MAX };
            for word in w {
                match word {
                    "plain" => cut.plain = true,
                    of => match (of.strip_prefix("cut"), of.strip_prefix("start")) {
                        (Some(fewest), _) => cut.cuts = fewest.parse().ok().filter(|n| *n > 0)?,
                        (_, Some(fewest)) => cut.starts = fewest.parse().ok().filter(|n| *n > 0)?,
                        _ => cut.group = GROUPS.iter().position(|g| *g == of)?,
                    },
                }
            }
            fits.then_some(cut)
        };
        let said: Vec<Cut> = text.lines().filter_map(line).collect();
        if !said.is_empty() {
            all.entry(hash).or_default().extend(said);
        }
    }
    all.values_mut().for_each(|said| said.sort_by_key(|s| matches!(s.way, Way::Corners(_))));
    all
}

/// The digest in the head of a DXIL container.
pub(super) fn digest(code: &[u8]) -> Option<u128> {
    (code.get(..4)? == b"DXBC").then(|| code.get(4..20)?.try_into().ok().map(u128::from_be_bytes)).flatten()
}

/// The halves there are of mesh program `hash` as this code has it, the better way first.
pub(super) fn of_code(hash: u64, code: &[u8]) -> Vec<Cut> {
    let Some(digest) = digest(code) else { return Vec::new() };
    cut().get(&hash).into_iter().flatten().filter(|c| c.digest == digest).copied().collect()
}

/// The code of a half.
pub(super) fn file(hash: u64, form: u8) -> Option<PathBuf> {
    let of = match form {
        FRONT => "front",
        FRONT_PACKED => "front-packed",
        BACK => "back",
        BACK_PACKED => "back-packed",
        LIST => "list",
        LIST_PACKED => "list-packed",
        VERT => "vert",
        VERT_PACKED => "vert-packed",
        LEAD_LIST => "leadlist",
        LEAD => "lead",
        _ => return None,
    };
    Some(folder()?.join(format!("{hash:016x}.{of}.dxil")))
}

/// The two halves of a pipeline.
pub(super) struct Halves {
    pub(super) front: Arc<Made>,
    pub(super) back: Arc<Made>,
    pub(super) cut: Cut,
    pub(super) seen: Seen,
}

/// What a program knows of its halves.
#[derive(Default)]
pub(super) struct Of {
    asked: AtomicBool,
    halves: OnceLock<Option<Halves>>,
    /// It was said that one of them will never be there.
    said: AtomicBool,
}

/// The halves of `p`, if both are there now. The first time they are only asked for: a thread of their own finds out and has them made.
#[inline]
pub(super) fn halves<'a>(r: &Arc<Renderer>, p: &'a Arc<Program>) -> Option<&'a Halves> {
    let mesh = p.mesh().or_else(|| p.vertex().filter(|_| leads()))?;
    if let Some(known) = p.first.halves.get() {
        let halves = known.as_ref()?;
        let pipelines = &r.programs.pipelines;
        // (Both, so that neither goes while the other is waited for.)
        let there = pipelines.want(&halves.front) & pipelines.want(&halves.back);
        if !there && !p.first.said.load(Relaxed) {
            never(p, halves);
        }
        return there.then_some(halves);
    }
    if cut().contains_key(&mesh) {
        ask(r, p);
    }
    None
}

/// A half that fails is made behind the draws' backs, so nobody else says so: its draws stay whole for the rest of the run (run 67: the five dearest programs).
#[cold]
fn never(p: &Program, halves: &Halves) {
    let Some(why) = halves.front.failed().or(halves.back.failed()) else { return };
    if !p.first.said.swap(true, Relaxed) {
        tracing::warn!("PC renderer: {} stays whole: a half of it cannot be made: {why}", p.names());
    }
}

#[cold]
fn ask(r: &Arc<Renderer>, p: &Arc<Program>) {
    type Asked = (Arc<Renderer>, Arc<Program>);
    static TO: OnceLock<Option<Mutex<Sender<Asked>>>> = OnceLock::new();
    if p.first.asked.swap(true, Relaxed) {
        return;
    }
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<Asked>();
        let finds = move || {
            for (r, p) in from {
                let found = r.programs.halves(&p);
                if let Err(why) = &found {
                    tracing::warn!("PC renderer: {} stays whole: {why}", p.names());
                }
                let _ = p.first.halves.set(found.ok());
            }
        };
        std::thread::Builder::new().name("pc-first".into()).spawn(finds).ok().map(|_| Mutex::new(to))
    });
    if let Some(to) = to {
        let _ = to.lock().unwrap_or_else(|e| e.into_inner()).send((r.clone(), p.clone()));
    }
}

/// The buffer. (The views of it lie at [`super::views::FIRST_WRITES`].)
struct Buffer {
    _held: ID3D12Resource,
    va: u64,
}

// SAFETY: a buffer of the card's, which any thread may name.
unsafe impl Send for Buffer {}
// SAFETY: as above.
unsafe impl Sync for Buffer {}

static BUFFER: OnceLock<Option<Buffer>> = OnceLock::new();

/// All of the buffer as indices, once there was room in it.
pub(super) fn indices() -> Option<D3D12_INDEX_BUFFER_VIEW> {
    let va = BUFFER.get()?.as_ref()?.va;
    Some(D3D12_INDEX_BUFFER_VIEW { BufferLocation: va, SizeInBytes: ring() as u32, Format: DXGI_FORMAT_R32_UINT })
}

fn buffer(r: &Renderer) -> bool {
    let make = || {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: ring(),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: a description that lives for the call.
        unsafe {
            r.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made).inspect_err(|e| tracing::warn!("PC renderer: no buffer for the first halves: {e}")).ok()?;
            let made = made?;
            r.views.between_halves(&made, (ring() / 4) as u32);
            let va = made.GetGPUVirtualAddress();
            Some(Buffer { _held: made, va })
        }
    };
    BUFFER.get_or_init(make).is_some()
}

/// Where the next draw writes, and how much each of the last frames took. (Bytes are counted on and on: a place in the buffer is what is left over of
/// [`RING`].)
struct Cursor {
    /// The buffer's size.
    ring: u64,
    next: u64,
    /// All before this one is free again.
    done: u64,
    /// How far it had been handed out at a time.
    ends: VecDeque<(Instant, u64)>,
    frames: [(u64, u64); 4],
}

const NEW: Cursor = Cursor { ring: RING, next: 0, done: 0, ends: VecDeque::new(), frames: [(u64::MAX, 0); 4] };
/// So often it is written down how far it was handed out, at the least.
const STEP: u64 = 8 << 20;

/// Room for `bytes` in frame `frame`: the first byte there. `None`: the frame has had its part.
pub(super) fn room(r: &Renderer, frame: u64, bytes: u64) -> Option<u32> {
    static CURSOR: Mutex<Cursor> = Mutex::new(NEW);
    if !buffer(r) {
        return None;
    }
    let mut c = CURSOR.lock().unwrap_or_else(|e| e.into_inner());
    c.ring = ring();
    let at = c.room(frame, bytes, if leads() { 64 } else { megabytes() } << 20, Instant::now(), |when| r.lists.through(when));
    drop(c);
    if at.is_none() {
        COUNTS.full.fetch_add(1, Relaxed);
    }
    at
}

impl Cursor {
    /// (`through`: whether every list begun before a time is over.)
    fn room(&mut self, frame: u64, bytes: u64, most: u64, now: Instant, through: impl Fn(Instant) -> bool) -> Option<u32> {
        let ring = self.ring;
        let of = &mut self.frames[(frame % 4) as usize];
        let begins = of.0 != frame;
        if begins {
            // (A list of long ago gets none: its frame's part is told of no more.)
            if of.0 != u64::MAX && of.0 > frame {
                return None;
            }
            *of = (frame, 0);
        }
        // (Raw writes go fastest from whole lines.)
        let bytes = bytes.next_multiple_of(256);
        let left_over = if self.next % ring + bytes > ring { ring - self.next % ring } else { 0 };
        if of.1 + bytes + left_over > most.min(ring / 5) {
            return None;
        }
        let last = self.ends.back().map_or(self.done, |e| e.1);
        let short = self.next + left_over + bytes > self.done + ring;
        if self.next > last && (begins || short || self.next - last >= STEP) {
            self.ends.push_back((now, self.next));
        }
        if short {
            while let Some(&(when, end)) = self.ends.front()
                && through(when)
            {
                self.done = end;
                self.ends.pop_front();
            }
            if self.next + left_over + bytes > self.done + ring {
                return None;
            }
        }
        self.frames[(frame % 4) as usize].1 += bytes + left_over;
        let at = self.next + left_over;
        self.next = at + bytes;
        Some((at % ring) as u32)
    }
}

/// The front halves of the open list, as the recorder keeps them.
#[derive(Default)]
pub(super) struct First {
    /// The list with them, if there are any.
    pub(super) open: Option<Open>,
    /// Draws of the open list are cut at all.
    pub(super) goes: bool,
    /// So often the title's list was cut for them ([`cuts`]), and what the part before left, for the list between: those have to run in this order.
    pub(super) cuts: u32,
    pub(super) between: Option<Box<super::layouts::Split>>,
    /// There a first half may read textures as well: every one that a draw reads was where it is read ([`super::layouts::Tracker::readable`]).
    pub(super) textures: bool,
    /// The buffer had no room for one: no list is ended for others.
    pub(super) full: bool,
    /// Whose draws are, by [`GROUPS`].
    pub(super) groups: [bool; 4],
    /// The open list may have some: it began behind nothing else, and nothing it does itself has to be over before something in it so far.
    pub(super) may: bool,
    /// The open list has the wait for them.
    pub(super) told: bool,
    /// The pipeline state the list in front has.
    pub(super) state: usize,
    /// Draws with a half in the list in front, their groups, and the draws of these that take a list of triangles.
    pub(super) counts: [u32; 3],
}

impl First {
    pub(super) fn begins(&mut self, goes: bool, may: bool) {
        self.goes = goes;
        self.groups = GROUPS.map(|g| goes && stays(g));
        (self.may, self.told, self.state, self.counts) = (may, false, 0, [0; 3]);
        (self.cuts, self.between, self.textures, self.full) = (0, None, false, false);
    }

    /// Whether a draw of so many groups may have its front half in front.
    #[inline]
    pub(super) fn takes(&self, groups: u32) -> bool {
        self.may && groups != 0 && groups <= MOST_GROUPS
    }

    /// The open list ends: its front halves, closed, to be sent in front of it.
    pub(super) fn ends(&mut self) -> Option<Open> {
        let mut open = self.open.take()?;
        super::work::ends(&open);
        if let Some(clock) = super::clock::running() {
            clock.close(&mut open);
        }
        let c = &COUNTS;
        c.lists.fetch_add(1, Relaxed);
        c.draws.fetch_add(self.counts[0].into(), Relaxed);
        c.groups.fetch_add(self.counts[1].into(), Relaxed);
        c.by_list.fetch_add(self.counts[2].into(), Relaxed);
        Some(open)
    }
}

/// A list of front halves that does not go.
pub(super) fn wastes(r: &Renderer, open: Open) {
    if let Some(clock) = super::clock::running() {
        clock.given_up(&open);
    }
    r.lists.waste(open);
}

/// A wait of every kind of work that writes, before the front halves read (`true`), or of them, before the back halves do.
pub(super) fn wait(list: &ID3D12GraphicsCommandList7, before: bool) {
    // (Whether the tests see that a wait is missing.)
    if cfg!(test) && std::env::var("LARP_TEST_NO_WAIT").is_ok_and(|v| v == if before { "front" } else { "draw" }) {
        return;
    }
    let all = if before {
        D3D12_GLOBAL_BARRIER { SyncBefore: D3D12_BARRIER_SYNC_ALL, SyncAfter: D3D12_BARRIER_SYNC_COMPUTE_SHADING, AccessBefore: D3D12_BARRIER_ACCESS_COMMON, AccessAfter: D3D12_BARRIER_ACCESS_COMMON }
    } else {
        D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
            SyncAfter: D3D12_BARRIER_SYNC(D3D12_BARRIER_SYNC_NON_PIXEL_SHADING.0 | D3D12_BARRIER_SYNC_INDEX_INPUT.0),
            AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
            AccessAfter: D3D12_BARRIER_ACCESS(D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0 | D3D12_BARRIER_ACCESS_INDEX_BUFFER.0),
        }
    };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &all } };
    // SAFETY: a list of the caller's; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

#[derive(Default)]
struct Counts {
    lists: AtomicU64,
    draws: AtomicU64,
    groups: AtomicU64,
    by_list: AtomicU64,
    /// Draws of cut programs that were drawn whole: behind a wait of the list's own, or the buffer had no room.
    behind: AtomicU64,
    full: AtomicU64,
    /// Those of too few groups ([`Cut::least`]).
    few: AtomicU64,
    /// Lists that were ended for them ([`cuts`]).
    cuts: AtomicU64,
    /// Lists that had theirs from the beginning on, for the frame before had so many groups ([`Cut::starts`]).
    starts: AtomicU64,
    /// Draws for which none was, as textures were on their way.
    away: AtomicU64,
}

static COUNTS: Counts = Counts { lists: AtomicU64::new(0), draws: AtomicU64::new(0), groups: AtomicU64::new(0), by_list: AtomicU64::new(0), behind: AtomicU64::new(0), full: AtomicU64::new(0), few: AtomicU64::new(0), cuts: AtomicU64::new(0), starts: AtomicU64::new(0), away: AtomicU64::new(0) };

pub(super) fn behind() {
    COUNTS.behind.fetch_add(1, Relaxed);
}

pub(super) fn away() {
    COUNTS.away.fetch_add(1, Relaxed);
}

pub(super) fn started_one() {
    COUNTS.starts.fetch_add(1, Relaxed);
}

pub(super) fn cut_one() {
    COUNTS.cuts.fetch_add(1, Relaxed);
}

pub(super) fn few() {
    COUNTS.few.fetch_add(1, Relaxed);
}

/// For the log.
pub(super) fn line() -> String {
    if !asked() {
        return String::new();
    }
    let n = |v: &AtomicU64| v.load(Relaxed);
    let c = &COUNTS;
    format!(
        "; first halves: {} draws ({} by lists of triangles, {} of them of shared corners) with {} groups had theirs in {} lists in front, {} came behind a wait of their list's, {} had too few groups, {} found no room, {} lists were ended for them, {} had theirs from the beginning on, {} draws had textures on their way, {} lists refused; {} programs are cut",
        n(&c.draws),
        n(&c.by_list),
        n(&LED),
        n(&c.groups),
        n(&c.lists),
        n(&c.behind),
        n(&c.few),
        n(&c.full),
        n(&c.cuts),
        n(&c.starts),
        n(&c.away),
        n(&FAILED),
        cut().len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn what_a_file_says_is_read_and_nonsense_is_not() {
        let folder = std::env::temp_dir().join(format!("larp-first-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("0a2ea81ca59d6510.first"), "000102030405060708090a0b0c0d0e0f usual 24064\nff packed 19456\nzz usual 4\n01 usual 0\n01 usual 7\n").unwrap();
        std::fs::write(folder.join("0a2ea81ca59d6510.lists"), "ff packed 112 8\nfe usual 64 3 wide plain cut20 start600\nfd usual 64 3 broad\nfd usual 64 3 cut0\n01 usual 0\n01 usual 129\n01 usual 100 x\n").unwrap();
        std::fs::write(folder.join("0a2ea81ca59d6511.first"), "").unwrap();
        std::fs::write(folder.join("0a2ea81ca59d6512.mesh.dxil"), "x").unwrap();
        let all = read(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[&0x0a2e_a81c_a59d_6510], [
            Cut { digest: 0xff, packed: true, way: Way::Lists(112), least: 8, group: 0, plain: false, cuts: u32::MAX, starts: u32::MAX },
            Cut { digest: 0xfe, packed: false, way: Way::Lists(64), least: 3, group: 2, plain: true, cuts: 20, starts: 600 },
            Cut { digest: 0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f, packed: false, way: Way::Corners(24064), least: 1, group: 0, plain: false, cuts: u32::MAX, starts: u32::MAX },
            Cut { digest: 0xff, packed: true, way: Way::Corners(19456), least: 1, group: 0, plain: false, cuts: u32::MAX, starts: u32::MAX }
        ]);
        assert_eq!((Way::Lists(112).bytes(3), Way::Corners(256).bytes(3)), (3 * 112 * 12 + 16, 768));
    }

    #[test]
    fn a_digest_is_the_sixteen_bytes_behind_the_tag() {
        let mut code = b"DXBC".to_vec();
        code.extend(0..16u8);
        assert_eq!(digest(&code), Some(0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f));
        assert_eq!((digest(b"DXBC123"), digest(b"XXBC0123456789abcdef")), (None, None));
    }

    #[test]
    fn the_frame_before_says_whether_there_is_enough_for_a_list_of_its_own() {
        let s = Seen::default();
        // (38 draws of 16 groups; the frame before the first had none.)
        for frame in 7..10u64 {
            for _ in 0..38 {
                assert_eq!(s.adds(frame, 16), if frame == 7 { 0 } else { 608 }, "frame {frame}");
            }
        }
        // A list of the frame before is still recorded: it counts for nothing, and knows nothing.
        assert_eq!((s.adds(8, 500), s.adds(9, 1)), (0, 608));
        // None drawn for a frame; and the turn of a number of 32 bits.
        assert_eq!((s.adds(11, 16), s.adds(12, 16)), (0, 16));
        let s = Seen::default();
        s.adds(0x7fff_ffff, 1);
        s.adds(0xffff_fffe, 1);
        s.adds(0xffff_ffff, 5);
        assert_eq!(s.adds(0x1_0000_0000, 1), 5);
        assert_eq!([3u64, 3, 4].map(|frame| s.ends_one(frame)), [true, false, true], "one list a frame");
        // Several threads: none of their draws is lost within a frame.
        let s = Seen::default();
        s.adds(1, 1);
        std::thread::scope(|threads| (0..4).for_each(|_| _ = threads.spawn(|| (0..5000).for_each(|_| _ = s.adds(2, 3)))));
        assert_eq!(s.adds(3, 1), 4 * 5000 * 3);
    }

    #[test]
    fn nothing_is_handed_out_that_a_list_still_reads() {
        for memory in [8u64 << 30, 16 << 30] {
            handed_out(ring_for(memory));
        }
    }

    fn handed_out(ring: u64) {
        // (What a frame may have, and the largest piece, as they are to the whole.)
        let (most, large) = (ring / 5, ring / 320 * 6);
        let start = Instant::now();
        let at_time = |us: u64| start + Duration::from_micros(us);
        let mut c = Cursor { ring, ..NEW };
        // (When it was handed out, from, to.)
        let mut there: Vec<(u64, u64, u64)> = Vec::new();
        let (mut n, mut time) = (1u64, 1u64);
        let (mut refused, mut given, mut waited) = (0, 0, 0);
        for frame in 0..400u64 {
            // (The card is two frames behind as a rule, and now and then for many frames at the same list.)
            let behind = if frame % 100 > 80 { frame % 100 - 78 } else { 2 };
            let over = (frame.saturating_sub(behind)) * 1000;
            // (Lists of the frame before are still recorded at the start of one.)
            for k in 0..60u64 {
                time = time.max(frame * 1000) + 1;
                let of = if k < 10 { frame.saturating_sub(1) } else { frame };
                n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let bytes = (n >> 40) % large + 1;
                let before = c.frames;
                let Some(at) = c.room(of, bytes, most, at_time(time), |when| when < at_time(over)) else {
                    refused += 1;
                    waited += u32::from(before[(of % 4) as usize].1 + bytes + large < most && behind > 2);
                    continue;
                };
                given += 1;
                let (at, to) = (u64::from(at), u64::from(at) + bytes);
                assert!(at % 256 == 0 && to <= ring);
                assert!(there.iter().all(|t| t.0 < over || t.2 <= at || to <= t.1), "frame {of} writes over what a list may still read");
                there.push((time, at, to));
            }
            there.retain(|t| t.0 >= over);
        }
        assert!(refused > 100 && given > 4000 && waited > 20, "{refused} refused, {given} given, {waited} for a card that was late");
        assert!(c.room(1000, ring / 5 + 1, u64::MAX, at_time(time + 1), |_| true).is_none());
        assert!(c.room(997, 256, most, at_time(time + 1), |_| true).is_some(), "another frame's place");
        assert!(c.room(996, 256, most, at_time(time + 1), |_| true).is_none(), "a frame of long ago");
    }
}
