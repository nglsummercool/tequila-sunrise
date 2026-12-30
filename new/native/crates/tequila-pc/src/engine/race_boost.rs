//! The catch-up of the rivals in a race, toned down (`LARP_X_RACE_BOOST=<share of the extra that stays, 0 to 1>`;
//! nothing of this runs without it; 1 changes nothing and only measures).
//!
//! The title has a manager for races (update +0x1750CA0): a list of the racers with each one's way along the
//! route. Once a frame +0x1751B20 goes through it and gives each driver of the computer's, by how far he is
//! ahead of or behind the player ALONG THE ROUTE:
//! - extra power (up to +1.0, twice the engine) and a second extra that rises when the wheels slip (most likely
//!   grip), both through the call at +0x1751EC0;
//! - a top speed raised or lowered in percent, through the call at +0x1751FBC. The title's own numbers for a
//!   racer: +50 % at 100 m behind, -50 % at 200 m ahead; a race's script may set others.
//!
//! These two calls come here. What is above 0 is multiplied by the share, so a car never gets less than its own
//! power, and what holds a rival back when he leads stays as it is. Nothing is kept, so nothing has to be put
//! back: the title works the numbers out again in the next frame. Pursuits, traffic and missions without a race
//! of this manager do not pass these two calls; story races that use the same manager do.
//!
//! One line a second in the log while a race is on: each near rival's place, how far he is ahead of the player,
//! what the title asked for and what it got; and, all along the route and not in the world, his speed and his
//! longest step in one frame (a car that is put somewhere else should show up there). Read in the program only,
//! never seen in a race: that these are metres, that the second extra is grip, and which races use the manager.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The code read: where it is and how it begins.
const BAND: (usize, [u8; 16]) = (0x175_1B20, [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xF8]);
const EXTRAS: (usize, [u8; 16]) = (0x4A1_9240, [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x70, 0xC5, 0x78, 0x29, 0x44, 0x24, 0x60, 0xC5, 0xF8, 0x29]);
const PERCENT: (usize, [u8; 16]) = (0x1A7_D940, [0xC5, 0xFA, 0x10, 0x81, 0x64, 0x04, 0x00, 0x00, 0xC5, 0xF8, 0x2E, 0xC1, 0x75, 0x03, 0x7A, 0x01]);
const EXTRAS_CALL: (usize, [u8; 5]) = (0x175_1EC0, [0xE8, 0x7B, 0x73, 0x2C, 0x03]);
const PERCENT_CALL: (usize, [u8; 5]) = (0x175_1FBC, [0xE8, 0x7F, 0xB9, 0x32, 0x00]);

/// The manager's data: the racers, how many, which one is the player; and the pool of the vehicles.
const RACERS: usize = 0xA4B_9C70;
const COUNT: usize = 0xA4B_9C6C;
const PLAYER: usize = 0xA4B_BF7C;
const POOL: usize = 0xABB_E8C8;
/// A racer: its vehicle's handle at 0, its way along the route at 8 (a pointer), its numbers from 0x14 to 0x74.
const RACER: usize = 0x88;
const MOST: usize = 64;
const NOBODY: u32 = 0x1_FFFF;

/// `(vehicle or its driver's task's owner, power, second extra, kind, a third number)`.
type Extras = unsafe extern "system" fn(usize, f32, f32, u8, f32);
/// `(the vehicle's part with the percentages, percent)`.
type Percent = unsafe extern "system" fn(usize, f32);

static TITLE_EXTRAS: AtomicUsize = AtomicUsize::new(0);
static TITLE_PERCENT: AtomicUsize = AtomicUsize::new(0);
/// The share, as the bits of an `f32`.
static SHARE: AtomicU32 = AtomicU32::new(0x3F80_0000);
static PLACES: OnceLock<Places> = OnceLock::new();
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
/// Said already that a car was not among the racers.
static STRANGER: AtomicBool = AtomicBool::new(false);

/// What stays of an extra: the part above 0 times the share. (No number: as it came.)
fn toned(extra: f32, share: f32) -> f32 {
    if extra > 0.0 { extra * share } else { extra }
}

/// Where the manager's data are.
#[derive(Clone, Copy, Debug)]
struct Places {
    racers: usize,
    count: usize,
    player: usize,
    pool: usize,
}

