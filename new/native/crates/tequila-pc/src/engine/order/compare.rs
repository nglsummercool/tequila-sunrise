//! Are more recording threads any good? (`LARP_X_RECORDERS_TURNS=1`)
//!
//! The threads added work and rest by turns, in the order rest, work, work, rest: so whatever drifts (the place, the time of day) is in both alike. Two
//! turns beside each other are a pair, compared only between frames with about as many draws. If the frames with them are slower, and surely so, the
//! threads rest for good.
//!
//! [`Compare::settling`] (tequila-sunrise) is for a test that ends itself: shorter turns, and as soon as it is sure the better way stays for the rest of the run,
//! without turns. Sure of nothing after [`LAST`] pairs, or with more hitches than before, it stays as it was.

/// For [`Compare::settling`]: frames of a turn, how many of them pass until it counts, the first verdict, one after so many pairs more, and the last one.
/// (By the frames of run 58 shorter turns of as many frames in all are surer: what the scene changes by between two turns grows with their length.)
/// Twice as many frames as one turn of the self-test (`render/sides.rs`, 40): with 60 one side of this comparison had up to 40 % more of the other test's new
/// frames, by how the two happened to begin; with 80 both have as many at any beginning.
const SHORT_TURN: u32 = 80;
const SHORT_SETTLES: u32 = 10;
const SETTLING: usize = 40;
const SETTLING_MORE: usize = 20;
const LAST: usize = 240;
/// As [`FEW`] of a turn of 300 frames, for a short one: where the draws go to and fro over the border of two classes, both still count.
const SHORT_FEW: u32 = 8;
/// So many turns end it whatever they had: in four of five pairs of turns the draws were never alike.
const TURNS_AT_MOST: u32 = 5 * 2 * LAST as u32;
/// So many hitches more than in the turns at rest are a sign of trouble.
const HITCHES_MORE: u32 = 5;

/// Frames of a turn, how many of them pass until it counts, and how many of a class both turns of a pair must have.
const TURN: u32 = 300;
const SETTLES: u32 = 30;
const FEW: u32 = 30;
/// Draws of a class; the last one has all above.
const DRAWS: u64 = 2_000;
const CLASSES: usize = 8;
/// Pairs until the first verdict, and from one to the next.
const ENOUGH: usize = 12;
const MORE: usize = 6;
/// So sure it has to be: many looks are taken, and one of them must not go wrong by chance.
const SURE: f64 = 3.0;
/// A frame this long (microseconds) is a hitch: counted by itself.
const HITCH: u64 = 100_000;

#[derive(Clone, Copy, Default)]
struct Sum {
    frames: u32,
    /// Until all jobs were recorded, and the whole frame (microseconds).
    done: u64,
    whole: u64,
}

impl Sum {
    fn ms(&self) -> [f64; 2] {
        [self.done, self.whole].map(|us| us as f64 / 1000.0 / f64::from(self.frames.max(1)))
    }
}

type Turn = [Sum; CLASSES];

pub(in crate::engine) struct Compare {
    turn: u32,
    frames: u32,
    now: Turn,
    before: Turn,
    /// At rest, and at work.
    all: [Turn; 2],
    hitches: [u32; 2],
    /// Work less rest, in milliseconds: until all was recorded, and the whole frame.
    pairs: Vec<[f64; 2]>,
    given_up: bool,
    /// It ends itself: what it compares, for the log, and whether the new way was settled for.
    settling: Option<&'static str>,
    settled: bool,
}

