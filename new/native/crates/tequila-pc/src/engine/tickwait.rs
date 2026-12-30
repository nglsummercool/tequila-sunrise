//! tequila-sunrise: `LARP_X_TICK_WAIT=1`: which of the waits in the middle of its tick the main thread stands in, and on whose work each of them hangs. It
//! only looks at the clock.
//!
//! The main thread does next to nothing itself: it starts graphs of jobs and waits for them. Six of those waits follow each other in one row of steps
//! (+0x589f200); three of them stand in the same function, +0x5df600, the end of a *phase* of a graph (a count that the graph's jobs bring to nought, and an event), which is why
//! the profile of runs 66 to 68 shows 2.0 ms there and cannot say whose. How long each takes is measured in every tick, and in one tick of [`EVERY`] every
//! job of the engine's is kept (whose graph, which function, from when to when). From the end of a wait it is then walked back, as in [`super::handsteps`],
//! through the jobs of the graph waited for: what lies on that way is what the wait is made of. Where no job of that graph lies on it, the way says how
//! many jobs of any kind ran meanwhile: with nearly all thirteen workers busy the next job stood in the row behind others, with few it was a wake-up.
//!
//! What ran between the jobs of the graph is told by function too. Up to run 70 only jobs of graphs were seen here, by their own call: a system that hands its
//! work on in tasks (+0x548c0, up to eight at a time from +0x8f68c0) looked as if nobody ran, 1.2 to 1.6 ms of the third graph's phase. So everything a worker
//! takes out of a pool is kept now, where it runs it ([`RUNS`]). And five more graphs are waited for that the main thread starts and joins in one go: with them
//! goes most of the 8 to 10 ms of its tick that no line named.
//!
//! Run 71 had all of those, and 4.9 of the 15 ms stood in a join that still had no name. By the program five more are on the main thread's way,
//! three of them inside the step that waits for the third graph's phase: the end of that graph itself, and two graphs that the world's own job
//! +0x21e5160 and that step start. They are measured too, and two things are told besides: where in the tick each wait lies (so the row can be read as one
//! chain, with what is left between them), and how many jobs ran anywhere while it lasted. At most one: a single long job or a wake-up. Two to nine: too few pieces for
//! thirteen workers. Ten and more: the next job stood behind others, and only then does an earlier row help ([`super::tickfirst`]).
//!
//! In run 73 ten and more ran for two thirds of the two waits for the frame's preparation, but "between the jobs of the graph" said too much there: the parts a job is cut into
//! are tasks, and 51 of the second graph's 244 jobs are cut up. So each part is told by whose it is now, and one line more says of those two waits together how much of all
//! threads' time went into the two graphs, how much into the look at what can be seen that they wait for ([`SCAN`]), and how much into work nobody waits for there.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock, PoisonError};

use super::handsteps::now;

