//! Where the processor's time of a frame goes, measured while somebody plays: `LARP_X_RECPROF=1`. (`clock`: without the second of the two.)
//!
//! Two clocks. First, every recording job says how long it took and how much of that its thread really worked (Windows counts the cycles a thread
//! was on a processor); the difference it stood, waiting for somebody. When it was queued and taken is known too, so the log can say how long jobs lay
//! ready with no thread free. The same for the render thread between the last job and the next frame's first, and for the title's main thread.
//!
//! Second, some 200 times a second one of these threads is stopped for some microseconds to see where it is: in the title, in this library, in the
//! driver, in Windows. Only a recording thread that is in a job is stopped, and only while the world is drawn. If it is neither in the title nor in this
//! library, the top of its stack is copied; who of ours or the title's called is worked out from the copy, when the thread runs again. So nothing is
//! looked up while it stands: whatever lock it may hold, nobody here needs it.
//!
//! The threads themselves only write down moments; all the sums are made on the thread that looks. Every minute the file `recprof.txt` beside the log is
//! written anew, every five minutes the log gets three lines. A script puts names to this library's places. If anything goes wrong,
//! or stopping a thread turns out to be dear, it switches itself off.
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering::*, fence};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext, IMAGE_RUNTIME_FUNCTION_ENTRY, ReadProcessMemory, RtlLookupFunctionEntry,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW, GetProcAddress,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, GetCurrentThreadStackLimits, OpenThread, ResumeThread, SetThreadPriority, SuspendThread, THREAD_GET_CONTEXT,
    THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_TIME_CRITICAL, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};
use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;

/// A frame with so many draws is a busy one, and one with fewer than so many is not of the world.
const BUSY: u64 = 8_000;
const WORLD: u64 = 1_000;
/// Between two looks (milliseconds): a different time each, so that they do not fall into step with the frames.
const BETWEEN: (u64, u64) = (3, 6);
/// How often the file is written, and how often the log hears of it.
const WRITTEN: Duration = Duration::from_secs(60);
const SAID: Duration = Duration::from_secs(300);
/// So many places are told of, and so many are kept count of.
const TOLD: usize = 40;
const KEPT: usize = 60_000;
/// Of a stack at the most so many words are copied.
const COPIED: usize = 1_536;
/// It ends if a thread stands for longer than this on average (microseconds).
const DEAR: f64 = 60.0;

/// The threads that are known: the render thread, the title's main one, and those that record.
const THREADS: usize = 18;
const RENDER: usize = 0;
const MAIN: usize = 1;
const RECORDS: usize = 2;

static ON: AtomicBool = AtomicBool::new(false);
/// Whether threads are looked at at all (`LARP_X_RECPROF=clock`: only the clocks).
static LOOKS: AtomicBool = AtomicBool::new(false);
static SINCE: OnceLock<Instant> = OnceLock::new();

struct Known {
    id: AtomicU32,
    /// Its stack.
    low: AtomicUsize,
    high: AtomicUsize,
    /// The kind of job it records, and one more (nought: none).
    doing: AtomicU32,
}

static KNOWN: [Known; THREADS] = [const { Known { id: AtomicU32::new(0), low: AtomicUsize::new(0), high: AtomicUsize::new(0), doing: AtomicU32::new(0) } }; THREADS];
static RECORDING: AtomicUsize = AtomicUsize::new(0);
/// The render thread, open to ask how much it has worked.
static RENDER_THREAD: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static ME: Cell<usize> = const { Cell::new(usize::MAX) };
    /// When the job this thread is about to record was queued and taken.
    static TOOK: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// When each job was queued, by its address.
static QUEUED: [(AtomicUsize, AtomicU64); 512] = [const { (AtomicUsize::new(0), AtomicU64::new(0)) }; 512];
/// The jobs of this frame that are queued and not done.
static OPEN: AtomicI32 = AtomicI32::new(0);

/// A job as it was recorded (nanoseconds since the start; cycles).
struct Done {
    /// Its number and one more, written last.
    number: AtomicU64,
    frame: AtomicU64,
    kind: AtomicU32,
    times: [AtomicU64; 4],
    worked: AtomicU64,
}

const DONES: usize = 4_096;
static DONE: [Done; DONES] =
    [const { Done { number: AtomicU64::new(0), frame: AtomicU64::new(0), kind: AtomicU32::new(0), times: [const { AtomicU64::new(0) }; 4], worked: AtomicU64::new(0) } }; DONES];
static ALL_DONE: AtomicU64 = AtomicU64::new(0);

/// A frame: when its first job was queued, what the render thread had worked by then and by the time the last job was done, and its draws.
struct Frame {
    began: AtomicU64,
    worked: AtomicU64,
    alone: AtomicU64,
    draws: AtomicU64,
    /// What took turns in it, two bits for each of [`TURNS`]: 1 as before, 2 the new way, 0 no turns.
    turn: AtomicU64,
}

const FRAMES: usize = 256;
static FRAME: [Frame; FRAMES] = [const { Frame { began: AtomicU64::new(0), worked: AtomicU64::new(0), alone: AtomicU64::new(0), draws: AtomicU64::new(0), turn: AtomicU64::new(0) } }; FRAMES];
static AT: AtomicU64 = AtomicU64::new(0);

/// The draws of the last whole frame, and all of them so far.
static DRAWS: AtomicU64 = AtomicU64::new(0);
static DRAWN: AtomicU64 = AtomicU64::new(0);

/// The main thread's ticks: when the last one was and what it had worked; ticks, time and cycles of calm and busy frames.
static TICK: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static TICKS: [[AtomicU64; 3]; 2] = [const { [const { AtomicU64::new(0) }; 3] }; 2];

/// The game ends: the last file is to be written, and it is.
static ENDS: AtomicU32 = AtomicU32::new(0);

fn now() -> u64 {
    SINCE.get().map_or(0, |since| since.elapsed().as_nanos() as u64)
}

/// What the calling thread has worked so far, in cycles.
fn worked() -> u64 {
    // SAFETY: the calling thread's own.
    worked_by(unsafe { GetCurrentThread() })
}

fn worked_by(thread: HANDLE) -> u64 {
    let mut cycles = 0;
    // SAFETY: a question about an open thread; writes our own number.
    unsafe { QueryThreadCycleTime(thread, &mut cycles) };
    cycles
}

/// The calling thread's place among the known ones; `as_what`: what it is if it is new.
fn me(as_what: usize) -> Option<usize> {
    let known = ME.get();
    if known != usize::MAX {
        return (known < THREADS).then_some(known);
    }
    let place = if as_what == RECORDS { RECORDS + RECORDING.fetch_add(1, Relaxed) } else { as_what };
    ME.set(place);
    let k = KNOWN.get(place)?;
    let (mut low, mut high) = (0, 0);
    // SAFETY: plain questions of the calling thread about itself.
    let id = unsafe {
        GetCurrentThreadStackLimits(&mut low, &mut high);
        GetCurrentThreadId()
    };
    k.low.store(low, Relaxed);
    k.high.store(high, Relaxed);
    k.id.store(id, Release);
    Some(place)
}

fn slot(job: usize) -> &'static (AtomicUsize, AtomicU64) {
    &QUEUED[(job >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55]
}