/// Mean, and how unsure it is.
fn mean(pairs: &[[f64; 2]], k: usize) -> (f64, f64) {
    let n = pairs.len() as f64;
    let mean = pairs.iter().map(|p| p[k]).sum::<f64>() / n;
    let spread = pairs.iter().map(|p| (p[k] - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    (mean, (spread / n).sqrt())
}

impl Compare {
    pub fn new() -> Compare {
        let none = [Sum::default(); CLASSES];
        Compare { turn: 0, frames: 0, now: none, before: none, all: [none; 2], hitches: [0; 2], pairs: Vec::new(), given_up: false, settling: None, settled: false }
    }

    /// One that ends itself and leaves the better way on; `what`: for the log.
    pub fn settling(what: &'static str) -> Compare {
        Compare { settling: Some(what), ..Compare::new() }
    }

    /// Frames of a turn, and how many of them pass until it counts.
    fn turn_of(&self) -> (u32, u32) {
        if self.settling.is_some() { (SHORT_TURN, SHORT_SETTLES) } else { (TURN, SETTLES) }
    }

    /// Whether there is nothing left to find out.
    pub fn is_over(&self) -> bool {
        self.given_up || self.settled
    }

    /// Which way this frame's turn is; none: it takes no turns any more.
    pub fn turn(&self) -> Option<bool> {
        (!self.is_over()).then(|| self.works())
    }

    /// Something went wrong that has no number: as it was, for good.
    pub fn gives_up(&mut self) {
        self.given_up = true;
    }

    /// Whether the threads added work now.
    pub fn works(&self) -> bool {
        !self.given_up && (self.settled || matches!(self.turn % 4, 1 | 2))
    }

    pub fn has_given_up(&self) -> bool {
        self.given_up
    }

    /// Nobody plays: the pair at hand is none, and the next begins anew.
    pub fn stops(&mut self) {
        if self.frames > 0 || self.turn % 2 == 1 {
            (self.turn, self.frames) = (self.turn.next_multiple_of(2), 0);
            self.now = [Sum::default(); CLASSES];
        }
    }

    /// A frame with so many draws was recorded after `done` and took `whole` microseconds.
    pub fn frame(&mut self, draws: u64, done: u64, whole: u64) {
        if self.is_over() {
            return;
        }
        let (turn, settles) = self.turn_of();
        self.frames += 1;
        if self.frames > settles && draws > 0 {
            let works = usize::from(self.works());
            if whole >= HITCH {
                self.hitches[works] += 1;
            } else {
                let class = ((draws / DRAWS) as usize).min(CLASSES - 1);
                for sum in [&mut self.now[class], &mut self.all[works][class]] {
                    sum.frames += 1;
                    sum.done += done;
                    sum.whole += whole;
                }
            }
        }
        if self.settling.is_some() && self.hitches[1] >= self.hitches[0] + HITCHES_MORE {
            self.given_up = true;
        } else if self.frames >= turn {
            self.over();
            if self.settling.is_some() && self.turn >= TURNS_AT_MOST && !self.is_over() {
                self.settles();
            }
        }
    }

    /// The last verdict: the new way if it surely is the better one, else as it was.
    fn settles(&mut self) {
        self.settled = self.pairs.len() >= SETTLING && self.quicker();
        self.given_up = !self.settled;
    }

    fn over(&mut self) {
        let it = std::mem::replace(&mut self.now, [Sum::default(); CLASSES]);
        if self.turn % 2 == 1 {
            let (rest, work) = if self.works() { (&self.before, &it) } else { (&it, &self.before) };
            let (mut sum, mut frames) = ([0.0; 2], 0.0);
            let few = if self.settling.is_some() { SHORT_FEW } else { FEW };
            for (r, w) in rest.iter().zip(work).filter(|(r, w)| r.frames >= few && w.frames >= few) {
                let n = f64::from(r.frames.min(w.frames));
                let (r, w) = (r.ms(), w.ms());
                (0..2).for_each(|k| sum[k] += (w[k] - r[k]) * n);
                frames += n;
            }
            if frames > 0.0 {
                self.pairs.push(sum.map(|s| s / frames));
                let n = self.pairs.len();
                if self.settling.is_none() {
                    self.given_up = n >= ENOUGH && (n - ENOUGH) % MORE == 0 && self.slower();
                } else if n >= SETTLING && (n - SETTLING).is_multiple_of(SETTLING_MORE) {
                    if n >= LAST || self.slower() || self.quicker() {
                        self.settles();
                    }
                }
            }
        }
        self.before = it;
        (self.turn, self.frames) = (self.turn + 1, 0);
    }

    /// Recording is surely shorter and the frames are not longer (where the card sets the pace they can be no shorter), or the frames surely are shorter.
    fn quicker(&self) -> bool {
        let [(done, done_unsure), (whole, whole_unsure)] = [0, 1].map(|k| mean(&self.pairs, k));
        whole < -SURE * whole_unsure || (done < -SURE * done_unsure && whole <= 1.5 * whole_unsure)
    }

    /// The frames are slower with them; or their recording is, and the frames are no faster.
    fn slower(&self) -> bool {
        let [(done, done_unsure), (whole, whole_unsure)] = [0, 1].map(|k| mean(&self.pairs, k));
        whole > SURE * whole_unsure || (done > SURE * done_unsure && whole >= 0.0)
    }

    /// For the log.
    pub fn line(&self) -> String {
        let frames = |works: usize| self.all[works].iter().map(|s| s.frames).sum::<u32>();
        if let Some(what) = self.settling {
            return self.settling_line(what, [frames(0), frames(1)]);
        }
        let mut line = format!("the threads added at rest for {} frames, at work for {}", frames(0), frames(1));
        for (class, (r, w)) in self.all[0].iter().zip(&self.all[1]).enumerate().filter(|(_, (r, w))| r.frames >= FEW && w.frames >= FEW) {
            let ([rest, rest_whole], [work, work_whole]) = (r.ms(), w.ms());
            line += &format!(
                "; from {} draws on: all done after {rest:.1} ms at rest and {work:.1} at work, a frame {rest_whole:.1} and {work_whole:.1} ({} and {} frames)",
                class as u64 * DRAWS,
                r.frames,
                w.frames
            );
        }
        if self.hitches != [0; 2] {
            line += &format!("; over {} ms, not counted: {} and {}", HITCH / 1000, self.hitches[0], self.hitches[1]);
        }
        if self.pairs.len() > 1 {
            let [(done, done_unsure), (whole, whole_unsure)] = [0, 1].map(|k| mean(&self.pairs, k));
            line += &format!(
                "; {} pairs of turns at as many draws, work less rest: all done {done:+.2} +-{done_unsure:.2} ms, a frame {whole:+.2} +-{whole_unsure:.2} ms",
                self.pairs.len()
            );
        }
        line + if self.given_up { "; slower: they rest for good" } else { "" }
    }

    /// The same for one that ends itself: recording, gap and frame, before and now.
    fn settling_line(&self, what: &str, frames: [u32; 2]) -> String {
        let mut line = format!("{what}: {} frames as before, {} the new way (ms: recording done | gap | frame)", frames[0], frames[1]);
        for (class, (r, w)) in self.all[0].iter().zip(&self.all[1]).enumerate().filter(|(_, (r, w))| r.frames >= FEW && w.frames >= FEW) {
            let ([r_done, r_whole], [w_done, w_whole]) = (r.ms(), w.ms());
            line += &format!(
                "; from {} draws on: {r_done:.2} -> {w_done:.2} | {:.2} -> {:.2} | {r_whole:.2} -> {w_whole:.2} ({} and {} frames)",
                class as u64 * DRAWS,
                r_whole - r_done,
                w_whole - w_done,
                r.frames,
                w.frames
            );
        }
        if self.pairs.len() > 1 {
            let [(done, done_unsure), (whole, whole_unsure)] = [0, 1].map(|k| mean(&self.pairs, k));
            line += &format!("; {} pairs of turns at as many draws: recording {done:+.3} +-{done_unsure:.3} ms, a frame {whole:+.3} +-{whole_unsure:.3} ms", self.pairs.len());
        }
        line += &format!("; hitches {} and {}", self.hitches[0], self.hitches[1]);
        line + match (self.given_up, self.settled) {
            (true, _) => "; it stays as before for this run",
            (_, true) => "; the new way stays for this run",
            _ => "; not decided yet",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays `turns` turns; at work a frame is recorded `done` later and takes `whole` more (microseconds). The place changes all the time, and slowly.
    fn play(seed: u64, turns: u32, done: i64, whole: i64) -> Compare {
        let mut of = Compare::new();
        let mut dice = seed;
        let mut next = |below: u64| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) % below
        };
        for frame in 0..turns * TURN {
            let draws = 6_000 + ((f64::from(frame) / 4_000.0).sin() * 3_500.0) as i64 + next(600) as i64;
            let own = draws + next(4_000) as i64;
            let works = i64::from(of.works());
            of.frame(draws as u64, (5_000 + own + works * done) as u64, (9_000 + own + works * whole) as u64);
        }
        of
    }

    /// [`play`] for one that ends itself: how many turns it took, and it.
    fn settles(seed: u64, done: i64, whole: i64) -> (u32, Compare) {
        let mut of = Compare::settling("test");
        let mut dice = seed;
        let mut next = |below: u64| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) % below
        };
        for frame in 0..600 * SHORT_TURN {
            if of.is_over() {
                break;
            }
            let draws = 6_000 + ((f64::from(frame) / 4_000.0).sin() * 3_500.0) as i64 + next(600) as i64;
            let own = draws + next(4_000) as i64;
            let works = i64::from(of.works());
            of.frame(draws as u64, (5_000 + own + works * done) as u64, (9_000 + own + works * whole) as u64);
        }
        (of.turn, of)
    }

    #[test]
    fn a_test_that_ends_itself_keeps_the_better_way() {
        if let Ok(n) = std::env::var("TEQUILA_TEST_SEEDS") {
            let n = n.parse::<u64>().unwrap();
            let of = |done, whole| (1..=n).filter(|&seed| settles(seed, done, whole).1.settled).count();
            println!("of {n}: better kept {}, worse kept {}, dear kept {}, nothing kept {}", of(-600, 0), of(600, 600), of(-600, 500), of(0, 0));
        }
        // (By the dice the frame is seen to be longer now and then where it is not: then it stays as it was, which costs a gain and no harm.)
        let kept = (1..=100).filter(|&seed| {
            let (turns, better) = settles(seed, -600, 0);
            assert!(better.is_over() && turns <= 480 && (!better.settled || better.works() && better.turn().is_none()), "{turns} turns, {}", better.line());
            better.settled
        });
        let kept = kept.count();
        assert!(kept >= 90, "{kept} of 100");
        for seed in 1..=20 {
            let (_, worse) = settles(seed, 600, 600);
            assert!(worse.given_up && !worse.works(), "{}", worse.line());
            // Recording is shorter and the frame is longer: that is no gain.
            let (_, dear) = settles(seed, -600, 500);
            assert!(dear.given_up && !dear.works(), "{}", dear.line());
        }
        // Nothing to find: it comes to an end all the same, nearly always as it was.
        let kept = (1..=100).filter(|&seed| settles(seed, 0, 0).1.settled).count();
        assert!(kept <= 5, "{kept} of 100");
        assert!((1..=20).all(|seed| settles(seed, 0, 0).1.is_over()));
    }

    #[test]
    fn draws_that_go_to_and_fro_between_two_classes_still_count() {
        let mut of = Compare::settling("test");
        for n in 0..200 * SHORT_TURN {
            if of.is_over() {
                break;
            }
            let works = u64::from(of.works());
            of.frame(if n % 2 == 0 { 5_950 } else { 6_050 }, 9_000 + u64::from(n * 37 % 500) - works * 600, 14_000 + u64::from(n * 53 % 700));
        }
        assert!(of.settled && of.turn <= 120, "{}", of.line());
    }

    #[test]
    fn it_ends_even_if_no_two_turns_are_alike() {
        let mut of = Compare::settling("test");
        let mut frames = 0;
        while !of.is_over() {
            of.frame(u64::from(of.turn % 7) * 2_500 + 100, 9_000, 14_000);
            frames += 1;
            assert!(frames <= (TURNS_AT_MOST + 1) * SHORT_TURN);
        }
        assert!(of.given_up && !of.works(), "{}", of.line());
    }

    #[test]
    fn hitches_end_it() {
        let mut of = Compare::settling("test");
        for n in 0..40 * SHORT_TURN {
            let hitch = of.works() && n % 50 == 0;
            of.frame(8_000, 9_000, if hitch { 400_000 } else { 15_000 });
        }
        assert!(of.given_up && !of.works(), "{}", of.line());
    }

    #[test]
    fn the_turns_are_rest_work_work_rest() {
        let mut of = Compare::new();
        let mut turns = Vec::new();
        for _ in 0..8 {
            turns.push(of.works());
            (0..TURN).for_each(|_| of.frame(5_000, 9_000, 16_000));
        }
        assert_eq!(turns, [false, true, true, false, false, true, true, false]);
        assert_eq!(of.pairs.len(), 4);
    }

    #[test]
    fn slower_threads_rest_for_good_and_faster_ones_do_not() {
        for seed in 1..=20 {
            let slower = play(seed, 80, 700, 700);
            assert!(slower.has_given_up() && !slower.works(), "{}", slower.line());
            let faster = play(seed, 80, -1_500, -300);
            assert!(!faster.has_given_up(), "{}", faster.line());
            let (done, unsure) = mean(&faster.pairs, 0);
            assert!((done + 1.5).abs() < 0.3 && unsure < 0.2, "{}", faster.line());
            // The card holds the frame up: recording is faster, the frame is not.
            assert!(!play(seed, 80, -1_500, 0).has_given_up());
        }
    }

    #[test]
    fn chance_hardly_ever_sends_them_to_rest() {
        let gone = (1..=100).filter(|&seed| play(seed, 80, 0, 0).has_given_up()).count();
        assert!(gone <= 5, "{gone} of 100");
    }

    #[test]
    fn a_pair_is_of_like_draws_and_of_one_stretch_of_play() {
        let mut of = Compare::new();
        (0..TURN).for_each(|_| of.frame(3_000, 9_000, 16_000));
        (0..TURN).for_each(|_| of.frame(9_000, 15_000, 20_000));
        assert!(of.pairs.is_empty(), "no class in common");
        (0..TURN + 10).for_each(|_| of.frame(9_000, 15_000, 20_000));
        of.stops();
        assert_eq!((of.turn, of.frames), (4, 0), "the pair cut in two is none");
        (0..2 * TURN).for_each(|_| of.frame(9_000, 15_000, 20_000));
        assert_eq!(of.pairs.len(), 1);
        of.stops();
        assert_eq!(of.turn, 6, "nothing to cut");
    }

    #[test]
    fn a_hitch_is_counted_by_itself() {
        let mut of = Compare::new();
        (0..TURN).for_each(|n| of.frame(3_000, 9_000, if n == 100 { 400_000 } else { 16_000 }));
        assert_eq!((of.hitches, of.all[0][1].frames), ([1, 0], TURN - SETTLES - 1));
    }
}
