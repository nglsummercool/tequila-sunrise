//! A key for the player: F2 says "something looked wrong just now", and the log gets what the renderer counted in each frame of the seconds before
//! (tequila-sunrise). A picture fault of a tenth of a second is in no line that comes every four seconds. `LARP_X_MARK_KEY=off`: there is no such key.
//! `LARP_X_START_MARKS=1,3,6`: marks of its own as well, so many seconds after the world's first picture. (Run 73: smoke everywhere in the first seconds,
//! gone before anybody pressed a key.)
//! `LARP_X_MARK_EVERY=60`: and one whenever none was made for so many seconds of the world (10 at the least, [`MOST_REGULAR`] a run): the picture and what
//! each pass took, without the long list of what it read and wrote. (Behind each of the twelve marks of run 73 there was a frame of 36 to 61 ms, for the picture: since patch 12 the
//! thread that writes the file waits for the card, [`super::screen::Taken::here`]. The frame that counts pixels, 56 to 92 ms, comes with the player's own first mark only.)
//! (It was F8 in mk0: that one switches how the camera turns behind a car, `tequila-input\src\vehicle.rs`.)

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What is counted, since the start, in this order.
pub(super) const NAMES: [&str; 9] = [
    "draws left out",
    "dispatches left out",
    "programs waited for",
    "programs waited for in vain",
    "views of bytes written over under a draw",
    "views of textures written over under a draw",
    "granules of memory left twice",
    "shared buffers changed without a word",
    "times the upscaler began anew",
];
const KINDS: usize = NAMES.len();

/// The seconds kept, frames at the most, and those of them a mark names.
const KEPT: Duration = Duration::from_secs(5);
const MOST: usize = 1024;
const TOLD: usize = 40;
/// `VK_F2`: nothing else of ours has it.
const KEY: i32 = 0x71;

/// So many regular marks a run, some 9 MB each.
const MOST_REGULAR: u32 = 90;

struct Frame {
    ended: Instant,
    took: Duration,
    counted: [u32; KINDS],
}

#[derive(Default)]
struct Kept {
    before: Option<(Instant, [u64; KINDS])>,
    frames: VecDeque<Frame>,
    down: bool,
    marks: u32,
    /// So many of its own marks were made.
    own: usize,
    /// The last mark of any kind, and how many of the regular ones there were.
    last: Option<Instant>,
    regular: u32,
}

impl Kept {
    /// A frame ended at `now`; `all`: the counts since the start. (One that is lower than before began anew.)
    fn ends(&mut self, now: Instant, all: [u64; KINDS]) {
        if let Some((ended, before)) = self.before.replace((now, all)) {
            let counted = std::array::from_fn(|i| all[i].checked_sub(before[i]).unwrap_or(all[i]).min(u32::MAX.into()) as u32);
            self.frames.push_back(Frame { ended: now, took: now.saturating_duration_since(ended), counted });
        }
        while self.frames.len() > MOST || self.frames.front().is_some_and(|f| now.saturating_duration_since(f.ended) > KEPT) {
            self.frames.pop_front();
        }
    }

    /// Whether the key went down just now.
    fn pressed(&mut self, down: bool) -> bool {
        let was = std::mem::replace(&mut self.down, down);
        down && !was
    }

    /// Whether another of the times in `at` is over, `since` the world's first picture. (Two at once are one mark.)
    fn due(&mut self, since: Duration, at: &[Duration]) -> bool {
        let over = at.iter().filter(|t| since >= **t).count();
        let due = over > self.own;
        self.own = self.own.max(over);
        due
    }

    /// Whether it is time for a regular one: `every` behind the last mark of any kind, or behind the first frame this is asked for.
    fn regular(&mut self, now: Instant, every: Option<Duration>) -> bool {
        let Some(every) = every.filter(|_| self.regular < MOST_REGULAR) else { return false };
        now.saturating_duration_since(*self.last.get_or_insert(now)) >= every
    }