/// A wait: its name, the call, where that goes, where the program keeps the graph (nought: it is the call's first word).
type Wait = (&'static str, usize, usize, usize);
/// In the order of the row; the last one is the tick's end here.
const WAITS: [Wait; 22] = [
    ("the second graph's first phase", 0x6C_394B, 0x6C_3960, 0x93F_3648),
    // (Not the call at +0x67b774 itself: by that one's return address `joinwake` knows the main thread.)
    ("the world", 0x67_B749, 0x67_B770, 0x99A_AD40),
    ("the second graph", 0x53_9A15, 0x509_8940, 0x93F_3648),
    ("the third graph's phase", 0x8C_4E9B, 0x5D_F5F0, 0xAB7_60A0),
    ("the camera graph's phase", 0x5D_F5A6, 0x5D_F5F0, 0x745_5E68),
    // (Five that are started and joined at once. The first three stand in the row of steps before this one, +0x589f120.)
    ("the step +0x93dc10's graph", 0x2AF_E68E, 0x594_2AD0, 0x7BD_2500),
    ("the step +0x93dc10's other graph", 0x2AF_E6AF, 0x594_2AD0, 0x7BD_2508),
    ("the step +0x1da1f0's graph", 0x1D_A22A, 0x509_8940, 0x76D_5BD8),
    ("the step +0xb1ae00's graph", 0x29E_0B20, 0x509_8940, 0x7BC_4FF0),
    ("the step +0xb18e00's graph", 0x67_4B28, 0x509_8940, 0xA02_DFB8),
    // (Inside the step +0x21c1d50, behind the third graph's phase, in this order. The first is started by the world's job +0x21e5160 and goes on only when
    // the main thread has given its word right before it waits, +0xa6126f; the last two are one graph: a word of it, and later its end, in the step +0xb1ae00.)
    ("the graph +0xa210c48", 0xA6_12A9, 0x509_8940, 0),
    ("the third graph's end", 0x60_EC78, 0x509_8940, 0),
    ("the graph +0x99a9f80's word", 0x390_E092, 0x206_4E30, 0),
    ("the graph +0x99a9f80's end", 0x1CD_6FA8, 0x509_8940, 0),
    // (Behind the wait of the step +0xb18e00, only if it was started.)
    ("the step +0xb18e00's second graph", 0x67_4B64, 0x509_8940, 0),
    // (Inside "the world", which goes on until this one is over as well: its time is counted there too.)
    ("the world's second graph", 0x67_B79E, 0x509_8940, 0),
    // (Two batches of tasks, not graphs, inside the step +0x21c1d50: behind the third graph's phase, and behind that whole part of it. Only how long.)
    ("the tasks behind the third graph's phase", 0x8C_4EC7, 0xC6_9310, 0),
    ("the tasks in the middle of the step +0x21c1d50", 0x390_DFBE, 0xC6_9310, 0),
    // (Behind the row of steps, in this order: 3.5 to 4.5 ms of every tick stood in front of its first named wait up to run 72. The graph +0x98f6a00 makes the frame's
    // preparation, +0x93f35d8 is started by one of its jobs, and behind the hand-over the next tick begins.)
    ("the preparation +0x98f6a00", 0x7B_5A98, 0x509_8940, 0x98F_6A00),
    ("the preparation's second graph +0x93f35d8", 0x6C_5395, 0x509_8940, 0x93F_35D8),
    ("the hand-over's rest", 0x3D9_7373, 0x509_8940, 0x93F_3628),
    ("the camera graph", 0x47_0A28, 0x47_0A40, 0x745_5E68),
];
/// The one that lies within another.
const WITHIN: usize = 15;
/// Where a worker runs what it took, whatever it is: `mov rcx,rbx; call [rbx]`.
const RUNS: (usize, [u8; 5]) = (0x221_C297, [0x48, 0x89, 0xD9, 0xFF, 0x13]);
/// What stands first in a job of a graph (its own call of its function is [`super::handsteps`]'s) and in a task, and where that one has its own function.
const OF_A_GRAPH: usize = 0x4EA_A040;
const TASK: usize = 0x256_FA70;
const TASKS_OWN: usize = 0xB0;
/// Two more that only run another function, by far the most of what ran beside the waits of run 71 (0.95 and 2.93 ms a wait), and where they have it: in what the
/// third word behind their own function points to.
const CARRIERS: [(usize, usize); 2] = [(0x257_0310, 0x30), (0x257_05C0, 0x50)];
const CARRIED: usize = 0x18;
/// The first of them is a part of a job that was cut up; what it points to has that job's graph here (it calls it itself, +0x2570343).
const PART: usize = CARRIERS[0].0;
const PART_OF: usize = 0xA8;
/// A task of the look at what can be seen, behind which two gates of the preparation's second graph stand (+0x55af960).
const SCAN: usize = 0x23E_00F0;
/// The two waits for the preparation, and the engine's workers in its two larger pools (+0x6188d28).
const PREPARED: [usize; 2] = [18, 19];
const WORKERS: f64 = 13.0;
/// The row nearly every job has (+0x258da77).
const USUAL_ROW: usize = 5;
/// Where anything in a pool has the number of its row (a job of a graph too: +0x74 of it).
const ROW: usize = 0xC;
const LAST: usize = WAITS.len() - 1;
/// Where a job has its graph.
const GRAPH: usize = 0x80;

/// One tick of so many is looked at job by job.
const EVERY: u32 = 16;
/// So many jobs are kept of it (run 67 has about 5,800 a frame).
const ROOM: usize = 12_288;
/// A tick longer than this has no end of its own (nanoseconds): without the camera's graph the engine leaves out the wait that closes it (+0x470a1c).
const LONGEST: usize = 100_000_000;
/// So many functions are told of for a wait, and so many of those that were the last.
const TOLD: usize = 6;
const LASTS: usize = 3;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ON: AtomicBool = AtomicBool::new(false);
static MAIN: AtomicU32 = AtomicU32::new(0);
/// The tick under way is looked at.
static OPEN: AtomicBool = AtomicBool::new(false);
/// The one who walks back is through with the last one.
static FREE: AtomicBool = AtomicBool::new(true);
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// Graph, function, beginning and end (the end is written last, nought: not there yet), and whose graph's work it is (nought: none's).
static JOBS: [[AtomicUsize; 5]; ROOM] = [const { [const { AtomicUsize::new(0) }; 5] }; ROOM];
/// By wait, since the last line: how many, how long, the longest, how long behind the end of the tick before they began.
static WAITED: [[AtomicU64; 4]; WAITS.len()] = [const { [const { AtomicU64::new(0) }; 4] }; WAITS.len()];
/// The main thread's: when the last wait of the tick before was over (nought: there was none).
static ORIGIN: AtomicUsize = AtomicUsize::new(0);
/// How long the ticks were from one such end to the next: how many, and together.
static TICKS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Ticks that were looked at and thrown away.
static THROWN: AtomicU32 = AtomicU32::new(0);
static ALL: Mutex<Option<All>> = Mutex::new(None);
static WALKS: OnceLock<std::sync::mpsc::SyncSender<Vec<Stood>>> = OnceLock::new();

thread_local! {
    /// The main thread's: the ticks, and what it waited for in the one that is looked at.
    static TICK: RefCell<(u32, Vec<Stood>)> = const { RefCell::new((0, Vec::new())) };
}

/// A wait that is over.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stood {
    wait: usize,
    graph: usize,
    from: usize,
    to: usize,
}

#[derive(Clone, Copy)]
struct Job {
    graph: usize,
    function: usize,
    from: usize,
    to: usize,
    /// The graph it is work of: a job's own, or that of the job it is a part of.
    of: usize,
}

/// Whether the jobs are kept now.
pub(super) fn looks() -> bool {
    OPEN.load(Acquire)
}

/// A job ran.
///
/// # Safety
/// `graph` was read from the job before it ran.
pub(super) fn kept(graph: usize, function: usize, from: usize, to: usize) {
    kept_of(graph, function, from, to, graph);
}

/// The same for what may be a part of a job of the graph `of`.
fn kept_of(graph: usize, function: usize, from: usize, to: usize, of: usize) {
    if !looks() {
        return;
    }
    if let Some([g, f, a, b, o]) = JOBS.get(NEXT.fetch_add(1, AcqRel)) {
        g.store(graph, Relaxed);
        o.store(of, Relaxed);
        f.store(function, Relaxed);
        a.store(from, Relaxed);
        b.store(to, Release);
    }
}

/// In place of a graph: what belongs to none, and the row it stood in.
fn from_row(row: u8) -> usize {
    !usize::from(row)
}

/// The row that [`from_row`] wrote.
fn row_of(graph: usize) -> Option<usize> {
    (!graph < 0x100).then_some(!graph)
}

/// The function that `node` is there for: what runs others has them somewhere.
///
/// # Safety
/// `node` is about to be run by the engine, with `function` as its first word.
unsafe fn named(base: usize, node: usize, function: usize) -> usize {
    // SAFETY: by contract: each of these reads the same words itself before anything else runs (+0x54a89 writes the first, +0x2570322 and +0x25705e4 read the others).
    unsafe {
        if function == base + TASK {
            return ((node + TASKS_OWN) as *const usize).read();
        }
        match CARRIERS.iter().find(|(carrier, _)| function == base + carrier) {
            Some((_, at)) => ((((node + CARRIED) as *const usize).read() + at) as *const usize).read(),
            None => function,
        }
    }
}

