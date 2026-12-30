//! What comes when every one of them is got: larger than any other card, longer, and with a course of its own. First only the cup, lit; then black
//! ice spreads from it; at [`HIT`] it bursts into light, and what it is for is there; the count runs up to all; then northern lights move in the
//! ice until it goes. Its sound ([`crate::achievements::sound::crown`]) is made for the same course.
//!
//! It lies low like the others and leaves the middle of the picture free: whoever plays goes on playing.
use super::card::{Light, Star, between, chance, cracks, hill, mist, of, soft, twinkle, with};
use super::{Align, Card, FG, Fit, Paint, metal};
use crate::achievements::Tier;
use crate::panels::Pane;
use crate::panels::f1::overlay::dfont::{Canvas, Rgb};

pub(crate) use crate::achievements::sound::HIT;

/// On the grid, as with a card: how large, how far up, how round, how far its light goes.
const SIZE: (f32, f32) = (900.0, 236.0);
const UP: f32 = 62.0;
const ROUND: f32 = 30.0;
const LIGHT: f32 = 60.0;
const EDGE: f32 = 3.0;
/// The middle of its medal, and half of that.
const MEDAL: (f32, f32) = (128.0, 118.0);
const HALF: f32 = 84.0;
/// How long it is seen, in seconds; and when the ice begins to spread, and how long the count takes from when.
pub(crate) const STAYS: f32 = 11.5;
const SPREADS: f32 = 0.55;
const COUNTS: (f32, f32) = (HIT + 0.35, 1.5);
const GOES: f32 = 0.8;
/// Where the bar and the count are: left, top, width, height.
const BAR: (f32, f32, f32, f32) = (244.0, 184.0, 474.0, 12.0);
const COUNT: (f32, f32, f32, f32) = (730.0, 168.0, 134.0, 44.0);
const PIECES: i32 = 54;

/// As `hill`, but nothing beyond `wide`, and quick.
fn bump(d: f32, wide: f32) -> f32 {
    let t = d / wide;
    (1.0 - t * t).max(0.0).powi(2)
}

fn ground(x: f32, y: f32) -> Light {
    let base = between([0.006, 0.010, 0.022], [0.012, 0.019, 0.042], x / SIZE.0);
    let one = (mist(x / 190.0, y / 120.0, 131) - 0.52).max(0.0) * 1.1;
    let other = (mist(x / 150.0 + 5.0, y / 100.0, 147) - 0.50).max(0.0) * 1.3;
    let sky = with(with(base, [0.24, 0.12, 0.50], one), [0.03, 0.32, 0.52], other);
    let from = ((x - MEDAL.0).powi(2) + (y - MEDAL.1).powi(2)).sqrt();
    let clear = 0.26 + 0.74 * soft((x - 600.0) / 220.0).max(hill(from - HALF, 70.0));
    let (crack, side) = cracks(x + 40.0, y + 25.0);
    let ice = with(sky, [0.55, 0.84, 1.0], clear * (0.52 * crack + 0.028 * side));
    let rim = x.min(SIZE.0 - x).min(y.min(SIZE.1 - y)).max(0.0);
    let frost = hill(rim, 9.0 + 12.0 * mist(x / 40.0, y / 40.0, 163)) * (0.30 + 0.9 * mist(x / 9.0, y / 9.0, 171));
    let gloss = 0.07 * (1.0 - y / 80.0).max(0.0) + 0.045 * hill(x + 0.9 * y - 800.0, 44.0);
    with(ice, [0.66, 0.86, 1.0], 0.36 * frost + gloss)
}

fn stars() -> Vec<Star> {
    let star = |n: i32| {
        let c = |which: u32| chance(n, 191, which);
        let rays = n % 12 == 0;
        let bright = if rays { 0.55 + 0.4 * c(3) } else { 0.12 + 0.75 * c(3).powi(3) };
        Star { x: 10.0 + (SIZE.0 - 20.0) * c(1), y: 10.0 + (SIZE.1 - 20.0) * c(2), bright, wide: 0.8 + 0.7 * c(4), rays, turn: c(5) * std::f32::consts::TAU }
    };
    let free = |s: &Star| {
        let medal = (s.x - MEDAL.0).hypot(s.y - MEDAL.1) < HALF + 8.0;
        let words = s.x > 234.0 && s.x < 700.0 && s.y > 22.0 && s.y < 160.0;
        let row = s.x > 234.0 && s.y > 164.0 && s.y < 214.0;
        !medal && if s.rays { !words && !row } else { !row }
    };
    (0..170).map(star).filter(free).collect()
}