/// # Safety
/// `at` is a place in the title's memory that the title itself reads in this call.
unsafe fn get<T: Copy>(at: usize) -> T {
    // SAFETY: by contract.
    unsafe { (at as *const T).read_unaligned() }
}

impl Places {
    fn of(base: usize) -> Places {
        Places { racers: base + RACERS, count: base + COUNT, player: base + PLAYER, pool: base + POOL }
    }

    /// # Safety
    /// The title's data, on the thread that goes through the racers (this and the two below).
    unsafe fn vehicle(&self, racer: usize) -> Option<usize> {
        // SAFETY: by contract; the pool's fields as the title reads them.
        unsafe {
            let handle: u32 = get(self.racers + racer * RACER);
            let pool: usize = get(self.pool);
            if handle == NOBODY || pool == 0 {
                return None;
            }
            let at = (handle & NOBODY) as usize;
            let age: u32 = get(get::<usize>(pool + 0x28) + 4 * at);
            let first: usize = get(pool);
            if !age & get::<u32>(pool + 0x30) != 0 || age & 0x7FE_0000 != handle & 0xFFFE_0000 || first == 0 {
                return None;
            }
            Some(first + at * get::<u32>(pool + 8) as usize)
        }
    }

    unsafe fn count(&self) -> usize {
        // SAFETY: by contract.
        (unsafe { get::<u32>(self.count) } as usize).min(MOST)
    }

    unsafe fn player(&self) -> Option<usize> {
        // SAFETY: by contract.
        let at = usize::try_from(unsafe { get::<i32>(self.player) }).ok()?;
        // SAFETY: by contract.
        (at < unsafe { self.count() }).then_some(at)
    }

    /// Which racer has the entity `who` (its number at +0x9C is compared, so that a part of it will do).
    unsafe fn racer_of(&self, who: usize) -> Option<usize> {
        // SAFETY: by contract; `who` is an entity the title just handed over.
        unsafe {
            let id: u32 = get(who + 0x9C);
            (0..self.count()).find(|&i| self.vehicle(i).is_some_and(|v| v == who || get::<u32>(v + 0x9C) == id))
        }
    }

    /// Metres along the route and the place, of a racer who has a way.
    unsafe fn way(&self, racer: usize) -> Option<(f32, i32)> {
        // SAFETY: by contract.
        unsafe {
            let way: usize = get(self.racers + racer * RACER + 8);
            (way != 0).then(|| (get(way + 0x160), get(way + 0x344)))
        }
    }
}

/// One racer since the last line.
#[derive(Clone, Copy, Default, Debug)]
struct Racer {
    /// Metres along the route, the way made since the last line, and the longest step from one frame to the next.
    at: Option<f32>,
    driven: f32,
    longest: f32,
    ahead: f32,
    place: i32,
    /// Power, second extra, percent: asked for, and the script's own percent, which counts before the title's.
    asked: [f32; 3],
    script: f32,
}

impl Racer {
    fn stands(&mut self, now: f32) {
        if let Some(before) = self.at.replace(now) {
            self.driven += now - before;
            if (now - before).abs() > self.longest.abs() {
                self.longest = now - before;
            }
        }
    }
}

struct Seen {
    since: Instant,
    last: usize,
    racers: [Racer; MOST],
    /// The numbers of each racer the log has already.
    told: [Option<[u32; 24]>; MOST],
}

/// How far along the route a rival is still in the line, in metres.
const NEAR: f32 = 300.0;
const EVERY: Duration = Duration::from_secs(1);

fn line(racers: &[Racer], player: usize, seconds: f32, share: f32) -> String {
    let you = &racers[player];
    let mut text = format!("race: you place {} {:.0} m/s at {:.0} m of the route", you.place, you.driven / seconds, you.at.unwrap_or(f32::NAN));
    for (i, r) in racers.iter().enumerate().filter(|&(i, r)| i != player && r.at.is_some() && r.ahead.abs() <= NEAR) {
        let [p, g, t] = r.asked;
        text += &format!(
            " | #{i} place {} {:+.0} m from you, {:.0} m/s, longest step {:+.1} m, asked power {p:+.2} second {g:+.2} top {t:+.0} %, given {:+.2} {:+.2} {:+.0} %",
            r.place, r.ahead, r.driven / seconds, r.longest, toned(p, share), toned(g, share), toned(t, share),
        );
        if r.script.abs() > 1e-6 {
            text += &format!(" (a script's own {:+.0} % counts instead)", r.script);
        }
    }
    text
}

