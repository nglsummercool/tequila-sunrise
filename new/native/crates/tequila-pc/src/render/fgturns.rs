//! `LARP_X_FG_HOLD=1`: who holds the ticks best while DLSS makes pictures between the engine's, found out in play.
//!
//! By itself the driver holds them then ([`super::reflex::own_hold`]). In run 67 (an RTX 5080, 2x) it began every frame 1 to 2 ms too late: the card stood
//! without work for 1.5 to 2.4 ms of each, against 0.02 to 0.2 ms where [`super::tickhold`] held them without such pictures. Whether ours is better with them
//! depends on the scene and on how Streamline shows them, so both take turns of [`TURN`] frames, the pairs once this way round and once the other, and the
//! better one stays for the run. The first [`SETTLES`] frames of a turn do not count: the line in front of the card is another one then. What decides is how
//! long the frames take. (Not what the engine's queue stood without work: most of that is the card making the pictures, whoever holds, as a bench
//! showed: 1.3 ms of it, of which better timing gives back 0.3.) `LARP_X_FG_HOLD=always`: ours without turns.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

const TURN: u32 = 240;
const SETTLES: u32 = 60;
/// Pairs before anything is said, and at the most.
const PAIRS: [usize; 2] = [6, 16];
/// In milliseconds: what ours has to save of a frame (or [`EVENER`] of the step from one frame to the next, with frames no longer than [`NO_LONGER`]; the bench
/// had 0.15 and more than that), what it may cost in evenness (the mean step from one frame to the next), and how much later the card may
/// be done after a tick (what the player's hands wait for).
const GAIN: f64 = 0.15;
const EVENER: f64 = 0.5;
const NO_LONGER: f64 = 0.05;
const UNEVEN: f64 = 0.35;
const LATER: f64 = 6.0;
/// So many turns of ours that ended with the hold giving up are enough.
const GIVEN_UP: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    No,
    Turns,
    Always,
}

fn asked_by(value: &str) -> Asked {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" => Asked::Turns,
        "always" => Asked::Always,
        _ => Asked::No,
    }
}

fn asked() -> Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    *ASKED.get_or_init(|| asked_by(&std::env::var("LARP_X_FG_HOLD").unwrap_or_default()))
}

/// Asked for, in whatever way.
pub(super) fn rules() -> bool {
    asked() != Asked::No
}

/// Ours has the ticks now, with pictures between.
static OURS: AtomicBool = AtomicBool::new(false);

pub(super) fn ours() -> bool {
    match asked() {
        Asked::No => false,
        Asked::Always => true,
        Asked::Turns => OURS.load(Relaxed),
    }
}

/// `LARP_X_FG_HOLD_CALLS=1`: Streamline's sleep is called for each frame all the same where ours has the ticks.
pub(super) fn calls() -> bool {
    static CALLS: OnceLock<bool> = OnceLock::new();
    *CALLS.get_or_init(|| super::screen::on("LARP_X_FG_HOLD_CALLS"))
}

/// What the frames of a turn were like, all in milliseconds: from one to the next, the card without work, the step from one frame's length to the next one's,
/// from the tick to the card being done; and how many pictures were shown to each.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Sum {
    frames: u32,
    long: f64,
    dry: f64,
    step: f64,
    late: f64,
    presents: u32,
    pictures: u32,
}

impl Sum {
    fn mean(&self) -> [f64; 5] {
        let n = f64::from(self.frames.max(1));
        [self.long / n, self.dry / n, self.step / n, self.late / n, f64::from(self.pictures) / f64::from(self.presents.max(1))]
    }
}

#[derive(Default)]
struct Turns {
    /// Of the turn: frames since it began, and what they were like.
    frames: u32,
    sum: Sum,
    last: Option<f64>,
    /// The turns so far, and the first half of a pair.
    turn: u32,
    half: Option<[f64; 5]>,
    /// The driver's less ours, for each pair.
    pairs: Vec<[f64; 5]>,
    given_up: u32,
    over: bool,
}

