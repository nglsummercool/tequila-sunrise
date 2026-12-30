//! The card that comes up for an achievement. Each cup has a ground of its own: bronze a plain one, silver grey metal with a shine, gold dark with
//! facets like a cut stone's, platinum black ice with the night sky in it. A soft light lies round the card and round its medal, and a shine runs over it.
//!
//! What stands still is painted once ([`Laid::of`]); [`Laid::pane`] puts the light of a moment on it.
use super::{Align, Card, FG, Fit, MUTED, Paint, icons, metal};
use crate::achievements::Tier;
use crate::panels::Pane;
use crate::panels::f1::overlay::dfont::{Canvas, Rgb};

/// How large a card is on the grid, how far from the lower edge, how round, and how far its light goes.
const CARD: (f32, f32) = (640.0, 150.0);
const UP: f32 = 64.0;
const ROUND: f32 = 22.0;
const LIGHT: f32 = 36.0;
const EDGE: f32 = 2.5;
/// Where the medal lies in it (its middle and its half).
const MEDAL: (f32, f32) = (75.0, 54.0);
/// How long it takes to come and to go, and when a shine begins to run over it, and for how long, in seconds.
const COMES: f32 = 0.25;
const GOES: f32 = 0.35;
const SHINES: [f32; 2] = [0.3, 3.0];
const SHINE: f32 = 0.85;
/// The light is stronger at first, for so long.
const FLASH: f32 = 2.0;

pub(super) type Light = [f32; 3];

pub(super) fn of(c: Rgb) -> Light {
    [c.0, c.1, c.2].map(|v| f32::from(v) / 255.0)
}