/// The graph whose job `node` is a part of (nought: it is no such part).
///
/// # Safety
/// As [`named`].
unsafe fn part_of(base: usize, node: usize, function: usize) -> usize {
    if function != base + PART {
        return 0;
    }
    // SAFETY: by contract: it reads both itself before anything else runs (+0x2570322, +0x2570343).
    unsafe { ((((node + CARRIED) as *const usize).read() + PART_OF) as *const usize).read() }
}

/// The graph of a job that is about to run.
///
/// # Safety
/// `job` is a job of the engine's.
pub(super) unsafe fn graph_of(job: usize) -> usize {
    // SAFETY: by contract; the engine reads it itself right before (+0x63d12).
    unsafe { ((job + GRAPH) as *const usize).read() }
}

/// In place of [`RUNS`], with rbx as it is there.
#[unsafe(naked)]
unsafe extern "system" fn runs() -> usize {
    core::arch::naked_asm!("mov rcx, rbx", "jmp {to}", to = sym runs_one)
}

/// A worker runs what it took out of a pool.
extern "system" fn runs_one(node: usize) -> usize {
    // SAFETY: what the engine calls itself there, with the same word.
    let function = unsafe { (node as *const usize).read() };
    // SAFETY: as above. (What comes back is a byte; all of the word is handed on.)
    let original: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(function) };
    let base = BASE.load(Relaxed);
    if !looks() || function == base + OF_A_GRAPH {
        return original(node);
    }
    // (Read before it runs: a task that is done is somebody else's.)
    // SAFETY: the engine is about to run it; its row stands where the pool wrote it.
    let (named, row, of) = unsafe { (named(base, node, function), ((node + ROW) as *const u8).read(), part_of(base, node, function)) };
    let from = now();
    let done = original(node);
    kept_of(from_row(row), named, from, now(), of);
    done
}

/// What stands in place of the calls: the same with the clock before and behind it.
extern "system" fn waits<const N: usize>(a: usize, b: usize, c: usize, d: usize) -> usize {
    let base = BASE.load(Relaxed);
    // SAFETY: what the call named (its bytes were compared); none of them takes more than three words.
    let original: extern "system" fn(usize, usize, usize, usize) -> usize = unsafe { std::mem::transmute(base + WAITS[N].2) };
    // SAFETY: a pointer of the program's own image, which it has just read itself.
    let graph = if WAITS[N].3 == 0 { a } else { unsafe { ((base + WAITS[N].3) as *const usize).read_volatile() } };
    let from = now();
    let done = original(a, b, c, d);
    // SAFETY: Windows' own.
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    if N == 1 {
        MAIN.store(thread, Relaxed);
    }
    if MAIN.load(Relaxed) == thread {
        over(Stood { wait: N, graph, from, to: now() });
    }
    done
}

/// On the main thread, behind a wait.
fn over(stood: Stood) {
    let [times, ns, longest, at] = &WAITED[stood.wait];
    let took = (stood.to - stood.from) as u64;
    times.fetch_add(1, Relaxed);
    ns.fetch_add(took, Relaxed);
    longest.fetch_max(took, Relaxed);
    let origin = ORIGIN.load(Relaxed);
    at.fetch_add(if origin == 0 { 0 } else { stood.from.saturating_sub(origin) as u64 }, Relaxed);
    if stood.wait == LAST {
        ORIGIN.store(stood.to, Relaxed);
        // (A load or a pause is no tick.)
        let tick = stood.to.saturating_sub(origin);
        if origin != 0 && tick < LONGEST {
            TICKS[0].fetch_add(1, Relaxed);
            TICKS[1].fetch_add(tick as u64, Relaxed);
        }
    }
    _ = TICK.try_with(|t| {
        let mut t = t.borrow_mut();
        let looked = OPEN.load(Relaxed);
        if looked && endless(&t.1, &stood) {
            OPEN.store(false, Release);
            t.1.clear();
            clear();
            THROWN.fetch_add(1, Relaxed);
            return;
        }
        if looked {
            t.1.push(stood);
        }
        if stood.wait != LAST {
            return;
        }
        t.0 = t.0.wrapping_add(1);
        if looked {
            OPEN.store(false, Release);
            FREE.store(false, Release);
            let told = WALKS.get().is_some_and(|w| w.try_send(std::mem::take(&mut t.1)).is_ok());
            if !told {
                clear();
                FREE.store(true, Release);
            }
        } else if t.0 % EVERY == 0 && FREE.load(Acquire) {
            // (From here on, so that nothing that runs into the first wait is missing.)
            t.1.clear();
            OPEN.store(true, Release);
        }
    });
}

/// The tick these waits belong to goes on without its end.
fn endless(waits: &[Stood], now: &Stood) -> bool {
    waits.len() >= 4 * WAITS.len() || waits.first().is_some_and(|f| now.to.saturating_sub(f.from) > LONGEST)
}

/// The places are free for the next tick. (By who walked back: up to [`ROOM`] of them are too many for the main thread.)
fn clear() {
    JOBS.iter().take(NEXT.swap(0, AcqRel)).for_each(|j| j[3].store(0, Relaxed));
}

/// The jobs that were kept, by their ends.
fn all_kept(base: usize) -> Vec<Job> {
    let mut jobs: Vec<Job> = JOBS
        .iter()
        .take(NEXT.load(Acquire))
        .filter_map(|[g, f, a, b, o]| {
            let to = b.load(Acquire);
            (to != 0).then(|| Job { graph: g.load(Relaxed), function: f.load(Relaxed).wrapping_sub(base), from: a.load(Relaxed), to, of: o.load(Relaxed) })
        })
        .collect();
    jobs.sort_unstable_by_key(|j| j.to);
    jobs
}

/// What a wait is made of.
#[derive(Default, Debug, PartialEq)]
struct Way {
    /// The functions of the graph's jobs on it, each with what of it lies in the wait.
    on: Vec<(usize, usize)>,
    /// From the end of the last of them to the end of the wait: the main thread's own wake-up.
    woke: usize,
    /// Nobody's time between them, and the same times how many jobs of any graph ran then.
    between: usize,
    beside: usize,
    /// How long before the wait the graph's first job in this tick began.
    ahead: usize,
    /// The pieces of [`Way::between`], from when to when.
    gaps: Vec<(usize, usize)>,
    /// The graph's job that ended last before the wait was over: its function, and all of its length.
    last: Option<(usize, usize)>,
}