/// How far each splinter of the burst has flown, how large it is and how bright, so long after it; none once it is gone.
fn splinter(n: i32, since: f32) -> Option<(f32, f32, f32, f32)> {
    let c = |which: u32| chance(n, 211, which);
    let life = 0.8 + 0.9 * c(1);
    if since <= 0.0 || since >= life {
        return None;
    }
    // (More of them to the right, where the room is.)
    let turn = (c(2) - 0.5) * std::f32::consts::TAU * if n % 3 == 0 { 1.0 } else { 0.32 };
    let far = HALF * 0.9 + (240.0 + 520.0 * c(3)) * (1.0 - (-1.6 * since).exp()) / 1.6 * 1.9;
    let fall = 70.0 * since * since;
    let bright = (1.0 - since / life).powf(0.7) * (0.6 + 0.4 * (since * 23.0 + 6.0 * c(4)).sin());
    Some((MEDAL.0 + far * turn.cos(), MEDAL.1 + far * turn.sin() * 0.62 + fall, 1.6 + 2.9 * c(5), bright))
}

pub(crate) struct Crown {
    at: [u32; 2],
    size: [u32; 2],
    s: f32,
    margin: f32,
    total: u32,
    covers: Vec<f32>,
    round: Vec<f32>,
    /// How soon the ice is at a place: how far it is from the medal, and a little more or less.
    reach: Vec<f32>,
    /// The ice and the medal; with the words and an empty bar; with everything.
    bare: Vec<Light>,
    words: Vec<Light>,
    full: Vec<Light>,
    stars: Vec<Star>,
}

