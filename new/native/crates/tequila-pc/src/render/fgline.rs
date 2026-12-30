//! The line of frames whose generated pictures are made beside the engine's next frame (`screen_generated.rs`), and when each picture is shown.
//!
//! [`super::generate::Pace`] goes by when a frame is handed over, and shows the last one's own picture at the latest as the next is handed over. A card
//! that is the limit is 13 ms behind that: the generated picture is made only after the next frame came, so the two went to the screen as a pair, with a
//! gap of a whole frame behind them. Here a frame waits in line until the card has made its first picture. That is shown then, or a step after the last
//! picture if that is later; the others and the engine's own follow at even steps. A frame that is handed over pushes nobody.
//!
//! It holds times and numbers only: whoever has the line shows what it says.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::generate::One;

/// What is to be done next.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    /// The card has to come to this number first.
    Card(u64),
    /// Nothing before that.
    Until(Instant),
    /// This one of the first frame's, now.
    Show(One),
}

struct Waits<F> {
    /// Until the first of its pictures is shown.
    frame: Option<F>,
    each: u32,
    /// The card has made its pictures when it has come to this number.
    made: u64,
    /// So many of its pictures were shown.
    shown: u32,
    /// When the next one is due, once they are made.
    at: Option<Instant>,
}

pub(super) struct Line<F> {
    frames: VecDeque<Waits<F>>,
    /// How long a frame takes lately.
    every: Duration,
    /// When the last frame came.
    came: Option<Instant>,
    /// When the last of the engine's own was shown.
    real: Option<Instant>,
    counts: Counts,
    /// What became of each, by the number the card had to come to.
    #[cfg(test)]
    pub(super) trace: Vec<(&'static str, u64, Instant)>,
}

/// What became of the frames since somebody last asked.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Counts {
    pub(super) frames: u32,
    /// Generated pictures shown, and those left out: the card had made two more frames by then; the next frame needed the place; the line ended.
    pub(super) shown: u32,
    pub(super) behind: u32,
    pub(super) hurried: u32,
    pub(super) ended: u32,
}

impl<F> Default for Line<F> {
    fn default() -> Self {
        Line { frames: VecDeque::new(), every: Duration::ZERO, came: None, real: None, counts: Counts::default(), #[cfg(test)] trace: Vec::new() }
    }
}

/// Shown later than this behind its time, a picture's own time is what the next goes by.
const LATE: Duration = Duration::from_micros(500);

impl<F> Line<F> {
    /// A frame with `each` generated pictures, which are made when the card has come to `made`.
    pub(super) fn comes(&mut self, frame: F, each: u32, made: u64, now: Instant) {
        if let Some(last) = self.came.replace(now) {
            // (Neither a hitch nor two frames at once say how long the next takes.)
            let took = now.saturating_duration_since(last).clamp(Duration::from_millis(4), Duration::from_millis(160));
            self.every = if self.every.is_zero() { took } else { (self.every * 7 + took.min(self.every * 2)) / 8 };
        }
        self.counts.frames += 1;
        self.says("comes", made, now);
        self.frames.push_back(Waits { frame: Some(frame), each, made, shown: 0, at: None });
    }

    fn says(&mut self, _what: &'static str, _made: u64, _now: Instant) {
        #[cfg(test)]
        self.trace.push((_what, _made, _now));
    }