    /// What stands out in the frames before `now`: those that took half as long again as the middle one, and counts over twice their middle.
    fn says(&self, now: Instant) -> String {
        let middle = |mut all: Vec<u64>| {
            all.sort_unstable();
            all.get(all.len() / 2).copied().unwrap_or(0)
        };
        let usual = middle(self.frames.iter().map(|f| f.took.as_micros() as u64).collect());
        let usually: [u64; KINDS] = std::array::from_fn(|i| middle(self.frames.iter().map(|f| f.counted[i].into()).collect()));
        let mut text = format!("{} frames of {:.1} ms in the middle", self.frames.len(), usual as f64 / 1000.0);
        for (i, name) in NAMES.iter().enumerate() {
            let sum: u64 = self.frames.iter().map(|f| u64::from(f.counted[i])).sum();
            if sum != 0 {
                text.push_str(&format!(", {sum} {name}"));
            }
        }
        let mut told = 0;
        for f in self.frames.iter().rev() {
            let mut says: Vec<String> = Vec::new();
            if f.took.as_micros() as u64 * 2 > usual * 3 {
                says.push(format!("took {:.1} ms", f.took.as_secs_f64() * 1000.0));
            }
            says.extend((0..KINDS).filter(|&i| u64::from(f.counted[i]) > 2 * usually[i]).map(|i| format!("{} {}", f.counted[i], NAMES[i])));
            if says.is_empty() {
                continue;
            }
            told += 1;
            if told > TOLD {
                text.push_str("; and more before that");
                break;
            }
            text.push_str(&format!("; {:.2} s before: {}", now.saturating_duration_since(f.ended).as_secs_f64(), says.join(", ")));
        }
        text
    }
}

fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_X_MARK_KEY").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")))
}

/// The seconds of `LARP_X_START_MARKS`, eight at the most and none later than a minute; what is no such number is left out.
fn seconds(text: &str) -> Vec<Duration> {
    text.split(',').filter_map(|s| s.trim().parse::<f32>().ok()).filter(|s| (0.0..=60.0).contains(s)).take(8).map(Duration::from_secs_f32).collect()
}

fn start_marks() -> &'static [Duration] {
    static AT: OnceLock<Vec<Duration>> = OnceLock::new();
    AT.get_or_init(|| std::env::var("LARP_X_START_MARKS").map(|v| seconds(&v)).unwrap_or_default())
}

fn regularly(text: &str) -> Option<Duration> {
    text.trim().parse::<u64>().ok().filter(|s| *s != 0).map(|s| Duration::from_secs(s.max(10)))
}

fn mark_every() -> Option<Duration> {
    static EVERY: OnceLock<Option<Duration>> = OnceLock::new();
    *EVERY.get_or_init(|| std::env::var("LARP_X_MARK_EVERY").ok().and_then(|v| regularly(&v)))
}

/// The window in front is ours.
fn in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: plain questions about a window; `process` is there for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
    process == std::process::id()
}