/// Turns 0, 1, 2, 3: the driver's, ours, ours, the driver's.
const fn is_ours(turn: u32) -> bool {
    matches!(turn % 4, 1 | 2)
}

/// The mean of a row and how unsure it is.
fn mean_of(of: impl Iterator<Item = f64> + Clone) -> (f64, f64) {
    let n = of.clone().count() as f64;
    let mean = of.clone().sum::<f64>() / n;
    let spread = of.map(|v| (v - mean) * (v - mean)).sum::<f64>() / (n - 1.0).max(1.0);
    (mean, (spread / n).sqrt())
}

/// What a frame, or the end of a turn, led to.
#[derive(Debug, PartialEq)]
enum Next {
    Goes,
    Turns,
    /// Ours stays, or not, and why.
    Stays(bool, String),
}

impl Turns {
    /// The card is done with a frame: how long after the one before it, how long it stood without work, how long after the tick. `gave_up`: the hold says it
    /// cannot hold the ticks now.
    fn frame(&mut self, long: f64, dry: f64, late: f64, gave_up: bool) -> Next {
        if self.over {
            return Next::Goes;
        }
        if gave_up && is_ours(self.turn) {
            // (The driver has them again for a while: this turn says nothing of ours, but that. Right at its beginning it is still the time before.)
            self.given_up += u32::from(self.frames > SETTLES / 2);
            self.again();
            if self.given_up >= GIVEN_UP {
                return self.stays(false, format!("the hold gave up {} times", self.given_up));
            }
            // (From the pair's beginning; the driver's turns come first.)
            (self.turn, self.half) = (0, None);
            return Next::Turns;
        }
        self.frames += 1;
        let before = self.last.replace(long);
        if self.frames > SETTLES {
            let s = &mut self.sum;
            s.frames += 1;
            s.long += long;
            s.dry += dry;
            s.late += late;
            s.step += before.map_or(0.0, |b| (long - b).abs());
        }
        if self.frames < TURN { Next::Goes } else { self.ends() }
    }

    fn shown(&mut self, pictures: u32) {
        if !self.over && self.frames >= SETTLES {
            self.sum.presents += 1;
            self.sum.pictures += pictures;
        }
    }

    /// The turn begins anew, or the next one.
    fn again(&mut self) {
        (self.frames, self.sum, self.last) = (0, Sum::default(), None);
    }

    /// What was between is no frame of play: the pair begins anew, or its halves would be of two scenes.
    fn pair_again(&mut self) {
        self.again();
        self.turn -= u32::from(self.half.take().is_some());
    }

    /// A turn of ours in which the driver holds the ticks all the same: it would be held against itself. (While the turn settles it is only not there yet.)
    fn nobody_took_it(&mut self, ours_now: bool) -> bool {
        let so = !self.over && is_ours(self.turn) && !ours_now && self.frames >= SETTLES;
        if so {
            self.pair_again();
        }
        so
    }

    fn ends(&mut self) -> Next {
        if self.sum.presents == 0 {
            // (Nobody said how many pictures were shown: the window was behind another one.)
            self.pair_again();
            return Next::Turns;
        }
        let (mean, ours) = (self.sum.mean(), is_ours(self.turn));
        self.again();
        self.turn += 1;
        let Some(half) = self.half.take() else {
            self.half = Some(mean);
            return Next::Turns;
        };
        let (driver, own) = if ours { (half, mean) } else { (mean, half) };
        self.pairs.push(std::array::from_fn(|i| driver[i] - own[i]));
        self.says().unwrap_or(Next::Turns)
    }