pub(super) fn between(a: Light, b: Light, t: f32) -> Light {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

pub(super) fn with(a: Light, b: Light, much: f32) -> Light {
    std::array::from_fn(|i| a[i] + b[i] * much)
}

/// From 0 to 1, without a corner at either end.
pub(super) fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A hill of height 1 that is `wide` to each side.
pub(super) fn hill(d: f32, wide: f32) -> f32 {
    (-(d / wide) * (d / wide)).exp()
}

/// A number from 0 to 1 that is always the same for the same place.
pub(super) fn chance(x: i32, y: i32, which: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ which.wrapping_mul(0xC2B2_AE3D);
    n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
    (n ^ n >> 15) as f32 / u32::MAX as f32
}

/// Such numbers, one for each unit, running into each other.
fn cloud(x: f32, y: f32, which: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (soft(x - i), soft(y - j));
    let at = |a: i32, b: i32| chance(i as i32 + a, j as i32 + b, which);
    let (top, low) = (at(0, 0) + (at(1, 0) - at(0, 0)) * u, at(0, 1) + (at(1, 1) - at(0, 1)) * u);
    top + (low - top) * v
}

/// Clouds in clouds.
pub(super) fn mist(x: f32, y: f32, which: u32) -> f32 {
    (0..4).map(|n| cloud(x * (1 << n) as f32, y * (1 << n) as f32, which + n) * 0.5f32.powi(n as i32 + 1)).sum::<f32>() / 0.9375
}

/// The ground of a cup's card at a place on the grid.
fn ground(tier: Tier, x: f32, y: f32) -> Light {
    match tier {
        Tier::Bronze => between([0.17, 0.11, 0.21], [0.24, 0.14, 0.28], x / CARD.0),
        Tier::Silver => {
            // Brushed metal, and two bands of light across it.
            let base = between([0.40, 0.42, 0.46], [0.19, 0.20, 0.23], y / CARD.1);
            let brushed = (cloud(x * 0.03, y * 2.1, 7) - 0.5) * 0.035;
            let slant = x + 0.6 * y;
            with(base, [1.0, 1.02, 1.06], brushed + 0.13 * hill(slant - 505.0, 46.0) + 0.09 * hill(slant - 588.0, 15.0))
        }
        Tier::Gold => {
            let base = between([0.10, 0.08, 0.07], [0.20, 0.145, 0.07], x / CARD.0);
            // Three-cornered faces, each with its own light; quiet under the words, clearer to the right and round the medal.
            let (u, v) = (x / 62.0, y / 50.0);
            let (i, j) = (u.floor() as i32, v.floor() as i32);
            let (mut f, g) = (u - u.floor(), v - v.floor());
            if (i + j) % 2 != 0 {
                f = 1.0 - f;
            }
            let face = chance(i, j, 21 + u32::from(f + g > 1.0));
            let edge = hill((f + g - 1.0).abs().min(f.min(1.0 - f)).min(g.min(1.0 - g)), 0.022);
            let much = 0.30 + 0.70 * soft((x - 330.0) / 290.0).max(hill(x - MEDAL.0, 90.0));
            with(base, [1.0, 0.76, 0.32], much * (0.19 * face * face + 0.07 * edge))
        }
        Tier::Platinum => {
            // Black ice: nearly black and glossy, deep in it a little of the night sky, cracks through it, frost along its edge.
            let base = between([0.010, 0.016, 0.034], [0.020, 0.030, 0.062], x / CARD.0);
            let one = (mist(x / 150.0, y / 95.0, 31) - 0.50).max(0.0) * 1.6;
            let other = (mist(x / 120.0 + 9.0, y / 80.0, 47) - 0.48).max(0.0) * 1.9;
            let sky = with(with(base, [0.26, 0.12, 0.52], one), [0.04, 0.36, 0.56], other);
            // (Quiet under the words.)
            let clear = 0.34 + 0.66 * soft((x - 400.0) / 190.0).max(hill(x - MEDAL.0, 80.0));
            let (crack, side) = cracks(x, y);
            let ice = with(sky, [0.55, 0.84, 1.0], clear * (0.50 * crack + 0.035 * side));
            let rim = (x.min(CARD.0 - x)).min(y.min(CARD.1 - y)).max(0.0);
            let frost = hill(rim, 9.0 + 9.0 * mist(x / 34.0, y / 34.0, 63)) * (0.35 + 0.9 * mist(x / 9.0, y / 9.0, 71));
            // What lies above is mirrored in it: a cold band along the top, and a streak.
            let gloss = 0.10 * (1.0 - y / 58.0).max(0.0) + 0.055 * hill(x + 0.9 * y - 560.0, 34.0);
            with(ice, [0.66, 0.86, 1.0], 0.40 * frost + gloss)
        }
    }
}

/// Cracks through ice at a place: how much of one is there, and how light the piece between them is (0 to 1).
pub(super) fn cracks(x: f32, y: f32) -> (f32, f32) {
    // (Bent a little, for no crack is quite straight.)
    let (x, y) = (x + 9.0 * (cloud(x / 21.0, y / 21.0, 81) - 0.5), y + 9.0 * (cloud(x / 21.0, y / 21.0, 82) - 0.5));
    let (u, v) = (x / 104.0, y / 70.0);
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let (mut first, mut second, mut whose) = (f32::MAX, f32::MAX, (0, 0));
    for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))) {
        let (cx, cy) = (a as f32 + chance(a, b, 83), b as f32 + chance(a, b, 84));
        let far = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
        if far < first {
            (second, first, whose) = (first, far, (a, b));
        } else if far < second {
            second = far;
        }
    }
    let line = second - first;
    // A sharp line with a little white beside it; not equally strong everywhere.
    let much = 0.35 + 0.65 * cloud(x / 47.0, y / 47.0, 85);
    ((hill(line, 0.010) + 0.22 * hill(line, 0.055)) * much, chance(whose.0, whose.1, 86))
}

/// A point of light on the ground: where, how bright, how large, whether it has rays, and when it is at its brightest.
#[derive(Clone, Copy)]
pub(super) struct Star {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) bright: f32,
    pub(super) wide: f32,
    pub(super) rays: bool,
    pub(super) turn: f32,
}

fn stars(tier: Tier) -> Vec<Star> {
    let many = match tier {
        Tier::Platinum => 95,
        Tier::Gold => 9,
        Tier::Bronze | Tier::Silver => 0,
    };
    let star = |n: i32| {
        let c = |which: u32| chance(n, 77, which);
        let rays = tier == Tier::Gold || n % 14 == 0;
        // (Gold's few lie where the words are not.)
        let x = if tier == Tier::Gold && n % 3 != 0 { 400.0 + 220.0 * c(1) } else { 8.0 + 624.0 * c(1) };
        let bright = if rays { 0.55 + 0.35 * c(3) } else { 0.12 + 0.75 * c(3).powi(3) };
        Star { x, y: 8.0 + 134.0 * c(2), bright: if tier == Tier::Gold { bright * 0.6 } else { bright }, wide: 0.75 + 0.6 * c(4), rays, turn: c(5) * std::f32::consts::TAU }
    };
    (0..many).map(star).filter(|s| !under_words(s)).collect()
}

