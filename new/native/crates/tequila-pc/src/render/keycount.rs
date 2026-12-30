//! What the frames of the player's key have beside the usual clock ([`super::clock`], F2): marks for all stretches of a list, however many, and how often
//! each program ran and what became of the triangles, by the card's own statistics.
//!
//! Statistics are dear: 6 to 10 us for each stretch, measured, which is more than most stretches take, and 6000 of them are a frame twice over. So the frame of the key has its times alone, and
//! the one right behind it, which is written down too ([`super::listmap`]), is counted. Only lists that were begun in those two have any of this. All of
//! it lies in two heaps in pieces, which a list takes as it needs them and gives back when the card is through with it; nothing waits for an answer.
//! A stretch is counted from its first call to the next one's, so whatever lies between
//! (barriers, other targets, what we dispatch ourselves to prepare a call) is in it: queries may run over all of that, only not over a list's end.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

use super::clock::lock;
use super::recorder::Open;
use crate::d3d::err;

/// Timestamps in a piece, and pieces. (Run 58: 4000 to 6300 stretches in 140 to 160 lists; five of those lists had more than the 511 they have room for.)
const STAMPS: [usize; 2] = [256, 64];
/// The same for statistics.
const STATISTICS: [usize; 2] = [64, 256];
/// Numbers of one answer: those of `D3D12_QUERY_DATA_PIPELINE_STATISTICS1` in its order. The older kind has the first eleven.
const NUMBERS: usize = size_of::<D3D12_QUERY_DATA_PIPELINE_STATISTICS1>() / 8;
const OLDER: usize = size_of::<D3D12_QUERY_DATA_PIPELINE_STATISTICS>() / 8;

/// Of one stretch: how many calls were recorded for it, and what the card counted (none: not work of programs, not a list that may ask, or no room).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Counted {
    pub(super) calls: u32,
    pub(super) numbers: Option<[u64; NUMBERS]>,
}

/// What lists have that begin in a frame: nothing of this, marks without an end (the frame of the key), or those and statistics (the next one).
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub(super) enum Turn {
    Nothing,
    Marks,
    Counts,
}

/// What a list of those frames left.
#[derive(Default)]
pub(super) struct Said {
    /// Its timestamps beyond its own room.
    pub(super) at: Vec<u64>,
    /// By stretches.
    pub(super) counted: Vec<Counted>,
    /// It is of the frame that is counted: its times are not the usual ones.
    pub(super) counts: bool,
}

/// What a file says of them, and in which order.
pub(super) const COLUMNS: &str = "calls\tvertices\ttriangles in\tvertex runs\tgeometry+hull+domain runs\tamplification runs\tmesh runs\ttriangles to clip\ttriangles behind it\tpixel runs\tcompute runs";

impl Counted {
    pub(super) fn add(&mut self, other: &Counted) {
        self.calls += other.calls;
        if let Some(numbers) = &other.numbers {
            self.numbers.get_or_insert_default().iter_mut().zip(numbers).for_each(|(sum, n)| *sum += n);
        }
    }

    /// As [`COLUMNS`].
    pub(super) fn row(&self) -> String {
        let Some(n) = &self.numbers else { return format!("{}{}", self.calls, "\t-".repeat(COLUMNS.matches('\t').count())) };
        let [vertices, primitives, vs, gs, _, clip, drawn, ps, hs, ds, cs, amplification, ms, meshed] = *n;
        let shown = [vertices, primitives + meshed, vs, gs + hs + ds, amplification, ms, clip, drawn, ps, cs];
        format!("{}{}", self.calls, shown.map(|n| format!("\t{n}")).concat())
    }
}

/// A heap of queries with room for their answers, in pieces.
struct Pieces {
    heap: ID3D12QueryHeap,
    answers: ID3D12Resource,
    /// The answers, for the processor.
    seen: usize,
    of: D3D12_QUERY_TYPE,
    /// Queries of a piece, and numbers of an answer.
    piece: usize,
    numbers: usize,
    free: Vec<u32>,
}