/// A racer's numbers as the race set them, in words.
fn numbers(racer: usize, n: &[u32; 24]) -> String {
    // (Words from +0x14 on.)
    let f = |at: usize| f32::from_bits(n[(at - 0x14) / 4]);
    let on = |at: usize| if n[(at - 0x14) / 4] & 0xFF == 1 { "on" } else { "off" };
    format!(
        "race: rival #{racer} is set to: power {:+.2} (fades {} from {:.0} to {:.0} m ahead), second extra {:+.2}; speed cap {} {:.0} m/s at {:.0} m ahead to {:.0} at {:.0}; top speed {} {:+.0} % at {:.0} m behind, {:+.0} % at {:.0} m ahead, middle {:.0} m",
        f(0x24), on(0x14), f(0x18), f(0x1C), f(0x20), on(0x28), f(0x30), f(0x2C), f(0x38), f(0x34), on(0x3C), f(0x48), f(0x44), f(0x50), f(0x4C), f(0x40),
    )
}

/// Keeps what the title asks of a racer, and gives the lines that are due.
///
/// # Safety
/// As [`Places::vehicle`].
unsafe fn see(places: &Places, seen: &mut Option<Seen>, racer: usize, power: f32, second: f32, now: Instant, share: f32) -> Vec<String> {
    let mut lines = Vec::new();
    // SAFETY: by contract.
    let Some(player) = (unsafe { places.player() }) else {
        return lines;
    };
    let fresh = || Seen { since: now, last: MOST, racers: [Racer::default(); MOST], told: [None; MOST] };
    let s = seen.get_or_insert_with(fresh);
    // A new race, or a long rest: start again.
    if now.duration_since(s.since) > 5 * EVERY {
        *s = fresh();
    }
    if racer <= s.last {
        // A new round through the racers.
        let passed = now.duration_since(s.since);
        if passed >= EVERY {
            lines.push(line(&s.racers, player, passed.as_secs_f32(), share));
            s.since = now;
            for r in &mut s.racers {
                *r = Racer { at: r.at, ..Racer::default() };
            }
        }
        // SAFETY: by contract.
        if let Some((along, place)) = unsafe { places.way(player) } {
            s.racers[player].stands(along);
            s.racers[player].place = place;
        }
    }
    s.last = racer;
    // SAFETY: by contract.
    let (own, his) = unsafe { (places.way(player), places.way(racer)) };
    let r = &mut s.racers[racer];
    if let Some((along, place)) = his {
        r.stands(along);
        r.place = place;
    }
    r.ahead = his.zip(own).map_or(f32::NAN, |(h, o)| h.0 - o.0);
    [r.asked[0], r.asked[1]] = [power, second];
    // SAFETY: by contract: the racer's own numbers.
    let set: [u32; 24] = unsafe { get(places.racers + racer * RACER + 0x14) };
    if s.told[racer] != Some(set) && lines.is_empty() && (s.told[racer].is_none() || now.duration_since(s.since) < EVERY / 50) {
        s.told[racer] = Some(set);
        lines.push(numbers(racer, &set));
    }
    lines
}

unsafe extern "system" fn extras(who: usize, power: f32, second: f32, kind: u8, third: f32) {
    let share = f32::from_bits(SHARE.load(Ordering::Relaxed));
    let mut give = (power, second);
    if who != 0
        // SAFETY: as below.
        && PLACES.get().is_some_and(|p| unsafe { p.racer_of(who) }.is_none())
        && !STRANGER.swap(true, Ordering::Relaxed)
    {
        tracing::warn!("race boost: the title asks for a car that is not in its list of racers; it gets what was asked");
    }
    if who != 0
        && let Some(places) = PLACES.get()
        // SAFETY: the title just went to this racer, on this thread.
        && let Some(racer) = unsafe { places.racer_of(who) }
        // SAFETY: as above. The player's own car is left alone.
        && unsafe { places.player() }.is_some_and(|p| p != racer)
    {
        give = (toned(power, share), toned(second, share));
        if let Ok(mut seen) = SEEN.try_lock() {
            // SAFETY: as above.
            for text in unsafe { see(places, &mut seen, racer, power, second, Instant::now(), share) } {
                tracing::info!("{text}");
            }
        }
    }
    // SAFETY: the function this call named, with its own arguments.
    unsafe {
        let title = std::mem::transmute::<usize, Extras>(TITLE_EXTRAS.load(Ordering::Acquire));
        title(who, give.0, give.1, kind, third);
    }
}