/// The render thread is about to queue a job, the frame's `index`th.
pub(super) fn queued(job: usize, index: u32) {
    if !ON.load(Relaxed) {
        return;
    }
    let at = now();
    if index == 0 {
        me(RENDER);
        let n = AT.load(Relaxed) + 1;
        let f = &FRAME[n as usize % FRAMES];
        f.began.store(at, Relaxed);
        f.worked.store(worked(), Relaxed);
        f.alone.store(0, Relaxed);
        f.draws.store(0, Relaxed);
        OPEN.store(0, Relaxed);
        AT.store(n, Release);
    }
    let q = slot(job);
    q.0.store(job, Relaxed);
    q.1.store(at, Relaxed);
    OPEN.fetch_add(1, Relaxed);
}

/// The calling thread takes this job out of the ring, which it has locked.
pub(super) fn takes(job: usize) {
    if ON.load(Relaxed) {
        let (q, at) = (slot(job), now());
        // (Two jobs may share a place there: then nobody knows when the first of them was queued.)
        TOOK.set((if q.0.load(Relaxed) == job { q.1.load(Relaxed) } else { 0 }, at));
    }
}

/// The calling thread records a job out of the ring, by `f`.
pub(super) fn job<T>(kind: usize, f: impl FnOnce() -> T) -> T {
    if !ON.load(Relaxed) {
        return f();
    }
    let (Some(me), (queued, taken)) = (me(RECORDS), TOOK.take()) else { return f() };
    let doing = &KNOWN[me].doing;
    doing.store(kind as u32 + 1, Relaxed);
    let (before, began) = (worked(), now());
    let answer = f();
    let (ended, after) = (now(), worked());
    doing.store(0, Relaxed);
    let frame = AT.load(Acquire);
    if OPEN.fetch_sub(1, AcqRel) == 1 {
        // The last one, or the render thread is slow to queue the next, and then this is said again.
        let render = RENDER_THREAD.load(Relaxed);
        if render != 0 {
            FRAME[frame as usize % FRAMES].alone.store(worked_by(render as HANDLE), Relaxed);
        }
    }
    let n = ALL_DONE.fetch_add(1, Relaxed);
    let d = &DONE[n as usize % DONES];
    d.number.store(0, Relaxed);
    fence(Release);
    d.frame.store(frame, Relaxed);
    d.kind.store(kind as u32, Relaxed);
    let taken = if taken == 0 { began } else { taken };
    for (to, at) in d.times.iter().zip([if queued == 0 { taken } else { queued }, taken, began, ended]) {
        to.store(at, Relaxed);
    }
    d.worked.store(after.saturating_sub(before), Relaxed);
    d.number.store(n + 1, Release);
    answer
}

/// A frame is over; `draws`: all since the start.
pub(crate) fn frame(draws: u64) {
    if ON.load(Relaxed) {
        let of_it = draws.saturating_sub(DRAWN.swap(draws, Relaxed));
        DRAWS.store(of_it, Relaxed);
        let f = &FRAME[AT.load(Relaxed) as usize % FRAMES];
        f.draws.store(of_it, Relaxed);
        let turns = [crate::render::sides::takes_turns("once"), super::order::turn(), super::threads::turn()];
        f.turn.store(turns.iter().rev().fold(0, |word, turn| word << 2 | turn.map_or(0, |new| 1 + u64::from(new))), Relaxed);
    }
}

/// The title's main thread begins a tick.
pub(crate) fn tick() {
    if !ON.load(Relaxed) {
        return;
    }
    me(MAIN);
    let (at, cycles) = (now(), worked());
    let (last, before) = (TICK[0].swap(at, Relaxed), TICK[1].swap(cycles, Relaxed));
    if let Some(busy) = class(DRAWS.load(Relaxed)).filter(|_| last != 0 && at.saturating_sub(last) < 1_000_000_000) {
        for (sum, n) in TICKS[busy].iter().zip([1, at.saturating_sub(last), cycles.saturating_sub(before)]) {
            sum.fetch_add(n, Relaxed);
        }
    }
}

/// The game is about to end: the last file is written now. (No longer than a moment is waited for that.)
pub(crate) fn ends() {
    if ON.load(Relaxed) && ENDS.swap(1, AcqRel) == 0 {
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(5));
            if ENDS.load(Acquire) == 2 {
                break;
            }
        }
    }
}

/// Nobody is stopped any more: somebody else is about to stop every thread, this one's too.
pub(crate) fn looks_no_more() {
    LOOKS.store(false, SeqCst);
}

/// 1: a busy frame, 0: a calm one, none: not of the world.
fn class(draws: u64) -> Option<usize> {
    (draws >= WORLD).then_some(usize::from(draws >= BUSY))
}

// ---- What is made of it --------------------------------------------------------------------------------------------------------------------------

/// A job in milliseconds since its frame's first was queued.
#[derive(Clone, Copy, Debug, Default)]
struct Job {
    kind: u32,
    queued: f64,
    taken: f64,
    began: f64,
    ended: f64,
    worked: f64,
}

/// Sums over frames, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sums {
    frames: f64,
    jobs: f64,
    /// Until the last job was done.
    done: f64,
    /// All jobs together: from beginning to end, and what of that was work.
    took: f64,
    worked: f64,
    /// How long jobs lay ready, all together; and for how long at least one did while every thread was in a job, and while one was free.
    lay: f64,
    short: f64,
    slow: f64,
    /// Until all would be done with so many threads, if a job took as long as it did ([`WITH`]).
    with: [f64; WITH.len()],
    /// From the last job to the next frame's first, and what the render thread worked in that time and in the whole frame.
    rest: f64,
    alone: f64,
    render: f64,
    whole: f64,
}

/// What takes turns with the way it was before, as far as recording is concerned, and what its new way is called.
const TURNS: [(&str, &str); 3] =
    [("looking up once", "once"), ("the wider order of the jobs (LARP_X_ORDER_WIDE)", "wide"), ("a seventh and eighth thread (LARP_X_RECORDERS_TURNS=last)", "more")];

/// Nought: as many as there are, to see how good the reckoning is.
const WITH: [usize; 4] = [0, 6, 7, 8];

impl Sums {
    fn fields(&mut self) -> [&mut f64; 12] {
        let Sums { frames, jobs, done, took, worked, lay, short, slow, rest, alone, render, whole, with: _ } = self;
        [frames, jobs, done, took, worked, lay, short, slow, rest, alone, render, whole]
    }

    fn add(&mut self, o: &Sums) {
        let mut o = *o;
        self.fields().into_iter().zip(o.fields()).for_each(|(to, n)| *to += *n);
        self.with.iter_mut().zip(o.with).for_each(|(to, n)| *to += n);
    }

    /// One frame's jobs on `threads` threads.
    fn of(jobs: &[Job], threads: usize) -> Sums {
        let mut s = Sums { frames: 1.0, jobs: jobs.len() as f64, ..Sums::default() };
        // What changes when: how many wait, how many threads are in a job.
        let mut steps = Vec::with_capacity(jobs.len() * 3);
        for j in jobs {
            s.done = s.done.max(j.ended);
            s.took += (j.ended - j.began).max(0.0);
            s.worked += j.worked.min((j.ended - j.began).max(0.0));
            s.lay += (j.taken - j.queued).max(0.0);
            steps.extend([(j.queued, 1i32, 0i32), (j.taken.max(j.queued), -1, 1), (j.ended, 0, -1)]);
        }
        steps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut waits, mut busy) = (0, 0);
        for pair in steps.windows(2) {
            waits += pair[0].1;
            busy += pair[0].2;
            if waits > 0 {
                *(if busy as usize >= threads { &mut s.short } else { &mut s.slow }) += pair[1].0 - pair[0].0;
            }
        }
        s.with = WITH.map(|n| with(jobs, if n == 0 { threads } else { n }));
        s
    }
}

