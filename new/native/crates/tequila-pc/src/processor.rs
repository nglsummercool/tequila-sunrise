//! How much of our work with the PC's processor runs: the sixth thread that prepares a frame, jobs that go ahead of their turn, copies, unpacking and
//! clean-up on threads of our own. All of it was made and measured on ONE processor, of sixteen cores. So it is fitted to the one that is there, and there is a
//! switch: the file `processor.txt` beside the player's settings (`LARP_X_PROCESSOR` goes before it).
//!
//! - `auto`: all of it, as far as the processor has room: with fewer than [`ROOMY`] processors the game keeps its own five threads that prepare a frame. (How
//!   many read, and which cores threads sit on, goes by the processor's size anyway: `system::helpers`, `engine::placement`, `render::driver`.)
//! - `safe`: nothing that gives the game's threads and jobs another number, order or place. The cheaper ways of preparing a frame stay.
//! - `off`: as Tequila has it: nothing is bound to cores either, and nothing measured.
//!
//! WHEN A START FAILS: before the game begins a second file ([`MARK`]) says how much runs in this start. It goes when the world was drawn for [`SURE`], or when
//! the game was closed. If it is still there at the next start, that one never came so far, and this one runs one step less, which is written into
//! `processor.txt` and stays until somebody writes `auto` there again.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

const FILE: &str = "processor.txt";
const MARK: &str = "start-not-finished.txt";
/// From so many processors on (two for a core with two hardware threads) a sixth thread that prepares a frame has room beside the game's main thread, its
/// render thread and its workers. (Tequila's own rule for more such threads: `engine::threads::default_workers`.)
const ROOMY: usize = 16;
/// The world was drawn for so long: the start went well. (What begins last begins 5 s after the world's first picture; run 62 ended after 20 s.)
const SURE: Duration = Duration::from_secs(30);

/// What hangs on a sixth thread that prepares a frame.
const SIXTH: [&str; 7] = [
    "LARP_X_MORE_RECORDERS", "LARP_X_RECORDERS_REST", "LARP_X_ASYNC_STAYS", "LARP_X_SIDE_RR", "LARP_X_ORDER_WIDE", "LARP_X_ASYNC_PLACES", "LARP_X_LIGHT_TAIL",
];
/// What gives the game's threads and jobs another order or place, or has threads of its own.
const MOVED: [&str; 9] = [
    "LARP_X_TICK_FIRST", "LARP_X_BALANCE", "LARP_X_HAND_BESIDE", "LARP_X_COPIES", "LARP_X_COPIES_FIRST", "LARP_X_ENDS_BESIDE", "LARP_X_DRIVER_ROOM", "LARP_X_READERS",
    "LARP_X_SEATS",
];
/// What only measures.
const LOOKS: [&str; 8] = [
    "LARP_X_GAP", "LARP_X_GAP_MAIN", "LARP_X_GAP_FIRSTS", "LARP_X_GAP_PHASES", "LARP_X_GAP_STEPS", "LARP_X_TICK_WAIT", "LARP_X_FRAME_PHASES", "LARP_X_RECPROF",
];
/// What is on by itself, and how it is told to be off.
const PLAIN: [(&str, &str); 3] = [("LARP_PC_JOB_ORDER", "0"), ("LARP_CORES", "free"), ("LARP_RECORD_SIDE", "0")];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Much {
    Off,
    Safe,
    Auto,
}

impl Much {
    fn named(text: &str) -> Option<Much> {
        let line = text.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#'))?;
        match line.split_whitespace().next()?.to_ascii_lowercase().as_str() {
            "auto" | "on" | "1" => Some(Much::Auto),
            "safe" => Some(Much::Safe),
            "off" | "0" => Some(Much::Off),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Much::Auto => "auto",
            Much::Safe => "safe",
            Much::Off => "off",
        }
    }

    fn less(self) -> Much {
        if self == Much::Auto { Much::Safe } else { Much::Off }
    }

