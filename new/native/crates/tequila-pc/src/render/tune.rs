//! `LARP_X_TUNE=1` (tequila-sunrise): the card itself says which way of writing a program is the quicker one, while somebody plays.
//!
//! A bench draws one saved frame, and the driver makes the same program quick in one text and slow in another without saying why; what a bench calls 5 % is
//! nought in play as often as not. So compute programs may have up to four other texts that do the very same ([`WAYS`]; proven before they come here, by
//! `scripts\tuner`), in the folder `tune` beside the programs of `LARP_PC_RENDER_SWAP`: `<hash>.<digest of the text they stand in for>.<1 to 4>.dxil`. A text
//! that was made of another digest than the one that runs is left alone.
//!
//! While one of them is undecided, the clock by samples ([`super::clock`], `LARP_X_CARD_SAMPLE`) takes a second frame [`BEHIND`] frames behind each: the scene
//! is the same then. In one of the two a program runs as it is, in the other with one of its other texts; which comes first is a coin of its own for each
//! program and pair, so that neither the scene nor the neighbours speak for one side. The logarithm of the two times is one word on it. A text that is surely
//! quicker by [`LEAST`] stays, one that surely is not goes, and `LARP_X_TUNE_BOOK=<file>` keeps the words for the next start, with the driver's version: another
//! driver begins anew. Nothing here changes the picture: all texts of a program write the same.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::clock::lock;
use super::desc::Stage;
use super::pack::{Code, Pack};

/// The forms of the other texts: this one and the next three.
const FORMS: u8 = 85;
/// Other texts a program may have.
const WAYS: u8 = 4;
/// Programs that may have some.
const MOST: usize = 96;
/// The second frame of a pair comes so many behind the first: the card is through with the lists of that one then.
pub(super) const BEHIND: u32 = 16;

/// Pairs before there is a verdict, and pairs after which one that is still undecided goes.
const PAIRS: u32 = 24;
const LONG: u32 = 2000;
/// What a text has to save of the program's time (as a logarithm), and by how many times what that is unsure by.
const LEAST: f64 = 0.005;
const SURE: f64 = 3.0;
/// A program that took so much more or less in one frame than in the other had other work to do. (As a logarithm.)
const OTHER: f64 = 0.4;
/// Less than this in milliseconds is no time to compare.
const SHORT: f64 = 0.002;

pub(super) fn is(form: u8) -> bool {
    (FORMS..FORMS + WAYS).contains(&form)
}

/// What is known of one text: pairs, the mean of the logarithms and the sum of their squares about it, and what the program takes as it is, in ms.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Words {
    n: u32,
    mean: f64,
    squares: f64,
    took: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Open,
    Won,
    Out,
}

impl Words {
    fn hears(&mut self, ln: f64, took: f64) {
        self.n += 1;
        let off = ln - self.mean;
        self.mean += off / f64::from(self.n);
        self.squares += off * (ln - self.mean);
        self.took += (took - self.took) / f64::from(self.n);
    }

    /// How unsure the mean is.
    fn give(&self) -> f64 {
        if self.n < 2 { f64::INFINITY } else { (self.squares / f64::from(self.n - 1) / f64::from(self.n)).sqrt() }
    }

    fn verdict(&self) -> Verdict {
        let give = SURE * self.give();
        match () {
            () if self.n < PAIRS => Verdict::Open,
            () if self.mean + give < -LEAST => Verdict::Won,
            () if self.mean - give > -LEAST || self.n >= LONG => Verdict::Out,
            () => Verdict::Open,
        }
    }
}

struct Way {
    form: u8,
    digest: u128,
    file: PathBuf,
}

struct Tried {
    hash: u64,
    /// Of the text it runs with as a rule.
    digest: u128,
    ways: Vec<Way>,
    /// The form it runs in now.
    now: AtomicU8,
}

#[derive(Default)]
struct State {
    /// By program and way.
    words: Vec<Vec<Words>>,
    pair: u64,
    /// What the kinds of the clock are: the program's place, and its form.
    kinds: HashMap<u64, (usize, u8)>,
    /// What the first frame of the pair left.
    first: HashMap<usize, Seen>,
}