/// When the last of these jobs (in the order they were taken in) would be done by so many threads, if each took as long as it did.
fn with(jobs: &[Job], threads: usize) -> f64 {
    let mut free = [0.0f64; 16];
    let free = &mut free[..threads.clamp(1, 16)];
    for j in jobs {
        let next = free.iter_mut().min_by(|a, b| a.total_cmp(b)).expect("one at least");
        *next = next.max(j.queued) + (j.ended - j.began).max(0.0);
    }
    free.iter().copied().fold(0.0, f64::max)
}

/// Of one kind of job: how many, how long, how much work, how long they lay ready.
type Kinds = HashMap<u32, [[f64; 4]; 2]>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Group {
    Title,
    Ours,
    Driver,
    Direct3D,
    /// In a call of the system, where a thread that waits is; and elsewhere in Windows' libraries.
    Asleep,
    Windows,
    Rest,
}

const GROUPS: [(Group, &str); 7] = [
    (Group::Title, "title"),
    (Group::Ours, "our library"),
    (Group::Driver, "driver"),
    (Group::Direct3D, "Direct3D"),
    (Group::Asleep, "Windows, in a system call"),
    (Group::Windows, "Windows, at work"),
    (Group::Rest, "rest"),
];

fn group_of(library: &str) -> Group {
    let name = library.to_ascii_lowercase();
    let begins = |with: &[&str]| with.iter().any(|w| name.starts_with(w));
    if begins(&["nvwgf", "nvlddmkm", "nvapi", "nvcuda", "nvgpucomp", "nvrtum", "nvppe", "amdxx", "amdxc", "igd12"]) {
        Group::Driver
    } else if begins(&["d3d12", "dxgi", "d3d11", "dxcore"]) {
        Group::Direct3D
    } else if begins(&["ntdll", "kernel", "win32u", "ucrtbase", "vcruntime", "msvcp", "user32", "gdi32", "combase", "sechost", "rpcrt4", "advapi32", "bcrypt", "msvcrt"]) {
        Group::Windows
    } else {
        Group::Rest
    }
}

struct Module {
    begins: u64,
    ends: u64,
    name: String,
    group: Group,
}

/// Where a thread was: its library and the function in it (or the 4 KiB), and who of the title or ours called, if it was in neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Place {
    group: Group,
    module: u16,
    at: u32,
    by: Option<(u16, u32)>,
}

/// How often in calm frames and in busy ones.
type Counts<K> = HashMap<K, [u32; 2]>;

/// The looks at a library neither the title's nor ours, by who called: whose time it is by group and caller. (The table of places tells only the dearest
/// functions, and a driver has thousands that are asked for a little each.)
fn by_caller(places: &Counts<Place>) -> Vec<((Group, Option<(u16, u32)>), [u32; 2])> {
    let mut sums: Counts<(Group, Option<(u16, u32)>)> = HashMap::new();
    for (p, n) in places.iter().filter(|(p, _)| !matches!(p.group, Group::Title | Group::Ours)) {
        let sum = sums.entry((p.group, p.by)).or_default();
        (sum[0], sum[1]) = (sum[0] + n[0], sum[1] + n[1]);
    }
    let mut sums: Vec<_> = sums.into_iter().collect();
    sums.sort_by_key(|(who, n)| (std::cmp::Reverse(n[0] + n[1]), *who));
    sums
}

fn count<K: std::hash::Hash + Eq>(of: &mut Counts<K>, what: K, busy: usize) {
    if of.len() < KEPT || of.contains_key(&what) {
        of.entry(what).or_default()[busy] += 1;
    }
}

/// `GetThreadContext` wants a context at 16 bytes.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

type WithinLimits = unsafe extern "system" fn(
    u32,
    u64,
    u64,
    *const IMAGE_RUNTIME_FUNCTION_ENTRY,
    *mut CONTEXT,
    *mut u8,
    *mut *mut c_void,
    *mut u64,
    *mut c_void,
    *const u64,
    *const u64,
    *mut *mut c_void,
    u32,
) -> i32;

/// The unwinder that is told where the stack ends, if this Windows has it: without it nobody's caller is looked for.
fn within_limits() -> Option<WithinLimits> {
    // SAFETY: a library that is always there; the function has this signature.
    unsafe {
        let it = GetProcAddress(GetModuleHandleW(windows_sys::core::w!("ntdll.dll")), c"RtlVirtualUnwind2".as_ptr().cast())?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, WithinLimits>(it))
    }
}

/// What lies between `low` and `end` of a stack was copied to `copy`: whatever points into the one points into the other from here on.
fn aimed(words: &mut [u64], low: u64, copy: u64) {
    let end = low + words.len() as u64 * 8;
    words.iter_mut().filter(|w| (low..end).contains(*w)).for_each(|w| *w = *w - low + copy);
}

/// The function an address lies in, or the 4 KiB if nobody knows; and where its image begins.
fn function(pc: u64) -> (u64, Option<u64>) {
    let mut image = 0;
    // SAFETY: looks up the entry of the function table that covers the address; what is found stays with its image.
    unsafe {
        let entry = RtlLookupFunctionEntry(pc, &mut image, std::ptr::null_mut());
        if entry.is_null() { (pc & !0xFFF, None) } else { (image + u64::from((*entry).BeginAddress), Some(image)) }
    }
}

struct Looker {
    names: &'static [(u32, &'static str)],
    threads: [HANDLE; THREADS],
    modules: Vec<Module>,
    stack: Box<[u64; COPIED]>,
    unwinds: Option<WithinLimits>,
    dice: u64,
    /// Cycles in a millisecond.
    rate: f64,
    /// Jobs read so far, and those of the frame that is not whole yet.
    read: u64,
    lost: u64,
    pending: Vec<(u64, Job)>,
    all: [Sums; 2],
    part: [Sums; 2],
    /// While what is recorded is looked up in two ways by turns: as before, and the new way. And the draws of those frames.
    turns: [[[Sums; 2]; 2]; TURNS.len()],
    drawn: [[[f64; 2]; 2]; TURNS.len()],
    kinds: Kinds,
    /// Looks at the recording threads: where, in which kind of job, and at which 16 bytes of this library; those that found one without a job.
    places: Counts<Place>,
    part_groups: Counts<Group>,
    by_kind: Counts<(u32, Group)>,
    /// The same by function, whoever called it.
    in_kind: Counts<(u32, Place)>,
    fine: Counts<u32>,
    idle: [u32; 2],
    /// The render thread's while no job was queued or recorded, and the main thread's.
    others: [Counts<Place>; 2],
    /// Threads stopped, for how long all together and at the most (microseconds).
    stops: (u64, f64, f64),
    said: Vec<String>,
}

// SAFETY: open handles, good on every thread.
unsafe impl Send for Looker {}