/// How long at most one job ran anywhere while a wait lasted, two to four, five to nine, ten and more. `jobs`: by their ends.
fn crowd(stood: &Stood, jobs: &[Job]) -> [usize; 4] {
    let mut marks: Vec<(usize, i32)> = Vec::new();
    for j in jobs[jobs.partition_point(|j| j.to <= stood.from)..].iter().filter(|j| j.from < stood.to && j.from < j.to) {
        marks.extend([(j.from.max(stood.from), 1), (j.to.min(stood.to), -1)]);
    }
    marks.sort_unstable();
    let (mut at, mut run, mut long) = (stood.from, 0, [0; 4]);
    for (when, more) in marks.into_iter().chain([(stood.to, 0)]) {
        long[match run {
            ..=1 => 0,
            2..=4 => 1,
            5..=9 => 2,
            _ => 3,
        }] += when - at;
        (at, run) = (when, run + more);
    }
    long
}

/// `jobs`: by their ends.
fn way(stood: &Stood, jobs: &[Job]) -> Way {
    let own = |j: &&Job| j.graph == stood.graph && j.from < j.to;
    let running = |at: usize| jobs.iter().filter(|j| j.from <= at && at < j.to).count();
    let mut w = Way { ahead: jobs.iter().filter(own).map(|j| j.from).min().map_or(0, |first| stood.from.saturating_sub(first)), ..Way::default() };
    let mut at = stood.to;
    let gap = |from: usize, to: usize, w: &mut Way| {
        let (from, to) = (from.max(stood.from), to.max(stood.from));
        w.between += to - from;
        w.beside += (to - from) * running(from + (to - from) / 2);
        if from < to {
            w.gaps.push((from, to));
        }
    };
    for j in jobs.iter().rev().filter(own) {
        if at <= stood.from {
            break;
        }
        if j.to > at {
            continue;
        }
        if w.last.is_none() {
            w.last = Some((j.function, j.to - j.from));
            w.woke = at - j.to.max(stood.from);
        } else {
            gap(j.to, at, &mut w);
        }
        if j.to > stood.from {
            w.on.push((j.function, j.to - j.from.max(stood.from)));
        }
        at = j.from;
    }
    if at > stood.from {
        gap(stood.from, at, &mut w);
    }
    w
}

/// The two waits for the preparation as one: how long from the first one's beginning to the second one's end, and what all threads did in it.
#[derive(Default, Debug, PartialEq)]
struct Front {
    ns: usize,
    /// Jobs of the two graphs and parts of them, the look at what can be seen, all others.
    own: usize,
    scan: usize,
    rest: Vec<(usize, usize)>,
    /// What of the others stood in the usual row or above it, or was a job of another graph: only that can be passed by.
    level: usize,
    /// Tasks of that look, and when its first one began and its last one was over, from the first wait's beginning on.
    tasks: usize,
    begun: usize,
    over: usize,
}

/// `jobs`: by their ends.
fn front(stood: &[Stood], jobs: &[Job]) -> Option<Front> {
    let [first, second] = PREPARED.map(|w| stood.iter().find(|s| s.wait == w));
    let (first, second) = (first?, second?);
    let (from, to) = (first.from, second.to);
    if to <= from {
        return None;
    }
    let mut f = Front { ns: to - from, begun: usize::MAX, ..Front::default() };
    for j in jobs[jobs.partition_point(|j| j.to <= from)..].iter().filter(|j| j.from < to) {
        let both = j.to.min(to) - j.from.max(from);
        if j.function == SCAN {
            f.scan += both;
            f.tasks += 1;
            f.begun = f.begun.min(j.from.saturating_sub(from));
            f.over = f.over.max(j.to.min(to) - from);
        } else if j.of != 0 && (j.of == first.graph || j.of == second.graph) {
            f.own += both;
        } else if both != 0 {
            f.rest.push((j.function, both));
            if row_of(j.graph).is_none_or(|row| row >= USUAL_ROW) {
                f.level += both;
            }
        }
    }
    if f.tasks == 0 {
        f.begun = 0;
    }
    Some(f)
}

/// The sums of [`Front`].
#[derive(Default)]
struct Fronts {
    n: u64,
    ns: u64,
    own: u64,
    scan: u64,
    tasks: u64,
    /// Ticks in which that look ran in these waits, and its two times.
    seen: u64,
    begun: u64,
    over: u64,
    level: u64,
    rest: HashMap<usize, u64>,
}

impl Fronts {
    fn add(&mut self, f: Front) {
        self.n += 1;
        self.ns += f.ns as u64;
        self.own += f.own as u64;
        self.scan += f.scan as u64;
        self.tasks += f.tasks as u64;
        self.level += f.level as u64;
        if f.tasks != 0 {
            self.seen += 1;
            self.begun += f.begun as u64;
            self.over += f.over as u64;
        }
        for (function, ns) in f.rest {
            *self.rest.entry(function).or_default() += ns as u64;
        }
    }

    fn line(&self) -> Option<String> {
        let ms = |ns: u64, n: u64| ns as f64 / 1e6 / n.max(1) as f64;
        let rest: u64 = self.rest.values().sum();
        let mut most: Vec<_> = self.rest.iter().collect();
        most.sort_by_key(|(f, ns)| (std::cmp::Reverse(**ns), **f));
        let most: Vec<_> = most.iter().take(TOLD).map(|(f, ns)| format!("+{f:#x} {:.3} ms", ms(**ns, self.n))).collect();
        (self.n != 0).then(|| {
            format!(
                "the frame's preparation, both waits as one, {} looked at: {:.3} ms; all threads together in it: {:.3} ms for its two graphs and what their jobs are cut into, {:.3} ms for the look at what can be seen ({:.1} tasks), {:.3} ms for others, {:.3} of it in the usual row or above (as much as {:.3} ms of all {WORKERS} workers: only that can LARP_X_PREP_FIRST pass by); that look began {:.3} ms after the first wait did and was over at {:.3}, {:.3} ms before the second one's end; most of the others: {}",
                self.n,
                ms(self.ns, self.n),
                ms(self.own, self.n),
                ms(self.scan, self.n),
                self.tasks as f64 / self.n as f64,
                ms(rest, self.n),
                ms(self.level, self.n),
                ms(self.level, self.n) / WORKERS,
                ms(self.begun, self.seen),
                ms(self.over, self.seen),
                ms(self.ns, self.n) - ms(self.over, self.seen),
                if most.is_empty() { "none".to_string() } else { most.join("; ") }
            )
        })
    }
}

