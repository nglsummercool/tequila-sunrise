//! `LARP_X_CONSTANTS=<file>` (tequila-sunrise): which of the constants a program reads never change.
//!
//! The title's programs carry every branch of every setting; the driver cannot know that some words of their blocks of constants are the same from the start
//! of the game to its end, and makes code for all of it, with registers for all of it. A program written for the words as they are could leave that out. This
//! only looks: in frames that have a clock ([`super::clock`]) it reads the blocks the programs are given, a part of them each time ([`ROOM`]), and keeps for
//! each word its value while that is the same, or that it changed. Once a minute the file is written anew: a line a block,
//! `<stage>=<hash> <root parameter>.<entry> <bytes> <times looked at> <words seen> <word>:<value in hex> ..`, with the words that never changed alone.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::{self, Relaxed}};
use std::sync::{Mutex, OnceLock};

use super::clock::lock;
use super::desc::Stage;

/// Bytes read in a frame, and of a block, at most. (They may lie in the card's memory: slow to read, some 50 MB a second in the worst case.)
const ROOM: u32 = 24 << 10;
pub(super) const LARGEST: u32 = 4096;
/// Programs whose blocks have a room of their own ([`THEIRS`]): the ones a form with the settings in it gained most in ([`super::recorder`]'s
/// `known`). They come late in a frame, and what the first programs of it leave of [`ROOM`] is nothing for a long time: after ten minutes of play eight of
/// these ten had not been looked at once. (This list alone says so: nothing else has to be switched on, and no file of theirs has to be there.)
const FIRST: [u64; 10] = [
    0x03e3_e267_83a5_799b, 0x1127_6d0c_8bbe_180a, 0x2dc3_64df_5d32_78b8, 0x34fb_51b8_a031_2e82, 0x6338_1c32_50b2_87fa, 0x7168_dd78_1ca7_efb9, 0x8cb2_7ccf_2d50_c606, 0x940c_2635_dc13_12f4, 0xa64f_464c_720e_baed,
    0xeab9_6ed5_d168_4967,
];
/// Their room: all their blocks in one frame (24 of them, 36 KB in the saved frames; twice as large in play they still fit in two frames).
const THEIRS: u32 = 64 << 10;
/// So many times they are looked at in every frame with a clock, and after that in one of [`THEN`]; the others 8 times, and in one of 16.
const SOON: u32 = 32;
const THEN: u32 = 4;
/// Blocks there are.
const MOST: usize = 4096;

type Key = (Stage, u64, u8, u32);

#[derive(Clone, Default)]
struct Block {
    size: u32,
    times: u32,
    /// The frame it was last looked at in.
    frame: u32,
    /// None: it changed.
    words: Vec<Option<u32>>,
}

struct Seen {
    file: PathBuf,
    blocks: Mutex<HashMap<Key, Block>>,
}

static LOOKS: AtomicBool = AtomicBool::new(false);
static LEFT: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static FRAME: AtomicU32 = AtomicU32::new(0);
/// The file is being written.
static WRITES: AtomicBool = AtomicBool::new(false);

fn seen() -> Option<&'static Seen> {
    static SEEN: OnceLock<Option<Seen>> = OnceLock::new();
    SEEN.get_or_init(|| {
        let file = std::env::var_os("LARP_X_CONSTANTS").filter(|f| !f.is_empty())?;
        Some(Seen { file: file.into(), blocks: Mutex::default() })
    })
    .as_ref()
}

/// A frame with a clock begins, or one without.
pub(super) fn frame(takes: bool) {
    if seen().is_some() {
        LEFT.iter().zip([ROOM, THEIRS]).for_each(|(left, room)| left.store(room, Relaxed));
        FRAME.fetch_add(u32::from(takes), Relaxed);
        LOOKS.store(takes, Relaxed);
    }
}

#[inline]
pub(super) fn looks() -> bool {
    LOOKS.load(Relaxed)
}