impl Pieces {
    fn new(device: &ID3D12Device, heap: D3D12_QUERY_HEAP_TYPE, of: D3D12_QUERY_TYPE, [piece, pieces]: [usize; 2], numbers: usize) -> Result<Pieces, String> {
        let kind = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let desc = super::space::buffer_desc((piece * pieces * numbers * 8) as u64, D3D12_RESOURCE_FLAG_NONE);
        let (mut made, mut answers): (Option<ID3D12QueryHeap>, Option<ID3D12Resource>) = (None, None);
        // SAFETY: plain creations; the descriptions live for the calls. The buffer stays mapped as long as it lives.
        unsafe {
            device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: heap, Count: (piece * pieces) as u32, NodeMask: 0 }, &mut made).map_err(err("queries"))?;
            device
                .CreateCommittedResource(&kind, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut answers)
                .map_err(err("room for answers"))?;
            let (heap, answers) = (made.ok_or("no queries")?, answers.ok_or("no room for answers")?);
            let mut seen = std::ptr::null_mut();
            answers.Map(0, None, Some(&mut seen)).map_err(err("answers for the processor"))?;
            Ok(Pieces { heap, answers, seen: seen as usize, of, piece, numbers, free: (0..pieces as u32).rev().collect() })
        }
    }

    /// Where the `n`th query of a list with these pieces lies.
    fn place(&self, pieces: &[u32], n: usize) -> u32 {
        pieces[n / self.piece] * self.piece as u32 + (n % self.piece) as u32
    }

    /// The first `n` queries of these pieces get their answers.
    fn resolve(&self, list: &ID3D12GraphicsCommandList7, pieces: &[u32], n: usize) {
        for (i, &piece) in pieces.iter().enumerate() {
            let (first, count) = (piece as usize * self.piece, n.saturating_sub(i * self.piece).min(self.piece));
            if count != 0 {
                // SAFETY: a list that is open; each of these was asked in it, and has a place among the answers.
                unsafe { list.ResolveQueryData(&self.heap, self.of, first as u32, count as u32, &self.answers, (first * self.numbers * 8) as u64) };
            }
        }
    }

    /// The numbers of one answer. The card has to be through with it.
    fn answer(&self, place: u32) -> &[u64] {
        // SAFETY: a place within the answers, which are mapped as long as they live; its list is through.
        unsafe { std::slice::from_raw_parts((self.seen as *const u64).add(place as usize * self.numbers), self.numbers) }
    }
}

/// What a list has of it.
#[derive(Default)]
struct Has {
    /// It is of the frame that is counted, and its list may ask for statistics.
    counts: bool,
    asks: bool,
    stamps: Vec<u32>,
    statistics: Vec<u32>,
    /// The calls of each stretch, and which of the list's statistics it has.
    stretches: Vec<(u32, Option<usize>)>,
    asked: usize,
    /// The query that runs.
    runs: Option<u32>,
}

struct All {
    stamps: Pieces,
    statistics: Pieces,
    lists: HashMap<usize, Has>,
}

impl All {
    fn gives_back(&mut self, number: usize) {
        if let Some(has) = self.lists.remove(&number) {
            self.stamps.free.extend(has.stamps);
            self.statistics.free.extend(has.statistics);
        }
    }

    fn ends(&mut self, open: &Open) {
        if let Some(n) = self.lists.get_mut(&open.number).and_then(|has| has.runs.take()) {
            // SAFETY: a list that is open, in which this query was begun.
            unsafe { open.list.EndQuery(&self.statistics.heap, self.statistics.of, n) };
        }
    }
}

pub(super) struct KeyCount {
    all: Mutex<All>,
    /// The [`Turn`] of lists whose first mark comes now.
    now: AtomicU8,
    /// By the numbers of the lists: those that are.
    of: Box<[AtomicBool]>,
}

// SAFETY: D3D12 objects are free-threaded; the answers are only read.
unsafe impl Send for KeyCount {}
// SAFETY: as above.
unsafe impl Sync for KeyCount {}