#[derive(Default)]
struct All {
    ticks: u64,
    jobs: u64,
    front: Fronts,
    of: [Sum; WAITS.len()],
}

#[derive(Default)]
struct Sum {
    n: u64,
    ns: u64,
    woke: u64,
    between: u64,
    beside: u64,
    ahead: u64,
    /// By function: in how many waits, how often on the way, for how long.
    by: HashMap<usize, [u64; 3]>,
    /// By function and row (none: a job of a graph): what ran between them, all threads together.
    during: HashMap<(usize, Option<usize>), u64>,
    /// By function: how often it was the graph's last job, and how long that one ran.
    last: HashMap<usize, [u64; 2]>,
    /// By [`crowd`].
    crowd: [u64; 4],
}

impl All {
    fn add(&mut self, stood: &[Stood], jobs: &[Job]) {
        self.ticks += 1;
        self.jobs += jobs.len() as u64;
        if let Some(f) = front(stood, jobs) {
            self.front.add(f);
        }
        for s in stood {
            let (w, sum) = (way(s, jobs), &mut self.of[s.wait]);
            sum.n += 1;
            sum.ns += (s.to - s.from) as u64;
            sum.woke += w.woke as u64;
            sum.between += w.between as u64;
            sum.beside += w.beside as u64;
            sum.ahead += w.ahead as u64;
            for &(from, to) in &w.gaps {
                // (By their ends: whoever ended before is out at once.)
                for j in &jobs[jobs.partition_point(|j| j.to <= from)..] {
                    let both = j.to.min(to).saturating_sub(j.from.max(from));
                    if both != 0 {
                        *sum.during.entry((j.function, row_of(j.graph))).or_default() += both as u64;
                    }
                }
            }
            for (sum, one) in sum.crowd.iter_mut().zip(crowd(s, jobs)) {
                *sum += one as u64;
            }
            if let Some((function, long)) = w.last {
                let l = sum.last.entry(function).or_default();
                l[0] += 1;
                l[1] += long as u64;
            }
            let mut seen = Vec::new();
            for (function, took) in w.on {
                let b = sum.by.entry(function).or_default();
                b[0] += u64::from(!seen.contains(&function));
                b[1] += 1;
                b[2] += took as u64;
                seen.push(function);
            }
        }
    }

    fn lines(&self) -> Vec<String> {
        let line = |(s, w): (&Sum, &Wait)| {
            let each = |ns: u64| ns as f64 / 1e6 / s.n as f64;
            let mut most: Vec<_> = s.by.iter().collect();
            most.sort_by_key(|(f, b)| (std::cmp::Reverse(b[2]), **f));
            let on: u64 = s.by.values().map(|b| b[2]).sum();
            let most: Vec<_> = most.iter().take(TOLD).map(|(f, b)| format!("+{f:#x} {:.3} ms ({:.1} of them, in {:.0} % of the waits)", each(b[2]), b[1] as f64 / s.n as f64, 100.0 * b[0] as f64 / s.n as f64)).collect();
            let mut last: Vec<_> = s.last.iter().collect();
            last.sort_by_key(|(f, l)| (std::cmp::Reverse(l[0]), **f));
            let last: Vec<_> = last.iter().take(LASTS).map(|(f, l)| format!("+{f:#x} in {:.0} % ({:.3} ms long)", 100.0 * l[0] as f64 / s.n as f64, l[1] as f64 / 1e6 / l[0] as f64)).collect();
            let [one, few, some, many] = s.crowd.map(each);
            let mut ran: Vec<_> = s.during.iter().collect();
            ran.sort_by_key(|(f, ns)| (std::cmp::Reverse(**ns), **f));
            let ran: Vec<_> = ran.iter().take(TOLD).map(|((f, row), ns)| format!("+{f:#x}{} {:.3} ms", row.map(|r| format!(" (row {r})")).unwrap_or_default(), each(**ns))).collect();
            format!(
                "the tick's wait for {}, {} looked at: {:.3} ms, of it {:.3} ms in jobs of that graph, {:.3} ms between them ({:.1} jobs of any kind ran then), {:.3} ms until the main thread went on; its first job began {:.2} ms before: {}; the last job: {}; jobs running anywhere: at most one for {one:.3} ms, two to four {few:.3}, five to nine {some:.3}, ten and more {many:.3}; between them ran, all threads together: {}",
                w.0,
                s.n,
                each(s.ns),
                each(on),
                each(s.between),
                s.beside as f64 / s.between.max(1) as f64,
                each(s.woke),
                each(s.ahead),
                most.join("; "),
                if last.is_empty() { "none".to_string() } else { last.join(", ") },
                if ran.is_empty() { "nothing".to_string() } else { ran.join("; ") }
            )
        };
        self.of.iter().zip(&WAITS).filter(|(s, _)| s.n != 0).map(line).chain(self.front.line()).collect()
    }
}

/// How long each took since the last line, and what they are made of since the start of the game.
pub(super) fn lines() -> Vec<String> {
    if !ON.load(Relaxed) {
        return Vec::new();
    }
    let ticks = WAITED[LAST][0].load(Relaxed);
    let waited: Vec<_> = WAITS.iter().zip(&WAITED).map(|(w, n)| (w.0, n.each_ref().map(|n| n.swap(0, Relaxed)))).collect();
    let chain = chain(&waited, TICKS.each_ref().map(|t| t.swap(0, Relaxed)));
    let said: Vec<_> = waited
        .iter()
        .filter(|(_, n)| n[0] != 0)
        .map(|(name, [n, ns, longest, _])| format!("{name} {:.2} ms (longest {:.1})", *ns as f64 / 1e6 / *n as f64, *longest as f64 / 1e6))
        .collect();
    let now = (!said.is_empty()).then(|| format!("the main thread's waits in the row of its tick, {ticks} ticks ({} looked at had no end): {}", THROWN.load(Relaxed), said.join(", ")));
    now.into_iter().chain(chain).chain(ALL.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(All::lines).unwrap_or_default()).collect()
}