impl Looker {
    fn new(base: usize, names: &'static [(u32, &'static str)]) -> Looker {
        let mut l = Looker {
            names,
            threads: [std::ptr::null_mut(); THREADS],
            modules: Vec::new(),
            stack: Box::new([0; COPIED]),
            unwinds: within_limits(),
            dice: 0x9E37_79B9_7F4A_7C15,
            rate: 1.0,
            read: 0,
            lost: 0,
            pending: Vec::new(),
            all: Default::default(),
            part: Default::default(),
            turns: Default::default(),
            drawn: Default::default(),
            kinds: HashMap::new(),
            places: HashMap::new(),
            part_groups: HashMap::new(),
            by_kind: HashMap::new(),
            in_kind: HashMap::new(),
            fine: HashMap::new(),
            idle: [0; 2],
            others: Default::default(),
            stops: (0, 0.0, 0.0),
            said: Vec::new(),
        };
        // The first is nobody's, then the title and this library: what lies in these two is known without asking.
        l.modules.push(Module { begins: 0, ends: 0, name: "?".into(), group: Group::Rest });
        let title = size_of_image(base).unwrap_or(0xC00_0000);
        l.modules.push(Module { begins: base as u64, ends: base as u64 + title, name: "title".into(), group: Group::Title });
        let ours = l.module(worked as *const () as u64);
        if ours != 0 {
            l.modules[ours].group = Group::Ours;
        }
        l
    }

    fn dice(&mut self, below: u64) -> u64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 16) % below
    }

    /// The library an address lies in (nought: none).
    fn module(&mut self, pc: u64) -> usize {
        if let Some(at) = self.modules.iter().position(|m| (m.begins..m.ends).contains(&pc)) {
            return at;
        }
        let mut module = std::ptr::null_mut();
        // SAFETY: looks up the library at the address, without a reference taken; asks for its name into our own room.
        let (found, name) = unsafe {
            let how = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            let found = GetModuleHandleExW(how, pc as *const u16, &mut module) != 0;
            let mut path = [0u16; 260];
            let len = if found { GetModuleFileNameW(module, path.as_mut_ptr(), 260) as usize } else { 0 };
            (found, String::from_utf16_lossy(&path[..len]))
        };
        let Some(size) = size_of_image(module as usize).filter(|_| found && self.modules.len() < 500) else { return 0 };
        let name = name.rsplit('\\').next().unwrap_or("?").to_string();
        self.modules.push(Module { begins: module as u64, ends: module as u64 + size, group: group_of(&name), name });
        self.modules.len() - 1
    }

    /// Whether an address lies in the title or in this library.
    fn near(&self, pc: u64) -> bool {
        self.modules[1..].iter().take(2).any(|m| (m.begins..m.ends).contains(&pc) && m.group != Group::Rest)
    }

    /// Where a thread is, and who called if it is neither in the title nor here. It is stopped for some microseconds.
    fn look(&mut self, which: usize) -> Option<(u64, Option<u64>)> {
        let known = &KNOWN[which];
        let id = known.id.load(Acquire);
        if id == 0 {
            return None;
        }
        if self.threads[which].is_null() {
            // SAFETY: opens a thread of our own process.
            self.threads[which] = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id) };
            if which == RENDER {
                RENDER_THREAD.store(self.threads[which] as usize, Relaxed);
            }
        }
        let thread = self.threads[which];
        if thread.is_null() {
            return None;
        }
        let (lowest, high) = (known.low.load(Relaxed), known.high.load(Relaxed));
        // SAFETY: zeroed is a valid CONTEXT.
        let mut c = Aligned(unsafe { std::mem::zeroed() });
        c.0.ContextFlags = CONTEXT_CONTROL_AMD64 | CONTEXT_INTEGER_AMD64;
        let (mut copied, mut there) = (0, false);
        let before = Instant::now();
        // SAFETY: stops, reads and lets go on a thread that is not this one. Between the two nothing allocates, locks, logs or can panic: three calls of the
        // system, and numbers compared.
        unsafe {
            if SuspendThread(thread) == u32::MAX {
                return None;
            }
            if GetThreadContext(thread, &mut c.0) != 0 {
                there = true;
                let low = c.0.Rsp as usize;
                if !self.near(c.0.Rip) && low >= lowest && low < high && low.is_multiple_of(8) {
                    copied = ((high - low) / 8).min(COPIED);
                    // (By a call of the system: a thread stopped just where its stack grows has a page below it that a plain read of ours would fault
                    // on, and rob of its guard.)
                    let mut got = 0;
                    if ReadProcessMemory(GetCurrentProcess(), low as *const c_void, self.stack.as_mut_ptr().cast(), copied * 8, &mut got) == 0 {
                        copied = 0;
                    }
                }
            }
            ResumeThread(thread);
        }
        let stood = before.elapsed().as_nanos() as f64 / 1000.0;
        self.stops = (self.stops.0 + 1, self.stops.1 + stood, self.stops.2.max(stood));
        there.then(|| (c.0.Rip, self.caller(&mut c, copied)))
    }

    /// Who of the title or this library called, from the copy of the stack.
    fn caller(&mut self, c: &mut Aligned, copied: usize) -> Option<u64> {
        let unwind = self.unwinds.filter(|_| copied > 0)?;
        let (low, copy) = (c.0.Rsp, self.stack.as_ptr() as u64);
        let limits = (copy, copy + copied as u64 * 8);
        aimed(&mut self.stack[..copied], low, copy);
        let c = &mut c.0;
        let mut registers = [c.Rsp, c.Rbp, c.Rbx, c.Rsi, c.Rdi, c.R12, c.R13, c.R14, c.R15];
        let end = low + copied as u64 * 8;
        registers.iter_mut().filter(|r| (low..end).contains(*r)).for_each(|r| *r = *r - low + copy);
        [c.Rsp, c.Rbp, c.Rbx, c.Rsi, c.Rdi, c.R12, c.R13, c.R14, c.R15] = registers;
        for _ in 0..32 {
            if c.Rsp < limits.0 || c.Rsp + 8 > limits.1 || !c.Rsp.is_multiple_of(8) {
                return None;
            }
            let (mut image, pc) = (0, c.Rip);
            // SAFETY: looks up the function table's entry for the address; reads and writes our own copies, within the limits it is told.
            unsafe {
                let entry = RtlLookupFunctionEntry(pc, &mut image, std::ptr::null_mut());
                if entry.is_null() {
                    c.Rip = (c.Rsp as *const u64).read();
                    c.Rsp += 8;
                } else {
                    let (mut data, mut frame, none) = (std::ptr::null_mut(), 0, std::ptr::null_mut());
                    if unwind(0, image, pc, entry, c, std::ptr::null_mut(), &mut data, &mut frame, none, &limits.0, &limits.1, std::ptr::null_mut(), 0) != 0 {
                        return None;
                    }
                }
            }
            if self.near(c.Rip) {
                return Some(c.Rip);
            }
            if c.Rip == 0 {
                return None;
            }
        }
        None
    }

    fn place(&mut self, pc: u64, by: Option<u64>) -> Place {
        let (of, image) = function(pc);
        // (The title's image may be nobody's library for Windows.)
        let title = self.modules[1].begins;
        let module = if image == Some(title) { 1 } else { self.module(pc) };
        let m = &self.modules[module];
        let mut group = m.group;
        // SAFETY: the two bytes before an address a thread is at in a library's code. (`syscall`: it is in the kernel, or just back.)
        if group == Group::Windows && pc > m.begins + 0x1000 && unsafe { ((pc - 2) as *const [u8; 2]).read() } == [0x0F, 0x05] {
            group = Group::Asleep;
        }
        let at = of.wrapping_sub(m.begins) as u32;
        // (A call may be the last thing in a function: what it returns to is behind it.)
        let by = by.map(|by| {
            let module = self.module(by);
            (module as u16, function(by - 1).0.wrapping_sub(self.modules[module].begins) as u32)
        });
        Place { group, module: module as u16, at: if module == 0 { 0 } else { at }, by }
    }

    /// One look, at whoever's turn it is.
    fn one(&mut self) {
        let Some(busy) = class(DRAWS.load(Relaxed)) else { return };
        if self.dice(6) == 0 {
            return self.other(MAIN, busy);
        }
        if OPEN.load(Relaxed) <= 0 {
            return self.other(RENDER, busy);
        }
        let threads = RECORDING.load(Relaxed).min(THREADS - RECORDS);
        if threads == 0 {
            return;
        }
        let which = RECORDS + self.dice(threads as u64) as usize;
        let kind = KNOWN[which].doing.load(Relaxed);
        if kind == 0 {
            self.idle[busy] += 1;
            return;
        }
        let Some((pc, by)) = self.look(which) else { return };
        if KNOWN[which].doing.load(Relaxed) != kind {
            // (It was done with the job just then.)
            return;
        }
        let place = self.place(pc, by);
        count(&mut self.places, place, busy);
        count(&mut self.part_groups, place.group, busy);
        count(&mut self.by_kind, (kind - 1, place.group), busy);
        count(&mut self.in_kind, (kind - 1, Place { by: None, ..place }), busy);
        if place.group == Group::Ours {
            let at = pc.wrapping_sub(self.modules[usize::from(place.module)].begins) as u32 & !0xF;
            count(&mut self.fine, at, busy);
        }
    }

    fn other(&mut self, which: usize, busy: usize) {
        if let Some((pc, by)) = self.look(which)
            && (which == MAIN || OPEN.load(Relaxed) <= 0)
        {
            let place = self.place(pc, by);
            count(&mut self.others[which], place, busy);
        }
    }

    /// Takes over what the threads wrote down; frames that are whole are summed up.
    fn takes_over(&mut self) {
        let all = ALL_DONE.load(Acquire);
        if all - self.read > DONES as u64 / 2 {
            // (Too long asleep: what is overwritten soon is left.)
            self.lost += all - 256 - self.read;
            self.read = all - 256;
            self.pending.clear();
        }
        while self.read < all {
            let d = &DONE[self.read as usize % DONES];
            if d.number.load(Acquire) != self.read + 1 {
                break;
            }
            let ms = |ns: u64| ns as f64 / 1e6;
            let [queued, taken, began, ended] = d.times.each_ref().map(|t| ms(t.load(Relaxed)));
            let job = Job { kind: d.kind.load(Relaxed), queued, taken, began, ended, worked: d.worked.load(Relaxed) as f64 / self.rate };
            let frame = d.frame.load(Relaxed);
            fence(Acquire);
            if d.number.load(Relaxed) == self.read + 1 {
                self.pending.push((frame, job));
            }
            self.read += 1;
        }
        let at = AT.load(Acquire);
        while let Some(&(frame, _)) = self.pending.iter().min_by_key(|(frame, _)| *frame) {
            // (Its last jobs are written down a moment after the next one began.)
            if at < frame + 2 {
                break;
            }
            let mut jobs: Vec<Job> = self.pending.iter().filter(|(f, _)| *f == frame).map(|(_, j)| *j).collect();
            self.pending.retain(|(f, _)| *f != frame);
            if at < frame + FRAMES as u64 / 2 {
                self.whole(frame, &mut jobs);
            }
        }
    }

    fn whole(&mut self, frame: u64, jobs: &mut [Job]) {
        let (f, next) = (&FRAME[frame as usize % FRAMES], &FRAME[(frame + 1) as usize % FRAMES]);
        let (began, ends) = (f.began.load(Relaxed) as f64 / 1e6, next.began.load(Relaxed) as f64 / 1e6);
        let Some(busy) = class(f.draws.load(Relaxed)).filter(|_| (0.0..1000.0).contains(&(ends - began))) else { return };
        for j in jobs.iter_mut() {
            for at in [&mut j.queued, &mut j.taken, &mut j.began, &mut j.ended] {
                *at = (*at - began).max(0.0);
            }
        }
        jobs.sort_by(|a, b| a.taken.total_cmp(&b.taken));
        let mut s = Sums::of(jobs, RECORDING.load(Relaxed).clamp(1, THREADS - RECORDS));
        let [before, alone, after] = [f.worked.load(Relaxed), f.alone.load(Relaxed), next.worked.load(Relaxed)];
        s.whole = ends - began;
        s.rest = (s.whole - s.done).max(0.0);
        s.render = after.saturating_sub(before) as f64 / self.rate;
        s.alone = if alone == 0 { 0.0 } else { (after.saturating_sub(alone) as f64 / self.rate).min(s.rest) };
        self.all[busy].add(&s);
        self.part[busy].add(&s);
        let word = f.turn.load(Relaxed);
        for which in 0..TURNS.len() {
            let Some(way) = (word >> (2 * which) & 3).checked_sub(1) else { continue };
            self.turns[which][way as usize & 1][busy].add(&s);
            self.drawn[which][way as usize & 1][busy] += f.draws.load(Relaxed) as f64;
        }
        for j in jobs.iter() {
            let sums = &mut self.kinds.entry(j.kind).or_default()[busy];
            for (sum, n) in sums.iter_mut().zip([1.0, j.ended - j.began, j.worked.min(j.ended - j.began), j.taken - j.queued]) {
                *sum += n;
            }
        }
    }

    fn name(&self, kind: u32) -> String {
        self.names.iter().find(|(id, _)| *id == kind).map_or_else(|| format!("job {kind}"), |(_, name)| name.to_string())
    }

    fn told(&self, p: &Place) -> String {
        let at = |module: u16, at: u32| format!("{}+{at:#x}", self.modules[usize::from(module)].name);
        let mut s = at(p.module, p.at);
        if p.group == Group::Asleep {
            s += " (system call)";
        }
        if let Some((module, by)) = p.by {
            let _ = write!(s, " < {}", at(module, by));
        }
        s
    }

    /// The three lines for the log, of the frames since the last ones.
    fn lines(&mut self) -> [String; 3] {
        let part = std::mem::take(&mut self.part);
        let groups = std::mem::take(&mut self.part_groups);
        let threads = RECORDING.load(Relaxed).clamp(1, THREADS - RECORDS);
        let of = |f: &dyn Fn(&Sums) -> String| {
            let one = |busy: usize, what: &str| if part[busy].frames > 0.0 { format!("{what}: {}", f(&part[busy])) } else { format!("{what}: none") };
            format!("{}; {}", one(1, "busy frames"), one(0, "calm ones"))
        };
        let jobs = of(&|s| {
            let ms = |n: f64| n / s.frames;
            format!(
                "{:.0} of them, all done after {:.1} ms, jobs {:.1} ms work + {:.1} ms standing, {threads} threads {:.0} % at work, jobs lay ready with no thread free for {:.1} ms (6 threads: {:.1}, 8: {:.1} ms, \
                 reckoned; as it is {:.1})",
                s.frames, ms(s.done), ms(s.worked), ms(s.took - s.worked), 100.0 * s.worked / (threads as f64 * s.done).max(1e-9), ms(s.short), ms(s.with[1]), ms(s.with[3]), ms(s.with[0])
            )
        });
        let sum = |busy: usize| groups.values().map(|n| f64::from(n[busy])).sum::<f64>().max(1.0);
        let shares: Vec<_> = GROUPS.iter().map(|(g, name)| {
            let n = groups.get(g).copied().unwrap_or_default();
            format!("{name} {:.0}/{:.0} %", 100.0 * f64::from(n[1]) / sum(1), 100.0 * f64::from(n[0]) / sum(0))
        }).collect();
        let render = of(&|s| format!("{:.1} ms from the last job to the next frame's first, {:.1} of it work; {:.1} of {:.1} ms work in the whole frame", s.rest / s.frames, s.alone / s.frames, s.render / s.frames, s.whole / s.frames));
        [
            format!("recprof: recording: {jobs}"),
            format!("recprof: where the recording threads are in their jobs (busy/calm frames, {:.0}/{:.0} looks): {}", sum(1), sum(0), shares.join(", ")),
            format!("recprof: the render thread: {render}; the main thread: {}; {} looks so far, a thread stands {:.1} us for one, {:.0} at the most", self.main(), self.stops.0, self.stops.1 / self.stops.0.max(1) as f64, self.stops.2),
        ]
    }

    fn main(&self) -> String {
        let one = |busy: usize| {
            let [n, time, cycles] = TICKS[busy].each_ref().map(|n| n.load(Relaxed) as f64);
            if n == 0.0 { "no ticks".to_string() } else { format!("{:.1} of {:.1} ms work", cycles / self.rate / n, time / 1e6 / n) }
        };
        format!("{} a tick in busy frames, {} in calm ones (all so far)", one(1), one(0))
    }

    /// The whole file, of everything since the start.
    fn text(&self) -> String {
        let threads = RECORDING.load(Relaxed).clamp(1, THREADS - RECORDS);
        let mut t = String::new();
        let ours = self.modules.iter().find(|m| m.group == Group::Ours);
        let _ = writeln!(t, "# where the processor's time goes (LARP_X_RECPROF)");
        let _ = writeln!(t, "library {} stamp {:#x}", ours.map_or("?", |m| &m.name), ours.map_or(0, |m| stamp(m.begins as usize)));
        let _ = writeln!(t, "{:.0} s since the start; {threads} recording threads; {:.0} cycles a millisecond; {} jobs lost", now() as f64 / 1e9, self.rate, self.lost);
        let _ = writeln!(t, "{} looks, a thread stands {:.1} us for one, {:.0} us at the most", self.stops.0, self.stops.1 / self.stops.0.max(1) as f64, self.stops.2);
        let _ = writeln!(t, "\n== frames (milliseconds a frame; busy: {BUSY} draws and more) ==\n{:<62} {:>9} {:>9}", "", "busy", "calm");
        let mut row = |what: &str, f: &dyn Fn(&Sums) -> f64| {
            let n = [1, 0].map(|busy| { let s = &self.all[busy]; if s.frames > 0.0 { f(s) } else { 0.0 } });
            let _ = writeln!(t, "{what:<62} {:>9.2} {:>9.2}", n[0], n[1]);
        };
        row("frames", &|s| s.frames);
        row("jobs a frame", &|s| s.jobs / s.frames);
        row("from the first job queued to the next frame's", &|s| s.whole / s.frames);
        row("until the last job is done", &|s| s.done / s.frames);
        row("all jobs together", &|s| s.took / s.frames);
        row("  of it work", &|s| s.worked / s.frames);
        row("  of it standing", &|s| (s.took - s.worked) / s.frames);
        row("threads at work until all is done, %", &|s| 100.0 * s.worked / (threads as f64 * s.done).max(1e-9));
        row("threads in a job until all is done, %", &|s| 100.0 * s.took / (threads as f64 * s.done).max(1e-9));
        row("jobs lay ready, all together", &|s| s.lay / s.frames);
        row("at least one lay ready and no thread was free, for", &|s| s.short / s.frames);
        row("at least one lay ready though a thread was free, for", &|s| s.slow / s.frames);
        for (k, n) in WITH.iter().enumerate() {
            let what = if *n == 0 { "reckoned: all done with as many threads as there are".into() } else { format!("reckoned: all done with {n} threads") };
            row(&what, &|s| s.with[k] / s.frames);
        }
        row("render thread: work in the whole frame", &|s| s.render / s.frames);
        row("render thread: from the last job to the next frame's first", &|s| s.rest / s.frames);
        row("  of it work", &|s| s.alone / s.frames);
        let _ = writeln!(t, "main thread: {}", self.main());

        for ((turns, drawn), (named, new)) in self.turns.iter().zip(&self.drawn).zip(TURNS).filter(|((turns, _), _)| turns.iter().flatten().any(|s| s.frames > 0.0)) {
            let _ = writeln!(t, "\n== while {named} took turns with the way it was before (milliseconds a frame) ==");
            for (busy, what) in [(1, "busy"), (0, "calm")] {
                for (way, name) in [(0, "as before"), (1, new)] {
                    let (s, n) = (&turns[way][busy], turns[way][busy].frames.max(1.0));
                    let _ = writeln!(
                        t,
                        "{what} {name:<10} {:>6.0} frames, {:>6.0} draws: last job done {:.3}, all jobs' work {:.3}, first job to the next frame's {:.3}",
                        s.frames, drawn[way][busy] / n, s.done / n, s.worked / n, s.whole / n
                    );
                }
            }
        }

        let _ = writeln!(t, "\n== kinds of jobs (a frame; busy | calm) ==\n{:<28} {:>6} {:>7} {:>7} {:>7} | {:>6} {:>7} {:>7} {:>7}", "", "jobs", "work", "stands", "lay", "jobs", "work", "stands", "lay");
        let mut kinds: Vec<_> = self.kinds.iter().collect();
        let each = |k: &[[f64; 4]; 2], busy: usize| k[busy].map(|n| n / self.all[busy].frames.max(1.0));
        kinds.sort_by(|a, b| (each(b.1, 1)[1] + each(b.1, 0)[1]).total_cmp(&(each(a.1, 1)[1] + each(a.1, 0)[1])));
        for (kind, k) in kinds {
            let [[n, took, work, lay], [n0, took0, work0, lay0]] = [each(k, 1), each(k, 0)];
            let _ = writeln!(t, "{:<28} {n:>6.2} {work:>7.2} {:>7.2} {lay:>7.2} | {n0:>6.2} {work0:>7.2} {:>7.2} {lay0:>7.2}", self.name(*kind), took - work, took0 - work0);
        }

        // Where: shares of the looks at threads that were in a job.
        let all = [0, 1].map(|busy| f64::from(self.places.values().map(|n| n[busy]).sum::<u32>()).max(1.0));
        let share = |n: &[u32; 2]| [1, 0].map(|busy| 100.0 * f64::from(n[busy]) / all[busy]);
        let _ = writeln!(t, "\n== where the recording threads are while they are in a job: % of the looks ==\n{:>6} {:>6}  ({:.0} and {:.0} looks; {} and {} more found a thread without a job)", "busy", "calm", all[1], all[0], self.idle[1], self.idle[0]);
        let mut groups: Counts<Group> = HashMap::new();
        for (p, n) in &self.places {
            let sum = groups.entry(p.group).or_default();
            (sum[0], sum[1]) = (sum[0] + n[0], sum[1] + n[1]);
        }
        for (g, name) in GROUPS {
            let [busy, calm] = share(&groups.get(&g).copied().unwrap_or_default());
            let _ = writeln!(t, "{busy:>6.1} {calm:>6.1}  {name}");
        }
        let _ = writeln!(t, "\n== the same by kind of job (busy and calm together, % of the kind's looks) ==\n{:<28} {:>6}  {}", "", "looks", GROUPS.map(|(_, name)| name).join(" | "));
        let mut by_kind: HashMap<u32, [u32; GROUPS.len()]> = HashMap::new();
        for ((kind, group), n) in &self.by_kind {
            by_kind.entry(*kind).or_default()[GROUPS.iter().position(|(g, _)| g == group).unwrap_or(0)] += n[0] + n[1];
        }
        let mut by_kind: Vec<_> = by_kind.into_iter().collect();
        by_kind.sort_by_key(|(_, n)| std::cmp::Reverse(n.iter().sum::<u32>()));
        for (kind, n) in by_kind.iter().take(20) {
            let sum = n.iter().sum::<u32>().max(1);
            let _ = writeln!(t, "{:<28} {sum:>6}  {}", self.name(*kind), n.map(|n| format!("{:.0}", 100.0 * f64::from(n) / f64::from(sum))).join(" | "));
        }
        let _ = writeln!(t, "\n== the dearest kinds of jobs, by function (busy and calm together, % of the kind's looks) ==");
        for (kind, n) in by_kind.iter().take(5) {
            let sum = f64::from(n.iter().sum::<u32>().max(1));
            let mut of: Vec<_> = self.in_kind.iter().filter(|((k, _), _)| k == kind).map(|((_, p), n)| (n[0] + n[1], p)).collect();
            of.sort_by_key(|(n, p)| (std::cmp::Reverse(*n), **p));
            let _ = writeln!(t, "{}", self.name(*kind));
            for (n, p) in of.into_iter().take(14) {
                let _ = writeln!(t, "{:>6.2}  {}", 100.0 * f64::from(n) / sum, self.told(p));
            }
        }
        let mut table = |what: &str, of: &Counts<Place>, most: usize| {
            let all = [0, 1].map(|busy| f64::from(of.values().map(|n| n[busy]).sum::<u32>()).max(1.0));
            let share = |n: &[u32; 2]| [1, 0].map(|busy| 100.0 * f64::from(n[busy]) / all[busy]);
            let _ = writeln!(t, "\n== {what}: % of {:.0} looks in busy frames, {:.0} in calm ones ==", all[1], all[0]);
            let mut sorted: Vec<_> = of.iter().collect();
            sorted.sort_by(|a, b| share(b.1).iter().sum::<f64>().total_cmp(&share(a.1).iter().sum::<f64>()).then(a.0.cmp(b.0)));
            for (p, n) in sorted.into_iter().take(most) {
                let [busy, calm] = share(n);
                let _ = writeln!(t, "{busy:>6.2} {calm:>6.2}  {}", self.told(p));
            }
        };
        table("the recording threads' places, by function", &self.places, TOLD);
        table("the render thread while nobody records", &self.others[RENDER], TOLD / 2);
        table("the main thread", &self.others[MAIN], TOLD / 2);
        let _ = writeln!(t, "\n== the recording threads in other libraries, by who called: % of the looks at recording threads ==");
        for ((group, by), n) in by_caller(&self.places).iter().take(2 * TOLD) {
            let [busy, calm] = share(n);
            let what = GROUPS.iter().find(|(g, _)| g == group).map_or("", |(_, name)| name);
            let who = by.map_or("?".into(), |(module, at)| format!("{}+{at:#x}", self.modules[usize::from(module)].name));
            let _ = writeln!(t, "{busy:>6.2} {calm:>6.2}  {what} < {who}");
        }

        let _ = writeln!(t, "\n== hottest 16 bytes of this library, recording threads (looks in busy and calm frames) ==");
        let mut fine: Vec<_> = self.fine.iter().collect();
        fine.sort_by_key(|(at, n)| (std::cmp::Reverse(n[0] + n[1]), **at));
        for (at, n) in fine.into_iter().take(300) {
            let _ = writeln!(t, "fine {:>5} {:>5}  {}+{at:#x}", n[1], n[0], ours.map_or("?", |m| &m.name));
        }
        if !self.said.is_empty() {
            let _ = writeln!(t, "\n== every five minutes ==\n{}", self.said.join("\n"));
        }
        t
    }

    fn work(&mut self, file: Option<PathBuf>) -> Result<(), String> {
        self.rate = rate();
        let (mut written, mut said) = (Instant::now(), Instant::now());
        loop {
            let ms = BETWEEN.0 + self.dice(BETWEEN.1 - BETWEEN.0 + 1);
            std::thread::sleep(Duration::from_millis(ms) + Duration::from_micros(self.dice(1000)));
            if DRAWS.load(Relaxed) < WORLD && ENDS.load(Relaxed) == 0 {
                // (Menus, films, the way into the world: nobody is looked at.)
                std::thread::sleep(Duration::from_millis(20));
            }
            if LOOKS.load(SeqCst) {
                self.one();
            }
            self.takes_over();
            if self.stops.0 >= 500 && self.stops.1 / self.stops.0 as f64 > DEAR {
                return Err(format!("a thread stands {:.0} us for a look on average", self.stops.1 / self.stops.0 as f64));
            }
            let ends = ENDS.load(Acquire) == 1;
            if ends || said.elapsed() >= SAID {
                said = Instant::now();
                if self.part.iter().any(|s| s.frames > 0.0) {
                    for line in self.lines() {
                        tracing::info!("{line}");
                        self.said.push(format!("{:.0} s: {line}", now() as f64 / 1e9));
                    }
                }
            }
            if ends || written.elapsed() >= WRITTEN {
                written = Instant::now();
                if let Some(file) = &file {
                    // (Nobody stands meanwhile, so it need not go before anybody.)
                    rank(THREAD_PRIORITY_NORMAL);
                    let beside = file.with_extension("new");
                    let done = std::fs::write(&beside, self.text()).and_then(|()| std::fs::rename(&beside, file));
                    rank(THREAD_PRIORITY_TIME_CRITICAL);
                    done.map_err(|e| format!("{}: {e}", file.display()))?;
                }
            }
            if ends {
                ENDS.store(2, Release);
                return Ok(());
            }
        }
    }
}

