//! What each of the card's queues was at when the card stopped (tequila-sunrise).
//!
//! A card that reads an address with nothing behind it takes the whole device with it, and all that is left is one number (run 52, frame 31308: 0x887A0006,
//! and nobody could say in which pass). So each list of ours has the card write two words: one when it comes to the list, one when all of the list is over.
//! They lie in memory of this process and not of the device's, so they are there afterwards. What is in a list (which programs, in which order, how often)
//! is noted while it is recorded. When the device is gone, the lists that began and did not end are named, for each queue ([`tell`]).
//!
//! The card waits for nothing here, and it is two words a list, about 230 a frame. `LARP_PC_RENDER_LAST_WORDS=0`: none of it. `=steps`: two words at each
//! change of programs as well, which say how far in the list the card was; that is some thousands a frame, and for a hunt only.
use std::ffi::c_void;
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
use windows::core::Interface;

use super::recorder::Open;
use crate::d3d::err;

/// Lists that have words, by their number: the engine's, then the window's (as in [`super::work`]).
const ALL: usize = 2048 + 64;
/// The words of a list: it began, it is over, the last change of programs the card came to, and the last one all before which was over.
const WORDS: usize = 4;
/// So many changes of programs are kept of a list.
const MOST: usize = 4096;
/// So many lists are told of for each queue, and so many programs of each.
const LISTS_TOLD: usize = 6;
const PROGRAMS_TOLD: usize = 48;
/// Memory is opened for the card in pieces of this.
const BYTES: usize = 64 << 10;
const _: () = assert!(ALL * WORDS * 4 <= BYTES);

/// Draws or dispatches in a row by the same programs.
#[derive(Clone, Copy)]
struct Run {
    programs: [Option<u64>; 3],
    times: u32,
}

/// What a list has in it, noted while it is recorded.
#[derive(Default)]
pub(crate) struct Did {
    runs: Vec<Run>,
    /// Changes of programs past [`MOST`].
    more: u32,
}

/// What was in a list that went to a queue.
#[derive(Default)]
struct Sent {
    /// Which time it was begun, as the card's words have it (0: it never went anywhere).
    nth: u32,
    queue: usize,
    /// The how manieth of all, its name ([`Open::name`]), and the frame the engine was at.
    order: u64,
    name: u64,
    frame: u64,
    did: Did,
}

struct Words {
    /// (Kept: the card writes there.)
    _heap: ID3D12Heap,
    _buffer: ID3D12Resource,
    va: u64,
    /// The words, for the processor.
    seen: usize,
    /// How often each list was begun.
    nth: Box<[AtomicU32]>,
    sent: Box<[Mutex<Sent>]>,
    order: AtomicU64,
}

// SAFETY: D3D12 objects are free-threaded; the memory is there for good, and only read here.
unsafe impl Send for Words {}
// SAFETY: as above.
unsafe impl Sync for Words {}

static HERE: OnceLock<Option<Words>> = OnceLock::new();

fn asked() -> &'static str {
    static ASKED: OnceLock<String> = OnceLock::new();
    ASKED.get_or_init(|| std::env::var("LARP_PC_RENDER_LAST_WORDS").unwrap_or_default().trim().to_ascii_lowercase())
}

fn steps() -> bool {
    static STEPS: OnceLock<bool> = OnceLock::new();
    *STEPS.get_or_init(|| asked() == "steps")
}

/// Before the first list is made.
pub(super) fn start(device: &ID3D12Device) {
    if matches!(asked(), "0" | "off" | "false" | "no") {
        return;
    }
    HERE.get_or_init(|| match Words::new(device) {
        Ok(words) => {
            tracing::info!("PC renderer: each list has the card write down where it is{} (LARP_PC_RENDER_LAST_WORDS)", if steps() { ", and each change of programs" } else { "" });
            Some(words)
        }
        Err(why) => {
            tracing::warn!(why, "PC renderer: if the card stops nobody will know in which list");
            None
        }
    });
}

#[inline]
fn here() -> Option<&'static Words> {
    HERE.get()?.as_ref()
}

static STOPPED: AtomicBool = AtomicBool::new(false);

