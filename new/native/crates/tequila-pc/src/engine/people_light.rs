//! Light on people and cars that move follows them sooner (`LARP_X_PEOPLE_LIGHT=10`, any number from 4 to 15; `1` is 10; off without it).
//!
//! The bounce light of a pixel (`34fb51b8`, `CS_ScreenProbes_TemporalResolve`) is a mean over up to 16 frames. The title has a number of its own for people
//! and cars (stencil classes 1 and 2) and has it at 16 like the one for everything else, so somebody who walks from the light into the shade takes the old
//! light along. Here `256 + N` goes in the place of that one 16. Our form of the program reads it as: 16 while the thing stands still in the world, down to
//! N as it moves (all the way from about two pixels a frame on; the camera's own motion does not count). Reflections stay as they are.
//!
//! A form that does not know the mark takes it for "no limit", and the count cannot pass 16 there: nothing changes without our program in the folder.
//! The program asks for the mark exactly, for the title itself has 16, 1 at a reset, and 65536 while it is paused and the camera stands.
//!
//! The title loads its tuning numbers some seconds after its start and puts its 16 back (0x5787fc0; in 11 of 11 runs of the older version), so the number is
//! looked at after every frame. Only the title's 16 is ever replaced. THE PICTURE CHANGES: a little more grain on moving people near lamps.
//!
//! From tequila-sunrise (`EXP_PEOPLE_LIGHT`, `larp-hle/src/people_light.rs`), GPL-3.0-or-later.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

const SWITCH: &str = "LARP_X_PEOPLE_LIGHT";
/// The count for people and cars (`.data`, i32); the one for everything else lies right before it.
const PEOPLE: usize = 0x06B4_DC80;
/// The two instructions that read them for the program: `mov ecx, [..dc7c]`, `mov ebp, [..dc80]`.
const READ: [(usize, [u8; 6]); 2] = [
    (0x0356_6DCA, [0x8B, 0x0D, 0xAC, 0x6E, 0x5E, 0x03]),
    (0x0356_6DF9, [0x8B, 0x2D, 0x81, 0x6E, 0x5E, 0x03]),
];
/// The title's own.
const TITLE: u32 = 16;
/// Tells our program "only while it moves".
const MARK: u32 = 256;
/// The frames after which the log says how it went: three minutes of play or so.
const SAY_AFTER: u32 = 10_000;

/// Where the number is (nought: not asked for), and what goes there.
static AT: AtomicUsize = AtomicUsize::new(0);
static OURS: AtomicU32 = AtomicU32::new(0);
static SEEN: Seen = Seen::new();

/// The number to write, if the switch asks for one; the text back if it says something else.
fn asked(said: &str) -> Result<Option<u32>, &str> {
    match said.trim() {
        "" | "0" | "off" => Ok(None),
        "1" | "on" => Ok(Some(MARK + 10)),
        other => match other.parse::<u32>() {
            Ok(n) if (4..=15).contains(&n) => Ok(Some(MARK + n)),
            _ => Err(other),
        },
    }
}

/// What was found after the frames so far.
struct Seen {
    frames: AtomicU32,
    /// So many times the title's 16 gave way to ours.
    put: AtomicU32,
    /// After so many frames there was a number that is neither.
    other: AtomicU32,
}

impl Seen {
    const fn new() -> Seen {
        Seen {
            frames: AtomicU32::new(0),
            put: AtomicU32::new(0),
            other: AtomicU32::new(0),
        }
    }

    /// Looks at the number after a frame; what there is to say of it.
    fn look(&self, number: &AtomicU32, ours: u32) -> Option<String> {
        let frames = self.frames.fetch_add(1, Relaxed).wrapping_add(1);
        let n = ours - MARK;
        let mut line = None;
        match number.compare_exchange(TITLE, ours, Relaxed, Relaxed) {
            Ok(_) => {
                let put = self.put.fetch_add(1, Relaxed) + 1;
                line = (put <= 4).then(|| {
                    format!("people light: the bounce light of moving people and cars is a mean of {n} frames, not {TITLE} (written {put} times so far, now after frame {frames}; {SWITCH})")
                });
            }
            Err(there) if there != ours => {
                line = (self.other.fetch_add(1, Relaxed) == 0)
                    .then(|| format!("people light: the title's count is {there} now, neither {TITLE} nor ours; left alone ({SWITCH})"));
            }
            Err(_) => {}
        }
        if frames == SAY_AFTER {
            return Some(format!(
                "people light: over {frames} frames the title's {TITLE} was replaced {} times, another number was there after {} ({SWITCH}; it shows only with our 34fb51b8 in the folder of programs)",
                self.put.load(Relaxed),
                self.other.load(Relaxed)
            ));
        }
        line
    }
}