impl Drop for Looker {
    fn drop(&mut self) {
        // (The render thread's stays open: a job may just be asking it something.)
        for thread in self.threads.iter().skip(1).filter(|t| !t.is_null()) {
            // SAFETY: opened by us.
            unsafe { CloseHandle(*thread) };
        }
    }
}

fn header(image: usize) -> Option<usize> {
    if image == 0 {
        return None;
    }
    // SAFETY: the beginning of an image that is mapped.
    unsafe {
        let at = (image as *const u16).read_unaligned() == 0x5A4D;
        let pe = image + ((image + 0x3C) as *const u32).read_unaligned() as usize;
        (at && pe - image < 0x1000 && (pe as *const u32).read_unaligned() == 0x4550).then_some(pe)
    }
}

fn size_of_image(image: usize) -> Option<u64> {
    // SAFETY: within the header.
    header(image).map(|pe| u64::from(unsafe { ((pe + 0x50) as *const u32).read_unaligned() }))
}

/// Tells one build of a library from another.
fn stamp(image: usize) -> u32 {
    // SAFETY: within the header.
    header(image).map_or(0, |pe| unsafe { ((pe + 8) as *const u32).read_unaligned() })
}

/// How many cycles Windows counts for a thread that works for a millisecond: the most of a few tries, since a thread that is put aside has fewer.
fn rate() -> f64 {
    (0..5).map(|_| {
        let (at, cycles) = (Instant::now(), worked());
        while at.elapsed() < Duration::from_millis(1) {
            std::hint::spin_loop();
        }
        (worked() - cycles) as f64 / (at.elapsed().as_nanos() as f64 / 1e6)
    }).fold(1.0, f64::max)
}