/// What one frame says of a program: the form it had (none: more than one), ticks, how many stretches.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    form: Option<u8>,
    ticks: u64,
    times: u64,
}

struct Tuner {
    /// By rising hash.
    programs: Vec<Tried>,
    state: Mutex<State>,
    book: Option<(PathBuf, String)>,
    /// None of them is undecided any more.
    settled: AtomicBool,
}

static TUNER: OnceLock<Option<Tuner>> = OnceLock::new();
/// A list was refused: every program as it is, for the rest of the run.
static STOPPED: AtomicBool = AtomicBool::new(false);

#[inline]
fn running() -> Option<&'static Tuner> {
    TUNER.get()?.as_ref().filter(|_| !STOPPED.load(Relaxed))
}

pub(super) fn stops() {
    STOPPED.store(true, Relaxed);
}

/// Looks for the other texts and what is known of them. The compute programs and forms to be made; `driver` is its version.
pub(super) fn start(pack: &Pack, driver: &str) -> Vec<(u64, u8)> {
    let says = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    if says("LARP_X_TUNE").as_deref().map(str::trim) != Some("1") {
        return Vec::new();
    }
    let tuner = TUNER.get_or_init(|| {
        let folder = PathBuf::from(says("LARP_PC_RENDER_SWAP")?).join("tune");
        let programs = of_pack(&folder, pack);
        if programs.is_empty() {
            tracing::info!("PC renderer: no programs to try in {}", folder.display());
            return None;
        }
        let tuner = Tuner::new(programs, says("LARP_X_TUNE_BOOK").map(|b| (PathBuf::from(b), driver.to_owned())));
        tracing::info!("PC renderer: {}", tuner.line());
        if super::clock::every() < 4 * BEHIND {
            tracing::warn!("PC renderer: no program is tried: that takes a clock in one frame of {} or more (LARP_X_CARD_SAMPLE)", 4 * BEHIND);
        }
        Some(tuner)
    });
    tuner.as_ref().map(Tuner::forms).unwrap_or_default()
}

fn of_pack(folder: &Path, pack: &Pack) -> Vec<Tried> {
    found(folder, |hash| super::first::digest(&pack.program(hash, Stage::Compute).ok()?.code))
}

/// For a test with a card: the texts of a folder, for the rest of the process.
#[cfg(test)]
pub(super) fn starts_with(folder: &Path, pack: &Pack) -> Vec<(u64, u8)> {
    TUNER.get_or_init(|| Some(Tuner::new(of_pack(folder, pack), None))).as_ref().map(Tuner::forms).unwrap_or_default()
}

/// For a test: `hash` runs in that form from now on.
#[cfg(test)]
pub(super) fn runs_in(hash: u64, form: u8) {
    let t = running().expect("texts to try");
    t.programs[t.place(hash).expect("one of them")].now.store(form, Relaxed);
}

/// The other texts of a folder, of programs that run with the text they stand in for.
fn found(folder: &Path, runs: impl Fn(u64) -> Option<u128>) -> Vec<Tried> {
    let mut all: Vec<(u64, u128, u8, PathBuf)> = Vec::new();
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        let parts: Vec<&str> = name.to_str().unwrap_or_default().split('.').collect();
        let &[hash, of, way, "dxil"] = parts.as_slice() else { continue };
        let (Ok(hash), Ok(of), Ok(way)) = (u64::from_str_radix(hash, 16), u128::from_str_radix(of, 16), way.parse::<u8>()) else { continue };
        if (1..=WAYS).contains(&way) {
            all.push((hash, of, way, file.path()));
        }
    }
    all.sort();
    let mut programs: Vec<Tried> = Vec::new();
    let mut old = 0;
    for (hash, of, way, file) in all {
        let new = programs.last().is_none_or(|p| p.hash != hash);
        if new && programs.len() == MOST {
            break;
        }
        if runs(hash) != Some(of) {
            old += 1;
            continue;
        }
        let Some(digest) = super::pack::file(&file).ok().and_then(|code| super::first::digest(&code)) else { continue };
        if new {
            programs.push(Tried { hash, digest: of, ways: Vec::new(), now: AtomicU8::new(0) });
        }
        if let Some(p) = programs.last_mut() {
            p.ways.push(Way { form: FORMS + way - 1, digest, file });
        }
    }
    if old > 0 {
        tracing::warn!("PC renderer: {old} texts to try were made of programs that do not run any more");
    }
    programs
}

