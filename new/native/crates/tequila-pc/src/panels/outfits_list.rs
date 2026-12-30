//! The list "Story Outfits & Gear" at the right of the picture, as [`crate::wardrobe`] fills it: beside the title's own outfits menu and beside the
//! character, so that one sees what is put on. In the look of the achievements' page, whose painter it uses, and laid out on its grid (1920 x 1080):
//! the title, the own clothes always on top, the list with its groups, a line for what happens, and the buttons at the bottom.
use super::{ACCENT, Align, Button, CORNERS, Canvas, FG, FOOT_PAD, Fit, MUTED, Paint, Prompts, SELECTED, SELECTED_FG, SELECTED_MUTED};
use crate::panels::Pane;

/// Where it lies on the grid, and its size.
const AT: (f32, f32) = (1236.0, 50.0);
const SIZE: (f32, f32) = (644.0, 980.0);
/// A line of the list, how many are seen, and where they begin.
const LINE: f32 = 52.0;
const LINES: usize = 12;
const TOP: f32 = 170.0;
/// How much the ground covers the game.
const GROUND: u8 = 0xEC;
const WARNING: (u8, u8, u8) = (0xFF, 0xB4, 0x9C);

/// Something that can be chosen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    /// In small letters at its right: the day (may be empty).
    pub(crate) about: String,
    /// The character has it on.
    pub(crate) on: bool,
    pub(crate) chosen: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Heading(String),
    Entry(Entry),
    /// In place of entries: why there are none (takes two lines).
    Words(String),
}

/// What the list shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListView {
    pub(crate) title: String,
    pub(crate) own: Entry,
    pub(crate) lines: Vec<Line>,
    /// The line of the chosen entry, which is always seen.
    pub(crate) line: usize,
    /// "3 / 41" (may be empty).
    pub(crate) counter: String,
    /// What happens, or why something did not (may be empty).
    pub(crate) note: String,
    pub(crate) refused: bool,
    pub(crate) prompts: Prompts,
}

/// The first line seen, so that the chosen one is about in the middle.
fn first(line: usize, of: usize) -> usize {
    line.saturating_sub(LINES / 2).min(of.saturating_sub(LINES))
}

fn entry(p: &mut Paint, e: &Entry, y: f32) {
    if e.chosen {
        p.rect(20.0, y, 588.0, LINE - 4.0, 3.0, SELECTED, 1.0);
    }
    let (fg, muted) = if e.chosen { (SELECTED_FG, SELECTED_MUTED) } else { (FG, MUTED) };
    p.text(&e.name, 38.0, y, 340.0, LINE - 4.0, 25.0, fg, true, Align::Left);
    p.text(&e.about, 384.0, y, 130.0, LINE - 4.0, 19.0, muted, false, Align::Right);
    if e.on {
        p.text("✓ On", 520.0, y, 76.0, LINE - 4.0, 21.0, if e.chosen { (0x72, 0x51, 0x74) } else { ACCENT }, true, Align::Right);
    }
}

/// The list for a picture of that size; none on one too small to read it.
pub(in crate::panels) fn paint(v: &ListView, [w, h]: [u32; 2]) -> Option<Pane> {
    let whole = Fit::new(w, h);
    if whole.s < 0.3 {
        return None;
    }
    let (left, top) = whole.at(AT.0, AT.1);
    let size = [SIZE.0, SIZE.1].map(|n| (n * whole.s).round() as u32);
    let ground = CORNERS[2];
    let mut p = Paint { c: Canvas::new(size[0], size[1])?, f: Fit { s: whole.s, x: 0.0, y: 0.0 } };
    p.c.clear(ground);

    p.rect(0.0, 0.0, SIZE.0, 5.0, 0.0, ACCENT, 1.0);
    p.text(&v.title.to_uppercase(), 38.0, 24.0, 568.0, 50.0, 32.0, (0xF8, 0xEF, 0xF8), true, Align::Left);
    entry(&mut p, &v.own, 92.0);
    p.rect(38.0, 154.0, 568.0, 2.0, 1.0, MUTED, 0.45);

    let from = first(v.line, v.lines.len());
    for (slot, line) in v.lines.iter().skip(from).take(LINES).enumerate() {
        let y = TOP + slot as f32 * LINE;
        match line {
            Line::Heading(text) => p.text(&text.to_uppercase(), 38.0, y + 8.0, 560.0, LINE - 8.0, 20.0, ACCENT, true, Align::Left),
            Line::Entry(e) => entry(&mut p, e, y),
            Line::Words(text) => words(&mut p, text, y + 1.0, 2, 19.0, MUTED, 25.0),
        }
    }
    if v.lines.len() > LINES {
        let (all, high) = (v.lines.len() as f32, LINES as f32 * LINE);
        p.rect(622.0, TOP, 5.0, high, 2.5, (0xFF, 0xE6, 0xFF), 0.16);
        p.rect(622.0, TOP + high * from as f32 / all, 5.0, high * LINES as f32 / all, 2.5, (0xCF, 0xAC, 0xC8), 1.0);
    }

    p.text(&v.counter, 38.0, 806.0, 560.0, 30.0, 20.0, MUTED, false, Align::Left);
    words(&mut p, &v.note, 840.0, 2, 21.0, if v.refused { WARNING } else { FG }, 30.0);

    // The buttons, from the right: [A] Put on   [LB] [RB] Group   [B] Close, each picture before its word.
    p.rect(38.0, 908.0, 568.0, 2.0, 1.0, MUTED, 0.45);
    let mut x = 38.0;
    let mut item = |p: &mut Paint, buttons: &[Button], caption: &str| {
        for &b in buttons {
            x += p.prompt(v.prompts, b, x, 944.0, FOOT_PAD, 29.0) + 7.0;
        }
        p.text(caption, x + 2.0, 922.0, 130.0, 42.0, 22.0, (0xFF, 0xF9, 0xFD), true, Align::Left);
        let face = p.f.face(22.0, true);
        x += p.c.text_width(caption, face) as f32 / p.f.s + 34.0;
    };
    item(&mut p, &[Button::Select], "Put on");
    item(&mut p, &[Button::Prev, Button::Next], "Next group");
    item(&mut p, &[Button::Back], "Close");

    // (Colours are multiplied by how much they cover; only the bare ground lets the game through.)
    let texel = |[r, g, b, a]: [u8; 4]| {
        let less = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
        u32::from_le_bytes([less(b), less(g), less(r), a])
    };
    let at = [left, top].map(|n| n.max(0) as u32);
    Some(Pane { at, size, texels: p.c.rgba(ground, GROUND).into_iter().map(texel).collect() })
}