/// After a frame of the world's.
pub(super) fn frame() {
    let at = AT.load(Relaxed);
    if at == 0 {
        return;
    }
    // SAFETY: `install` compared the code that reads this number; an aligned i32 of the program's writable data, mapped for good.
    let number = unsafe { AtomicU32::from_ptr(at as *mut u32) };
    if let Some(line) = SEEN.look(number, OURS.load(Relaxed)) {
        tracing::info!("{line}");
    }
}

/// Has the number looked after from the first frame on, if it is asked for. The program of this build is mapped at `base`, for good.
pub(super) fn install(base: usize) {
    let said = std::env::var(SWITCH).unwrap_or_default();
    let ours = match asked(&said) {
        Ok(None) => return,
        Ok(Some(ours)) => ours,
        Err(said) => {
            tracing::warn!(
                "people light: {SWITCH}={said} is not known (4 to 15, 1 for 10, 0); it stays as the title has it"
            );
            return;
        }
    };
    if !READ
        .iter()
        .all(|(at, code)| super::image::matches(base, *at, code))
    {
        tracing::warn!(
            "people light: the game's code is not the one read; it stays as the title has it"
        );
        return;
    }
    OURS.store(ours, Relaxed);
    AT.store(base + PEOPLE, Relaxed);
    tracing::info!(
        "people light: {SWITCH}={}: on, from the first frame of the world",
        ours - MARK
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_on_people_is_the_title_s_unless_asked() {
        for off in ["", " ", "0", "off"] {
            assert_eq!(asked(off), Ok(None));
        }
        for (said, number) in [("1", 266), (" 10 ", 266), ("4", 260), ("15", 271)] {
            assert_eq!(asked(said), Ok(Some(number)));
        }
        for wrong in ["2", "3", "16", "266", "-8", "x"] {
            assert_eq!(asked(wrong), Err(wrong));
        }
    }

    #[test]
    fn the_two_instructions_read_the_two_counts() {
        for ((at, code), count) in READ.iter().zip([PEOPLE - 4, PEOPLE]) {
            let ahead = i32::from_le_bytes(code[2..].try_into().unwrap());
            assert_eq!((at + 6).wrapping_add_signed(ahead as isize), count);
        }
        assert_eq!(PEOPLE % 4, 0);
    }

    #[test]
    fn only_the_title_s_sixteen_gives_way_and_the_log_says_how_often() {
        let (seen, number) = (Seen::new(), AtomicU32::new(TITLE));
        assert!(
            seen.look(&number, 266)
                .unwrap()
                .contains("mean of 10 frames")
        );
        assert_eq!((number.load(Relaxed), seen.look(&number, 266)), (266, None));
        // The title loads its numbers again.
        number.store(TITLE, Relaxed);
        assert!(seen.look(&number, 266).unwrap().contains("written 2 times"));
        // Another number of the title's: left alone, said once.
        for (n, says) in [(12, true), (1, false), (65536, false)] {
            number.store(n, Relaxed);
            assert_eq!(
                (seen.look(&number, 266).is_some(), number.load(Relaxed)),
                (says, n)
            );
        }
        number.store(266, Relaxed);
        let lines: Vec<_> = (6..SAY_AFTER + 50)
            .filter_map(|_| seen.look(&number, 266))
            .collect();
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("replaced 2 times, another number was there after 3 "),
            "{}",
            lines[0]
        );
    }

    /// The frames in the mean for a person or car, as our program works them out (`count`: how many there are).
    fn mean_of(all: i32, people: i32, moving: f32, count: i32) -> i32 {
        let sooner = count.min(all - ((all - (people & 255)).max(0) as f32 * moving) as i32);
        if people >> 8 == 1 {
            sooner.max(1)
        } else {
            count.min(people)
        }
    }

    #[test]
    fn only_what_moves_has_the_shorter_mean() {
        for n in 4..=15 {
            for count in 1..=16 {
                assert_eq!(mean_of(16, 256 + n, 0.0, count), count);
                assert_eq!(mean_of(16, 256 + n, 1.0, count), count.min(n));
                assert!(
                    [1, 16, 65536]
                        .iter()
                        .all(|&all| mean_of(all, 256 + n, 0.5, count) >= 1)
                );
            }
        }
        // The title's own numbers are never taken for the mark.
        for people in [1, 16, 65536] {
            assert_eq!(mean_of(16, people, 1.0, 16), 16.min(people));
        }
    }
}