    fn says(&mut self) -> Option<Next> {
        let n = self.pairs.len();
        if n < PAIRS[0] {
            return None;
        }
        let of = |i: usize| mean_of(self.pairs.iter().map(move |p| p[i]));
        let [long, dry, step, late, pictures] = std::array::from_fn(of);
        let words = format!(
            "{n} pairs of turns, ours against the driver's: the card without work {:+.2} +-{:.2} ms a frame, a frame {:+.2} +-{:.2} ms, from one frame to the next {:+.2} ms, done \
             after its tick {:+.1} ms, {:+.2} pictures to a frame",
            -dry.0, dry.1, -long.0, long.1, -step.0, -late.0, -pictures.0
        );
        // (Fewer pictures, less even ones or later ones are no gain whatever the rest says.)
        let well = pictures.0 < 0.03 && -step.0 < UNEVEN && -late.0 < LATER;
        let quicker = long.0 >= GAIN && long.0 > 2.0 * long.1;
        // (No longer, and that is known; a scene that changes much leaves it open for a while.)
        let evener = step.0 >= EVENER && step.0 > 2.0 * step.1 && long.0 > -NO_LONGER && long.1 < GAIN;
        if (quicker || evener) && well {
            return Some(self.stays(true, words));
        }
        let hopeless = long.0 + 2.0 * long.1 < GAIN && step.0 + 2.0 * step.1 < EVENER || long.0 + 2.0 * long.1 < -NO_LONGER;
        (hopeless || !well || n >= PAIRS[1]).then(|| self.stays(false, words))
    }

    fn stays(&mut self, ours: bool, why: String) -> Next {
        self.over = true;
        Next::Stays(ours, why)
    }
}

static TURNS: Mutex<Option<Turns>> = Mutex::new(None);

/// The card is done with a frame, all in microseconds: after the one before it, without work before it, after its tick. `between`: DLSS makes pictures between.
/// `ours_now`: we did hold the ticks (a limit for the frames, or the hold not yet knowing the scene, leaves them to the driver in our turns too).
pub(super) fn done(long: i64, dry: i64, late: i64, between: bool, gave_up: bool, ours_now: bool) {
    if asked() != Asked::Turns {
        return;
    }
    let mut turns = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
    if !between || !(cfg!(test) || super::frames::world_now()) {
        // (A menu, or turned off.)
        if let Some(turns) = turns.as_mut().filter(|t| !t.over && (t.frames != 0 || t.half.is_some())) {
            turns.pair_again();
            OURS.store(is_ours(turns.turn), Relaxed);
        }
        return;
    }
    let turns = turns.get_or_insert_default();
    // (Where the hold gave up the driver has them too: that is counted, below.)
    if !gave_up && turns.nobody_took_it(ours_now) {
        OURS.store(is_ours(turns.turn), Relaxed);
        return;
    }
    let ms = |us: i64| us as f64 / 1e3;
    match turns.frame(ms(long), ms(dry), ms(late), gave_up) {
        Next::Goes => {}
        Next::Turns => OURS.store(is_ours(turns.turn), Relaxed),
        Next::Stays(ours, why) => {
            OURS.store(ours, Relaxed);
            tracing::info!("frame generation: {} the ticks for the rest of the run: {why}", if ours { "we hold" } else { "the driver holds" });
        }
    }
}