/// The waits in the order in which they come, and what of a tick lies in none of them. (By ticks: a wait that comes in every second one counts half.)
fn chain(waited: &[(&str, [u64; 4])], [ticks, ns]: [u64; 2]) -> Option<String> {
    if ticks == 0 {
        return None;
    }
    let ms = |ns: u64, n: u64| ns as f64 / 1e6 / n as f64;
    let mut row: Vec<_> = waited.iter().enumerate().filter(|(_, (_, n))| n[0] != 0).map(|(at, (name, [n, ns, _, begun]))| (ms(*begun, *n), at, *name, ms(*ns, ticks))).collect();
    row.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let named: f64 = row.iter().filter(|r| r.1 != WITHIN).map(|r| r.3).sum();
    let row: Vec<_> = row.iter().map(|(at, _, name, long)| format!("at {at:.2} {name} {long:.2}")).collect();
    let tick = ms(ns, ticks);
    Some(format!("the main thread's tick as a chain, {ticks} ticks of {tick:.2} ms, from the end of one's last wait to the next one's (ms): {}; in these {named:.2}, in none of them {:.2}", row.join(", "), tick - named))
}

fn call_bytes(call: usize, to: usize) -> [u8; 5] {
    let [a, b, c, d] = ((to as i64 - call as i64 - 5) as i32).to_le_bytes();
    [0xE8, a, b, c, d]
}

