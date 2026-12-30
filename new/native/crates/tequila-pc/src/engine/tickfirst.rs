//! tequila-sunrise: `LARP_X_TICK_FIRST=1` (or names joined by `+`: `camera`, `third`, `second`, `world`): the jobs of a graph the main thread stands and waits for are taken
//! before the others.
//!
//! The engine's workers look through seven rows of ready jobs, from the highest number (6) down (+0x4d9d9f0; +0x6188d28), and nearly every job stands in row 5, the one
//! a job is made with (+0x258d7fb). So the graph the camera's step starts (+0xca3370), at whose first phase the main thread stands from the next step but one on (+0x5df580: 2.0 ms a tick
//! with many draws as with few, runs 66 to 68), waits in one row with whatever else was started before it. The engine has row 6 for jobs in a hurry and
//! uses it itself (+0x279ff21: both bytes of the job, as here). `1` is `camera`.
//!
//! Only the row changes: which jobs there are, who waits for whom, on which threads they run and with what stays the engine's. It is written on the
//! thread that starts the graph, right before it does, and only when nothing of the graph is under way (its count of open jobs is nought, as the engine
//! itself waits for there): a row changed while the job is being put into one could lose it.
//!
//! `LARP_X_PREP_FIRST=1` does the same for the second graph of the frame's preparation (+0x93f35d8, 244 jobs), at whose end the main thread stands 2.5 ms at the front of every tick
//! (run 73, with ten and more workers busy for two thirds of it). 51 of its jobs are cut into parts, and a part does not get its job's row but its graph's (+0x58 of it, 5 from +0x258ae18
//! on; +0x4e6aab2): that goes to 6 as well there, or the parts would stand behind all others again. What it brings hangs on how much of others' work is ready in that time, which
//! nobody has measured yet ([`super::tickwait`] tells it now): in a model with made-up lengths that ends as the real graph does it is 0.0 ms with none and 0.46 to 0.68 with 10 ms of threads' time.
//!
//! Not done, though it looks right: the look at what can be seen (+0x23e00f0), behind which 199 of the 244 jobs stand (+0x55af960), goes into row 4 of the second pool, and eight of the
//! thirteen workers pass it by while they find usual jobs. In front of all others its end comes sooner in the model, and the graph's end 0.05 to 0.21 ms *later*: it pushes away
//! what the graph has to do beside it.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

use larp_loader::callhook::{self, Regs};

/// Starts a graph (rcx). Eight pushes: nothing in them depends on where they stand.
const START: usize = 0x509_B3E0;
const PUSHES: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
/// Name, where the program keeps the graph (as in [`super::tickwait`]), and whether the parts of its jobs go with them.
const GRAPHS: [(&str, usize, bool); 5] = [("camera", 0x745_5E68, false), ("third", 0xAB7_60A0, false), ("second", 0x93F_3648, false), ("world", 0x99A_AD40, false), ("preparation", 0x93F_35D8, true)];
/// The bit of the last one.
const PREPARATION: u32 = 1 << 4;

/// In a graph: changes it waits to take over, how many jobs it has, where the list of them is, how many are open.
const CHANGES: usize = 0x1C;
const COUNT: usize = 0x3C;
const JOBS: usize = 0x40;
const UNDER_WAY: usize = 0x48;
/// The row of the parts its jobs are cut into (four bytes).
const PARTS_ROW: usize = 0x58;
/// The engine makes no graph with more (+0x258da3b).
const MOST: u32 = 0x400;
/// In a job: its pool, the row it goes into, the row it has.
const POOL: usize = 0x73;
const ROW_NOW: usize = 0x74;
const ROW: usize = 0xC8;
/// The pools, and in one of them the number of its highest row.
const POOLS: usize = 0x71B_FD00;
const POOL_BYTES: usize = 0x40;
const TOP: usize = 0x18;

const USUAL: u8 = 5;
const HURRY: u8 = 6;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// A bit for each of [`GRAPHS`] that was asked for.
static ASKED: AtomicU32 = AtomicU32::new(0);
static STATES: Mutex<[State; GRAPHS.len()]> = Mutex::new([const { State::new() }; GRAPHS.len()]);

/// What was done to a graph.
struct State {
    /// The graph as it was then: itself, how many jobs, their list, the first and the last of them.
    of: [usize; 5],
    first: bool,
    /// The jobs whose row is ours, by their places in the list. (Not by their addresses: a graph that was made anew may lie where the old one lay.)
    ours: Vec<u32>,
    /// The row of its parts is ours.
    parts: bool,
    said: bool,
}

impl State {
    const fn new() -> State {
        State { of: [0; 5], first: false, ours: Vec::new(), parts: false, said: false }
    }