/// The code of one of them.
pub(super) fn code(hash: u64, form: u8) -> Result<Code, String> {
    let tuner = TUNER.get().and_then(|t| t.as_ref()).ok_or("no programs are tried")?;
    let way = tuner.place(hash).and_then(|i| tuner.programs[i].ways.iter().find(|w| w.form == form));
    super::pack::file(&way.ok_or_else(|| format!("no text {form} of compute program {hash:016x}"))?.file)
}

/// The form compute program `hash` runs in now; nought: as it is.
#[inline]
pub(super) fn form(hash: u64) -> u8 {
    running().and_then(|t| t.place(hash).map(|i| t.programs[i].now.load(Relaxed))).unwrap_or(0)
}

/// What the clock calls the work of a program (`object`: the engine's) in this form.
pub(super) fn kind(object: u64, hash: Option<u64>, form: u8) -> u64 {
    // (Addresses of a process have 47 bits, and the last bit is for draws.)
    let kind = object | u64::from(form) << 48;
    if let Some(tuner) = running() {
        let mut state = lock(&tuner.state);
        match hash.and_then(|h| tuner.place(h)) {
            Some(i) => _ = state.kinds.insert(kind, (i, form)),
            // (The engine may have put another program where one of ours lay.)
            None => _ = state.kinds.remove(&kind),
        }
    }
    kind
}

/// Whether the clock is to take two frames each time.
pub(super) fn goes_on() -> bool {
    running().is_some_and(|t| !t.settled.load(Relaxed))
}

/// A frame with a clock begins, the first or the second of a pair.
pub(super) fn begins(second: bool) {
    if let Some(t) = running() {
        t.begins(second);
    }
}

/// The second frame of a pair is recorded: from here on each runs as is best for all that is known.
pub(super) fn rests() {
    if let Some(t) = running() {
        t.rests();
    }
}

/// All a frame with a clock left is there: ticks and stretches of each kind, by queue. `rate`: ticks of a millisecond.
pub(super) fn over(second: bool, kinds: &HashMap<(usize, u64), (u64, u64)>, rate: f64) {
    if let Some(t) = running() {
        t.over(second, kinds, rate);
    }
}

/// For the log, once a minute; the book is written then too.
pub(super) fn says() -> Option<String> {
    let tuner = running()?;
    tuner.writes();
    Some(tuner.line())
}

/// A coin of its own for each program and pair.
fn coin(hash: u64, pair: u64) -> bool {
    let mut x = hash ^ pair.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) & 1 == 1
}

impl Tuner {
    fn new(programs: Vec<Tried>, book: Option<(PathBuf, String)>) -> Tuner {
        let known = book.as_ref().and_then(|(file, driver)| Some(read(&std::fs::read_to_string(file).ok()?, driver))).unwrap_or_default();
        let words = programs.iter().map(|p| p.ways.iter().map(|w| known.get(&(p.hash, p.digest, w.digest)).copied().unwrap_or_default()).collect()).collect();
        let tuner = Tuner { programs, state: Mutex::new(State { words, ..Default::default() }), book, settled: AtomicBool::new(false) };
        tuner.rests();
        tuner
    }

    /// The compute programs and forms to be made.
    fn forms(&self) -> Vec<(u64, u8)> {
        self.programs.iter().flat_map(|p| p.ways.iter().map(|w| (p.hash, w.form))).collect()
    }

    #[inline]
    fn place(&self, hash: u64) -> Option<usize> {
        self.programs.binary_search_by_key(&hash, |p| p.hash).ok()
    }

    /// The best that won, else as it is.
    fn best(&self, words: &[Words], i: usize) -> u8 {
        let won = words.iter().zip(&self.programs[i].ways).filter(|(w, _)| w.verdict() == Verdict::Won);
        won.min_by(|a, b| a.0.mean.total_cmp(&b.0.mean)).map_or(0, |(_, way)| way.form)
    }