    /// The variables that are taken away with so many processors.
    fn without(self, processors: usize) -> Vec<&'static str> {
        let mut all = Vec::new();
        if self < Much::Auto || processors < ROOMY {
            all.extend(SIXTH);
        }
        if self < Much::Auto {
            all.extend(MOVED);
        }
        if self == Much::Off {
            all.extend(LOOKS);
        }
        all
    }
}

/// How much runs, and whether that is less than was wanted because the start before never came into the world. `said`: the variable, `kept`: the file,
/// `failed`: what the start before left behind.
fn decide(said: Option<&str>, kept: Option<&str>, failed: Option<&str>) -> (Much, bool) {
    if let Some(much) = said.and_then(Much::named) {
        return (much, false);
    }
    let wanted = kept.and_then(Much::named).unwrap_or(Much::Auto);
    let Some(failed) = failed else { return (wanted, false) };
    // (A file nobody can read counts as `auto`: the computer went down while it was written.)
    let much = Much::named(failed).unwrap_or(Much::Auto).less().min(wanted);
    (much, much < wanted)
}

/// The text of the switch.
fn text(much: Much, failed: bool) -> String {
    let why = if failed { "# The start before this one never came into the game, so this was set one step lower by itself. Write auto to try all of it again.\r\n" } else { "" };
    format!(
        "{}\r\n{why}# How much of the added processor work runs (first line; counts from the next start on):\r\n\
         #   auto  all of it, fitted to the processor\r\n#   safe  the game's threads stay as the game has them\r\n#   off   none of it\r\n",
        much.name()
    )
}

static LEFT: OnceLock<PathBuf> = OnceLock::new();
static WAITS: AtomicBool = AtomicBool::new(false);

/// The game is about to begin; `data`: where the player's settings are. Before anything reads one of the variables above.
pub(crate) fn begins(data: &Path) {
    let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
    let said = std::env::var("LARP_X_PROCESSOR").ok();
    let (much, failed) = looked_up(data, said.as_deref());
    let gone: Vec<&str> = much.without(processors).into_iter().filter(|name| std::env::var_os(name).is_some()).collect();
    // SAFETY: this program runs on Windows alone, whose own calls keep these apart from each other.
    unsafe {
        gone.iter().for_each(|name| std::env::remove_var(name));
        if much == Much::Off {
            PLAIN.iter().for_each(|(name, off)| std::env::set_var(name, off));
        }
    }
    let six = if much == Much::Auto && processors < ROOMY { "; the game keeps its own five threads that prepare a frame, a sixth has no room" } else { "" };
    tracing::info!("the processor: {} ({FILE}), {processors} processors{six}; left out: {}", much.name(), if gone.is_empty() { "nothing".to_owned() } else { gone.join(" ") });
    if failed {
        tracing::warn!("the processor: the start before this one never came into the game: one step less of our own work with it now, \"{}\" in {FILE}", much.name());
    }
    if LEFT.set(data.join(MARK)).is_ok() {
        WAITS.store(true, Relaxed);
    }
}

/// Reads both files, and leaves them as they are to be while the game starts.
fn looked_up(data: &Path, said: Option<&str>) -> (Much, bool) {
    let (file, mark) = (data.join(FILE), data.join(MARK));
    let kept = std::fs::read(&file).ok().map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned());
    let left = std::fs::read(&mark).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    let (much, failed) = decide(said, kept.as_deref(), left.as_deref());
    if (failed || kept.is_none())
        && let Err(e) = std::fs::write(&file, text(if kept.is_none() && !failed { Much::Auto } else { much }, failed))
    {
        tracing::warn!("the processor: {} cannot be written: {e}", file.display());
    }
    if let Err(e) = std::fs::write(&mark, much.name()) {
        tracing::warn!("the processor: {} cannot be written, so nobody would know of a start that fails: {e}", mark.display());
    }
    (much, failed)
}