    /// The graph is about to be started: its jobs are in a hurry from now on, or not.
    ///
    /// # Safety
    /// `graph` is a graph of the engine's, `base` its image, and nobody else touches the jobs of a graph of which nothing is under way.
    unsafe fn starts(&mut self, base: usize, graph: usize, first: bool, with_parts: bool) -> Option<usize> {
        // SAFETY: by contract, as all of them here.
        let word = |at: usize| unsafe { ((graph + at) as *const u32).read_volatile() };
        let count = word(COUNT);
        if word(CHANGES) != 0 || word(UNDER_WAY) != 0 || !(1..=MOST).contains(&count) {
            return None;
        }
        let list = unsafe { ((graph + JOBS) as *const usize).read_volatile() };
        if list == 0 {
            return None;
        }
        let job = |n: u32| unsafe { (list as *const usize).add(n as usize).read_volatile() };
        let of = [graph, count as usize, list, job(0), job(count - 1)];
        let row = |job: usize| unsafe { ((job + ROW) as *const u8).read_volatile() };
        let ours = |n: u32| n < count && job(n) != 0 && row(job(n)) == HURRY;
        if of != self.of || self.first && self.ours.first().is_some_and(|&n| !ours(n)) {
            // (Another graph than last time: what was changed went with the old one.)
            *self = State { of, said: self.said, parts: self.parts && self.of[0] == graph, ..State::new() };
        }
        if first == self.first {
            return None;
        }
        self.first = first;
        let set = |job: usize, row: u8| unsafe {
            ((job + ROW_NOW) as *mut u8).write_volatile(row);
            ((job + ROW) as *mut u8).write_volatile(row);
        };
        // SAFETY: by contract. (The engine reads it where a job under way is cut up, and nothing is.)
        let parts = |row: u8| unsafe { ((graph + PARTS_ROW) as *mut u32).write_volatile(u32::from(row)) };
        if !first {
            if std::mem::take(&mut self.parts) && word(PARTS_ROW) == u32::from(HURRY) {
                parts(USUAL);
            }
            for n in self.ours.drain(..).filter(|&n| ours(n)) {
                set(job(n), USUAL);
            }
            return Some(0);
        }
        for n in (0..count).filter(|&n| job(n) != 0 && row(job(n)) == USUAL) {
            let job = job(n);
            let pool = usize::from(unsafe { ((job + POOL) as *const u8).read_volatile() });
            let top = unsafe { ((base + POOLS + pool * POOL_BYTES + TOP) as *const i32).read_volatile() };
            if pool < 4 && top >= i32::from(HURRY) {
                set(job, HURRY);
                self.ours.push(n);
            }
        }
        // (Its parts go into the pools of its jobs: only where all of those have the row.)
        if with_parts && !self.ours.is_empty() && word(PARTS_ROW) == u32::from(USUAL) {
            let pool = |n: u32| usize::from(unsafe { ((job(n) + POOL) as *const u8).read_volatile() });
            let top = |pool: usize| unsafe { ((base + POOLS + pool * POOL_BYTES + TOP) as *const i32).read_volatile() };
            if (0..count).filter(|&n| job(n) != 0).all(|n| pool(n) < 4 && top(pool(n)) >= i32::from(HURRY)) {
                parts(HURRY);
                self.parts = true;
            }
        }
        Some(self.ours.len())
    }
}

/// In front of the engine's start of any graph.
unsafe extern "C" fn starts(regs: *mut Regs) {
    // SAFETY: the registers the stub kept.
    let graph = unsafe { (*regs).rcx } as usize;
    let (base, asked) = (BASE.load(Relaxed), ASKED.load(Relaxed));
    for (n, (name, at, parts)) in GRAPHS.iter().enumerate() {
        // SAFETY: a pointer of the program's own image.
        if asked & 1 << n == 0 || graph == 0 || unsafe { ((base + at) as *const usize).read_volatile() } != graph {
            continue;
        }
        let first = !crate::render::takes_turns_as_before("tick");
        let mut states = STATES.lock().unwrap_or_else(PoisonError::into_inner);
        let state = &mut states[n];
        // SAFETY: the engine is about to start it, on this thread.
        let changed = unsafe { state.starts(base, graph, first, *parts) };
        if let Some(jobs) = changed.filter(|_| first && !std::mem::replace(&mut state.said, true)) {
            let (all, with) = (state.of[1], if state.parts { ", and what they are cut into" } else { "" });
            tracing::info!("the engine: {jobs} of the {all} jobs of the graph `{name}`{with} go before the others ({})", if *parts { "LARP_X_PREP_FIRST" } else { "LARP_X_TICK_FIRST" });
        }
        return;
    }
}