    fn begins(&self, second: bool) {
        let mut s = lock(&self.state);
        s.pair += u64::from(!second);
        for (i, p) in self.programs.iter().enumerate() {
            let open: Vec<u8> = s.words[i].iter().zip(&p.ways).filter(|(w, _)| w.verdict() == Verdict::Open).map(|(_, way)| way.form).collect();
            let form = match open.len() {
                0 => self.best(&s.words[i], i),
                n if coin(p.hash, s.pair) != second => open[(s.pair as usize + i) % n],
                _ => 0,
            };
            p.now.store(form, Relaxed);
        }
    }

    fn rests(&self) {
        let s = lock(&self.state);
        for (i, p) in self.programs.iter().enumerate() {
            p.now.store(self.best(&s.words[i], i), Relaxed);
        }
        self.settled.store(s.words.iter().flatten().all(|w| w.verdict() != Verdict::Open), Relaxed);
    }

    fn over(&self, second: bool, kinds: &HashMap<(usize, u64), (u64, u64)>, rate: f64) {
        let mut s = lock(&self.state);
        let mut seen: HashMap<usize, Seen> = HashMap::new();
        for ((_, kind), &(ticks, times)) in kinds {
            let Some(&(i, form)) = s.kinds.get(kind) else { continue };
            let e = seen.entry(i).or_insert(Seen { form: Some(form), ticks: 0, times: 0 });
            e.form = e.form.filter(|f| *f == form);
            e.ticks += ticks;
            e.times += times;
        }
        if !second {
            s.first = seen;
            return;
        }
        let first = std::mem::take(&mut s.first);
        for (i, b) in seen {
            let Some(a) = first.get(&i) else { continue };
            // (One as it is, the other not; a program that ran more often in one of them had other work.)
            let (old, new, form) = match (a.form, b.form) {
                (Some(0), Some(f)) if f != 0 => (a, &b, f),
                (Some(f), Some(0)) if f != 0 => (&b, a, f),
                _ => continue,
            };
            let [was, is] = [old, new].map(|t| t.ticks as f64 / rate);
            if old.times != new.times || was < SHORT || is < SHORT {
                continue;
            }
            let ln = (is / was).ln();
            if ln.abs() < OTHER
                && let Some(way) = self.programs[i].ways.iter().position(|w| w.form == form)
            {
                s.words[i][way].hears(ln, was);
            }
        }
    }

    fn line(&self) -> String {
        let s = lock(&self.state);
        let all = || self.programs.iter().zip(&s.words).flat_map(|(p, words)| p.ways.iter().zip(words).map(move |(way, w)| (p, way, w)));
        let count = |v: Verdict| all().filter(|(_, _, w)| w.verdict() == v).count();
        let mut text = format!(
            "programs on trial: {} with {} other texts, {} undecided, {} won, {} out",
            self.programs.len(),
            all().count(),
            count(Verdict::Open),
            count(Verdict::Won),
            count(Verdict::Out)
        );
        let mut heard: Vec<_> = all().filter(|(_, _, w)| w.n >= 2).collect();
        heard.sort_by(|a, b| (a.2.mean * a.2.took).total_cmp(&(b.2.mean * b.2.took)));
        for (p, way, w) in heard.iter().take(40) {
            let part = |ln: f64| 100.0 * (ln.exp() - 1.0);
            let mark = match w.verdict() {
                Verdict::Open => "",
                Verdict::Won => " WON",
                Verdict::Out => " out",
            };
            text.push_str(&format!(" | {:08x}.{} {:+.1} +-{:.1} % of {:.0} us, {} pairs{mark}", p.hash >> 32, way.form - FORMS + 1, part(w.mean), 100.0 * SURE * w.give(), 1000.0 * w.took, w.n));
        }
        text
    }

    /// Writes the book, on a thread of its own.
    fn writes(&self) {
        let Some((file, driver)) = self.book.clone() else { return };
        let text = {
            let s = lock(&self.state);
            let rows = self.programs.iter().zip(&s.words).flat_map(|(p, words)| p.ways.iter().zip(words).map(|(way, w)| row((p.hash, p.digest, way.digest), w)).collect::<Vec<_>>());
            format!("driver {driver}\n{}", rows.collect::<String>())
        };
        let _ = std::thread::Builder::new().name("pc-tune".into()).spawn(move || {
            // (Whole or not at all: the game ends at any moment.)
            let new = file.with_extension("new");
            if let Err(e) = std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &file)) {
                tracing::warn!("PC renderer: the book of programs on trial: {e}");
            }
        });
    }
}

