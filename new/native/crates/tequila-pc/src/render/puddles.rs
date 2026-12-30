//! `LARP_X_PUDDLES=1` (unset or `0`: off): the title's puddle detector runs only when what it sees may be another picture.
//!
//! Each frame the title draws the world around the player from above into 64 x 64 pixels (`PS_PuddleDetect_*`, up to 617 draws and 935,000 triangles,
//! 0.30 ms of an RTX 5080 in the open), and a program (`PuddleDetectCS`) makes 4,096 bytes of it for the processor: how deep the puddle is under a foot
//! or a wheel. Nothing on the screen comes from it. Puddles stand still, and the title itself puts that camera on a grid as wide as a pixel (15 m / 64 =
//! 0.23 m) so that the picture stays the same inside a cell. So while the camera stays where it is, the draws AND the dispatch are left out, and the
//! title goes on reading what the last runs wrote. The clear, the barriers and the ring of three buffers go on as they are.
//!
//! It runs for [`MOVED`] passes when the camera moved (three buffers, and the title may be up to two frames ahead with the place we read), for
//! [`RING`] passes every [`EVERY`] ones or after [`LATEST`] (rain fills puddles, things drive over them), and always while a draw had no pipeline yet
//! or the title drew nothing.
//!
//! Whatever is not as expected (other code at the places the addresses come from, draws and dispatch in different contexts, another number of groups)
//! has it run as always for the rest of the run, which the log says once. Nothing is written into the title's memory.
use std::sync::OnceLock;
use std::time::Duration;

use super::super::{hooks, sides};
use super::*;

/// `PuddleDetectCS`, and how many groups the title has it do.
pub(super) const DETECT: u64 = 0x7933_a53d_52c6_862f;
const GROUPS: [u32; 3] = [8, 8, 1];

/// So many buffers take turns; each has to be written.
const RING: u32 = 3;
/// So many passes run when the camera moved.
const MOVED: u32 = RING + 2;
/// So many passes may be left out in a row, and for so long.
const EVERY: u32 = 30;
const LATEST: Duration = Duration::from_secs(1);
/// So many passes are watched first: draws and dispatch, one behind the other in one context.
const LEARNS: u32 = 300;
/// The camera stands still if it moved by less than this part of a pixel, and up or down by less than so many metres (height only decides what is cut
/// off, two metres above and below the player).
const PART: f32 = 0.02;
const HEIGHT: f32 = 0.05;

/// In the title's image: where the square's middle is, whether there is one, its size, and the two targets.
mod rva {
    pub const MIDDLE: usize = 0x84D_B910;
    pub const THERE: usize = 0x84D_B920;
    pub const SIZE: usize = 0x84D_B930;
    pub const DEPTH: usize = 0x84D_B940;
    pub const COLOUR: usize = 0x84D_B948;
    /// The instructions that name them, as 1.0.2.1 has them.
    pub const NAMED: [(usize, &[u8]); 5] = [
        (0x65_592A, &[0xC5, 0xF8, 0x29, 0x05, 0xDE, 0x5F, 0xE8, 0x07]),
        (0x65_5924, &[0x88, 0x05, 0xF6, 0x5F, 0xE8, 0x07]),
        (0x65_55F4, &[0xC5, 0xF8, 0x29, 0x05, 0x34, 0x63, 0xE8, 0x07]),
        (0x122_DA73, &[0x48, 0x8B, 0x3D, 0xC6, 0xDE, 0x2A, 0x07]),
        (0x122_DA7A, &[0x4C, 0x8B, 0x35, 0xC7, 0xDE, 0x2A, 0x07]),
    ];
}

/// Whether it was asked for at all.
#[inline]
pub(in crate::render) fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let asked = std::env::var("LARP_X_PUDDLES").is_ok_and(|v| v.trim() == "1");
        if asked {
            tracing::info!("PC renderer: LARP_X_PUDDLES=1: the puddle detector is to run only when its camera moved, and every {EVERY} passes");
        }
        asked
    })
}

/// The image, if its code names the places above.
fn image() -> Option<usize> {
    static IMAGE: OnceLock<Option<usize>> = OnceLock::new();
    let base = hooks::base()?;
    *IMAGE.get_or_init(|| {
        // SAFETY: inside the code of the build the renderer is for, which is mapped for good.
        let same = rva::NAMED.iter().all(|&(at, bytes)| bytes.iter().enumerate().all(|(i, &b)| unsafe { get::<u8>(base + at + i) } == b));
        if !same {
            tracing::warn!("PC renderer: puddles: the title's code is not as expected; the detector runs as always");
        }
        same.then_some(base)
    })
}