fn rank(priority: i32) {
    // SAFETY: the calling thread's own.
    unsafe { SetThreadPriority(GetCurrentThread(), priority) };
}

/// Starts it if it is asked for; `base`: the title's image, `names`: its kinds of jobs. (Whatever goes wrong here stops nothing but this.)
pub(super) fn start(base: usize, names: &'static [(u32, &'static str)]) {
    let asked = std::env::var("LARP_X_RECPROF").unwrap_or_default();
    if !matches!(asked.trim(), "1" | "clock") {
        return;
    }
    LOOKS.store(asked.trim() == "1", SeqCst);
    let file = std::env::var_os("LARP_LOG_FILE").and_then(|log| Some(PathBuf::from(log).parent()?.join("recprof.txt")));
    if let Some(file) = &file {
        // (The last run's, for whoever has not read it.)
        let _ = std::fs::rename(file, file.with_file_name("recprof-before.txt"));
    }
    let _ = SINCE.set(Instant::now());
    let work = move || {
        // (Whoever stops a thread must not be put aside before it lets it go on.)
        rank(THREAD_PRIORITY_TIME_CRITICAL);
        let ended = std::panic::catch_unwind(|| Looker::new(base, names).work(file));
        ON.store(false, Relaxed);
        match ended {
            Ok(Ok(())) => {}
            Ok(Err(why)) => tracing::info!("recprof: off from here on: {why}"),
            Err(_) => tracing::info!("recprof: off from here on: a mistake of its own"),
        }
    };
    ON.store(true, Relaxed);
    match std::thread::Builder::new().name("pc-recprof".into()).spawn(work) {
        Ok(_) => tracing::info!("recprof: where the processor's time goes is measured; the file recprof.txt beside the log"),
        Err(why) => {
            ON.store(false, Relaxed);
            tracing::info!("recprof: off: no thread for it: {why}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(kind: u32, queued: f64, taken: f64, ended: f64, worked: f64) -> Job {
        Job { kind, queued, taken, began: taken, ended, worked }
    }

    #[test]
    fn a_frame_is_summed_up() {
        // Two threads, four jobs: the third lies for 3 ms with both busy, the fourth is taken 1 ms late though one is free.
        let jobs = [job(1, 0.0, 0.0, 4.0, 4.0), job(2, 0.0, 0.0, 3.0, 1.0), job(3, 0.0, 3.0, 5.0, 2.0), job(4, 5.0, 6.0, 7.0, 9.0)];
        let s = Sums::of(&jobs, 2);
        assert_eq!((s.frames, s.jobs, s.done, s.took), (1.0, 4.0, 7.0, 10.0));
        assert_eq!(s.worked, 8.0, "no job works longer than it takes");
        assert_eq!((s.lay, s.short, s.slow), (4.0, 3.0, 1.0));
        assert_eq!(s.with[0], 6.0, "as it would be without the late one");
        assert_eq!(with(&jobs, 1), 10.0);
        assert_eq!(with(&jobs, 8), 6.0, "no more threads help the one that is queued last");
        let mut twice = s;
        twice.add(&s);
        assert_eq!((twice.frames, twice.done, twice.with[3]), (2.0, 14.0, 12.0));
        assert_eq!(Sums::of(&[], 5).done, 0.0);
    }

    #[test]
    fn what_points_into_a_stack_points_into_its_copy() {
        let mut words = [0x1000, 0x1018, 0x1020, 7, 0xFFF];
        aimed(&mut words[..4], 0x1000, 0x9000);
        assert_eq!(words, [0x9000, 0x9018, 0x1020, 7, 0xFFF], "the end is no part of it");
    }

    #[test]
    fn libraries_and_frames_are_sorted() {
        assert_eq!(["nvwgf2umx.dll", "NTDLL.DLL", "D3D12Core.dll", "KERNELBASE.dll", "sl.interposer.dll"].map(group_of), [
            Group::Driver,
            Group::Windows,
            Group::Direct3D,
            Group::Windows,
            Group::Rest
        ]);
        assert_eq!([0, 999, 1_000, 7_999, 8_000].map(class), [None, None, Some(0), Some(0), Some(1)]);
        let mut counts = Counts::new();
        [1, 1, 0].into_iter().for_each(|busy| count(&mut counts, 7u32, busy));
        assert_eq!(counts[&7], [1, 2]);
    }

    #[test]
    fn who_calls_other_libraries_is_summed_up() {
        let place = |group, at, by| Place { group, module: 3, at, by };
        let mut places: Counts<Place> = HashMap::new();
        for (p, n) in [
            (place(Group::Driver, 0x10, Some((2, 7))), [1, 2]),
            (place(Group::Driver, 0x20, Some((2, 7))), [0, 4]),
            (place(Group::Driver, 0x20, Some((2, 8))), [2, 1]),
            (place(Group::Direct3D, 0x30, Some((2, 7))), [0, 1]),
            (place(Group::Driver, 0x30, None), [1, 1]),
            (place(Group::Ours, 0x40, None), [9, 9]),
            (place(Group::Title, 0x50, None), [9, 9]),
        ] {
            places.insert(p, n);
        }
        let sums = by_caller(&places);
        assert_eq!(sums[..2], [((Group::Driver, Some((2, 7))), [1, 6]), ((Group::Driver, Some((2, 8))), [2, 1])]);
        assert_eq!(sums.len(), 4);
    }

    #[test]
    fn switched_off_it_only_calls() {
        assert_eq!(super::job(3, || 5), 5);
        queued(0x1000, 0);
        takes(0x1000);
        tick();
        frame(9_000);
        ends();
        assert_eq!((ALL_DONE.load(Relaxed), AT.load(Relaxed), DRAWS.load(Relaxed)), (0, 0, 0));
    }

    static GO_ON: AtomicBool = AtomicBool::new(true);

    #[inline(never)]
    fn planted(n: &mut u64) {
        while GO_ON.load(Relaxed) {
            *n = std::hint::black_box(n.wrapping_mul(31) + 1);
        }
    }

    #[inline(never)]
    fn stands(waits: &std::sync::mpsc::Receiver<()>) -> bool {
        std::hint::black_box(waits.recv()).is_err()
    }

    #[test]
    fn a_look_finds_who_works_and_who_stands() {
        let (go_on, waits) = std::sync::mpsc::channel::<()>();
        let works = std::thread::spawn(|| {
            me(MAIN);
            let mut n = 1;
            planted(&mut n);
            n
        });
        let sleeps = std::thread::spawn(move || {
            me(RENDER);
            stands(&waits)
        });
        while KNOWN[MAIN].id.load(Acquire) == 0 || KNOWN[RENDER].id.load(Acquire) == 0 {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(20));
        let mut l = Looker::new(0, &[]);
        assert!(l.unwinds.is_some());
        let cost = |l: &mut Looker, which: usize| {
            l.stops = (0, 0.0, 0.0);
            let mut last = None;
            for _ in 0..500 {
                last = l.look(which);
                std::thread::sleep(Duration::from_micros(200));
            }
            println!("thread {which}: stands {:.1} us for a look, {:.1} at the most", l.stops.1 / l.stops.0 as f64, l.stops.2);
            last.expect("it is there")
        };
        cost(&mut l, MAIN);
        // (Without the compiler's care what it calls are functions too: then only some looks find it itself.)
        let begins = (function(planted as *const () as u64).0 - l.modules[2].begins) as u32;
        assert!((0..2_000).any(|_| {
            let (pc, by) = l.look(MAIN).expect("it is there");
            let p = l.place(pc, by);
            (p.group, p.at, p.by) == (Group::Ours, begins, None)
        }));
        let (pc, by) = cost(&mut l, RENDER);
        let p = l.place(pc, by);
        println!("{}", l.told(&p));
        assert_eq!(p.group, Group::Asleep);
        assert_eq!(p.by.map(|by| by.0), Some(2), "somebody in this library called");
        GO_ON.store(false, Relaxed);
        drop(go_on);
        assert!(works.join().unwrap() != 1 && sleeps.join().unwrap());
        assert!(rate() > 100_000.0);
    }
}