impl KeyCount {
    pub(super) fn new(device: &ID3D12Device, lists: usize) -> Result<KeyCount, String> {
        let mut can = D3D12_FEATURE_DATA_D3D12_OPTIONS9::default();
        // SAFETY: a plain question; the answer has the size that is said.
        let asked = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS9, (&raw mut can).cast(), size_of_val(&can) as u32) };
        let meshes = asked.is_ok() && can.MeshShaderPipelineStatsSupported.as_bool();
        let (heap, of, numbers) = match meshes {
            true => (D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS1, D3D12_QUERY_TYPE_PIPELINE_STATISTICS1, NUMBERS),
            false => (D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, OLDER),
        };
        let stamps = Pieces::new(device, D3D12_QUERY_HEAP_TYPE_TIMESTAMP, D3D12_QUERY_TYPE_TIMESTAMP, STAMPS, 1)?;
        let statistics = Pieces::new(device, heap, of, STATISTICS, numbers)?;
        let all = Mutex::new(All { stamps, statistics, lists: HashMap::new() });
        Ok(KeyCount { all, now: AtomicU8::new(Turn::Nothing as u8), of: (0..lists).map(|_| AtomicBool::new(false)).collect() })
    }

    /// Lists that begin from here on have this. (Those of the last key are through long since, or were never run.)
    pub(super) fn turns(&self, turn: Turn) {
        if turn == Turn::Marks {
            let mut all = lock(&self.all);
            let left: Vec<usize> = all.lists.keys().copied().collect();
            left.into_iter().for_each(|number| all.gives_back(number));
        }
        self.now.store(turn as u8, Relaxed);
    }

    /// The first mark of a list comes.
    pub(super) fn begins(&self, open: &Open) {
        let now = self.now.load(Relaxed);
        let on = now != Turn::Nothing as u8;
        self.of[open.number].store(on, Relaxed);
        if on {
            // (A list of a compute queue may not ask for statistics: its `Close` fails then.)
            let counts = now == Turn::Counts as u8;
            // SAFETY: a plain question.
            let asks = counts && unsafe { open.list.GetType() } == D3D12_COMMAND_LIST_TYPE_DIRECT;
            let mut all = lock(&self.all);
            all.gives_back(open.number);
            all.lists.insert(open.number, Has { counts, asks, ..Default::default() });
        }
    }

    #[inline]
    pub(super) fn has(&self, number: usize) -> bool {
        self.of.get(number).is_some_and(|on| on.load(Relaxed))
    }

    /// Another call of the stretch that is recorded.
    pub(super) fn again(&self, number: usize) {
        if let Some(last) = lock(&self.all).lists.get_mut(&number).and_then(|has| has.stretches.last_mut()) {
            last.0 += 1;
        }
    }

    /// Room for timestamps a list has beyond its own.
    pub(super) fn room(&self, number: usize) -> usize {
        lock(&self.all).lists.get(&number).map_or(0, |has| has.stamps.len() * STAMPS[0])
    }

    /// The same with one piece more, if there is one.
    pub(super) fn grows(&self, number: usize) -> bool {
        let all = &mut *lock(&self.all);
        let Some(has) = all.lists.get_mut(&number) else { return false };
        let piece = all.stamps.free.pop();
        has.stamps.extend(piece);
        piece.is_some()
    }

    /// The `n`th timestamp of a list beyond its own.
    pub(super) fn stamp(&self, open: &Open, n: usize) {
        let all = lock(&self.all);
        let Some(has) = all.lists.get(&open.number).filter(|has| n < has.stamps.len() * STAMPS[0]) else { return };
        // SAFETY: a list that is open; a place of its own in the heap.
        unsafe { open.list.EndQuery(&all.stamps.heap, D3D12_QUERY_TYPE_TIMESTAMP, all.stamps.place(&has.stamps, n)) };
    }

    /// The stretch before is over.
    pub(super) fn ends(&self, open: &Open) {
        lock(&self.all).ends(open);
    }

    /// The next one begins with its first call; `programs`: draws or dispatches, whose runs the card counts.
    pub(super) fn starts(&self, open: &Open, programs: bool) {
        let all = &mut *lock(&self.all);
        let Some(has) = all.lists.get_mut(&open.number) else { return };
        let mut which = None;
        if programs && has.asks {
            if has.asked == has.statistics.len() * STATISTICS[0] {
                has.statistics.extend(all.statistics.free.pop());
            }
            if has.asked < has.statistics.len() * STATISTICS[0] {
                let n = all.statistics.place(&has.statistics, has.asked);
                // SAFETY: a list that is open, and one that may ask; a query of its own, which ends before the list does.
                unsafe { open.list.BeginQuery(&all.statistics.heap, all.statistics.of, n) };
                (which, has.runs) = (Some(has.asked), Some(n));
                has.asked += 1;
            }
        }
        has.stretches.push((1, which));
    }

    /// The list is closed next: all it asked is answered, `stamps` timestamps beyond its own among it.
    pub(super) fn closes(&self, open: &Open, stamps: usize) {
        let all = lock(&self.all);
        if let Some(has) = all.lists.get(&open.number) {
            all.stamps.resolve(&open.list, &has.stamps, stamps);
            all.statistics.resolve(&open.list, &has.statistics, has.asked);
        }
    }

    /// The list is closed, but never run.
    pub(super) fn given_up(&self, open: &Open) {
        if self.has(open.number) {
            let mut all = lock(&self.all);
            all.ends(open);
            all.gives_back(open.number);
        }
    }

    /// The card is through with the list: its timestamps beyond its own (`stamps` of them), and what was counted by stretches.
    pub(super) fn landed(&self, number: usize, stamps: usize) -> Option<Said> {
        if !self.has(number) {
            return None;
        }
        self.of[number].store(false, Relaxed);
        let mut all = lock(&self.all);
        let has = all.lists.get(&number).filter(|has| stamps <= has.stamps.len() * STAMPS[0])?;
        let at = (0..stamps).map(|n| all.stamps.answer(all.stamps.place(&has.stamps, n))[0]).collect();
        let counted = has.stretches.iter().map(|&(calls, which)| {
            let numbers = which.map(|n| {
                let said = all.statistics.answer(all.statistics.place(&has.statistics, n));
                std::array::from_fn(|i| said.get(i).copied().unwrap_or(0))
            });
            Counted { calls, numbers }
        });
        let said = Said { at, counted: counted.collect(), counts: has.counts };
        all.gives_back(number);
        Some(said)
    }

    /// Pieces that nobody has: of timestamps and of statistics.
    #[cfg(test)]
    pub(super) fn left(&self) -> [usize; 2] {
        let all = lock(&self.all);
        [all.stamps.free.len(), all.statistics.free.len()]
    }
}