/// Where the detector looks from: worked out as the title does it at 0x655619 (its middle put on a grid as wide as a pixel).
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    at: [f32; 2],
    half: f32,
    height: f32,
}

impl View {
    fn of(middle: [f32; 3], size: [f32; 2]) -> Option<View> {
        let sides = [0, 1].map(|i| {
            let half = size[i] * 0.5;
            let (low, high) = (middle[i] - half, middle[i] + half);
            let mid = (low + high) * 0.5;
            (mid, high - mid)
        });
        let half = sides[0].1.max(sides[1].1);
        let pixel = half * 0.03125;
        let at = sides.map(|(mid, _)| (mid * (1.0 / pixel)).floor() * pixel);
        (pixel > 0.0 && at.iter().chain([&half, &middle[2]]).all(|v| v.is_finite())).then_some(View { at, half, height: middle[2] })
    }

    fn stands(&self, was: &View) -> bool {
        let near = |a: f32, b: f32, by: f32| (a - b).abs() < by;
        let part = self.half * 0.03125 * PART;
        near(self.at[0], was.at[0], part) && near(self.at[1], was.at[1], part) && near(self.half, was.half, part) && near(self.height, was.height, HEIGHT)
    }
}

/// Why a pass runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// The camera moved, or there is none.
    Moved,
    /// It is time again.
    Again,
    /// A pass before was not whole.
    Lacked,
}

/// Which passes run. Asked once for each.
#[derive(Default)]
struct Rule {
    seen: Option<View>,
    /// Passes that still have to run, and why.
    owed: Option<(u32, Why)>,
    left_out: u32,
    last: Duration,
}

impl Rule {
    /// The next pass, at a time: why it runs; None: it would write what is there.
    fn next(&mut self, view: Option<View>, now: Duration) -> Option<Why> {
        let stands = matches!((&view, &self.seen), (Some(v), Some(was)) if v.stands(was));
        if !stands {
            self.seen = view;
            self.owed = Some((MOVED, Why::Moved));
        } else if self.owed.is_none() && (self.left_out >= EVERY || now.saturating_sub(self.last) >= LATEST) {
            self.owed = Some((RING, Why::Again));
        }
        let Some((passes, why)) = self.owed else {
            self.left_out += 1;
            return None;
        };
        self.owed = (passes > 1).then_some((passes - 1, why));
        (self.left_out, self.last) = (0, now);
        Some(why)
    }

    /// What the pass that just ran wrote may not be all: a whole turn again.
    fn lacked(&mut self) {
        self.owed = Some((MOVED, Why::Lacked));
    }
}

/// The pass whose dispatch is still to come.
struct Open {
    ctx: usize,
    leaves_out: bool,
    lacks: bool,
}

#[derive(Default)]
struct Pass {
    rule: Rule,
    open: Option<Open>,
    /// Passes that were as they should be.
    learned: u32,
    off: Option<&'static str>,
    /// Passes that ran because the camera moved, it was time, or one was not whole; without draws; left out; the draws of those.
    ran: [u64; 3],
    empty: u64,
    left_out: u64,
    draws: u64,
}

impl Pass {
    fn stop(&mut self, why: &'static str) {
        if self.off.is_none() {
            self.off = Some(why);
            tracing::warn!("PC renderer: puddles: {why}; the detector runs as always from here on");
        }
    }

    /// A draw of the detector in a context: whether it is left out. The first of a pass settles it for all.
    fn draw(&mut self, ctx: usize, may: bool, view: impl FnOnce() -> Option<View>, now: Duration) -> bool {
        match &self.open {
            Some(open) if open.ctx == ctx => {}
            Some(_) => {
                self.stop("its draws come from more than one context");
                return false;
            }
            None => {
                let why = self.rule.next(view(), now);
                let leaves_out = why.is_none() && may && self.off.is_none() && self.learned >= LEARNS;
                if let Some(why) = why {
                    self.ran[why as usize] += 1;
                }
                self.open = Some(Open { ctx, leaves_out, lacks: false });
            }
        }
        let out = self.open.as_ref().is_some_and(|o| o.leaves_out);
        self.draws += u64::from(out);
        out
    }

    /// The draw that was just asked about had no pipeline.
    fn lacks(&mut self) {
        if let Some(open) = &mut self.open {
            open.lacks = true;
        }
    }

