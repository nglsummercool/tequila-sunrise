//! What a thread without a context for asynchronous compute owes the engine at the end of a job.
//!
//! The engine sends the lists of asynchronous compute strictly in the jobs' order. It has 64 slots ([`super::super::async_places`]: or 128), a job's by its number, and one of them has the token:
//! a job's lists go out when the token is there, and it goes on to the next slot only when this one's job has reported. EVERY job reports, also one that
//! has nothing for that queue: the thread does it when it closes its context. A thread without one would close nothing and report nothing, the token
//! would stop at its first job, and what later jobs of the frame have for that queue would never go out.
//!
//! So [`Scheduler::reports`] does what the engine's own report of an empty job does (title+0x10E170), but for one thing: that brings a list, which is empty
//! and only given back, and for which a channel is picked and freed again. We have none. The channel makes a difference only to entries in the slot that
//! stand at -1, and those come from a context for asynchronous compute; what a graphics context enters stands at nought (title+0x5378C59).
use std::arch::x86_64::cmpxchg16b;
use std::sync::atomic::Ordering::SeqCst;

#[cfg(test)]
const SLOTS: u32 = 64;
/// In a slot's first eight bytes: the job's number; from bit 32 what it is at; from bit 40 the channel, all ones for none.
const AT: u32 = 32;
const CHANNEL: u32 = 40;
/// What it is at: the token is here; two and three: reported, with something and without.
const TOKEN: u64 = 1;
const EMPTY: u128 = 3 << AT;
const NO_CHANNEL: u32 = 0xFF;

/// The engine's object, its function that gives a number's slot (and waits until it is that one's), and the one that passes the token on from there.
#[derive(Clone, Copy)]
pub(in crate::engine) struct Scheduler {
    pub object: usize,
    pub slots_at: usize,
    /// How many slots it has.
    pub slots: u32,
    pub slot: extern "system" fn(usize, u32) -> usize,
    pub pass: extern "system" fn(usize, u32, u32),
}

impl Scheduler {
    /// The job with this number is recorded and has nothing for asynchronous compute.
    ///
    /// # Safety
    /// The engine's, on the thread that recorded the job, once a job, behind all it entered into the slot; the processor has `cmpxchg16b`, as the engine
    /// takes for granted.
    #[target_feature(enable = "cmpxchg16b")]
    pub unsafe fn reports(&self, number: u32) {
        let slot = (self.slot)(self.object, number) as *mut u128;
        // SAFETY: by contract a slot, sixteen bytes that all change this way only.
        unsafe {
            let mut seen = cmpxchg16b(slot, 0, 0, SeqCst, SeqCst);
            while (seen >> AT) as u8 == 0 {
                // The token is not here yet: whoever brings it goes on.
                let now = cmpxchg16b(slot, seen, seen | EMPTY, SeqCst, SeqCst);
                if now == seen {
                    return;
                }
                seen = now;
            }
            (self.pass)(self.object, number, (seen >> CHANNEL) as u32 & 0xFF);
        }
    }