/// The device is gone. What was noted so far stays as it is: every fence says then that all is through, so the lists the card was at are given back and
/// begun anew (Direct3D lets one), and the engine goes on for some hundred milliseconds before a present fails and [`tell`] is asked.
pub(super) fn stopped() {
    STOPPED.store(true, Relaxed);
}

/// The same as [`here`], as long as there is a card that writes.
#[inline]
fn noting() -> Option<&'static Words> {
    here().filter(|_| !STOPPED.load(Relaxed))
}

impl Words {
    fn new(device: &ID3D12Device) -> Result<Words, String> {
        // SAFETY: plain questions and creations; the memory is ours, new, and stays.
        unsafe {
            let mut can = D3D12_FEATURE_DATA_D3D12_OPTIONS3::default();
            device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS3, (&raw mut can).cast(), size_of_val(&can) as u32).map_err(err("what lists can write"))?;
            let both = D3D12_COMMAND_LIST_SUPPORT_FLAG_DIRECT.0 | D3D12_COMMAND_LIST_SUPPORT_FLAG_COMPUTE.0;
            if can.WriteBufferImmediateSupportFlags.0 & both != both {
                return Err("this card's lists cannot write a word".into());
            }
            let at = VirtualAlloc(None, BYTES, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
            if at.is_null() {
                return Err("no memory for the card's words".into());
            }
            // (As [`crate::system::pieces`] opens the title's. Memory of the device's own may be gone together with it.)
            let heap = super::under_recorder::open(device, at as usize, BYTES).map_err(err("memory for the card's words"))?;
            let desc = super::space::buffer_desc(BYTES as u64, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER);
            let mut buffer: Option<ID3D12Resource> = None;
            device.CreatePlacedResource(&heap, 0, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer).map_err(err("a buffer for the card's words"))?;
            let buffer = buffer.ok_or("no buffer for the card's words")?;
            Ok(Words {
                va: buffer.GetGPUVirtualAddress(),
                _heap: heap,
                _buffer: buffer,
                seen: at as usize,
                nth: (0..ALL).map(|_| AtomicU32::new(0)).collect(),
                sent: (0..ALL).map(|_| Mutex::default()).collect(),
                order: AtomicU64::new(0),
            })
        }
    }

    /// The card writes `value` into word `which` of a list: as soon as it comes there, or (`over`) when all before is done. Neither makes it wait.
    fn write(&self, list: &ID3D12GraphicsCommandList7, number: usize, which: usize, value: u32, over: bool) {
        let what = D3D12_WRITEBUFFERIMMEDIATE_PARAMETER { Dest: self.va + 4 * (WORDS * number + which) as u64, Value: value };
        let how = if over { D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_OUT } else { D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN };
        // SAFETY: a list that is open; a word of ours.
        unsafe { list.WriteBufferImmediate(1, &what, Some(&how)) };
    }

    fn word(&self, number: usize, which: usize) -> u32 {
        // SAFETY: inside our memory, which the card may write at any time.
        unsafe { ((self.seen + 4 * (WORDS * number + which)) as *const u32).read_volatile() }
    }
}

/// List `number` was opened.
#[inline]
pub(super) fn begins(list: &ID3D12GraphicsCommandList7, number: usize) {
    let Some(words) = noting().filter(|_| number < ALL) else { return };
    // (Nought is no time: memory begins with it.)
    let nth = words.nth[number].load(Relaxed).wrapping_add(1).max(1);
    words.nth[number].store(nth, Relaxed);
    words.write(list, number, 0, nth, false);
    if steps() {
        words.write(list, number, 2, 0, false);
        words.write(list, number, 3, 0, true);
    }
}

/// It is closed next.
#[inline]
pub(super) fn ends(list: &ID3D12GraphicsCommandList7, number: usize) {
    if let Some(words) = here().filter(|_| number < ALL) {
        words.write(list, number, 1, words.nth[number].load(Relaxed), true);
    }
}