/// A program gets a block of so many bytes; `read` copies its first bytes there, if it has memory.
#[cold]
pub(super) fn gets(key: (Stage, Option<u64>, u8, u32), size: u32, read: impl FnOnce(&mut [u32]) -> bool) {
    let (Some(seen), (stage, Some(hash), slot, entry)) = (seen(), key) else { return };
    let bytes = size.min(LARGEST) & !3;
    let frame = FRAME.load(Relaxed);
    // (All recording threads come here with every block of such a frame: nobody waits for the lock when nothing more is read.)
    let theirs = stage == Stage::Compute && FIRST.binary_search(&hash).is_ok();
    let (left, soon, then) = if theirs { (&LEFT[1], SOON, THEN) } else { (&LEFT[0], 8, 16) };
    if bytes == 0 || left.load(Relaxed) < bytes {
        return;
    }
    {
        // (Nobody who records waits here: whoever finds it taken leaves the block out, and it comes in another frame.)
        let Ok(mut all) = seen.blocks.try_lock() else { return };
        let full = all.len() >= MOST;
        let block = match all.get_mut(&(stage, hash, slot, entry)) {
            Some(b) => b,
            None if full => return,
            None => all.entry((stage, hash, slot, entry)).or_default(),
        };
        // (Those looked at least go first, or a frame's last programs would never be reached; nothing is left of one all of whose words changed.)
        let turn = block.times < soon || (hash as u32 ^ entry).wrapping_add(frame).is_multiple_of(then);
        if block.frame == frame || !turn || block.times > 0 && block.words.iter().all(|w| w.is_none()) {
            return;
        }
        if left.fetch_update(Relaxed, Relaxed, |left| left.checked_sub(bytes)).is_err() {
            return;
        }
        block.frame = frame;
    }
    let mut words = [0u32; LARGEST as usize / 4];
    let words = &mut words[..bytes as usize / 4];
    if read(words)
        && let Some(block) = lock(&seen.blocks).get_mut(&(stage, hash, slot, entry))
    {
        block.hears(size, words);
    }
}

impl Block {
    fn hears(&mut self, size: u32, words: &[u32]) {
        if self.times == 0 {
            (self.size, self.words) = (size, words.iter().map(|w| Some(*w)).collect());
        }
        self.times += 1;
        // (What a shorter block does not have is not known.)
        self.size = self.size.min(size);
        self.words.truncate(words.len());
        for (is, now) in self.words.iter_mut().zip(words) {
            *is = is.filter(|w| w == now);
        }
    }
}

/// For the log, once a minute; the file is written then too, on a thread of its own. (The title's frame ends on the thread this is called on, and the
/// recording threads want the lock: it is held for a block at a time.)
pub(super) fn says() -> Option<String> {
    let seen = seen()?;
    if WRITES.swap(true, Ordering::AcqRel) {
        return None;
    }
    let made = std::thread::Builder::new().name("pc-consts".into()).spawn(move || {
        let (text, words, stay) = seen.text();
        let new = seen.file.with_extension("new");
        match std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &seen.file)) {
            Ok(()) => tracing::info!("PC renderer: constants looked at: {stay} of {words} words never changed"),
            Err(e) => tracing::warn!("PC renderer: the constants that stay: {e}"),
        }
        WRITES.store(false, Ordering::Release);
    });
    if made.is_err() {
        WRITES.store(false, Ordering::Release);
    }
    Some(format!("constants looked at: {} blocks", lock(&seen.blocks).len()))
}

impl Seen {
    /// The file's lines, how many words there are, and how many of them never changed.
    fn text(&self) -> (String, usize, usize) {
        let mut keys: Vec<Key> = lock(&self.blocks).iter().filter(|(_, b)| b.times > 0).map(|(k, _)| *k).collect();
        keys.sort_by_key(|k| (k.0, k.1, k.2, k.3));
        let (mut text, mut words, mut stay) = (String::new(), 0, 0);
        for k in &keys {
            let block = lock(&self.blocks).get(k).cloned();
            if let Some(b) = block {
                words += b.words.len();
                stay += b.words.iter().flatten().count();
                text.push_str(&row(k, &b));
            }
        }
        (text, words, stay)
    }
}

/// What the file would have now, for the tests.
#[cfg(test)]
pub(super) fn text() -> String {
    seen().map(|s| s.text().0).unwrap_or_default()
}

fn row(&(stage, hash, slot, entry): &Key, b: &Block) -> String {
    let stage = match stage {
        Stage::Compute => "cs",
        Stage::Mesh => "ms",
        Stage::Vertex => "vs",
        Stage::Pixel | Stage::Quad => "ps",
    };
    let words: String = b.words.iter().enumerate().filter_map(|(i, w)| w.map(|w| format!(" {i}:{w:x}"))).collect();
    format!("{stage}={hash:016x} {slot}.{entry} {} {} {}{words}\n", b.size, b.times, b.words.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stay_until_they_change() {
        assert!(FIRST.is_sorted());
        let mut b = Block::default();
        b.hears(16, &[1, 2, 3, 4]);
        b.hears(16, &[1, 5, 3, 4]);
        b.hears(12, &[1, 2, 3]);
        assert_eq!((b.size, b.times, &b.words[..]), (12, 3, &[Some(1), None, Some(3)][..]));
        assert_eq!(row(&(Stage::Compute, 0x5cf0, 3, 7), &b), "cs=0000000000005cf0 3.7 12 3 3 0:1 2:3\n");
        let seen = Seen { file: PathBuf::new(), blocks: Mutex::new(HashMap::from([((Stage::Compute, 9, 1, 0), b.clone()), ((Stage::Compute, 7, 1, 0), b), ((Stage::Compute, 8, 0, 0), Block::default())])) };
        let (text, words, stay) = seen.text();
        assert_eq!((words, stay, text.lines().count(), text.starts_with("cs=0000000000000007 ")), (6, 4, 2, true));
    }
}