/// Text on so many lines at most, from the left, one `high` below the other.
fn words(p: &mut Paint, text: &str, y: f32, most: usize, size: f32, col: (u8, u8, u8), high: f32) {
    let (face, room) = (p.f.face(size, false), p.f.px(560.0) as i32);
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.len() - 1;
        let tried = if lines[last].is_empty() { word.to_owned() } else { format!("{} {word}", lines[last]) };
        // (What does not fit on the last line is made smaller there.)
        if lines[last].is_empty() || lines.len() == most || p.c.text_width(&tried, face) <= room {
            lines[last] = tried;
        } else {
            lines.push(word.to_owned());
        }
    }
    for (i, line) in lines.iter().enumerate() {
        p.text(line, 38.0, y + i as f32 * high, 560.0, high, size, col, false, Align::Left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_line_is_always_seen() {
        for of in [1, 5, 12, 13, 90] {
            for line in 0..of {
                let from = first(line, of);
                assert!((from..from + LINES).contains(&line) && (from + LINES <= of || from == 0), "{line} of {of}");
            }
        }
    }

    #[test]
    fn it_lies_inside_the_picture_and_lets_the_game_through() {
        for view in crate::wardrobe::some_to_look_at() {
            for [w, h] in [[1280, 720], [1968, 1104], [2560, 1440], [3440, 1440], [3840, 2160], [1280, 1024]] {
                let pane = paint(&view, [w, h]).expect("a list");
                assert_eq!(pane.texels.len() as u32, pane.size[0] * pane.size[1]);
                assert!(pane.at[0] + pane.size[0] <= w && pane.at[1] + pane.size[1] <= h && pane.at[0] > w / 2);
                let low = pane.texels[(pane.size[0] * (pane.size[1] - 2)) as usize].to_le_bytes();
                assert!(low[3] == GROUND && low[..3].iter().all(|c| *c <= low[3]), "{low:?}");
            }
            assert!(paint(&view, [320, 200]).is_none());
        }
    }

    /// Paints the lists into files, to be looked at: `LARP_PAGE_PICTURES=<folder>`.
    #[test]
    #[ignore = "writes pictures"]
    fn pictures_to_look_at() {
        let folder = std::path::PathBuf::from(std::env::var_os("LARP_PAGE_PICTURES").expect("a folder"));
        for ([w, h], which) in [([2560u32, 1440u32], 0..3), ([1968, 1104], 0..1), ([3840, 2160], 0..1)] {
            for (i, view) in crate::wardrobe::some_to_look_at().iter().enumerate().filter(|(i, _)| which.contains(i)) {
                let began = std::time::Instant::now();
                let pane = paint(view, [w, h]).unwrap();
                println!("{w}x{h} list {i}: {:.1} ms", began.elapsed().as_secs_f32() * 1000.0);
                // (Over a plain grey-blue with a light stripe, as the game would lie behind it.)
                let mut all: Vec<[u8; 3]> = (0..w * h).map(|n| if n % w / 40 % 8 == 0 { [0xC0, 0xC8, 0xD0] } else { [0x70, 0x58, 0x48] }).collect();
                for y in 0..pane.size[1] {
                    for x in 0..pane.size[0] {
                        let [b, g, r, a] = pane.texels[(y * pane.size[0] + x) as usize].to_le_bytes();
                        let to = &mut all[((y + pane.at[1]) * w + x + pane.at[0]) as usize];
                        for (to, from) in to.iter_mut().zip([b, g, r]) {
                            *to = (u32::from(*to) * (255 - u32::from(a)) / 255 + u32::from(from)).min(255) as u8;
                        }
                    }
                }
                let bytes = 54 + all.len() * 4;
                let mut file = Vec::with_capacity(bytes);
                file.extend(b"BM");
                for n in [bytes as u32, 0, 54, 40, w, h.wrapping_neg(), 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
                    file.extend(n.to_le_bytes());
                }
                all.iter().for_each(|p| file.extend([p[0], p[1], p[2], 0xFF]));
                std::fs::write(folder.join(format!("outfits-{w}x{h}-{i}.bmp")), file).unwrap();
            }
        }
    }
}