/// A draw or a dispatch by these programs comes next.
#[inline]
pub(super) fn does(open: &mut Open, programs: [Option<u64>; 3]) {
    let Some(words) = noting() else { return };
    let did = &mut open.did;
    if let Some(last) = did.runs.last_mut()
        && last.programs == programs
    {
        last.times += 1;
        return;
    }
    if did.runs.len() == MOST {
        did.more += 1;
        return;
    }
    if did.runs.is_empty() {
        did.runs.reserve(64);
    }
    did.runs.push(Run { programs, times: 1 });
    if steps() && open.number < ALL {
        let n = did.runs.len() as u32;
        words.write(&open.list, open.number, 3, n, true);
        words.write(&open.list, open.number, 2, n, false);
    }
}

/// List `number` goes to one of the card's queues.
pub(super) fn goes(queue: usize, number: usize, name: u64, did: Did) {
    let Some(words) = noting().filter(|_| number < ALL) else { return };
    let (nth, order) = (words.nth[number].load(Relaxed), words.order.fetch_add(1, Relaxed) + 1);
    *words.sent[number].lock().unwrap_or_else(PoisonError::into_inner) = Sent { nth, queue, order, name, frame: super::frames::now(), did };
}

/// A list as it is found when the card has stopped.
struct Found<'a> {
    sent: &'a Sent,
    /// Its words, and which time it was begun last.
    words: [u32; WORDS],
    nth: u32,
}

impl Found<'_> {
    /// (One that was begun anew since was through.)
    fn is_over(&self) -> bool {
        self.nth != self.sent.nth || self.words[1] == self.sent.nth
    }

    fn began(&self) -> bool {
        self.words[0] == self.sent.nth
    }
}

fn queue_name(queue: usize) -> &'static str {
    match queue {
        0 => "graphics",
        1..=4 => "compute, the engine's",
        5 => "builds beside the graphics queue",
        6 => "compute, the end of a frame",
        7 => "graphics, the end of a frame",
        _ => "the window's",
    }
}

/// The programs around number `at` of a list, or all from its beginning on.
fn programs(did: &Did, at: Option<usize>) -> String {
    let from = at.map_or(0, |at| at.saturating_sub(PROGRAMS_TOLD / 2));
    let mut text = String::new();
    for (i, run) in did.runs.iter().enumerate().skip(from).take(PROGRAMS_TOLD) {
        let names: Vec<String> = run.programs.iter().flatten().map(|hash| format!("{hash:016x}")).collect();
        let names = if names.is_empty() { "?".into() } else { names.join("+") };
        let _ = write!(text, " {i}:{names} x{}{}", run.times, if at == Some(i) { " <- HERE" } else { "" });
    }
    let left = (did.runs.len() + did.more as usize).saturating_sub(from + PROGRAMS_TOLD);
    if left != 0 {
        let _ = write!(text, " and {left} more changes");
    }
    if text.is_empty() { " none noted (copies, clears, DLSS or work of our own)".into() } else { text }
}

/// What is said of them, a line each. `steps`: the last two words count.
fn lines(all: &[Found], steps: bool) -> Vec<String> {
    let mut text = Vec::new();
    let mut queues: Vec<usize> = all.iter().map(|f| f.sent.queue).collect();
    queues.sort_unstable();
    queues.dedup();
    for queue in queues {
        let mut of: Vec<&Found> = all.iter().filter(|f| f.sent.queue == queue).collect();
        of.sort_unstable_by_key(|f| f.sent.order);
        let (over, open): (Vec<&Found>, Vec<&Found>) = of.into_iter().partition(|f| f.is_over());
        let under_way: Vec<&&Found> = open.iter().filter(|f| f.began()).collect();
        let last = over.last().map_or("none that is known".into(), |f| format!("list {} of frame {}", f.sent.name, f.sent.frame));
        text.push(format!(
            "last words: queue {queue} ({}): {} lists under way, {} not begun; the last that was over: {last}",
            queue_name(queue),
            under_way.len(),
            open.len() - under_way.len()
        ));
        for f in under_way.iter().take(LISTS_TOLD) {
            let at = (steps && f.words[2] != 0).then(|| f.words[2] as usize - 1);
            let over = if steps { format!(", {} of its changes of programs were over", f.words[3].saturating_sub(1)) } else { String::new() };
            text.push(format!("last words: UNDER WAY on queue {queue} ({}): list {} of frame {}{over}; its programs:{}", queue_name(queue), f.sent.name, f.sent.frame, programs(&f.sent.did, at)));
        }
    }
    text
}