    /// What each slot is at, and its number.
    fn slots(&self) -> impl Iterator<Item = (u64, u32)> + '_ {
        (0..self.slots as usize).map(|k| {
            // SAFETY: a slot's first half, which nobody changes in between.
            let low = unsafe { ((self.object + self.slots_at + k * 32) as *const u64).read_volatile() };
            (low >> AT & 0xFF, low as u32)
        })
    }

    /// Whether a job has reported and the token never came by.
    ///
    /// # Safety
    /// The engine's, while nobody records and all threads are through with their jobs.
    pub unsafe fn stands(&self) -> bool {
        self.slots().any(|(at, _)| at > TOKEN)
    }

    /// Takes the token on past the jobs that did not report, so that what waits goes out after all; how many those were. `None`: there is no token.
    ///
    /// # Safety
    /// As [`stands`](Self::stands), and nobody begins to record meanwhile.
    pub unsafe fn goes_on(&self) -> Option<u32> {
        let mut missing = 0;
        // SAFETY: by contract.
        while unsafe { self.stands() } {
            let (_, number) = self.slots().find(|(at, _)| *at == TOKEN).filter(|_| missing < self.slots)?;
            (self.pass)(self.object, number, NO_CHANNEL);
            missing += 1;
        }
        Some(missing)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Barrier, Mutex, MutexGuard, atomic::AtomicUsize};

    use super::*;

    /// Room for the engine's object as far as it is used here.
    #[repr(C, align(64))]
    struct Object([u64; 0x140]);
    const HEAD: usize = 0x30;

    /// What went out: the job of each list.
    static OUT: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    static ONE: Mutex<()> = Mutex::new(());

    fn alone() -> MutexGuard<'static, ()> {
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn slot_at(object: usize, number: u32) -> *mut u128 {
        (object + HEAD + (number % SLOTS) as usize * 32) as *mut u128
    }

    #[target_feature(enable = "cmpxchg16b")]
    unsafe fn swap(slot: *mut u128, old: u128, new: u128) -> u128 {
        unsafe { cmpxchg16b(slot, old, new, SeqCst, SeqCst) }
    }

    /// The engine's two as they are, without channels and waiting: a slot's upper half is the job whose list is there, and one.
    extern "system" fn slot(object: usize, number: u32) -> usize {
        assert_eq!(unsafe { swap(slot_at(object, number), 0, 0) } as u32, number);
        slot_at(object, number) as usize
    }

    extern "system" fn pass(object: usize, mut number: u32, _: u32) {
        loop {
            let at = slot_at(object, number);
            let mut seen = unsafe { swap(at, 0, 0) };
            loop {
                let here = (seen >> AT) as u8;
                let list = (seen >> 64) as u64;
                let new = if here == 0 { seen | 1 << AT } else { u128::from(number + SLOTS) | 0xFF << CHANNEL };
                let now = unsafe { swap(at, seen, new) };
                if now != seen {
                    seen = now;
                    continue;
                }
                if here == 0 {
                    return;
                }
                if list != 0 {
                    OUT.lock().unwrap().push(list - 1);
                }
                break;
            }
            number += 1;
        }
    }

    fn begin(object: &mut Object) -> usize {
        for k in 0..SLOTS as usize {
            object.0[HEAD / 8 + k * 4..][..4].copy_from_slice(&[k as u64 | 0xFF << CHANNEL | u64::from(k == 0) << AT, 0, 0, 0]);
        }
        OUT.lock().unwrap().clear();
        object.0.as_mut_ptr() as usize
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum End {
        Used,
        Empty,
        /// Nobody says anything.
        Silent,
    }

    #[target_feature(enable = "cmpxchg16b")]
    unsafe fn used(object: usize, number: u32) {
        let at = slot(object, number) as *mut u128;
        let mut seen = unsafe { swap(at, 0, 0) };
        while (seen >> AT) as u8 == 0 {
            let now = unsafe { swap(at, seen, seen as u64 as u128 | 2 << AT | u128::from(number + 1) << 64) };
            if now == seen {
                return;
            }
            seen = now;
        }
        OUT.lock().unwrap().push(number.into());
        pass(object, number, 0);
    }

    /// Four threads end so many jobs, about in their order.
    fn frame(of: Scheduler, ends: &[End], dice: &mut impl FnMut(usize) -> usize, used: unsafe fn(usize, u32)) {
        let mut order: Vec<usize> = (0..ends.len()).collect();
        for k in 0..ends.len() {
            order.swap(k, (k + dice(8)).min(ends.len() - 1));
        }
        let (taken, gate) = (AtomicUsize::new(0), Barrier::new(4));
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    gate.wait();
                    while let Some(&job) = order.get(taken.fetch_add(1, SeqCst)) {
                        match ends[job] {
                            End::Used => unsafe { used(of.object, job as u32) },
                            End::Empty => unsafe { of.reports(job as u32) },
                            End::Silent => {}
                        }
                    }
                });
            }
        });
    }

    fn dice(mut seed: u64) -> impl FnMut(usize) -> usize {
        move |below| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as usize % below
        }
    }

    fn wanted(ends: &[End]) -> Vec<u64> {
        ends.iter().enumerate().filter(|(_, e)| **e == End::Used).map(|(k, _)| k as u64).collect()
    }

    #[test]
    fn all_lists_go_out_in_order_when_jobs_without_any_report() {
        let _alone = alone();
        let mut object = Box::new(Object([0; 0x140]));
        let mut dice = dice(88_172_645_463_325_252);
        for _ in 0..400 {
            let object = begin(&mut object);
            let of = Scheduler { object, slots_at: HEAD, slots: SLOTS, slot, pass };
            let ends: Vec<_> = (0..1 + dice(60)).map(|_| if dice(2) == 0 { End::Used } else { End::Empty }).collect();
            frame(of, &ends, &mut dice, |o, n| unsafe { used(o, n) });
            assert_eq!(*OUT.lock().unwrap(), wanted(&ends));
            assert!(!unsafe { of.stands() });
            assert_eq!(unsafe { of.goes_on() }, Some(0));
            assert_eq!((unsafe { swap(slot_at(object, ends.len() as u32), 0, 0) } >> AT) as u8, TOKEN as u8, "the token is behind the last");
        }
    }

    #[test]
    fn one_that_says_nothing_stops_the_rest_and_that_is_seen_and_mended() {
        let _alone = alone();
        let mut object = Box::new(Object([0; 0x140]));
        let mut dice = dice(362_436_069);
        for _ in 0..400 {
            let object = begin(&mut object);
            let of = Scheduler { object, slots_at: HEAD, slots: SLOTS, slot, pass };
            let mut ends: Vec<_> = (0..20 + dice(40)).map(|_| if dice(2) == 0 { End::Used } else { End::Empty }).collect();
            let silent = [dice(18), dice(18)];
            silent.iter().for_each(|&k| ends[k] = End::Silent);
            frame(of, &ends, &mut dice, |o, n| unsafe { used(o, n) });
            let first = *silent.iter().min().unwrap() as u64;
            assert_eq!(*OUT.lock().unwrap(), wanted(&ends).into_iter().filter(|&k| k < first).collect::<Vec<_>>(), "the engine as it is");
            assert!(unsafe { of.stands() });
            assert_eq!(unsafe { of.goes_on() }, Some(if silent[0] == silent[1] { 1 } else { 2 }));
            assert_eq!(*OUT.lock().unwrap(), wanted(&ends));
        }
    }

    /// The same with the engine's own functions, out of the program laid out in memory: only what goes to the card is ours. And what is entered into the
    /// slots ends as it does when the engine reports its empty jobs itself.
    #[test]
    #[ignore = "needs the game's program"]
    fn the_engine_s_own_scheduler_takes_our_report_as_its_own() {
        let _alone = alone();
        let base = crate::engine::program_tests::lay_out().base;
        // A list: at +0x30 the next one's address, at +0x80 its job. (What it is told: whether anything is in it.)
        extern "system" fn sends(_: usize, _: u32, used: u32, list: usize) {
            if used as u8 != 0 {
                OUT.lock().unwrap().push(unsafe { ((list + 0x80) as *const u64).read() });
            }
        }
        let mut jump = vec![0xFF, 0x25, 0, 0, 0, 0];
        jump.extend((sends as *const () as usize as u64).to_le_bytes());
        unsafe { std::ptr::copy_nonoverlapping(jump.as_ptr(), (base + 0x13_3150) as *mut u8, jump.len()) };
        #[derive(Clone, Copy)]
        struct Theirs {
            slot: extern "system" fn(usize, u32) -> usize,
            pass: extern "system" fn(usize, u32, u32),
            resets: extern "system" fn(usize),
            empty: extern "system" fn(usize, u32, usize),
            enters: [extern "system" fn(usize, u32, usize); 2],
            channel: extern "system" fn(usize) -> u32,
        }
        // SAFETY: the engine's functions with their arguments, as read.
        let theirs = unsafe {
            use std::mem::transmute;
            Theirs {
                slot: transmute::<usize, extern "system" fn(usize, u32) -> usize>(base + 0x537_8C70),
                pass: transmute::<usize, extern "system" fn(usize, u32, u32)>(base + 0x4FD_FD70),
                resets: transmute::<usize, extern "system" fn(usize)>(base + 0x55A_CD00),
                empty: transmute::<usize, extern "system" fn(usize, u32, usize)>(base + 0x10_E170),
                enters: [0x537_8C40, 0x4E3_9EB0].map(|at| transmute::<usize, extern "system" fn(usize, u32, usize)>(base + at)),
                channel: transmute::<usize, extern "system" fn(usize) -> u32>(base + 0x4FD_FFD0),
            }
        };
        const JOBS: usize = 50;
        const CHANNELS: usize = 4;
        const FIRST: u8 = 1;
        let mut object = Box::new(Object([0; 0x140]));
        let at = object.0.as_mut_ptr() as usize;
        let mut free = Box::new([0usize; 2 * CHANNELS + 4]);
        let mut counts = [0u32; CHANNELS];
        let mut lists = vec![[0u64; 32]; JOBS];
        let mut dice = dice(521_288_629);
        for round in 0..4_000 {
            let ends: Vec<_> = (0..JOBS).map(|_| if dice(3) == 0 { End::Used } else { End::Empty }).collect();
            // Entries of graphics contexts: each begun by one job, ended by a later one.
            let spans: Vec<_> = (0..12)
                .map(|_| {
                    let from = dice(JOBS);
                    (from, from + dice(JOBS - from))
                })
                .collect();
            let order = dice(1 << 30) as u64 + 1;
            let mut after = Vec::new();
            for ours in [false, true] {
                // As the engine makes it: a ring of free channels, the least used one first.
                let node = |k: usize| free.as_ptr() as usize + k * 16;
                let ring: Vec<usize> = (0..CHANNELS)
                    .flat_map(|k| [node(k + 1), if k == 0 { node(CHANNELS) } else { node(k - 1) }])
                    .chain([node(0), node(CHANNELS - 1), node(CHANNELS + 1), node(CHANNELS + 1)])
                    .collect();
                free.copy_from_slice(&ring);
                counts.fill(0);
                unsafe {
                    (at as *mut usize).write(free.as_ptr() as usize);
                    ((at + 8) as *mut u8).write(FIRST);
                    ((at + 12) as *mut u32).write(CHANNELS as u32);
                    ((at + 16) as *mut usize).write(counts.as_mut_ptr() as usize);
                }
                (theirs.resets)(at);
                OUT.lock().unwrap().clear();
                lists.iter_mut().enumerate().for_each(|(k, l)| (*l, l[16]) = ([0; 32], k as u64));
                let mut entries = vec![[!0u64; 16]; spans.len()];
                entries.iter_mut().for_each(|e| (e[7], e[8]) = (0, 0));
                let (lists_at, entries_at) = (lists.as_mut_ptr() as usize, entries.as_mut_ptr() as usize);
                let (mut turns, taken, gate) = (self::dice(order), AtomicUsize::new(0), Barrier::new(4));
                let mut jobs: Vec<usize> = (0..JOBS).collect();
                (0..JOBS).for_each(|k| jobs.swap(k, (k + turns(8)).min(JOBS - 1)));
                let of = Scheduler { object: at, slots_at: HEAD, slots: SLOTS, slot: theirs.slot, pass: theirs.pass };
                std::thread::scope(|s| {
                    for _ in 0..4 {
                        s.spawn(|| {
                            gate.wait();
                            while let Some(&job) = jobs.get(taken.fetch_add(1, SeqCst)) {
                                let number = job as u32;
                                for (e, span) in spans.iter().enumerate() {
                                    for (k, of_job) in [span.0, span.1].into_iter().enumerate() {
                                        if of_job == job {
                                            let entry = entries_at + e * 128;
                                            (theirs.enters[k])(at, number, entry);
                                            // (What makes a channel of no account for a job without a context, see above.)
                                            assert!(k == 1 || unsafe { ((entry + 0x30) as *const u8).read() } == 0);
                                        }
                                    }
                                }
                                let list = lists_at + job * 256;
                                match ends[job] {
                                    End::Empty if ours => unsafe { of.reports(number) },
                                    End::Empty => (theirs.empty)(at, number, list),
                                    _ => unsafe {
                                        // The last part of title+0x10E250.
                                        let slot = (theirs.slot)(at, number) as *mut u128;
                                        let mut seen = swap(slot, 0, 0);
                                        loop {
                                            if (seen >> AT) as u8 != 0 {
                                                ((list + 0x30) as *mut u64).write(0);
                                                let channel = match (seen >> CHANNEL) as u32 & 0xFF {
                                                    NO_CHANNEL => (theirs.channel)(at) & 0xFF,
                                                    channel => channel,
                                                };
                                                sends(at, channel, 1, list);
                                                (theirs.pass)(at, number, channel);
                                                break;
                                            }
                                            ((list + 0x30) as *mut u64).write((seen >> 64) as u64);
                                            let now = swap(slot, seen, seen as u64 as u128 | 2 << AT | (list as u128) << 64);
                                            if now == seen {
                                                break;
                                            }
                                            seen = now;
                                        }
                                    },
                                }
                            }
                        });
                    }
                });
                assert_eq!(*OUT.lock().unwrap(), wanted(&ends), "round {round}, ours: {ours}");
                assert!(!unsafe { of.stands() });
                let slots: Vec<_> = of.slots().collect();
                assert_eq!(slots[JOBS], (TOKEN, JOBS as u32));
                assert!((0..CHANNELS).all(|k| free[2 * k] != 0), "the ring of channels is whole");
                after.push((slots, counts, entries));
            }
            assert!(after[0] == after[1], "round {round}: what is left differs from the engine's own report");
        }
    }
}