unsafe extern "system" fn percent(part: usize, asked: f32) {
    let share = f32::from_bits(SHARE.load(Ordering::Relaxed));
    let mut give = asked;
    if let Some(places) = PLACES.get()
        // SAFETY: the part names its vehicle at +8 (the low bits are flags), as the title reads it.
        && let owner = unsafe { get::<usize>(part + 8) } & !0xF
        && owner != 0
        // SAFETY: the title just went to this racer, on this thread.
        && let Some(racer) = unsafe { places.racer_of(owner) }
        // SAFETY: as above.
        && unsafe { places.player() }.is_some_and(|p| p != racer)
    {
        give = toned(asked, share);
        if let Ok(mut seen) = SEEN.try_lock()
            && let Some(s) = seen.as_mut()
        {
            s.racers[racer].asked[2] = asked;
            // SAFETY: the part's own field, beside the one the title writes now.
            s.racers[racer].script = unsafe { get(part + 0x460) };
        }
    }
    // SAFETY: the function this call named, with its own arguments.
    unsafe {
        let title = std::mem::transmute::<usize, Percent>(TITLE_PERCENT.load(Ordering::Acquire));
        title(part, give);
    }
}

/// The share asked for: a number from 0 to 1. `None`: not asked for. `Err`: something else.
fn wanted(said: Option<&str>) -> Option<Result<f32, String>> {
    let said = said?.trim();
    Some(match said.parse::<f32>() {
        Ok(share) if (0.0..=1.0).contains(&share) => Ok(share),
        _ => Err(format!("LARP_X_RACE_BOOST={said} is not a number from 0 to 1")),
    })
}

/// Whether all the code is the one read.
///
/// # Safety
/// The image is mapped at `base`.
unsafe fn known(base: usize) -> bool {
    // SAFETY: by contract.
    let code = |at: usize, len: usize| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) };
    [BAND, EXTRAS, PERCENT].iter().all(|(at, is)| code(*at, 16) == is) && [EXTRAS_CALL, PERCENT_CALL].iter().all(|(at, is)| code(*at, 5) == is)
}