/// The device is gone: what each queue was at goes into the log.
pub(super) fn tell() {
    let Some(words) = here() else { return };
    // (Nobody waits for a lock when everything has stopped.)
    let sent: Vec<_> = words.sent.iter().enumerate().filter_map(|(n, sent)| Some((n, sent.try_lock().ok()?))).filter(|(_, sent)| sent.nth != 0).collect();
    let all: Vec<Found> =
        sent.iter().map(|(n, sent)| Found { sent, words: std::array::from_fn(|which| words.word(*n, which)), nth: words.nth[*n].load(Relaxed) }).collect();
    for line in lines(&all, steps()) {
        tracing::error!("PC renderer: {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(nth: u32, queue: usize, order: u64, runs: &[(u64, u32)]) -> Sent {
        let runs = runs.iter().map(|&(hash, times)| Run { programs: [Some(hash), None, None], times }).collect();
        Sent { nth, queue, order, name: 100 + order, frame: 7, did: Did { runs, more: 0 } }
    }

    #[test]
    fn the_lists_that_began_and_did_not_end_are_named() {
        let all = [sent(3, 0, 1, &[(1, 1)]), sent(5, 0, 2, &[(0xAB, 2), (0xCD, 9)]), sent(2, 0, 3, &[]), sent(9, 4, 4, &[(0xEF, 1)]), sent(4, 4, 5, &[])];
        // Over; under way; not begun (its words are of the time before); begun anew since, so it was over; under way.
        let words = [[3, 3, 0, 0], [5, 4, 2, 2], [1, 1, 0, 0], [9, 8, 0, 0], [4, 3, 0, 0]];
        let nth = [3, 5, 2, 10, 4];
        let found = |steps| lines(&all.iter().zip(words).zip(nth).map(|((sent, words), nth)| Found { sent, words, nth }).collect::<Vec<_>>(), steps);
        let text = found(false);
        assert_eq!(text.len(), 4, "{text:?}");
        assert!(text[0].contains("queue 0 (graphics): 1 lists under way, 1 not begun; the last that was over: list 101 of frame 7"), "{}", text[0]);
        assert!(text[1].contains("list 102 of frame 7; its programs: 0:00000000000000ab x2 1:00000000000000cd x9"), "{}", text[1]);
        assert!(text[2].contains("queue 4") && text[2].contains("list 104") && text[3].contains("list 105") && text[3].contains("none noted"), "{text:?}");
        // With a word at each change of programs it is known which of them.
        assert!(found(true)[1].contains("1 of its changes of programs were over") && found(true)[1].contains("1:00000000000000cd x9 <- HERE"), "{:?}", found(true));
    }

    #[test]
    fn a_long_list_is_told_around_the_place_the_card_was_at() {
        let runs: Vec<Run> = (0..500).map(|n| Run { programs: [Some(n), Some(1), None], times: 1 }).collect();
        let did = Did { runs, more: 3 };
        let text = programs(&did, Some(300));
        assert!(text.contains(" 300:000000000000012c+0000000000000001 x1 <- HERE") && text.contains(" 276:") && !text.contains(" 275:"), "{text}");
        assert!(text.ends_with("and 179 more changes"), "{text}");
        assert!(programs(&did, None).starts_with(" 0:0000000000000000+"));
    }

    #[test]
    fn the_card_writes_where_it_is() {
        let Some(gpu) = super::super::testgpu::Gpu::get() else { return };
        let words = Words::new(&gpu.device).expect("words");
        gpu.run(|list| {
            words.write(list, 5, 0, 77, false);
            words.write(list, 5, 1, 78, true);
        });
        assert_eq!([0, 1, 2].map(|which| words.word(5, which)), [77, 78, 0]);
        assert_eq!(gpu.complaints(), Vec::<String>::new());
    }
}