    /// The dispatch that ends a pass: whether it is left out. It is if draws were, whatever else happened: it would write noughts.
    fn dispatch(&mut self, ctx: usize, as_known: bool) -> bool {
        if !as_known {
            self.stop("its dispatch is another one than expected");
        }
        let Some(open) = self.open.take() else {
            // The title drew nothing: noughts are right, and what comes next is another picture.
            self.empty += 1;
            self.rule = Rule::default();
            return false;
        };
        if open.ctx != ctx {
            self.stop("its draws and its dispatch are in different contexts");
        }
        if open.lacks {
            self.rule.lacked();
        }
        self.learned = self.learned.saturating_add(1);
        self.left_out += u64::from(open.leaves_out);
        open.leaves_out
    }
}

static PASS: Mutex<Option<Pass>> = Mutex::new(None);

fn pass<T>(f: impl FnOnce(&mut Pass) -> T) -> T {
    f(PASS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// For the log.
pub(super) fn line() -> String {
    if !asked() {
        return String::new();
    }
    pass(|p| {
        let ([moved, again, lacked], state) = (p.ran, p.off.unwrap_or(if p.learned < LEARNS { "still watching" } else { "on" }));
        format!(
            "; puddles: the detector was left out {} times with {} draws, and ran {moved} times because its camera moved, {again} because it was time, {lacked} because a draw had no pipeline, {} without draws ({state})",
            p.left_out, p.draws, p.empty
        )
    })
}

impl Recorder {
    /// The next draw goes into the detector's targets and is to be left out. `made`: it has a pipeline.
    ///
    /// # Safety
    /// See [`Recorder::begin`].
    pub(super) unsafe fn leaves_puddle(&mut self, made: bool) -> bool {
        let Some(base) = image() else { return false };
        let colour: usize = ctx!(self, at::TARGETS);
        // SAFETY: the title's own places ([`image`]), written by its threads as whole words.
        let [ours, depth] = [rva::COLOUR, rva::DEPTH].map(|at| unsafe { ((base + at) as *const usize).read_volatile() });
        if colour == 0 || colour != ours || ctx!(self, at::DEPTH, usize) != depth || ctx!(self, at::TARGET_COUNT, u32) != 1 {
            return false;
        }
        let view = || {
            // SAFETY: as above; four numbers each, of which three count.
            let [middle, size] = [rva::MIDDLE, rva::SIZE].map(|at| unsafe { ((base + at) as *const [f32; 4]).read_volatile() });
            // SAFETY: as above.
            let there = unsafe { ((base + rva::THERE) as *const u8).read_volatile() } == 1;
            if there { View::of([middle[0], middle[1], middle[2]], [size[0], size[1]]) } else { None }
        };
        static BEGAN: OnceLock<Instant> = OnceLock::new();
        let now = BEGAN.get_or_init(Instant::now).elapsed();
        let ctx = self.ctx;
        pass(|p| {
            let out = p.draw(ctx, !sides::before("puddles"), view, now);
            if !made && !out {
                p.lacks();
            }
            out
        })
    }

    /// The detector's dispatch is to be left out.
    pub(super) fn leaves_puddle_sum(&mut self, groups: [u32; 3], indirect: bool) -> bool {
        image().is_some() && pass(|p| p.dispatch(self.ctx, groups == GROUPS && !indirect))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [15.0, 15.0];
    const FRAME: Duration = Duration::from_millis(18);

    fn at(x: f32) -> Option<View> {
        View::of([x, 100.1, 30.0], SIZE)
    }

    /// How many of so many passes run, at 18 ms each.
    fn runs(rule: &mut Rule, now: &mut Duration, passes: u32, mut view: impl FnMut(u32) -> Option<View>) -> u32 {
        (0..passes)
            .filter(|&i| {
                *now += FRAME;
                rule.next(view(i), *now).is_some()
            })
            .count() as u32
    }

    #[test]
    fn the_camera_stands_still_inside_a_cell_and_moves_with_the_next() {
        let pixel = 15.0 / 64.0;
        let of = |x: f32, z: f32| View::of([x, 40.05, z], SIZE).unwrap();
        let first = of(10.0 * pixel + 0.01, 5.0);
        assert!((first.at[0] - 10.0 * pixel).abs() < 1e-4 && first.half == 7.5, "{first:?}");
        assert!(of(11.0 * pixel - 0.01, 5.0).stands(&first));
        assert!(!of(11.0 * pixel + 0.01, 5.0).stands(&first) && !of(10.0 * pixel - 0.01, 5.0).stands(&first));
        assert!(of(10.0 * pixel + 0.01, 5.04).stands(&first) && !of(10.0 * pixel + 0.01, 5.06).stands(&first));
        assert!(View::of([f32::NAN, 0.0, 0.0], SIZE).is_none() && View::of([0.0; 3], [0.0; 2]).is_none() && View::of([0.0, 0.0, f32::INFINITY], SIZE).is_none());
    }

    #[test]
    fn it_runs_a_whole_turn_when_it_moved_and_again_after_a_while() {
        let (mut rule, mut now) = (Rule::default(), Duration::ZERO);
        assert_eq!(runs(&mut rule, &mut now, MOVED, |_| at(50.0)), MOVED);
        assert_eq!(runs(&mut rule, &mut now, EVERY, |_| at(50.0)), 0);
        assert_eq!(runs(&mut rule, &mut now, RING, |_| at(50.0)), RING);
        assert_eq!(runs(&mut rule, &mut now, EVERY, |_| at(50.01)), 0);
        // One step in the middle of a turn begins the longer one.
        assert_eq!(rule.next(at(50.0), now), Some(Why::Again));
        assert_eq!((0..MOVED + 1).map(|_| rule.next(at(53.0), now)).collect::<Vec<_>>(), [vec![Some(Why::Moved); MOVED as usize], vec![None]].concat());
        // Driving: every pass. No place to look from: every pass.
        assert_eq!(runs(&mut rule, &mut now, 100, |i| at(60.0 + i as f32)), 100);
        assert_eq!(runs(&mut rule, &mut now, 100, |_| None), 100);
        // Slow frames: a second is the longest.
        rule = Rule::default();
        (0..MOVED).for_each(|_| _ = rule.next(at(1.0), now));
        assert_eq!((rule.next(at(1.0), now + LATEST / 2), rule.next(at(1.0), now + LATEST)), (None, Some(Why::Again)));
    }

    /// A pass of so many draws in a context: draws and dispatches that were left out.
    fn goes(p: &mut Pass, draws: u32, ctx: usize, end: usize) -> (u32, bool) {
        let out = (0..draws).filter(|_| p.draw(ctx, true, || at(50.0), Duration::ZERO)).count() as u32;
        (out, p.dispatch(end, true))
    }

    #[test]
    fn draws_and_dispatch_are_left_out_together_and_only_after_watching() {
        let mut p = Pass::default();
        (0..LEARNS).for_each(|_| assert_eq!(goes(&mut p, 9, 8, 8), (0, false)));
        let said: Vec<_> = (0..200).map(|_| goes(&mut p, 9, 8, 8)).collect();
        assert!(said.iter().all(|s| matches!(s, (9, true) | (0, false))) && said.iter().filter(|s| s.1).count() > 170, "{said:?}");
        // The title draws nothing: that is written, and the next ones run.
        assert_eq!(goes(&mut p, 0, 8, 8), (0, false));
        assert_eq!([(); 6].map(|_| goes(&mut p, 9, 8, 8).1), [false, false, false, false, false, true]);
        // A draw without a pipeline: the turn begins again behind it.
        while goes(&mut p, 9, 8, 8).1 {}
        assert!(!p.draw(8, true, || at(50.0), Duration::ZERO));
        p.lacks();
        assert!(!p.dispatch(8, true));
        assert_eq!([(); 6].map(|_| goes(&mut p, 9, 8, 8).1), [false, false, false, false, false, true]);
        // Not now: it runs.
        assert!(!p.draw(8, false, || at(50.0), Duration::ZERO) && !p.dispatch(8, true) && p.off.is_none());
    }

    #[test]
    fn whatever_is_odd_stops_it_for_good_and_no_half_picture_is_written() {
        let ready = || {
            let mut p = Pass::default();
            (0..LEARNS + 9).for_each(|_| _ = goes(&mut p, 1, 8, 8));
            while !goes(&mut p, 1, 8, 8).1 {}
            p
        };
        let never = |p: &mut Pass| p.off.is_some() && (0..100).all(|_| goes(p, 2, 8, 8) == (0, false));
        let mut p = ready();
        assert!(p.draw(8, true, || at(50.0), Duration::ZERO) && !p.draw(16, true, || at(50.0), Duration::ZERO));
        assert!(p.dispatch(8, true) && never(&mut p));
        let mut p = ready();
        assert!(goes(&mut p, 1, 8, 16) == (1, true) && never(&mut p));
        let mut p = ready();
        assert!(!p.dispatch(8, false) && never(&mut p));
    }
}