impl Crown {
    pub(crate) fn of(card: &Card, [w, h]: [u32; 2]) -> Option<Crown> {
        let s = Fit::new(w, h).s;
        if s < 0.3 {
            return None;
        }
        let up = |v: f32| (v * s - 0.01).ceil() as u32;
        let [cw, ch, margin] = [up(SIZE.0), up(SIZE.1), up(LIGHT)];
        let [light, dark] = metal(Tier::Platinum).map(of);
        let outside = |x: f32, y: f32| {
            let (qx, qy) = ((x - SIZE.0 / 2.0).abs() - SIZE.0 / 2.0 + ROUND, (y - SIZE.1 / 2.0).abs() - SIZE.1 / 2.0 + ROUND);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - ROUND
        };
        let all_stars = stars();
        let mut bgr = Vec::with_capacity((cw * ch * 3) as usize);
        for (py, px) in (0..ch).flat_map(|py| (0..cw).map(move |px| (py, px))) {
            let (x, y) = ((px as f32 + 0.5) / s, (py as f32 + 0.5) / s);
            let mut c = ground(x, y);
            for star in all_stars.iter().filter(|t| (t.x - x).abs() < t.reach() && (t.y - y).abs() < t.reach()) {
                c = with(c, [0.92, 0.96, 1.0], star.bright * star.at(x - star.x, y - star.y));
            }
            let from = (x - MEDAL.0).hypot(y - MEDAL.1) - HALF;
            c = with(c, light, 0.50 * hill(from.max(0.0), 26.0));
            let edge = ((outside(x, y) + EDGE) * s + 0.5).clamp(0.0, 1.0);
            c = between(c, between(light, dark, x / SIZE.0 * 0.7 + y / SIZE.1 * 0.3), edge);
            bgr.extend([c[2], c[1], c[0]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
        let mut p = Paint { c: Canvas::new(cw, ch)?, f: Fit { s, x: 0.0, y: 0.0 } };
        p.c.fill_bgr(&bgr);
        p.medal(Tier::Platinum, true, MEDAL.0 - HALF, MEDAL.1 - HALF, 2.0 * HALF);
        let size = [cw + 2 * margin, ch + 2 * margin];
        let whole = |p: &Paint| {
            let on = p.c.rgba((0, 0, 0), 0xFF);
            let of = |(py, px): (u32, u32)| {
                let (cx, cy) = (px.wrapping_sub(margin), py.wrapping_sub(margin));
                if cx < cw && cy < ch { on[(cy * cw + cx) as usize] } else { [0; 4] }
            };
            (0..size[1]).flat_map(|py| (0..size[0]).map(move |px| (py, px))).map(of).map(|[r, g, b, _]| self::of((r, g, b))).collect::<Vec<Light>>()
        };
        let bare = whole(&p);
        said(&mut p, card);
        let words = whole(&p);
        p.bar(BAR.0, BAR.1, BAR.2, BAR.3, 1.0, ((0, 0, 0), 0.0), metal(Tier::Platinum)[0]);
        p.text(&card.count, COUNT.0, COUNT.1, COUNT.2, COUNT.3, 30.0, FG, true, Align::Right);
        let full = whole(&p);

        let room = bare.len();
        let (mut covers, mut round, mut reach) = (Vec::with_capacity(room), Vec::with_capacity(room), Vec::with_capacity(room));
        for (py, px) in (0..size[1]).flat_map(|py| (0..size[0]).map(move |px| (py, px))) {
            let (x, y) = ((px as f32 + 0.5 - margin as f32) / s, (py as f32 + 0.5 - margin as f32) / s);
            let out = outside(x, y);
            let on = px.wrapping_sub(margin) < cw && py.wrapping_sub(margin) < ch;
            covers.push(if on { (0.5 - out * s).clamp(0.0, 1.0) } else { 0.0 });
            round.push(if out < LIGHT { hill(out.max(0.0), 0.38 * LIGHT) * soft((LIGHT - out) / 10.0) } else { 0.0 });
            let far = (x - MEDAL.0).hypot(y - MEDAL.1);
            // (The ice goes ahead along its cracks and lags between them.)
            let ahead = 130.0 * (mist(x / 60.0, y / 26.0, 221) - 0.35) - 34.0 * cracks(x + 40.0, y + 25.0).0;
            reach.push(if far <= HALF { far } else { (far + ahead * soft((far - HALF) / 60.0)).max(HALF + 0.5) });
        }
        let at = [(w - size[0].min(w)) / 2, h.saturating_sub(up(SIZE.1 + UP + LIGHT))];
        let total = card.count.rsplit(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        Some(Crown { at, size, s, margin: margin as f32, total, covers, round, reach, bare, words, full, stars: all_stars })
    }

    /// How it looks so long after it came and before it goes, in seconds.
    pub(crate) fn pane(&self, age: f32, left: f32) -> Pane {
        let (since, there) = (age - HIT, soft(age / 0.45) * soft(left / GOES));
        let light = of(metal(Tier::Platinum)[0]);
        // The ice: so far from the medal it is now. It is through just before the burst.
        let front = HALF + 940.0 * soft((age - SPREADS) / (HIT - SPREADS)).powf(1.25);
        let spreads = age < HIT + 0.1;
        let said = soft(since / 0.35);
        let burst = if since >= 0.0 { (-3.6 * since).exp() } else { 0.0 };
        let ring = 60.0 + 1150.0 * since;
        let ring_much = if since > 0.0 { 0.55 * (1.0 - since / 0.95).max(0.0) } else { 0.0 };
        let part = soft((age - COUNTS.0) / COUNTS.1);
        let tip = BAR.0 + BAR.2 * part;
        let counting = part < 1.0;
        let count = (counting && part > 0.0).then(|| self.count(part)).flatten();
        // It breathes a little, and is strongest at the burst.
        let around = 0.80 + 0.10 * (age * 1.7).sin() + 1.3 * burst;
        let shines = [HIT + 2.2, HIT + 5.4];
        let band = shines.iter().find(|&&from| age >= from && age <= from + 1.1).map(|from| -120.0 + (SIZE.0 + 240.0) * soft((age - from) / 1.1));
        let north = soft((since - 0.8) / 1.6);

        // For every column: where the northern lights are, how strong, and in which colour.
        let columns: Vec<(f32, f32, f32, Light)> = (0..self.size[0])
            .map(|px| {
                let x = (px as f32 + 0.5 - self.margin) / self.s;
                let y = 62.0 + 20.0 * (x / 95.0 + age * 0.55).sin() + 11.0 * (x / 41.0 - age * 0.8).sin();
                let much = 0.55 + 0.45 * (x / 70.0 + age * 0.9).sin() * (x / 31.0 - age * 0.6).cos();
                let quiet = 0.22 + 0.78 * soft((x - 520.0) / 240.0);
                let hue = 0.5 + 0.5 * (x / 210.0 - age * 0.35).sin();
                (x, y, 0.40 * much * quiet * north, between([0.10, 0.95, 0.62], [0.50, 0.32, 1.0], hue))
            })
            .collect();

        let wide = self.size[0] as usize;
        let mut texels = Vec::with_capacity(self.bare.len());
        for i in 0..self.bare.len() {
            let (covers, round, reach) = (self.covers[i], self.round[i], self.reach[i]);
            let (x, north_y, north_much, hue) = columns[i % wide];
            let y = ((i / wide) as f32 + 0.5 - self.margin) / self.s;
            let ice = if spreads { ((front - reach) * 0.35 + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            let on = covers * ice;
            let mut c = [0.0; 3];
            if on > 0.0 {
                c = if said <= 0.0 { self.bare[i] } else { between(self.bare[i], self.words[i], said) };
                let (bx, by) = (x - BAR.0, y - BAR.1);
                if part > 0.0 && by > -3.0 && by < BAR.3 + 3.0 && bx > -3.0 && bx < BAR.2 + 3.0 {
                    if x <= tip {
                        c = self.full[i];
                    }
                    if counting {
                        c = with(c, [0.8, 0.95, 1.0], 0.7 * bump(x - tip, 26.0));
                    }
                } else if !counting && y > COUNT.1 && x > COUNT.0 - 4.0 {
                    c = self.full[i];
                }
                c = with(c, hue, north_much * bump(y - north_y, if y < north_y { 26.0 } else { 58.0 }));
                if let Some(at) = band {
                    c = with(c, [1.0; 3], 0.20 * (bump(x + 0.5 * y - 40.0 - at, 70.0) + 0.5 * bump(x + 0.5 * y - 130.0 - at, 16.0)));
                }
                if spreads {
                    c = with(c, [0.75, 0.93, 1.0], 0.9 * bump(front - reach, 34.0) * soft((front - HALF) / 30.0));
                }
            }
            // Light that only adds: round the medal while it is alone, round the ice, the burst and its ring.
            let far = (x - MEDAL.0).hypot(y - MEDAL.1);
            let mut glow = (1.0 - on) * round * around * if spreads { soft((front - far) / 90.0) } else { 1.0 };
            if spreads {
                glow += (1.0 - on) * 0.85 * soft(age / 0.6) * bump((far - HALF).max(0.0), 46.0);
            }
            let white = 0.75 * burst * hill(far, 420.0) * on + ring_much * bump(far - ring, 60.0) * on.max(round);
            let texel: [u32; 3] = std::array::from_fn(|k| (((c[k] * on + light[k] * glow + white) * there).min(1.0) * 255.0).round() as u32);
            let alpha = ((on + (1.0 - on) * 0.5 * (glow + white)) * there).min(1.0);
            texels.push(texel[2] | texel[1] << 8 | texel[0] << 16 | ((alpha * 255.0).round() as u32) << 24);
        }
        if let Some((at, size, face)) = count {
            for (n, c) in face.iter().enumerate() {
                let (px, py) = (at[0] + n as u32 % size[0], at[1] + n as u32 / size[0]);
                if px < self.size[0] && py < self.size[1] {
                    let to = c.map(|v| ((v * there).min(1.0) * 255.0).round() as u32);
                    texels[(py * self.size[0] + px) as usize] = to[2] | to[1] << 8 | to[0] << 16 | ((there * 255.0).round() as u32) << 24;
                }
            }
        }
        if !spreads {
            twinkle(&self.stars, &mut texels, &self.covers, self.size, self.s, self.margin, age, there);
        }
        for (x, y, large, bright) in (0..PIECES).filter_map(|n| splinter(n, since)) {
            self.light(&mut texels, (x, y), large, bright * there);
        }
        Pane { at: self.at, size: self.size, texels }
    }

    /// The count on its way, on the ice as it is there: where, how large, and its pixels.
    fn count(&self, part: f32) -> Option<([u32; 2], [u32; 2], Vec<Light>)> {
        let [x, y, w, h] = [COUNT.0 * self.s + self.margin, COUNT.1 * self.s + self.margin, COUNT.2 * self.s, COUNT.3 * self.s].map(|v| v.ceil() as u32);
        let mut p = Paint { c: Canvas::new(w, h)?, f: Fit { s: self.s, x: -COUNT.0 * self.s, y: -COUNT.1 * self.s } };
        let mut bgr = Vec::with_capacity((w * h * 3) as usize);
        for (py, px) in (y..y + h).flat_map(|py| (x..x + w).map(move |px| (py, px))) {
            let c = self.words.get((py * self.size[0] + px) as usize).copied().unwrap_or_default();
            bgr.extend([c[2], c[1], c[0]].map(|v| (v * 255.0).round() as u8));
        }
        p.c.fill_bgr(&bgr);
        let n = (part * self.total as f32) as u32;
        p.text(&format!("{n} / {}", self.total), COUNT.0, COUNT.1, COUNT.2, COUNT.3, 30.0, FG, true, Align::Right);
        Some(([x, y], [w, h], p.c.rgba((0, 0, 0), 0xFF).into_iter().map(|[r, g, b, _]| of((r, g, b))).collect()))
    }

    /// A splinter of ice: a small light with four points.
    fn light(&self, texels: &mut [u32], (x, y): (f32, f32), large: f32, bright: f32) {
        let reach = 2.6 * large;
        let [x0, x1] = [x - reach, x + reach].map(|x| (x * self.s + self.margin).max(0.0) as u32);
        let [y0, y1] = [y - reach, y + reach].map(|y| (y * self.s + self.margin).max(0.0) as u32);
        for (py, px) in (y0..(y1 + 1).min(self.size[1])).flat_map(|py| (x0..(x1 + 1).min(self.size[0])).map(move |px| (py, px))) {
            let dx = ((px as f32 + 0.5 - self.margin) / self.s - x).abs() / large;
            let dy = ((py as f32 + 0.5 - self.margin) / self.s - y).abs() / large;
            let much = (hill(dx * dy, 0.16) * (1.0 - dx.hypot(dy) / 2.6).max(0.0).powi(2) * bright).clamp(0.0, 1.0);
            let t = &mut texels[(py * self.size[0] + px) as usize];
            let up = |shift: u32, by: f32| ((*t >> shift & 0xFF) + (much * by * 255.0) as u32).min(0xFF) << shift;
            *t = up(24, 0.6) | up(16, 0.82) | up(8, 0.95) | up(0, 1.0);
        }
    }
}

/// The words, the cups it took, and the bar's empty track.
fn said(p: &mut Paint, card: &Card) {
    let light = metal(Tier::Platinum)[0];
    let quiet: Rgb = (0xB4, 0xCC, 0xDF);
    let (x, room) = (BAR.0, SIZE.0 - BAR.0 - 36.0);
    p.text(&card.head.to_uppercase(), x, 26.0, room, 28.0, 18.0, light, true, Align::Left);
    p.text(&card.name, x, 54.0, room, 62.0, 50.0, (0xFF, 0xFF, 0xFF), true, Align::Left);
    let mut at = x;
    for tier in [Tier::Bronze, Tier::Silver, Tier::Gold] {
        p.medal(tier, true, at, 125.0, 34.0);
        p.text(&tier.how_many().to_string(), at + 42.0, 125.0, 48.0, 34.0, 23.0, (0xFF, 0xFC, 0xFF), true, Align::Left);
        at += 94.0;
    }
    p.text(&card.worth, at + 8.0, 125.0, x + room - at - 8.0, 34.0, 21.0, quiet, false, Align::Right);
    p.rect(BAR.0, BAR.1, BAR.2, BAR.3, BAR.3 / 2.0, (0xFF, 0xFF, 0xFF), 0.20);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn it_comes_bursts_counts_and_goes() {
        let card = crate::achievements::cards_to_look_at().into_iter().find(|c| c.tier == Tier::Platinum).unwrap();
        let crown = Crown::of(&card, [2560, 1440]).expect("a crown");
        assert_eq!(crown.total, 54);
        let all = |age: f32| crown.pane(age, STAYS - age);
        let sum = |p: &Pane, shift: u32| p.texels.iter().map(|t| u64::from(t >> shift & 0xFF)).sum::<u64>();
        assert_eq!((sum(&all(0.0), 24), sum(&all(STAYS), 24)), (0, 0));
        let [alone, burst, still] = [0.5, HIT + 0.03, 8.0].map(all);
        assert!(sum(&alone, 24) * 4 < sum(&still, 24), "first only the cup");
        assert!(sum(&burst, 0) > sum(&still, 0) * 3 / 2, "it bursts into light");
        for pane in [&alone, &burst, &still] {
            assert_eq!(pane.texels.len() as u32, pane.size[0] * pane.size[1]);
            assert_eq!(pane.texels[0], 0, "its corner shows the game");
            assert!(pane.at[1] > 1440 / 2 && pane.at[1] + pane.size[1] <= 1440, "the middle stays free");
        }
        // A frame of it is quickly made (a debug build aside).
        let began = std::time::Instant::now();
        (0..20).for_each(|n| _ = std::hint::black_box(all(1.0 + 0.4 * n as f32)));
        let each = began.elapsed().as_secs_f32() * 50.0;
        println!("a frame of the crown: {each:.1} ms");
        assert!(cfg!(debug_assertions) || each < 33.0, "{each}");
        assert!(Crown::of(&card, [320, 200]).is_none());
        for size in [[640, 360], [3840, 2160], [1024, 768]] {
            let pane = Crown::of(&card, size).expect("a crown").pane(4.0, 7.0);
            assert!(pane.at[0] + pane.size[0] <= size[0] && pane.at[1] + pane.size[1] <= size[1], "{size:?}");
        }
    }

    /// The whole of it as pictures, one for each fifteenth of a second, and its sound: `LARP_CROWN_FILM=<folder>`.
    #[test]
    #[ignore = "writes pictures"]
    fn a_film_of_it() {
        let folder = std::path::PathBuf::from(std::env::var_os("LARP_CROWN_FILM").expect("a folder"));
        let card = crate::achievements::cards_to_look_at().into_iter().find(|c| c.tier == Tier::Platinum).unwrap();
        let crown = Crown::of(&card, [1920, 1080]).unwrap();
        for n in 0..=(STAYS * 15.0) as u32 {
            let pane = crown.pane(n as f32 / 15.0, STAYS - n as f32 / 15.0);
            let [w, h] = pane.size;
            let mut file = Vec::with_capacity(54 + pane.texels.len() * 4);
            file.extend(b"BM");
            for v in [54 + 4 * w * h, 0, 54, 40, w, h.wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                file.extend(v.to_le_bytes());
            }
            for t in &pane.texels {
                // (Over something like a street at dusk.)
                let [b, g, r, a] = t.to_le_bytes().map(u32::from);
                file.extend([b + 0x3C * (255 - a) / 255, g + 0x30 * (255 - a) / 255, r + 0x2A * (255 - a) / 255, 255].map(|v| v.min(255) as u8));
            }
            std::fs::write(folder.join(format!("f{n:03}.bmp")), file).unwrap();
        }
        std::fs::write(folder.join("crown.wav"), crate::achievements::sound::synthesize_crown_wav(100)).unwrap();
    }
}