    pub(super) fn counts(&mut self) -> Counts {
        std::mem::take(&mut self.counts)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Those none of whose pictures was shown yet.
    pub(super) fn waiting(&self) -> impl Iterator<Item = &F> {
        self.frames.iter().filter_map(|w| w.frame.as_ref())
    }

    /// The first of them was begun, and its last picture is still to come.
    pub(super) fn begun(&self) -> bool {
        self.frames.front().is_some_and(|w| w.frame.is_none())
    }

    /// The next picture, and its frame if none of that one's was shown yet. (What [`Line::step`] says when its time has come, unless the card is far
    /// ahead of it by then.)
    pub(super) fn next(&self) -> Option<(One, Option<&F>)> {
        let first = self.frames.front()?;
        Some((if first.shown < first.each { One::Generated(first.shown as usize) } else { One::Real }, first.frame.as_ref()))
    }

    /// The card has come to `done`. None: nobody waits.
    pub(super) fn step(&mut self, done: u64, now: Instant) -> Option<Step> {
        // (More than one frame behind it is made as well: this one's time is over, its own picture ends it.)
        let behind = self.frames.iter().skip(1).filter(|w| w.made <= done).count() > 1;
        let (every, real) = (self.every, self.real);
        let first = self.frames.front_mut()?;
        let one = if first.shown < first.each && !behind { One::Generated(first.shown as usize) } else { One::Real };
        let at = match first.at {
            Some(at) => at,
            None if done < first.made => return Some(Step::Card(first.made)),
            None => {
                let step = every / (first.each + 1);
                // (A tenth less than a step: what was put off for a frame that came late is made good again. And never more than one.)
                let at = real.map_or(now, |last| (last + step * 9 / 10).clamp(now, now + step));
                *first.at.insert(at)
            }
        };
        Some(if at > now && !behind { Step::Until(at) } else { Step::Show(one) })
    }

    /// What [`Line::step`] said is shown now. The frame, if this is the first of its pictures.
    pub(super) fn shows(&mut self, one: One, now: Instant) -> Option<F> {
        let first = self.frames.front()?;
        let (made, left) = (first.made, if one == One::Real { first.each.saturating_sub(first.shown) } else { 0 });
        self.counts.behind += left;
        self.counts.shown += u32::from(one != One::Real);
        self.says(if one == One::Real { if left > 0 { "real alone" } else { "real" } } else { "generated" }, made, now);
        let first = self.frames.front_mut()?;
        let frame = first.frame.take();
        let due = first.at.filter(|&at| now.saturating_duration_since(at) < LATE).unwrap_or(now);
        if one == One::Real {
            self.frames.pop_front();
            self.real = Some(due);
        } else {
            first.shown += 1;
            first.at = Some(due + self.every / (first.each + 1));
        }
        frame
    }

    /// The first frame ends here: its own picture is shown now, whatever its time. The frame, if none of its pictures was shown yet.
    pub(super) fn hurries(&mut self, now: Instant) -> Option<F> {
        let behind = self.counts.behind;
        let frame = self.shows(One::Real, now);
        self.counts.hurried += std::mem::replace(&mut self.counts.behind, behind) - behind;
        self.says("(hurried)", 0, now);
        frame
    }

    /// Nobody waits any more: the last frame's own picture is all that is still shown, if there was one. As [`Line::hurries`] has it.
    pub(super) fn over(&mut self, now: Instant) -> Option<Option<F>> {
        self.came = None;
        self.counts.ended += self.frames.iter().map(|w| w.each - w.shown).sum::<u32>();
        self.says("(ended)", 0, now);
        let last = std::mem::take(&mut self.frames).pop_back()?;
        self.real = Some(now);
        Some(last.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn us(n: u64) -> Duration {
        Duration::from_micros(n)
    }

    /// Frames of `every` microseconds each came and were shown.
    fn steady(each: u32, every: u64) -> (Line<u32>, Instant) {
        let start = Instant::now();
        let mut line = Line::default();
        for i in 0..=20u64 {
            let now = start + us(i * every);
            line.comes(i as u32, each, i, now);
            assert_eq!(line.over(now), Some(Some(i as u32)));
            line.came = Some(now);
        }
        (line, start + us(20 * every))
    }

    #[test]
    fn a_picture_is_shown_when_it_is_made_and_the_frame_s_own_half_a_frame_later() {
        let (mut line, now) = steady(1, 16_000);
        line.real = Some(now);
        line.comes(7, 1, 100, now + us(16_000));
        // The card is 13 ms behind, and the next frame is handed over before it is through.
        let made = now + us(16_000 + 13_000);
        assert_eq!(line.step(99, made - us(1)), Some(Step::Card(100)));
        line.comes(8, 1, 200, made + us(3_000));
        assert_eq!(line.step(100, made), Some(Step::Show(One::Generated(0))));
        assert_eq!(line.shows(One::Generated(0), made), Some(7));
        assert!(line.begun());
        let step = line.every / 2;
        assert!(step > us(7_900) && step < us(8_500), "{step:?}");
        assert_eq!(line.step(100, made + us(3_000)), Some(Step::Until(made + step)));
        assert_eq!(line.step(100, made + step), Some(Step::Show(One::Real)));
        assert_eq!(line.shows(One::Real, made + step + us(20)), None);
        assert_eq!((line.begun(), line.waiting().copied().collect::<Vec<_>>()), (false, vec![8]));
        // A frame made too early waits until nearly a step after that.
        let early = made + step + us(1_000);
        assert_eq!(line.step(200, early), Some(Step::Until(made + step + step * 9 / 10)));
    }

    #[test]
    fn all_pictures_of_a_frame_come_at_even_steps() {
        let (mut line, now) = steady(3, 24_000);
        line.real = None;
        assert_eq!(line.next(), None);
        line.comes(9, 3, 50, now + us(24_000));
        assert_eq!(line.next(), Some((One::Generated(0), Some(&9))));
        let made = now + us(30_000);
        let step = line.every / 4;
        for k in 0..=3u32 {
            let one = if k == 3 { One::Real } else { One::Generated(k as usize) };
            assert_eq!(line.step(50, made + step * k), Some(Step::Show(one)));
            assert_eq!(line.next(), Some((one, (k == 0).then_some(&9))));
            assert_eq!(line.shows(one, made + step * k), (k == 0).then_some(9));
        }
        assert!(line.step(50, made + step * 4).is_none() && line.is_empty());
    }

    #[test]
    fn whoever_is_far_behind_shows_the_engine_s_own_only() {
        let (mut line, now) = steady(1, 16_000);
        line.real = Some(now + us(60_000));
        (1..=3u32).for_each(|i| line.comes(i, 1, u64::from(i), now + us(16_000) * i));
        let later = now + us(61_000);
        assert_eq!(line.step(3, later), Some(Step::Show(One::Real)));
        assert_eq!(line.shows(One::Real, later), Some(1));
        // One behind it is as it should be.
        assert!(matches!(line.step(3, later), Some(Step::Until(_))));
        assert_eq!((line.hurries(later), line.over(later), line.over(later)), (Some(2), Some(Some(3)), None));
    }

    /// Frames that each take another time, on a card that is `behind` what it is given: how far one gap between two pictures is from the next on average,
    /// and how long the engine's own waits from being drawn on, in milliseconds.
    fn played(vary: f64, behind: f64) -> (f64, f64) {
        const FRAMES: usize = 4000;
        let (mut line, start) = (Line::default(), Instant::now());
        let (mut drawn, mut seed) = (start + Duration::from_millis(100), 5u32);
        let (mut shown, mut waited, mut made) = (Vec::new(), 0.0, Vec::new());
        for i in 0..FRAMES {
            let mut random = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                f64::from(seed >> 8) / f64::from(1 << 24)
            };
            drawn += Duration::from_secs_f64((16.5 + ((0..6).map(|_| random()).sum::<f64>() - 3.0) * 1.414 * vary) / 1000.0);
            made.push((drawn - Duration::from_secs_f64(behind / 1000.0), drawn, drawn + us(2_500), i));
        }
        let (mut next, mut now) = (0, start);
        while shown.len() < 2 * FRAMES - 40 {
            // What happens next: a frame is handed over, the card has made one, or a picture's time has come.
            let done = made.iter().take_while(|m| m.2 <= now).count() as u64;
            while next < FRAMES && made[next].0 <= now {
                line.comes(next, 1, next as u64 + 1, made[next].0);
                next += 1;
            }
            let comes = (next < FRAMES).then(|| made[next].0);
            match line.step(done, now) {
                Some(Step::Show(one)) => {
                    line.shows(one, now);
                    shown.push(now);
                    if one == One::Real {
                        waited += (now - made[shown.len() / 2 - 1].1).as_secs_f64();
                    }
                }
                Some(Step::Until(at)) => now = comes.map_or(at, |c| c.min(at)),
                Some(Step::Card(n)) => now = comes.map_or(made[n as usize - 1].2, |c| c.min(made[n as usize - 1].2)),
                None => now = comes.unwrap(),
            }
        }
        let gaps: Vec<f64> = shown.windows(2).skip(50).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
        (gaps.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (gaps.len() - 1) as f64, waited / (shown.len() / 2) as f64 * 1000.0)
    }

    #[test]
    fn pictures_stay_apart_however_far_the_card_is_behind() {
        for behind in [2.0, 13.0, 16.0, 25.0] {
            for (vary, most) in [(0.2, 0.5), (1.5, 2.5), (3.0, 4.5)] {
                let (uneven, waited) = played(vary, behind);
                println!("LINE the card {behind} ms behind, frames of 16.5 ms that vary by {vary}: one gap to the next {uneven:.2} ms, the engine's own {waited:.1} ms after it was drawn");
                assert!(uneven < most && waited < 2.5 + 8.25 + 3.0, "{behind} {vary}: {uneven} {waited}");
            }
        }
    }
}