/// A star with rays behind a word would only make it harder to read, and one on the bar looks like a fault.
fn under_words(s: &Star) -> bool {
    let words = s.x > 140.0 && s.x < 470.0 && s.y > 12.0 && s.y < 104.0;
    let bar = s.x > 140.0 && s.y > 100.0;
    let worth = s.x > 545.0 && s.y < 44.0;
    if s.rays { words || bar || worth } else { bar && s.y > 110.0 && s.y < 131.0 }
}

impl Star {
    /// Its light so far from its middle.
    pub(super) fn at(&self, dx: f32, dy: f32) -> f32 {
        let point = hill((dx * dx + dy * dy).sqrt(), self.wide);
        if !self.rays {
            return point;
        }
        let ray = |along: f32, off: f32| hill(off, 0.55) * (1.0 - along.abs() / 9.0).max(0.0).powi(2);
        point.max(0.8 * ray(dx, dy)).max(0.8 * ray(dy, dx))
    }

    pub(super) fn reach(&self) -> f32 {
        if self.rays { 9.0 } else { 3.0 * self.wide }
    }
}

/// How strong a cup's shine is as it runs over, and how strong the light round it.
fn strength(tier: Tier) -> (f32, f32) {
    match tier {
        Tier::Bronze => (0.10, 0.55),
        Tier::Silver => (0.36, 0.60),
        Tier::Gold => (0.26, 0.75),
        Tier::Platinum => (0.18, 0.85),
    }
}

/// What is painted for a card: one like the others, or the one for all of them.
pub(in crate::panels) enum Seen {
    Card(Laid),
    Crown(Box<super::crown::Crown>),
}

impl Seen {
    pub(in crate::panels) fn of(card: &Card, picture: [u32; 2]) -> Option<Seen> {
        if card.crown {
            return super::crown::Crown::of(card, picture).map(|crown| Seen::Crown(Box::new(crown)));
        }
        Laid::of(card, picture).map(Seen::Card)
    }

    pub(in crate::panels) fn moves(&self, age: f32, left: f32) -> bool {
        match self {
            Seen::Card(card) => card.moves(age, left),
            Seen::Crown(_) => true,
        }
    }

    pub(in crate::panels) fn pane(&self, age: f32, left: f32) -> Pane {
        match self {
            Seen::Card(card) => card.pane(age, left),
            Seen::Crown(crown) => crown.pane(age, left),
        }
    }
}

/// A card as it is painted for a picture, without what moves.
pub(in crate::panels) struct Laid {
    at: [u32; 2],
    size: [u32; 2],
    s: f32,
    tier: Tier,
    /// For every pixel: its colour on the card, how much the card covers there, and how much of its light is there where it does not.
    face: Vec<Light>,
    covers: Vec<f32>,
    round: Vec<f32>,
    stars: Vec<Star>,
}