/// Which graphs a value names (a bit each), and what of it names none.
fn named(value: &str) -> (u32, Vec<&str>) {
    let mut unknown = Vec::new();
    let mut bits = 0;
    for name in value.split('+').map(str::trim).filter(|n| !n.is_empty() && *n != "0") {
        match GRAPHS.iter().position(|(known, ..)| *known == if name == "1" { "camera" } else { name }) {
            Some(n) => bits |= 1 << n,
            None => unknown.push(name),
        }
    }
    (bits, unknown)
}

/// Whether it is in place (then it can take turns).
pub(super) fn asked() -> bool {
    ASKED.load(Relaxed) != 0
}

/// # Safety
/// The program of our build is mapped at `base` and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    let value = |name| std::env::var(name).unwrap_or_default().trim().to_string();
    let (first, prep) = (value("LARP_X_TICK_FIRST"), value("LARP_X_PREP_FIRST"));
    let (mut bits, unknown) = named(&first);
    if !unknown.is_empty() {
        tracing::warn!("the engine: LARP_X_TICK_FIRST names no graph with {unknown:?}");
    }
    match prep.as_str() {
        "" | "0" => {}
        "1" => bits |= PREPARATION,
        _ => tracing::warn!("the engine: LARP_X_PREP_FIRST={prep} is neither 0 nor 1"),
    }
    if bits == 0 {
        return;
    }
    BASE.store(base, Relaxed);
    // SAFETY: by contract; the loader compares the bytes first.
    match unsafe { callhook::hook_entry(base + START, &PUSHES, starts) } {
        Ok(()) => {
            ASKED.store(bits, Relaxed);
            let names: Vec<_> = GRAPHS.iter().enumerate().filter(|(n, _)| bits & 1 << n != 0).map(|(_, g)| g.0).collect();
            tracing::info!("the engine: jobs the main thread waits for go before the others: {} (LARP_X_TICK_FIRST={first}, LARP_X_PREP_FIRST={prep})", names.join(", "));
        }
        Err(e) => tracing::warn!("the engine: jobs the main thread waits for do not go before the others: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image with four pools (the last with six rows only), and a graph of `rows.len()` jobs: pool and row of each.
    struct Engine {
        image: Vec<u8>,
        graph: Vec<u64>,
        jobs: Vec<Vec<u64>>,
        _list: Vec<usize>,
    }

    impl Engine {
        fn new(rows: &[(u8, u8)]) -> Engine {
            let mut image = vec![0u8; POOLS + 4 * POOL_BYTES];
            for (pool, top) in [7i32, 7, 7, 5].into_iter().enumerate() {
                image[POOLS + pool * POOL_BYTES + TOP..][..4].copy_from_slice(&top.to_le_bytes());
            }
            let mut jobs: Vec<Vec<u64>> = rows.iter().map(|_| vec![0u64; 0x20]).collect();
            for (job, &(pool, row)) in jobs.iter_mut().zip(rows) {
                let job = job.as_mut_ptr().cast::<u8>();
                // SAFETY: inside the job's 256 bytes.
                unsafe {
                    job.add(POOL).write(pool);
                    job.add(ROW_NOW).write(row);
                    job.add(ROW).write(row);
                }
            }
            let list: Vec<usize> = jobs.iter().map(|j| j.as_ptr() as usize).collect();
            let mut graph = vec![0u64; 0x20];
            // SAFETY: inside the graph's 256 bytes.
            unsafe {
                graph.as_mut_ptr().cast::<u8>().add(COUNT).cast::<u32>().write_unaligned(rows.len() as u32);
                graph.as_mut_ptr().cast::<u8>().add(JOBS).cast::<usize>().write_unaligned(list.as_ptr() as usize);
            }
            Engine { image, graph, jobs, _list: list }
        }

        fn rows(&self) -> Vec<[u8; 2]> {
            // SAFETY: inside the job's 256 bytes.
            self.jobs.iter().map(|j| [ROW_NOW, ROW].map(|at| unsafe { j.as_ptr().cast::<u8>().add(at).read() })).collect()
        }

        fn open(&mut self, at: usize, n: u32) {
            // SAFETY: inside the graph's 256 bytes.
            unsafe { self.graph.as_mut_ptr().cast::<u8>().add(at).cast::<u32>().write_unaligned(n) };
        }

        fn starts(&self, state: &mut State, first: bool) -> Option<usize> {
            // SAFETY: a graph as the engine has it, and nobody else has it.
            unsafe { state.starts(self.image.as_ptr() as usize, self.graph.as_ptr() as usize, first, false) }
        }
    }

    #[test]
    fn only_the_usual_row_is_changed_and_all_of_it_comes_back() {
        let was = [(0, 5), (1, 5), (0, 4), (0, 6), (3, 5), (0, 0), (9, 5)];
        let mut e = Engine::new(&was);
        let mut state = State::new();
        assert_eq!(e.starts(&mut state, false), None, "nothing was changed, nothing is to be");
        // The title's own 4, 6 and 0 stay, and what is in a pool without that row or in none we know.
        assert_eq!(e.starts(&mut state, true), Some(2));
        let hurry = [[6, 6], [6, 6], [4, 4], [6, 6], [5, 5], [0, 0], [5, 5]];
        assert_eq!(e.rows(), hurry);
        assert_eq!(e.starts(&mut state, true), None, "once is enough");
        // While something of it is under way, or is to be changed, nothing is written.
        for at in [UNDER_WAY, CHANGES] {
            e.open(at, 1);
            assert_eq!(e.starts(&mut state, false), None);
            assert_eq!(e.rows(), hurry);
            e.open(at, 0);
        }
        assert_eq!(e.starts(&mut state, false), Some(0));
        assert_eq!(e.rows(), was.map(|(_, row)| [row, row]));
        assert_eq!(e.starts(&mut state, true), Some(2));
        // Made anew: the old one's jobs are not touched any more.
        let other = Engine::new(&[(0, 5)]);
        assert_eq!(other.starts(&mut state, true), Some(1));
        assert_eq!(e.rows(), hurry);
        assert_eq!(other.starts(&mut state, false), Some(0));
        assert_eq!((other.rows(), e.rows()), (vec![[5, 5]], hurry.to_vec()));
        // Made anew where the old one lay, with the engine's own rows: they are changed again, and not taken for ours.
        let mut again = Engine::new(&[(0, 5), (1, 5)]);
        let mut state = State::new();
        assert_eq!(again.starts(&mut state, true), Some(2));
        for job in &mut again.jobs {
            for at in [ROW_NOW, ROW] {
                // SAFETY: inside the job's 256 bytes.
                unsafe { job.as_mut_ptr().cast::<u8>().add(at).write(5) };
            }
        }
        assert_eq!((again.starts(&mut state, true), again.rows()), (Some(2), vec![[6, 6]; 2]));
        // Nothing in it, or more than the engine makes.
        for n in [0, MOST + 1] {
            e.open(COUNT, n);
            assert_eq!(e.starts(&mut state, true), None);
        }
    }

    #[test]
    fn the_switch_names_graphs() {
        assert_eq!(named("1"), (1, vec![]));
        assert_eq!(named(" camera + world "), (0b1001, vec![]));
        assert_eq!(named("0"), (0, vec![]));
        assert_eq!(named("third+sky"), (0b10, vec!["sky"]));
        assert!(PUSHES.len() >= 5 && !asked());
        assert_eq!(named("preparation"), (PREPARATION, vec![]));
        assert!(GRAPHS.iter().all(|(name, _, parts)| *parts == (*name == "preparation")));
    }

    #[test]
    fn the_parts_of_a_graph_go_with_its_jobs_and_come_back() {
        let mut e = Engine::new(&[(0, 5), (1, 5), (0, 4)]);
        let parts = |e: &Engine| (e.graph[PARTS_ROW / 8] >> (PARTS_ROW % 8 * 8)) as u32;
        // SAFETY: as in `Engine::starts`.
        let starts = |e: &Engine, s: &mut State, first| unsafe { s.starts(e.image.as_ptr() as usize, e.graph.as_ptr() as usize, first, true) };
        let mut state = State::new();
        // Not the engine's usual row: it stays.
        e.open(PARTS_ROW, 3);
        assert_eq!((starts(&e, &mut state, true), parts(&e)), (Some(2), 3));
        assert_eq!((starts(&e, &mut state, false), parts(&e)), (Some(0), 3));
        e.open(PARTS_ROW, 5);
        assert_eq!((starts(&e, &mut state, true), parts(&e), state.parts), (Some(2), 6, true));
        // While something is under way neither of them is written.
        e.open(UNDER_WAY, 1);
        assert_eq!((starts(&e, &mut state, false), parts(&e)), (None, 6));
        e.open(UNDER_WAY, 0);
        assert_eq!((starts(&e, &mut state, false), parts(&e), state.parts), (Some(0), 5, false));
        assert_eq!(e.rows(), [[5, 5], [5, 5], [4, 4]]);
        // Made anew at the same place, with the engine's own number: ours again.
        assert_eq!(starts(&e, &mut state, true), Some(2));
        e.open(PARTS_ROW, 5);
        for job in &mut e.jobs {
            // SAFETY: inside the job's 256 bytes.
            unsafe { job.as_mut_ptr().cast::<u8>().add(ROW).write(5) };
        }
        assert_eq!((starts(&e, &mut state, true), parts(&e)), (Some(3), 6), "all three have row 5 now");
        // A job in a pool without that row: its parts would go there too.
        let mut e = Engine::new(&[(0, 5), (3, 5)]);
        e.open(PARTS_ROW, 5);
        assert_eq!((starts(&e, &mut State::new(), true), parts(&e)), (Some(1), 5));
    }
}