/// Tones the rivals' catch-up down if it is asked for.
///
/// # Safety
/// The program of this build is mapped at `base`, for good, and nothing of it runs yet.
pub(super) unsafe fn install(hash: &str, base: usize) {
    let share = match wanted(std::env::var("LARP_X_RACE_BOOST").ok().as_deref()) {
        None => return,
        Some(Err(why)) => return tracing::warn!("race boost: off: {why}"),
        Some(Ok(share)) => share,
    };
    // SAFETY: by contract.
    if !crate::title::BUILD.eq_ignore_ascii_case(hash) || !unsafe { known(base) } {
        return tracing::warn!("race boost: off: the game's code is not the one read");
    }
    SHARE.store(share.to_bits(), Ordering::Relaxed);
    TITLE_EXTRAS.store(base + EXTRAS.0, Ordering::Release);
    TITLE_PERCENT.store(base + PERCENT.0, Ordering::Release);
    let _ = PLACES.set(Places::of(base));
    for ((at, is), ours) in [(EXTRAS_CALL, extras as *const () as usize), (PERCENT_CALL, percent as *const () as usize)] {
        // SAFETY: a direct call of this image, compared above; ours has the called function's signature.
        if let Err(e) = unsafe { larp_loader::call_site(base + at, &is, ours) } {
            return tracing::warn!("race boost: the call at +{at:#x} stays as it is: {e}");
        }
    }
    if share < 1.0 {
        tracing::info!("race boost: rivals keep {share} of what lets them catch up (LARP_X_RACE_BOOST)");
    } else {
        tracing::info!("race boost: measuring only, nothing is changed (LARP_X_RACE_BOOST=1)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_part_above_nothing_gets_smaller() {
        assert_eq!([0.5, 1.0, 0.0, -0.3, -50.0].map(|v| toned(v, 0.5)), [0.25, 0.5, 0.0, -0.3, -50.0]);
        for v in [0.7, 50.0, -1.0, 0.0] {
            assert_eq!(toned(v, 1.0).to_bits(), v.to_bits(), "a share of 1 changes nothing");
            assert!(toned(v, 0.0) <= 0.0);
        }
        assert!(toned(f32::NAN, 0.5).is_nan());
    }

    #[test]
    fn a_share_is_a_number_from_0_to_1() {
        assert_eq!(wanted(None), None);
        assert_eq!(wanted(Some(" 0.35 ")), Some(Ok(0.35)));
        assert_eq!((wanted(Some("0")), wanted(Some("1"))), (Some(Ok(0.0)), Some(Ok(1.0))));
        for bad in ["", "on", "-0.1", "1.5", "NaN", "inf", "0,5"] {
            assert!(matches!(wanted(Some(bad)), Some(Err(_))), "{bad}");
        }
    }

    #[test]
    fn the_calls_name_the_functions_read() {
        for ((at, is), to) in [(EXTRAS_CALL, EXTRAS.0), (PERCENT_CALL, PERCENT.0)] {
            let by = i32::from_le_bytes(is[1..].try_into().unwrap());
            assert_eq!((at + 5).wrapping_add_signed(by as isize), to);
            assert!(at > BAND.0 && at < BAND.0 + 1311);
        }
    }

    /// A made-up title: a pool of three vehicles, two racers and the player.
    struct Title {
        vehicles: Vec<u32>,
        ways: [Vec<u32>; 3],
        racers: Vec<u32>,
        ages: Vec<u32>,
        pool: [usize; 7],
        pool_at: usize,
        count: u32,
        player: i32,
    }

    const VEHICLE: usize = 0x100;

    impl Title {
        fn new() -> Box<Title> {
            let mut t = Box::new(Title {
                vehicles: vec![0; 3 * VEHICLE / 4],
                ways: std::array::from_fn(|_| vec![0; 0x360 / 4]),
                racers: vec![0; 3 * RACER / 4],
                ages: vec![5 << 17; 3],
                pool: [0; 7],
                pool_at: 0,
                count: 3,
                player: 1,
            });
            t.pool[0] = t.vehicles.as_ptr() as usize;
            t.pool[1] = VEHICLE;
            t.pool[5] = t.ages.as_ptr() as usize;
            t.pool_at = t.pool.as_ptr() as usize;
            for i in 0..3 {
                t.vehicles[(i * VEHICLE + 0x9C) / 4] = 0x4_0000 + i as u32;
                t.racers[i * RACER / 4] = 5 << 17 | i as u32;
                let way = t.ways[i].as_ptr() as usize as u64;
                t.racers[(i * RACER + 8) / 4] = way as u32;
                t.racers[(i * RACER + 12) / 4] = (way >> 32) as u32;
            }
            t
        }

        fn places(&self) -> Places {
            Places {
                racers: self.racers.as_ptr() as usize,
                count: &raw const self.count as usize,
                player: &raw const self.player as usize,
                pool: &raw const self.pool_at as usize,
            }
        }

        fn stand(&mut self, i: usize, along: f32, place: u32) {
            self.ways[i][0x160 / 4] = along.to_bits();
            self.ways[i][0x344 / 4] = place;
        }

        fn vehicle(&self, i: usize) -> usize {
            self.vehicles.as_ptr() as usize + i * VEHICLE
        }
    }

    #[test]
    fn a_racer_is_found_by_his_vehicle_and_an_old_handle_is_nobody() {
        let mut t = Title::new();
        let p = t.places();
        // SAFETY: the made-up title above.
        unsafe {
            assert_eq!((0..3).map(|i| p.racer_of(t.vehicle(i))).collect::<Vec<_>>(), [Some(0), Some(1), Some(2)]);
            assert_eq!(p.player(), Some(1));
            t.ages[2] = 6 << 17;
            assert_eq!(p.racer_of(t.vehicle(2)), None);
            t.racers[0] = NOBODY;
            assert_eq!(p.racer_of(t.vehicle(0)), None);
            t.player = -1;
            assert_eq!(p.player(), None);
            t.player = 3;
            assert_eq!(p.player(), None);
        }
    }

    #[test]
    fn one_line_a_second_says_what_was_asked_and_given() {
        let mut t = Title::new();
        let p = t.places();
        let (start, mut seen, mut lines) = (Instant::now(), None, Vec::new());
        for frame in 0..=120u32 {
            let x = frame as f32 * 0.5;
            t.stand(1, 500.0 + x, 1);
            // The rival drives as fast and is set forward 20 m once.
            t.stand(0, 440.0 + x + if frame > 30 { 20.0 } else { 0.0 }, 2);
            t.stand(2, 9_000.0, 3);
            let now = start + Duration::from_micros(16_667 * u64::from(frame));
            for racer in [0, 2] {
                // SAFETY: the made-up title above.
                lines.extend(unsafe { see(&p, &mut seen, racer, 0.8, 0.5, now, 0.5) });
                seen.as_mut().unwrap().racers[racer].asked[2] = 50.0;
            }
        }
        let told: Vec<_> = lines.iter().filter(|l| l.contains("is set to")).collect();
        let every: Vec<_> = lines.iter().filter(|l| l.starts_with("race: you")).collect();
        assert_eq!((told.len(), every.len()), (2, 2), "{lines:#?}");
        let first = every[0];
        for part in ["you place 1", "#0 place 2 -40 m from you", "longest step +20.5 m", "asked power +0.80 second +0.50 top +50 %, given +0.40 +0.25 +25 %"] {
            assert!(first.contains(part), "{part}: {first}");
        }
        assert!(!first.contains("#2"), "too far away: {first}");
        // (The first second is a step short: it begins where the cars stand.)
        for part in ["you place 1 30 m/s", "-40 m from you, 30 m/s, longest step +0.5 m"] {
            assert!(every[1].contains(part), "{part}: {}", every[1]);
        }
    }

    /// What the made-up title's two functions were given last.
    static GIVEN: Mutex<Vec<f32>> = Mutex::new(Vec::new());

    #[test]
    fn the_player_and_strangers_get_what_the_title_asked() {
        unsafe extern "system" fn take(_: usize, power: f32, second: f32, kind: u8, third: f32) {
            *GIVEN.lock().unwrap() = vec![power, second, f32::from(kind), third];
        }
        unsafe extern "system" fn take_percent(_: usize, percent: f32) {
            *GIVEN.lock().unwrap() = vec![percent];
        }
        let t = Box::leak(Title::new());
        PLACES.set(t.places()).unwrap();
        TITLE_EXTRAS.store(take as *const () as usize, Ordering::Release);
        TITLE_PERCENT.store(take_percent as *const () as usize, Ordering::Release);
        SHARE.store(0.25f32.to_bits(), Ordering::Relaxed);
        let stranger = vec![0u32; VEHICLE / 4];
        let part = |of: usize| {
            let mut part = vec![0usize; 0x470 / 8];
            part[1] = of | 3;
            part
        };
        // SAFETY: the made-up title above and its two functions.
        unsafe {
            for (who, gives) in [(t.vehicle(0), [0.2, -0.5]), (t.vehicle(1), [0.8, -0.5]), (stranger.as_ptr() as usize, [0.8, -0.5])] {
                extras(who, 0.8, -0.5, 7, 9.0);
                assert_eq!(*GIVEN.lock().unwrap(), [gives[0], gives[1], 7.0, 9.0]);
            }
            for (who, asked, gives) in [(t.vehicle(0), 50.0, 12.5), (t.vehicle(0), -50.0, -50.0), (t.vehicle(1), 50.0, 50.0), (0, 50.0, 50.0)] {
                percent(part(who).as_ptr() as usize, asked);
                assert_eq!(*GIVEN.lock().unwrap(), [gives]);
            }
        }
    }
}