/// # Safety
/// The program of our build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    BASE.store(base, Relaxed);
    // SAFETY: by contract.
    if !unsafe { super::handsteps::hooked(base) } {
        return;
    }
    let ours: [usize; WAITS.len()] =
        [waits::<0> as *const () as usize, waits::<1> as *const () as usize, waits::<2> as *const () as usize, waits::<3> as *const () as usize, waits::<4> as *const () as usize, waits::<5> as *const () as usize, waits::<6> as *const () as usize, waits::<7> as *const () as usize, waits::<8> as *const () as usize, waits::<9> as *const () as usize, waits::<10> as *const () as usize, waits::<11> as *const () as usize, waits::<12> as *const () as usize, waits::<13> as *const () as usize, waits::<14> as *const () as usize, waits::<15> as *const () as usize, waits::<16> as *const () as usize, waits::<17> as *const () as usize, waits::<18> as *const () as usize, waits::<19> as *const () as usize, waits::<20> as *const () as usize, waits::<21> as *const () as usize];
    let mut there = 0;
    for ((name, call, to, _), ours) in WAITS.iter().zip(ours) {
        // SAFETY: by contract; the loader compares the bytes first.
        match unsafe { larp_loader::call_site(base + call, &call_bytes(*call, *to), ours) } {
            Ok(()) => there += 1,
            Err(e) => tracing::warn!("the engine: the tick's wait for {name} is not measured: {e}"),
        }
    }
    // SAFETY: by contract; both compare the bytes first, and nothing jumps between the two instructions.
    let all = unsafe {
        larp_loader::callhook::patch_bytes(base + RUNS.0, &RUNS.1, &[0xE8, 0, 0, 0, 0]).map_err(|e| e.to_string()).and_then(|()| {
            larp_loader::call_site(base + RUNS.0, &[0xE8, 0, 0, 0, 0], runs as *const () as usize).map_err(|e| {
                let back = larp_loader::callhook::patch_bytes(base + RUNS.0, &[0xE8, 0, 0, 0, 0], &RUNS.1);
                assert!(back.is_ok(), "the engine's workers are broken and cannot be mended: {e}");
                e.to_string()
            })
        })
    };
    if let Err(e) = all {
        tracing::warn!("the engine: only the jobs of graphs are seen in the tick's waits: {e}");
    }
    let (send, walks) = std::sync::mpsc::sync_channel::<Vec<Stood>>(1);
    let walker = std::thread::Builder::new().name("tick walk".into()).spawn(move || {
        while let Ok(stood) = walks.recv() {
            let jobs = all_kept(base);
            clear();
            ALL.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().add(&stood, &jobs);
            FREE.store(true, Release);
        }
    });
    if walker.is_ok() {
        _ = WALKS.set(send);
    }
    ON.store(there != 0, Relaxed);
    tracing::info!("the engine: {there} of {} waits in the row of the main thread's tick are measured, one tick of {EVERY} job by job (LARP_X_TICK_WAIT)", WAITS.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn job(graph: usize, function: usize, from: usize, to: usize) -> Job {
        Job { graph, function, from, to, of: graph }
    }

    #[test]
    fn a_wait_is_made_of_the_graphs_jobs_the_time_between_and_the_wake_up() {
        // Graph 7: job 1 begins before the wait, 2 behind it after a pause in which two jobs of graph 8 run, 3 beside 2 and shorter.
        let mut jobs = vec![job(7, 1, 50, 200), job(8, 9, 0, 1000), job(8, 9, 190, 260), job(7, 2, 250, 700), job(7, 3, 260, 500), job(7, 4, 800, 5000)];
        jobs.sort_by_key(|j| j.to);
        let stood = Stood { wait: 4, graph: 7, from: 100, to: 720 };
        assert_eq!(way(&stood, &jobs), Way { on: vec![(2, 450), (1, 100)], woke: 20, between: 50, beside: 100, ahead: 50, gaps: vec![(200, 250)], last: Some((2, 450)) });
        // Nothing of the graph's lies in it (it is over at once): all of it is nobody's.
        assert_eq!(way(&Stood { from: 740, to: 745, ..stood }, &jobs), Way { on: vec![], woke: 5, between: 0, beside: 0, ahead: 690, gaps: vec![], last: Some((2, 450)) });
        assert_eq!(way(&Stood { graph: 1, ..stood }, &jobs), Way { on: vec![], woke: 0, between: 620, beside: 1860, ahead: 0, gaps: vec![(100, 720)], last: None });
        // Every nanosecond of a wait is somebody's.
        for (from, to) in [(0, 60), (100, 720), (210, 240), (300, 480), (650, 900), (5, 6000)] {
            let w = way(&Stood { wait: 0, graph: 7, from, to }, &jobs);
            assert_eq!(w.on.iter().map(|o| o.1).sum::<usize>() + w.woke + w.between, to - from, "{from} {to} {w:?}");
        }
        let mut all = All::default();
        assert!(all.lines().is_empty());
        all.add(&[stood], &jobs);
        all.add(&[Stood { from: 100, to: 100, ..stood }], &jobs);
        let said = all.lines();
        assert!(said[0].ends_with("between them ran, all threads together: +0x9 0.000 ms"), "{said:?}");
        assert!(said.len() == 1 && said[0].contains("for the camera graph's phase, 2 looked at") && said[0].contains("(0.5 of them, in 50 % of the waits)"), "{said:?}");
    }

    #[test]
    fn a_wait_says_how_many_ran_and_which_job_was_its_last() {
        let mut jobs: Vec<Job> = (0..12).map(|n| job(8, 9, 300, 400 + n)).collect();
        jobs.extend([job(7, 1, 50, 200), job(7, 2, 150, 260), job(7, 3, 390, 480), job(7, 4, 0, 5000)]);
        jobs.sort_by_key(|j| j.to);
        // Job 4 runs through all of it, 1 and 2 beside it until 200 and 260, from 300 to 400 twelve more, which end one behind the other.
        let stood = Stood { wait: 11, graph: 7, from: 100, to: 500 };
        let long = crowd(&stood, &jobs);
        assert_eq!(long.iter().sum::<usize>(), 400);
        assert_eq!(long, [40 + 20, 160 + 2 + 69, 5, 100 + 4]);
        assert_eq!(crowd(&Stood { from: 6000, to: 6100, ..stood }, &jobs), [100, 0, 0, 0]);
        assert_eq!(crowd(&Stood { from: 100, to: 100, ..stood }, &jobs), [0; 4]);
        assert_eq!(way(&stood, &jobs).last, Some((3, 90)));
        let mut all = All::default();
        all.add(&[stood, stood], &jobs);
        let said = &all.lines()[0];
        assert!(said.contains("for the third graph's end, 2 looked at") && said.contains("; the last job: +0x3 in 100 % (0.000 ms long); jobs running anywhere: at most one for 0.000 ms, two to four 0.000,"), "{said}");
        // Nothing of the graph's ran while somebody looked.
        let mut all = All::default();
        all.add(&[Stood { graph: 1, ..stood }], &jobs);
        assert!(all.lines()[0].contains("; the last job: none; jobs running anywhere:"));
    }

    #[test]
    fn what_runs_others_is_told_by_what_it_runs_and_its_row() {
        const BASE: usize = 0x10_0000;
        let (mut node, mut lot) = ([0usize; 32], [0usize; 16]);
        node[TASKS_OWN / 8] = 0x111;
        node[CARRIED / 8] = lot.as_ptr() as usize;
        lot[0x30 / 8] = 0x222;
        lot[0x50 / 8] = 0x333;
        let (at, _alive) = (node.as_ptr() as usize, std::hint::black_box(&lot));
        // SAFETY: both are as the engine has them, and stay.
        let is = |function: usize| unsafe { named(BASE, at, function) };
        assert_eq!([BASE + TASK, BASE + 0x257_0310, BASE + 0x257_05C0, BASE + 0x53B_0D60].map(is), [0x111, 0x222, 0x333, BASE + 0x53B_0D60]);
        assert_eq!([0, 4, 7].map(|r| row_of(from_row(r))), [Some(0), Some(4), Some(7)]);
        assert_eq!([0, 7, 0x2B3_E391_0000].map(row_of), [None; 3]);
        let stood = Stood { wait: 3, graph: 7, from: 0, to: 2_000_000 };
        let mut all = All::default();
        all.add(&[stood], &[job(from_row(4), 0x333, 0, 1_000_000), job(8, 0x333, 0, 1_500_000), job(7, 1, 1_600_000, 2_000_000)]);
        assert!(all.lines()[0].ends_with("between them ran, all threads together: +0x333 1.500 ms; +0x333 (row 4) 1.000 ms"), "{:?}", all.lines());
    }

    #[test]
    fn the_preparation_is_told_by_whose_work_ran_in_it() {
        assert_eq!(PREPARED.map(|w| WAITS[w].3), [0x98F_6A00, 0x93F_35D8]);
        let ms = 1_000_000;
        let stood = [Stood { wait: 18, graph: 7, from: 10 * ms, to: 11 * ms }, Stood { wait: 19, graph: 8, from: 11 * ms, to: 13 * ms }];
        let part = |of, from, to| Job { graph: from_row(5), function: 0x55, from, to, of };
        let mut jobs = vec![
            // Over before, begun after: neither counts.
            job(7, 1, 9 * ms, 10 * ms),
            job(8, 1, 13 * ms, 14 * ms),
            // One job of the first graph (half of it before), a part of a job of the second, one of another graph's, one of nobody's.
            job(7, 2, 9 * ms, 11 * ms),
            part(8, 11 * ms, 13 * ms),
            part(9, 11 * ms, 12 * ms),
            part(0, 12 * ms, 15 * ms),
            // The look: two tasks.
            Job { graph: from_row(4), function: SCAN, from: 10 * ms + ms / 2, to: 11 * ms, of: 0 },
            Job { graph: from_row(4), function: SCAN, from: 11 * ms, to: 12 * ms, of: 0 },
        ];
        jobs.sort_by_key(|j| j.to);
        let f = front(&stood, &jobs).unwrap();
        assert_eq!((f.ns, f.own, f.scan, f.tasks, f.begun, f.over), (3 * ms, 3 * ms, ms + ms / 2, 2, ms / 2, 2 * ms));
        assert_eq!((f.rest, f.level), (vec![(0x55, ms), (0x55, ms)], 2 * ms));
        // What stands in a lower row is behind the graph's jobs already.
        let low = [Job { graph: from_row(4), function: 0x66, from: 11 * ms, to: 12 * ms, of: 0 }, job(9, 0x77, 12 * ms, 13 * ms)];
        let f = front(&stood, &low).unwrap();
        assert_eq!((f.rest.len(), f.level, f.tasks, f.begun, f.over), (2, ms, 0, 0, 0));
        // Without both waits there is nothing to tell.
        assert!(front(&stood[..1], &jobs).is_none() && front(&[], &jobs).is_none());
        let mut all = All::default();
        all.add(&stood, &jobs);
        // (A tick without that look: its times are those of the ticks that had one.)
        all.add(&stood, &[]);
        let said = all.lines();
        let last = said.last().unwrap();
        assert!(said.len() == 3 && last.contains("both waits as one, 2 looked at: 3.000 ms") && last.contains("1.500 ms for its two graphs") && last.contains("0.750 ms for the look at what can be seen (1.0 tasks), 1.000 ms for others, 1.000 of it in the usual row or above (as much as 0.077 ms of all 13 workers"), "{last}");
        assert!(last.contains("began 0.500 ms after the first wait did and was over at 2.000, 1.000 ms before") && last.ends_with("most of the others: +0x55 1.000 ms"), "{last}");
    }

    #[test]
    fn a_part_is_told_by_the_graph_of_its_job() {
        const BASE: usize = 0x10_0000;
        let (mut node, mut whole) = ([0usize; 32], [0usize; 32]);
        whole[PART_OF / 8] = 0x777;
        node[CARRIED / 8] = whole.as_ptr() as usize;
        let (at, _alive) = (node.as_ptr() as usize, std::hint::black_box(&whole));
        // SAFETY: both are as the engine has them, and stay.
        assert_eq!([BASE + PART, BASE + CARRIERS[1].0, BASE + TASK].map(|function| unsafe { part_of(BASE, at, function) }), [0x777, 0, 0]);
    }

    #[test]
    fn the_waits_are_told_in_the_order_they_come() {
        assert!(chain(&[("a", [1, 1, 1, 1])], [0, 0]).is_none());
        let mut waited: Vec<(&str, [u64; 4])> = WAITS.iter().map(|w| (w.0, [0; 4])).collect();
        waited[1].1 = [10, 20_000_000, 3_000_000, 40_000_000];
        // (It comes in half of the ticks.)
        waited[0].1 = [5, 5_000_000, 1_000_000, 5_000_000];
        waited[WITHIN].1 = [10, 10_000_000, 1_000_000, 50_000_000];
        let said = chain(&waited, [10, 150_000_000]).unwrap();
        assert!(said.contains("10 ticks of 15.00 ms") && said.ends_with("(ms): at 1.00 the second graph's first phase 0.50, at 4.00 the world 2.00, at 5.00 the world's second graph 1.00; in these 2.50, in none of them 12.50"), "{said}");
        assert_eq!((WAITS[WITHIN].0, WAITS[1].0, WAITS[LAST].0), ("the world's second graph", "the world", "the camera graph"));
    }

    #[test]
    fn the_calls_are_the_ones_of_the_title() {
        // (As they stand in the program, read there.)
        assert_eq!(call_bytes(WAITS[4].1, WAITS[4].2), [0xE8, 0x45, 0, 0, 0]);
        assert_eq!(call_bytes(WAITS[0].1, WAITS[0].2), [0xE8, 0x10, 0, 0, 0]);
        assert_eq!(call_bytes(WAITS[1].1, WAITS[1].2), [0xE8, 0x22, 0, 0, 0]);
        assert_eq!(call_bytes(WAITS[LAST].1, WAITS[LAST].2), [0xE8, 0x13, 0, 0, 0]);
        assert_eq!(WAITS[5..LAST].iter().map(|w| call_bytes(w.1, w.2)).collect::<Vec<_>>(), [[0xE8, 0x3D, 0x44, 0xE4, 0x02], [0xE8, 0x1C, 0x44, 0xE4, 0x02], [0xE8, 0x11, 0xE7, 0xEB, 0x04], [0xE8, 0x1B, 0x7E, 0x6B, 0x02], [0xE8, 0x13, 0x3E, 0xA2, 0x04], [0xE8, 0x92, 0x76, 0x63, 0x04], [0xE8, 0xC3, 0x9C, 0xA8, 0x04], [0xE8, 0x99, 0x6D, 0x75, 0xFE], [0xE8, 0x93, 0x19, 0x3C, 0x03], [0xE8, 0xD7, 0x3D, 0xA2, 0x04], [0xE8, 0x9D, 0xD1, 0xA1, 0x04], [0xE8, 0x44, 0x44, 0x3A, 0x00], [0xE8, 0x4D, 0xB3, 0x35, 0xFD], [0xE8, 0xA3, 0x2E, 0x8E, 0x04], [0xE8, 0xA6, 0x35, 0x9D, 0x04], [0xE8, 0xC8, 0x15, 0x30, 0x01]]);
    }

    #[test]
    fn a_tick_is_looked_at_and_the_ones_between_are_only_timed() {
        assert!(!looks() && lines().is_empty());
        kept(7, 1, 2, 3);
        assert_eq!(NEXT.load(Relaxed), 0, "nobody looks");
        let (send, walks) = std::sync::mpsc::sync_channel(1);
        WALKS.set(send).unwrap();
        ON.store(true, Relaxed);
        let stood = |wait, from| Stood { wait, graph: 7, from, to: from + 1_000_000 };
        for tick in 1..=EVERY + 1 {
            assert_eq!(looks(), tick == EVERY + 1);
            over(stood(4, 1));
            // More than there is room for, from many threads: those are left out.
            std::thread::scope(|s| (0..8).for_each(|_| _ = s.spawn(|| (0..2000).for_each(|n| kept(7, 0x500, n + 1, n + 500_000)))));
            over(stood(LAST, 2_000_000));
        }
        assert!(!looks() && !FREE.load(Relaxed));
        assert_eq!(walks.try_recv().unwrap(), [stood(4, 1), stood(LAST, 2_000_000)]);
        assert_eq!(all_kept(0x400).len(), ROOM);
        assert_eq!(all_kept(0x400)[0].function, 0x100);
        // While the walk is not through nothing is written over.
        for _ in 0..2 * EVERY {
            over(stood(LAST, 1));
        }
        assert!(!looks());
        ON.store(false, Relaxed);
        let [times, ns, longest, _] = WAITED[LAST].each_ref().map(|n| n.swap(0, Relaxed));
        assert_eq!((times, ns, longest), (u64::from(3 * EVERY + 1), u64::from(3 * EVERY + 1) * 1_000_000, 1_000_000));
    }
}