impl Laid {
    /// For a picture of that size, in the middle near its lower edge; none on one too small to read it.
    pub(in crate::panels) fn of(card: &Card, [w, h]: [u32; 2]) -> Option<Laid> {
        let s = Fit::new(w, h).s;
        if s < 0.3 {
            return None;
        }
        let tier = card.tier;
        let [light, dark] = metal(tier).map(of);
        let all_stars = stars(tier);
        // How far outside the card (or inside, below 0) a place on the grid lies.
        let outside = |x: f32, y: f32| {
            let (qx, qy) = ((x - CARD.0 / 2.0).abs() - CARD.0 / 2.0 + ROUND, (y - CARD.1 / 2.0).abs() - CARD.1 / 2.0 + ROUND);
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - ROUND
        };

        // The card's box alone: its ground, then the canvas's words and the medal on that.
        let up = |v: f32| (v * s - 0.01).ceil() as u32;
        let [cw, ch] = [up(CARD.0), up(CARD.1)];
        let mut p = Paint { c: Canvas::new(cw, ch)?, f: Fit { s, x: 0.0, y: 0.0 } };
        let mut bgr = Vec::with_capacity((cw * ch * 3) as usize);
        for py in 0..ch {
            for px in 0..cw {
                let (x, y) = ((px as f32 + 0.5) / s, (py as f32 + 0.5) / s);
                let mut c = ground(tier, x, y);
                for star in all_stars.iter().filter(|t| (t.x - x).abs() < t.reach() && (t.y - y).abs() < t.reach()) {
                    c = with(c, if tier == Tier::Gold { light } else { [0.92, 0.96, 1.0] }, star.bright * star.at(x - star.x, y - star.y));
                }
                // The medal's own light on the ground.
                let from = ((x - MEDAL.0).powi(2) + (y - MEDAL.0).powi(2)).sqrt() - MEDAL.1;
                c = with(c, light, 0.42 * hill(from.max(0.0), 17.0));
                // The edge, of the cup's metal.
                let edge = ((outside(x, y) + EDGE) * s + 0.5).clamp(0.0, 1.0);
                c = between(c, between(light, dark, x / CARD.0 * 0.8 + y / CARD.1 * 0.2), edge);
                bgr.extend([c[2], c[1], c[0]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
        }
        p.c.fill_bgr(&bgr);
        words(&mut p, card);

        // The whole, with room for the light round it.
        let margin = up(LIGHT);
        let size = [cw + 2 * margin, ch + 2 * margin];
        let room = (size[0] * size[1]) as usize;
        let (mut face, mut covers, mut round) = (Vec::with_capacity(room), Vec::with_capacity(room), Vec::with_capacity(room));
        let on_card = p.c.rgba((0, 0, 0), 0xFF);
        for py in 0..size[1] {
            for px in 0..size[0] {
                let (cx, cy) = (px.wrapping_sub(margin), py.wrapping_sub(margin));
                let out = outside((px as f32 + 0.5 - margin as f32) / s, (py as f32 + 0.5 - margin as f32) / s);
                let on = cx < cw && cy < ch;
                let [r, g, b, _] = if on { on_card[(cy * cw + cx) as usize] } else { [0; 4] };
                face.push(of((r, g, b)));
                covers.push(if on { (0.5 - out * s).clamp(0.0, 1.0) } else { 0.0 });
                round.push(if out < LIGHT { hill(out.max(0.0), 0.40 * LIGHT) * soft((LIGHT - out) / 8.0) } else { 0.0 });
            }
        }
        let at = [(w - size[0].min(w)) / 2, h.saturating_sub(up(CARD.1 + UP + LIGHT))];
        Some(Laid { at, size, s, tier, face, covers, round, stars: all_stars })
    }

    /// Whether it looks different a moment later, so long after it came and before it goes.
    pub(in crate::panels) fn moves(&self, age: f32, left: f32) -> bool {
        let shines = SHINES.iter().take(self.shines()).any(|&from| age >= from && age <= from + SHINE);
        self.tier == Tier::Platinum || age < FLASH || left < GOES || shines
    }

    /// (Bronze shines once, the others once more.)
    fn shines(&self) -> usize {
        if self.tier == Tier::Bronze { 1 } else { SHINES.len() }
    }

    /// How it looks so long after it came and before it goes, in seconds.
    pub(in crate::panels) fn pane(&self, age: f32, left: f32) -> Pane {
        let open = soft(age / COMES) * soft(left / GOES);
        let (shine, light) = strength(self.tier);
        let light = light * (0.80 + 0.45 * (-2.0 * age.max(0.0)).exp());
        let glow = of(metal(self.tier)[0]);
        let margin = (LIGHT * self.s - 0.01).ceil();
        // Where a shine is now: a slanted band.
        let band = SHINES.iter().take(self.shines()).find(|&&from| age >= from && age <= from + SHINE).map(|from| -90.0 + (CARD.0 + 180.0) * soft((age - from) / SHINE));
        let wide = self.size[0] as usize;
        let mut texels = Vec::with_capacity(self.face.len());
        for (i, ((face, covers), round)) in self.face.iter().zip(&self.covers).zip(&self.round).enumerate() {
            let mut c = *face;
            if let Some(at) = band.filter(|_| *covers > 0.0) {
                let (x, y) = (((i % wide) as f32 - margin) / self.s, ((i / wide) as f32 - margin) / self.s);
                let d = x + 0.5 * y - 40.0 - at;
                if d.abs() < 90.0 {
                    c = with(c, [1.0; 3], shine * (hill(d, 30.0) + 0.5 * hill(d - 52.0, 8.0)));
                }
            }
            // The light outside covers only half of what it adds, so that it shines and does not lie there like paint.
            let around = (1.0 - covers) * round * light;
            let alpha = (covers + 0.5 * around) * open;
            let texel = [0, 1, 2].map(|k| ((c[k].min(1.0) * covers + glow[k] * around) * open * 255.0).round().min(255.0) as u32);
            texels.push(texel[2] | texel[1] << 8 | texel[0] << 16 | ((alpha * 255.0).round().min(255.0) as u32) << 24);
        }
        if self.tier == Tier::Platinum {
            twinkle(&self.stars, &mut texels, &self.covers, self.size, self.s, margin, age, open);
        }
        Pane { at: self.at, size: self.size, texels }
    }
}

/// The stars in the ice grow brighter by turns.
#[allow(clippy::too_many_arguments)]
pub(super) fn twinkle(stars: &[Star], texels: &mut [u32], covers: &[f32], size: [u32; 2], s: f32, margin: f32, age: f32, open: f32) {
    for star in stars {
        let much = star.bright * 0.55 * (0.5 + 0.5 * (age * 2.6 + star.turn).sin()).powi(3) * open;
        let reach = star.reach();
        let [x0, x1] = [star.x - reach, star.x + reach].map(|x| (x * s + margin).max(0.0) as u32);
        let [y0, y1] = [star.y - reach, star.y + reach].map(|y| (y * s + margin).max(0.0) as u32);
        for (px, py) in (y0..=y1.min(size[1] - 1)).flat_map(|py| (x0..=x1.min(size[0] - 1)).map(move |px| (px, py))) {
            let i = (py * size[0] + px) as usize;
            let at = star.at((px as f32 + 0.5 - margin) / s - star.x, (py as f32 + 0.5 - margin) / s - star.y);
            let add = (at * much * covers[i] * 255.0) as u32;
            if add > 0 {
                let t = texels[i];
                let up = |shift: u32| ((t >> shift & 0xFF) + add).min(t >> 24) << shift;
                texels[i] = t & 0xFF00_0000 | up(16) | up(8) | up(0);
            }
        }
    }
}

/// The medal or picture, what it is called, what for, and how far everything is.
fn words(p: &mut Paint, card: &Card) {
    let [light, _] = metal(card.tier);
    // What the words of less weight and the empty part of the bar look like on each ground.
    let (quiet, about): (Rgb, Rgb) = match card.tier {
        Tier::Bronze => (MUTED, (0xE0, 0xCE, 0xE4)),
        Tier::Silver => ((0xD6, 0xDB, 0xE3), (0xEC, 0xEF, 0xF4)),
        Tier::Gold => ((0xD9, 0xC4, 0x98), (0xEE, 0xE2, 0xCB)),
        Tier::Platinum => ((0x9F, 0xBA, 0xD0), (0xC6, 0xDA, 0xEA)),
    };
    let icons = icons();
    let picture = card.index.is_some_and(|index| p.picture(icons.as_deref().map(Vec::as_slice), index, 21.0, 21.0, 108.0, 12.0, false));
    // (With a picture the medal is small, on its corner.)
    if picture {
        p.medal(card.tier, true, 92.0, 92.0, 46.0);
    } else {
        p.medal(card.tier, true, MEDAL.0 - MEDAL.1, MEDAL.0 - MEDAL.1, 2.0 * MEDAL.1);
    }
    let (x, room) = (151.0, CARD.0 - 151.0 - 24.0);
    p.text(&card.head.to_uppercase(), x, 14.0, room - 82.0, 24.0, 16.0, light, true, Align::Left);
    p.text(&card.worth, x + room - 78.0, 14.0, 78.0, 24.0, 17.0, quiet, true, Align::Right);
    let lower = if card.about.is_empty() { 12.0 } else { 0.0 };
    p.text(&card.name, x, 37.0 + lower, room, 38.0, 27.0, (0xFF, 0xFC, 0xFF), true, Align::Left);
    p.text(&card.about, x, 74.0, room, 28.0, 18.0, about, false, Align::Left);
    p.bar(x, 116.0, room - 96.0, 9.0, card.bar, ((0xFF, 0xFF, 0xFF), 0.20), light);
    p.text(&card.count, x + room - 86.0, 105.0, 86.0, 30.0, 19.0, FG, true, Align::Right);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(tier: Tier) -> Card {
        Card {
            tier,
            index: None,
            head: "Achievement unlocked · Gold".into(),
            name: "The long road".into(),
            about: "Reach 100% completion.".into(),
            bar: 0.5,
            count: "27 / 54".into(),
            worth: "100 G".into(),
            crown: false,
        }
    }

    #[test]
    fn it_lies_low_in_the_middle_with_its_light_round_it() {
        for tier in Tier::ALL {
            let laid = Laid::of(&card(tier), [2560, 1440]).expect("a card");
            let pane = laid.pane(2.5, 3.0);
            assert_eq!((pane.size, pane.at), ([950, 296], [805, 1106]), "{tier:?}");
            assert_eq!(pane.texels.len(), 950 * 296);
            let at = |x: usize, y: usize| pane.texels[y * 950 + x];
            assert_eq!([at(0, 0), at(949, 295), at(0, 295)], [0; 3], "its corners show the game");
            assert_eq!([at(475, 60) >> 24, at(475, 220) >> 24], [0xFF; 2], "the card covers");
            let light = at(475, 40) >> 24;
            assert!(light > 0x20 && light < 0xA0, "{tier:?}: light above it: {light:x}");
            // The colours are multiplied by what covers; only the light round it adds more than it covers.
            assert!(pane.texels.iter().all(|t| t >> 24 != 0 || t.to_le_bytes().iter().all(|&c| c <= 2)));
        }
        assert!(Laid::of(&card(Tier::Gold), [320, 200]).is_none());
        // (The smallest it is painted for, and a wide one.)
        for size in [[640, 360], [3840, 2160], [3440, 1440]] {
            let pane = Laid::of(&card(Tier::Platinum), size).expect("a card").pane(1.0, 5.0);
            assert_eq!(pane.texels.len() as u32, pane.size[0] * pane.size[1]);
            assert!(pane.at[0] + pane.size[0] <= size[0] && pane.at[1] + pane.size[1] <= size[1], "{size:?}");
        }
    }

    #[test]
    fn it_comes_shines_and_goes() {
        let laid = Laid::of(&card(Tier::Silver), [2560, 1440]).unwrap();
        let sum = |p: &Pane, shift: u32| p.texels.iter().map(|t| u64::from(t >> shift & 0xFF)).sum::<u64>();
        let [first, still, shining, last] = [(0.0, 6.0), (2.5, 3.5), (3.4, 2.6), (6.0, 0.0)].map(|(age, left)| laid.pane(age, left));
        assert_eq!((sum(&first, 24), sum(&last, 24)), (0, 0));
        assert!(sum(&shining, 0) > sum(&still, 0), "a shine is light");
        assert!(laid.moves(0.1, 5.9) && !laid.moves(2.5, 3.5) && laid.moves(3.4, 2.6) && !laid.moves(5.0, 1.0) && laid.moves(5.8, 0.2));
        let night = Laid::of(&card(Tier::Platinum), [2560, 1440]).unwrap();
        assert!(night.moves(2.5, 3.5), "its stars");
        assert!(night.pane(2.5, 3.5).texels != night.pane(2.9, 3.1).texels);
        assert!(!Laid::of(&card(Tier::Bronze), [2560, 1440]).unwrap().moves(3.4, 2.6), "bronze shines once");
    }

    /// Every word can be read: what lies under them stays much darker than they are.
    #[test]
    fn the_grounds_are_dark_enough_for_words() {
        let bright = |c: Light| {
            let l = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * l(c[0].min(1.0)) + 0.7152 * l(c[1].min(1.0)) + 0.0722 * l(c[2].min(1.0))
        };
        for tier in Tier::ALL {
            let mut worst: f32 = 0.0;
            let mut all = 0.0;
            let mut n = 0.0;
            for (x, y) in (151..616).flat_map(|x| (16..134).map(move |y| (x as f32, y as f32))) {
                let b = bright(ground(tier, x, y));
                worst = worst.max(b);
                all += b;
                n += 1.0;
            }
            // (White on it has at least 4.5 to 1 on the whole; a crack or a band may be lighter.)
            assert!(1.05 / (all / n + 0.05) > 4.5, "{tier:?}: {}", all / n);
            assert!(worst < 0.42, "{tier:?}: {worst}");
        }
    }
}