/// A frame is over; `all`: what [`NAMES`] counted since the start.
pub(super) fn frame(all: [u64; KINDS]) {
    crate::processor::reached(super::frames::world_for());
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    if !wanted() {
        return;
    }
    let mut kept = KEPT.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    kept.ends(now, all);
    // SAFETY: a question about a key.
    let down = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(KEY) } < 0;
    let pressed = kept.pressed(down) && in_front();
    // (`due` last: it uses the mark up.)
    let since = super::frames::world_for().filter(|since| super::frames::world_now() && in_front() && kept.due(*since, start_marks()));
    let regular = super::frames::world_now() && kept.regular(now, mark_every()) && in_front();
    if pressed || since.is_some() || regular {
        kept.last = Some(now);
        let whole = pressed || since.is_some();
        // (Counted only here: behind another window it stays due, frame after frame, and none is made.)
        kept.regular += u32::from(!whole);
        kept.marks += 1;
        // (This frame's picture is over: a frame soon after it is written down whole, what each pass took and what it read and wrote.)
        let written = if super::clock::keyed(!pressed) | (whole && super::listmap::keyed()) { "; one of the next frames is written down" } else { "" };
        let whose = match since {
            Some(since) if !pressed => format!("of its own, {:.1} s after the world's first picture", since.as_secs_f32()),
            _ if !whole => "of its own, the regular one".into(),
            _ => "of the player's (F2)".into(),
        };
        tracing::info!("PC renderer: MARK {} {whose}: {}{written}", kept.marks, kept.says(now));
        crate::screenshot::mark(kept.marks);
        // (So that the player knows it was heard: Windows' own short sound, which nobody waits for.)
        // SAFETY: a plain call.
        if pressed {
            unsafe { windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0x40) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_names_the_frames_that_stand_out() {
        let mut k = Kept::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut all = [0u64; KINDS];
        for n in 0..800 {
            // (Ten milliseconds each; views of bytes go over in every frame, once a lot of them, and once a draw is left out in a long frame.)
            all[4] += if n == 790 { 50 } else { 3 };
            all[0] += u64::from(n == 795);
            k.ends(at(10 * n + if n >= 795 { 20 } else { 0 }), all);
        }
        let now = at(8010);
        assert!(k.frames.len() <= 502, "{}", k.frames.len());
        let says = k.says(now);
        assert!(says.contains("of 10.0 ms in the middle, 1 draws left out, ") && says.contains("; 0.04 s before: took 30.0 ms, 1 draws left out; "), "{says}");
        assert!(says.contains(" s before: 50 views of bytes written over under a draw") && says.matches(" s before: ").count() == 2, "{says}");
        // A count that began anew.
        assert_eq!(all[0], 1);
        k.ends(at(8020), [2; KINDS]);
        assert_eq!(k.frames.back().map(|f| f.counted), Some(std::array::from_fn(|kind| if kind == 0 { 1 } else { 2 })));
    }

    #[test]
    fn marks_of_its_own_come_once_each() {
        let at = seconds("1, 3,x,6,-2,90,");
        assert_eq!(at, [1, 3, 6].map(Duration::from_secs));
        let mut k = Kept::default();
        let seen: Vec<bool> = [0.0, 0.9, 1.0, 1.1, 2.9, 7.0, 7.1, 900.0].into_iter().map(|s| k.due(Duration::from_secs_f32(s), &at)).collect();
        // (3 and 6 were over at once, behind a long frame: one mark.)
        assert_eq!(seen, [false, false, true, false, false, true, false, false]);
        assert!(!Kept::default().due(Duration::from_secs(5), &seconds("")));
    }

    #[test]
    fn a_regular_mark_comes_when_none_was_made_for_so_long() {
        assert_eq!([regularly("60"), regularly("3"), regularly("0"), regularly("x")], [Some(Duration::from_secs(60)), Some(Duration::from_secs(10)), None, None]);
        let (mut k, start, every) = (Kept::default(), Instant::now(), Some(Duration::from_secs(60)));
        let at = |s: u64| start + Duration::from_secs(s);
        assert!(!k.regular(at(0), None) && !k.regular(at(0), every) && !k.regular(at(59), every) && k.regular(at(60), every));
        // (Due as long as none is made: what is not made does not count.)
        assert!((61..300).all(|s| k.regular(at(s), every)) && k.regular == 0);
        // (Whoever marks says when: the player's own puts the next one off.)
        k.last = Some(at(90));
        assert!(!k.regular(at(120), every) && k.regular(at(150), every));
        k.regular = MOST_REGULAR;
        assert!(!k.regular(at(9000), every));
    }

    #[test]
    fn a_key_that_is_held_marks_once() {
        let mut k = Kept::default();
        let seen: Vec<bool> = [false, true, true, false, true].into_iter().map(|down| k.pressed(down)).collect();
        assert_eq!(seen, [false, true, false, false, true]);
    }
}