type Key = (u64, u128, u128);

fn row((hash, of, way): Key, w: &Words) -> String {
    format!("{hash:016x} {of:032x} {way:032x} {} {:e} {:e} {:e}\n", w.n, w.mean, w.squares, w.took)
}

/// What a book of this driver says; nothing of another's, and no row that does not read.
fn read(text: &str, driver: &str) -> HashMap<Key, Words> {
    let mut lines = text.lines();
    if lines.next().and_then(|l| l.strip_prefix("driver ")) != Some(driver) {
        return HashMap::new();
    }
    let one = |line: &str| {
        let p: Vec<&str> = line.split_whitespace().collect();
        let &[hash, of, way, n, mean, squares, took] = p.as_slice() else { return None };
        let number = |v: &str| v.parse::<f64>().ok().filter(|v| v.is_finite());
        let words = Words { n: n.parse().ok()?, mean: number(mean)?, squares: number(squares).filter(|s| *s >= 0.0)?, took: number(took)? };
        Some(((u64::from_str_radix(hash, 16).ok()?, u128::from_str_radix(of, 16).ok()?, u128::from_str_radix(way, 16).ok()?), words))
    };
    lines.filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(hash: u64, ways: u8) -> Tried {
        let ways = (0..ways).map(|w| Way { form: FORMS + w, digest: u128::from(hash) << 8 | u128::from(w), file: PathBuf::new() }).collect();
        Tried { hash, digest: u128::from(hash), ways, now: AtomicU8::new(0) }
    }

    /// Plays: scenes that wander, programs with a true gain, noise of the card. How the words end.
    fn plays(tuner: &Tuner, pairs: usize, gain: impl Fn(usize, u8) -> f64, seed: u64) {
        let mut x = seed | 1;
        let mut any = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut scene = 1.0;
        for _ in 0..pairs {
            // (Seconds lie between two pairs: another scene. The two of a pair are a quarter of a second apart, and something changes in it.)
            scene = (scene * (0.8 + 0.4 * any())).clamp(0.3, 3.0);
            for second in [false, true] {
                tuner.begins(second);
                scene *= 0.97 + 0.06 * any();
                let mut kinds = HashMap::new();
                for (i, p) in tuner.programs.iter().enumerate() {
                    let form = p.now.load(Relaxed);
                    let kind = (0x1000 + i as u64 * 16) | u64::from(form) << 48;
                    lock(&tuner.state).kinds.insert(kind, (i, form));
                    let took = 200_000.0 * scene * (1.0 + gain(i, form)) * (0.98 + 0.04 * any());
                    kinds.insert((0, kind), (took as u64, 2));
                }
                tuner.over(second, &kinds, 1_000_000.0);
            }
            tuner.rests();
        }
    }

    #[test]
    fn the_quicker_text_stays_and_the_others_go() {
        let tuner = Tuner::new(vec![tried(5, 3), tried(7, 1), tried(9, 1)], None);
        // Program 0: one text 1 % slower, one 4 % quicker, one 8 % quicker. Program 1: all the same. Program 2: 10 % slower.
        let gain = |i: usize, form: u8| match (i, form.wrapping_sub(FORMS)) {
            (0, 0) => 0.01,
            (0, 1) => -0.04,
            (0, 2) => -0.08,
            (2, 0) => 0.10,
            _ => 0.0,
        };
        plays(&tuner, 600, gain, 77);
        assert_eq!([5, 7, 9].map(|h| tuner.programs[tuner.place(h).unwrap()].now.load(Relaxed)), [FORMS + 2, 0, 0], "{}", tuner.line());
        assert!(tuner.settled.load(Relaxed), "{}", tuner.line());
        let words = lock(&tuner.state).words.clone();
        assert!((words[0][2].mean - (0.92f64).ln()).abs() < 0.01 && (words[2][0].mean - (1.1f64).ln()).abs() < 0.02, "{words:?}");
    }

    /// Texts that are as quick as the program itself do not stay by chance, but for a few.
    #[test]
    fn chance_seldom_wins() {
        let mut won = 0;
        for seed in 0..40 {
            let tuner = Tuner::new((1..=10).map(|h| tried(h * 3, 1)).collect(), None);
            plays(&tuner, 300, |_, _| 0.0, 1000 + seed * 7);
            won += lock(&tuner.state).words.iter().flatten().filter(|w| w.verdict() == Verdict::Won).count();
        }
        assert!(won <= 8, "{won} of 400");
    }

    #[test]
    fn a_frame_with_both_texts_or_other_work_says_nothing() {
        let tuner = Tuner::new(vec![tried(5, 1)], None);
        let [old, new] = [0x1000, 0x1000 | u64::from(FORMS) << 48];
        lock(&tuner.state).kinds.extend([(old, (0, 0)), (new, (0, FORMS))]);
        let frame = |of: &[(u64, u64, u64)]| of.iter().map(|&(kind, ticks, times)| ((0, kind), (ticks, times))).collect::<HashMap<_, _>>();
        let heard = || lock(&tuner.state).words[0][0].n;
        let pair = |a: &[(u64, u64, u64)], b: &[(u64, u64, u64)]| {
            tuner.over(false, &frame(a), 1000.0);
            tuner.over(true, &frame(b), 1000.0);
        };
        pair(&[(old, 100, 1)], &[(old, 90, 1)]);
        pair(&[(old, 100, 1), (new, 100, 1)], &[(new, 90, 1)]);
        pair(&[(old, 100, 1)], &[(new, 90, 2)]);
        pair(&[(old, 100, 1)], &[(new, 300, 1)]);
        pair(&[(old, 1, 1)], &[(new, 1, 1)]);
        pair(&[], &[(new, 90, 1)]);
        assert_eq!(heard(), 0);
        pair(&[(old, 100, 1)], &[(new, 90, 1)]);
        pair(&[(new, 90, 1)], &[(old, 100, 1)]);
        assert_eq!(heard(), 2);
        let w = lock(&tuner.state).words[0][0];
        assert!((w.mean - 0.9f64.ln()).abs() < 1e-12 && w.squares < 1e-20 && (w.took - 0.1).abs() < 1e-12, "{w:?}");
    }

    #[test]
    fn the_book_is_read_back_and_is_of_one_driver() {
        let mut w = Words::default();
        [-0.05, -0.04, -0.061].iter().for_each(|&ln| w.hears(ln, 0.21));
        let key = (0x5cf0_0dc3_9042_edaf, 77u128 << 100, 5u128);
        let text = format!("driver 32.0.1\n{}no row\n1 2 3 4 nan 5 6\n", row(key, &w));
        assert_eq!(read(&text, "32.0.1"), HashMap::from([(key, w)]));
        assert!(read(&text, "32.0.2").is_empty() && read("", "32.0.1").is_empty());
    }

    #[test]
    fn a_text_of_another_program_is_left_alone() {
        let folder = std::env::temp_dir().join(format!("tequila-tune-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut code = b"DXBC".to_vec();
        code.extend([7u8; 28]);
        for name in ["0000000000000005.0000000000000000000000000000000a.1.dxil", "0000000000000005.0000000000000000000000000000000b.2.dxil", "0000000000000006.0000000000000000000000000000000a.9.dxil", "readme.txt"] {
            std::fs::write(folder.join(name), &code).unwrap();
        }
        let found = found(&folder, |hash| Some(if hash == 5 { 10 } else { 11 }));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found.iter().map(|p| (p.hash, p.ways.iter().map(|w| w.form).collect::<Vec<_>>())).collect::<Vec<_>>(), [(5, vec![FORMS])]);
    }

    #[test]
    fn coins_are_even_and_of_their_own() {
        let heads = (0..10_000).filter(|&p| coin(0x5cf0_0dc3_9042_edaf, p)).count();
        let same = (0..10_000).filter(|&p| coin(0x5cf0_0dc3_9042_edaf, p) == coin(0x2dc3_64df_0000_0001, p)).count();
        assert!((4_800..5_200).contains(&heads) && (4_800..5_200).contains(&same), "{heads} {same}");
    }
}