/// A frame is over; `world`: for how long the world has been drawn.
pub(crate) fn reached(world: Option<Duration>) {
    if WAITS.load(Relaxed) && world.is_some_and(|world| world >= SURE) && WAITS.swap(false, Relaxed) {
        // (No frame waits for the disk.)
        let _ = std::thread::Builder::new().name("pc-start-done".into()).spawn(ended);
    }
}

/// The start went well, or the game was closed.
pub(crate) fn ended() {
    WAITS.store(false, Relaxed);
    if let Some(mark) = LEFT.get() {
        _ = std::fs::remove_file(mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_goes_by_the_variable_then_the_file_then_what_failed() {
        use Much::*;
        assert_eq!(decide(None, None, None), (Auto, false));
        assert_eq!(decide(None, Some("# words\r\n\r\n Safe  please"), None), (Safe, false));
        assert_eq!(decide(None, Some("what?"), None), (Auto, false));
        assert_eq!(decide(Some("off"), Some("auto"), Some("auto")), (Off, false), "somebody who says it has it so");
        // One step less after each start that never came into the world.
        assert_eq!(decide(None, Some("auto"), Some("auto")), (Safe, true));
        assert_eq!(decide(None, Some("safe"), Some("safe")), (Off, true));
        assert_eq!(decide(None, Some("off"), Some("off")), (Off, false), "there is nothing less");
        assert_eq!(decide(None, None, Some("\0\0\0\0")), (Safe, true));
        // Somebody wrote `off` after one that failed with `auto`: that is less still.
        assert_eq!(decide(None, Some("off"), Some("auto")), (Off, false));
        for much in [Auto, Safe, Off] {
            assert_eq!([false, true].map(|failed| Much::named(&text(much, failed))), [Some(much); 2], "what is written can be read");
        }
    }

    #[test]
    fn a_small_processor_keeps_the_games_own_five_and_a_large_one_has_all() {
        use Much::*;
        assert!(Auto.without(32).is_empty() && Auto.without(16).is_empty());
        for n in [4, 8, 12, 15] {
            assert_eq!(Auto.without(n), SIXTH);
        }
        assert_eq!(Safe.without(32).len(), SIXTH.len() + MOVED.len());
        assert_eq!(Off.without(32).len(), SIXTH.len() + MOVED.len() + LOOKS.len());
        // None is in two lists, and each has a name of ours.
        let all: std::collections::BTreeSet<_> = Off.without(4).into_iter().collect();
        assert!(all.len() == Off.without(4).len() && all.iter().all(|name| name.starts_with("LARP_X_")));
    }

    #[test]
    fn a_start_that_never_came_into_the_world_is_followed_by_a_smaller_one() {
        let data = std::env::temp_dir().join(format!("tequila-processor-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let (file, mark) = (data.join(FILE), data.join(MARK));
        let kept = || Much::named(&std::fs::read_to_string(&file).unwrap()).unwrap();
        // The first start ever: the switch is there afterwards, for whoever looks for it.
        assert_eq!((looked_up(&data, None), kept()), ((Much::Auto, false), Much::Auto));
        // It went well (the mark is gone), so does the next.
        std::fs::remove_file(&mark).unwrap();
        assert_eq!((looked_up(&data, None), kept()), ((Much::Auto, false), Much::Auto));
        // That one crashed: the mark is still there.
        assert_eq!((looked_up(&data, None), kept()), ((Much::Safe, true), Much::Safe));
        std::fs::remove_file(&mark).unwrap();
        assert_eq!((looked_up(&data, None), kept()), ((Much::Safe, false), Much::Safe), "it stays so");
        assert_eq!((looked_up(&data, None), kept()), ((Much::Off, true), Much::Off));
        // A variable goes before it and leaves the file alone.
        assert_eq!((looked_up(&data, Some("auto")), kept()), ((Much::Auto, false), Much::Off));
        // The player writes `auto` again.
        std::fs::remove_file(&mark).unwrap();
        std::fs::write(&file, "\u{feff}auto\r\n").unwrap();
        assert_eq!(looked_up(&data, None), (Much::Auto, false));
        std::fs::remove_dir_all(&data).unwrap();
    }
}