/// A present with DLSS's pictures showed so many.
pub(super) fn shown(pictures: u32) {
    if asked() == Asked::Turns
        && let Some(turns) = TURNS.lock().unwrap_or_else(PoisonError::into_inner).as_mut()
    {
        turns.shown(pictures);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turns of frames whose length the scene has a hand in; what ours and the driver's are like is given: empty time, step, late, pictures.
    fn play(driver: [f64; 3], ours: [f64; 3], pictures: [u32; 2], gives_up: bool) -> (u32, bool, String) {
        play_longer(driver, ours, pictures, gives_up, 0.0)
    }

    fn play_longer(driver: [f64; 3], ours: [f64; 3], pictures: [u32; 2], gives_up: bool, longer: f64) -> (u32, bool, String) {
        let mut turns = Turns::default();
        for i in 0u32.. {
            let own = is_ours(turns.turn);
            let [dry, step, late] = if own { ours } else { driver };
            let scene = 16.0 + (f64::from(i) / 700.0).sin() * 1.5;
            let long = scene + dry + longer * f64::from(own as u8) + if i % 2 == 0 { step / 2.0 } else { -step / 2.0 };
            turns.shown(pictures[usize::from(own)]);
            match turns.frame(long, dry, late, gives_up && own && turns.frames > 100) {
                Next::Stays(ours, why) => return (i, ours, why),
                _ => assert!(i < 40 * TURN, "it never ends"),
            }
        }
        unreachable!()
    }

    #[test]
    fn the_better_one_stays() {
        let (frames, ours, why) = play([1.6, 1.0, 33.0], [0.2, 1.0, 38.0], [2, 2], false);
        assert!(ours && frames < 20 * TURN, "{frames} {why}");
        assert!(why.contains("without work -1.40"), "{why}");
        // No gain, a loss, fewer pictures, uneven ones: the driver's.
        for (what, driver, ours, pictures) in [
            ("the same", [0.6, 1.0, 33.0], [0.6, 1.0, 33.0], [2, 2]),
            ("worse", [0.2, 1.0, 33.0], [0.9, 1.0, 38.0], [2, 2]),
            ("fewer pictures", [1.6, 1.0, 33.0], [0.2, 1.0, 38.0], [2, 1]),
            ("uneven", [1.6, 1.0, 33.0], [0.2, 2.5, 38.0], [2, 2]),
            ("much later", [1.6, 1.0, 33.0], [0.2, 1.0, 60.0], [2, 2]),
        ] {
            let (_, own, why) = play(driver, ours, pictures, false);
            assert!(!own, "{what}: {why}");
        }
        // Only evener: it stays if the frames are no longer for it.
        let (_, own, why) = play([1.2, 3.5, 30.0], [1.2, 1.5, 32.0], [2, 2], false);
        assert!(own, "{why}");
        let (_, own, why) = play_longer([1.2, 3.5, 30.0], [1.2, 1.5, 32.0], [2, 2], false, 0.4);
        assert!(!own, "{why}");
        // A menu in the second half of a pair: both halves are played again.
        let mut turns = Turns::default();
        for n in 0..TURN + 9 {
            turns.shown(2);
            assert!(matches!((n + 1 == TURN, turns.frame(16.0, 1.0, 30.0, false)), (true, Next::Turns) | (false, Next::Goes)));
        }
        assert!(turns.half.is_some() && turns.turn == 1);
        turns.pair_again();
        assert!(turns.half.is_none() && (turns.turn, turns.frames) == (0, 0));
        // The driver has the ticks in our turn as well (a limit): never a pair of that.
        let mut turns = Turns::default();
        for n in 0..10 * TURN {
            turns.shown(2);
            if !turns.nobody_took_it(false) {
                assert_ne!(turns.frame(16.0, 1.0, 30.0, false), Next::Stays(true, String::new()), "{n}");
            }
        }
        assert!(turns.pairs.is_empty() && !turns.over);
        // No present in a turn says how many pictures it showed: it does not count.
        (0..TURN).for_each(|_| _ = turns.frame(16.0, 1.0, 30.0, false));
        assert!(turns.half.is_none() && turns.turn == 0);
        let (_, own, why) = play([1.6, 1.0, 33.0], [0.2, 1.0, 38.0], [2, 2], true);
        assert!(!own && why.contains("gave up"), "{why}");
    }

    #[test]
    fn it_is_off_unless_asked_for() {
        assert_eq!(["", "0", "1", "on", " always ", "2"].map(asked_by), [Asked::No, Asked::No, Asked::Turns, Asked::Turns, Asked::Always, Asked::No]);
        assert_eq!([0, 1, 2, 3, 4].map(is_ours), [false, true, true, false, false]);
    }
}
