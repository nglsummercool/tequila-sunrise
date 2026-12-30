//! Story outfits, first step: it only LOOKS and writes into the log. `LARP_X_OUTFITS=look`; anything else or missing: off.
//!
//! What the player's character wears, piece by piece, when that changes, what the title has marked as throwaway (its own tag "TransientItem": such a
//! piece is left out when the title saves or copies an outfit), what it says about each piece being unlocked, when a mission begins and ends, and which of
//! the title's menus change their state.
//! No hook, no call, no write; numbers only in the log, no names. Each thing read is compared with the title's own code for it first, and what is not
//! as known is not read. `gear-candidates.txt` beside `settings.ini` (lines `kind hash`), if it is there: how the title marks those pieces, once.
//!
//! For the list ([`crate::wardrobe`]) it reads which outfits and pieces there are: the title's own table of named outfits (each one piece, or a kit of
//! several), and the known pieces of `gear-candidates.txt`. A lock keeps none of them out, it is only told; what is paid for ([`paid`]) stays out
//! altogether. `outfits-census.txt`, written once beside `settings.ini`, has all of them by number: the title has no names for them that could be read.
//!
//! The mission flag alone does not say whether a mission was passed or given up. So the log has the number of waiting mission stories beside it.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use crate::wardrobe::{Known, Out, Part};

mod paid;

const EVERY: Duration = Duration::from_secs(1);
/// Looks in a row that must agree before a change counts (another thread is writing meanwhile).
const SURE: u32 = 2;
/// Most pieces a person has (the title's own buffer for them holds 256 bits).
const MOST: u32 = 256;

const PLAYER: usize = 0xab5_6e38;
/// The parts people have: how many kinds, the table of numbers, the kinds' places.
const KINDS: usize = 0xabb_eecc;
const NUMBERS: usize = 0xabb_eed8;
const PLACES: usize = 0xabb_eee8;
const CLOTHES: usize = 7;
const CHARACTER: usize = 0x12;
/// The characters' stored outfits: rows, how many, size of one.
const ROWS: usize = 0x78a_ba10;
const ROW_COUNT: usize = 0x78a_ba18;
const ROW: usize = 0x948;
const PIECES: usize = 0xab5_66c0;
/// The kits (several pieces under one number), the title's named outfits, and the classes of pieces.
const KITS: usize = 0xab5_6730;
const NAMED: usize = 0xab5_67c0;
const NAMED_GROUPS: usize = 0xab5_67b8;
const CLASSES: usize = 0xab5_67f8;
const CLASS_COUNT: usize = 0xab5_6800;
const UNLOCKS: usize = 0xa92_2f90;
const MISSION: usize = 0x9e4_0e38;
const RADIO: usize = 0xab5_cdf8;
const STORIES: usize = 0x88c;
const MENUS: usize = 0x999_abd8;
/// Changes of menus that are written down in one session.
const MENU_LINES: usize = 400;
/// The two characters, for pieces made for a man's or a woman's body: the title has a record of either for both.
const JASON: u32 = 0x072b_3ff4;
const LUCIA: u32 = 0xd058_819f;
/// Kits in kits: so deep.
const DEEP: u32 = 3;
/// So many named outfits are offered at the most; above that those of the fewest pieces are left out.
const MOST_NAMED: usize = 4000;
/// Groups of the table of named outfits that are read at once.
const AT_ONCE: usize = 1024;
/// From so many pieces on an outfit goes on in place of the clothes, with fewer over them.
const WHOLE: usize = 3;
/// The hash of "TransientItem".
const THROWAWAY: u32 = 0x1696_2b54;

/// The title's own code for what is read.
const CODE: [(usize, &str); 26] = [
    // The player and the number of a person.
    (0x3ea_4bc2, "48 8B 05 6F 22 CB 06 48 85 C0 74 33 8B 88 9C 00 00 00"),
    // The part of a person that knows the character.
    (0x4e5_9150, "89 C8 25 00 00 3E 00 3D 00 00 06 00 75 3A 81 E1 FF FF 01 00 0F AF 0D 61 5D D6 05 48 8B 05 66 5D D6 05 83 C1 12 0F B7 04 48 48 3D FF FF 00 00 74 17 48 8B 0D 60 5D D6 05 48 0F AF 81 28 01 00 00 48 03 81 20 01 00 00 C3"),
    // The rows of the stored outfits, their size, and the place worn.
    (0x1aa_a7a5, "44 0F B7 15 6B 12 E0 05 31 C0 4D 85 D2 74 56 4C 8B 1D 55"),
    (0x1aa_a7cc, "4C 69 F7 48 09 00 00"),
    (0x1aa_a801, "41 0F B6 C0 41 8B 44 81 20"),
    // The list of what is worn, and the throwaway question about each piece of it.
    (0x1ad_8ecb, "89 C1 BA AB AA AA AA 48 0F AF CA 48 8B 54 24 50 48 C1 E9 21 48 8B AC CA 68 01 00 00 8D 0C 49 29 C8 48 8D 3C 80 48 8B 74 FD 00 8B 4E"),
    (0x1ad_8f04, "8B 56 50 44 89 E1 41 B8 54 2B 96 16 E8 7B EC 36 02"),
    // The table of all pieces, and the tags of one.
    (0x3e2_4463, "80 79 28 01 0F 85 B1 00 00 00 8B 41 18 48 85 C0 74 70 41 89 D1 4C 8B 41 20 41 89 D2 44 8D 58 FF 41 80 E1 7F 41 C1"),
    (0x3e4_7bb9, "0F B7 48 38 48 85 C9 74 47 4C 8B 40 30"),
    // The kits: their table, a record of it, its pieces, its tags. And the classes, of which those with a mark are the body itself.
    (0x3e4_79a0, "0F B6 C1 48 8D 0C 40 C1 E1 04 48 03 0D 7F ED D0 06 E9 5A F2 FF FF"),
    (0x3e2_3087, "41 8B 44 00 04 48 8D 04 80 48 C1 E0 04 48 03 41 10"),
    (0x1d8_e1a1, "31 C9 44 89 F2 45 31 E4 E8 F2 97 0B 02 48 85 C0 0F 84 26 01 00 00 44 8B 60 3C 4D 85 E4 0F 84 A3 00 00 00 4C 8B 70 40 49 C1 E4 03"),
    (0x277_6879, "41 0F B7 4E 18 48 85 C9 74 71 49 8B 56 10 49 89 C8"),
    (0x11d_6060, "56 0F B7 15 98 07 98 09 48 85 D2 74 4F 4C 8B 05 84 07 98 09"),
    // The named outfits: the table, a slot of it, and what the title takes from one (behind the name: which body, the piece, the variant).
    (0x147_39b1, "8B 15 01 2E 6E 09 85 D2 74 7A 41 89 C9 48 8B 05 FB 2D 6E 09"),
    (0x147_3a54, "C1 E9 04 83 E2 0F 48 69 C9 10 02 00 00 C1 E2 05"),
    (0x3e9_763d, "8A 58 08 8B 78 0C 8B 68 10 80 F3 01"),
    // What is unlocked: the list, and how it is searched.
    (0x15a_7d85, "48 8B 35 04 B2 37 09"),
    (0x93_e968, "8B 13 85 D2 0F 94 C0 85 FF 0F 94 C1 08 C1 75 6B FF CA 48 8B 43 08 89 D1 21 F9 49 89 C8 49 C1 E0 04 46 8B 04 00"),
    // The list of the title's menus, its order, how many, and a menu's state.
    (0x4ec_8b50, "48 8B 05 81 20 AD 04 C3"),
    (0xe_87d2, "4E 8D 5C 18 10 4C 01 CE 45 39 43 F0 49 0F 43 F2 49 0F 42 C3"),
    (0x278_99bf, "0F B7 50 28 48 8B 48 20"),
    (0x555_be07, "48 83 C1 18 0F B6 49 22"),
    // The mission flag; the stories that wait.
    (0x3e9_5de0, "38 0D 52 B0 FA 05 74 06 88 0D 4A B0 FA 05 C3"),
    (0x17a_8bc0, "48 8B 05 31 42 3B 09"),
    (0x245_b62d, "8B 99 90 08 00 00 44 8B 91 88 08 00 00 8B 81 8C 08 00 00 4C 8B 89 98 08 00 00"),
];

/// A piece as the title keeps it: its hash, its class, and three numbers beside it (one is the variant; which one the first run will show).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Piece {
    hash: u32,
    class: u32,
    beside: [u32; 3],
}

/// What the title says about a piece. Nothing: it could not be read, or the title has no entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Mark {
    /// In the table of this body: it can be worn.
    fits: Option<bool>,
    throwaway: Option<bool>,
    unlocked: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Look {
    character: u32,
    model: u64,
    /// The body's table of pieces (0 or 1).
    body: usize,
    /// The stored outfit worn, and the one put over it (0: none).
    worn: u32,
    over: u32,
    pieces: Vec<Piece>,
}

struct Title<R> {
    base: usize,
    read: R,
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Why an outfit has no clothes to tell: this body has no record of some of it, or it could not be read just now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum No {
    Record,
    Unread,
}

impl<R: Fn(usize, &mut [u8]) -> bool> Title<R> {
    /// Nothing: this is not the title as it is known.
    fn known(base: usize, read: R) -> Option<Title<R>> {
        let title = Title { base, read };
        CODE.iter()
            .all(|(at, code)| code.split(' ').enumerate().all(|(i, byte)| title.bytes(base + at + i).is_some_and(|[b]| u8::from_str_radix(byte, 16) == Ok(b))))
            .then_some(title)
    }

    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        (at >= 0x1_0000 && at >> 47 == 0 && (self.read)(at, &mut bytes)).then_some(bytes)
    }

    fn u16(&self, at: usize) -> Option<usize> {
        self.bytes(at).map(|b| u16::from_le_bytes(b).into())
    }

    fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn u64(&self, at: usize) -> Option<u64> {
        self.bytes(at).map(u64::from_le_bytes)
    }

    fn place(&self, at: usize) -> Option<usize> {
        self.u64(at).map(|p| p as usize).filter(|p| *p >= 0x1_0000 && p >> 47 == 0 && p.is_multiple_of(4))
    }

    fn mission(&self) -> Option<bool> {
        self.bytes(self.base + MISSION).map(|[b]| b != 0)
    }

    /// The state of one of the title's menus. `Some(None)`: the title does not have it now.
    fn menu(&self, hash: u32) -> Option<Option<u8>> {
        let list = self.place(self.base + MENUS)?;
        let (first, count) = (self.place(list + 0x20)?, self.u16(list + 0x28).filter(|n| *n <= 512)?);
        let Some(entry) = (0..count).map(|i| first + 16 * i).find(|at| self.u32(*at) == Some(hash)) else { return Some(None) };
        self.bytes::<1>(self.place(entry + 8)? + 0x3a).map(|[state]| Some(state))
    }

    fn stories(&self) -> Option<u32> {
        self.u32(self.place(self.base + RADIO)? + STORIES).filter(|n| *n < 1000)
    }

    /// The title's menus by the hash of their name, with a state (what its numbers mean the first run will show).
    fn menus(&self) -> Option<BTreeMap<u32, u8>> {
        let list = self.place(self.base + MENUS)?;
        let (first, count) = (self.place(list + 0x20)?, self.u16(list + 0x28).filter(|n| *n <= 512)?);
        let state = |i: usize| Some((self.u32(first + 16 * i)?, self.bytes::<1>(self.place(first + 16 * i + 8)? + 0x3a)?[0]));
        Some((0..count).filter_map(state).collect())
    }

    /// A part of a person, as the title finds it (+0x4E59150).
    fn part(&self, person: u32, kind: usize) -> Option<usize> {
        let kinds = self.u32(self.base + KINDS).filter(|k| (kind as u32 + 1..=512).contains(k))? as usize;
        if person & 0x3e_0000 != 0x6_0000 {
            return None;
        }
        let number = self.u16(self.place(self.base + NUMBERS)? + 2 * ((person as usize & 0x1_ffff) * kinds + kind)).filter(|n| *n != 0xffff)?;
        let places = self.place(self.base + PLACES)? + 16 * kind;
        let size = self.u64(places + 8).filter(|s| (1..=0x4_0000).contains(s))? as usize;
        Some(self.place(places)? + number * size)
    }

    fn look(&self) -> Option<Look> {
        let player = self.place(self.base + PLAYER)?;
        let person = self.u32(player + 0x9c)?;
        let record = self.place(player + 0x20)?;
        let clothes = self.part(person, CLOTHES)?;
        let count = self.u32(clothes + 0x160).filter(|n| (1..=MOST).contains(n))? as usize;
        let piece = |i: usize| {
            let slot = self.place(clothes + 0x168 + 8 * (i / 3))? + 0x28 * (i % 3);
            let (what, beside) = (self.place(slot)?, self.place(slot + 8)?);
            let beside = [self.u32(beside)?, self.u32(beside + 4)?, self.u32(beside + 0x10)?];
            Some(Piece { hash: self.u32(what + 0x50)?, class: self.u32(what + 0x54)?, beside })
        };
        let mut pieces = (0..count).map(piece).collect::<Option<Vec<_>>>()?;
        pieces.sort();
        let character = self.u32(self.place(self.part(person, CHARACTER)? + 0x58)?)?;
        let (worn, over) = self.stored(character).unwrap_or_default();
        // (The title asks the model's own record which of the two bodies it is.)
        let body = usize::from(self.u32(record + 0x264)? != 0xf6a7_0676);
        Some(Look { character, model: self.u64(record + 0x60)?, body, worn, over, pieces })
    }

    fn stored(&self, character: u32) -> Option<(u32, u32)> {
        let rows = self.place(self.base + ROWS)?;
        let row = (0..self.u16(self.base + ROW_COUNT)?).map(|i| rows + ROW * i).find(|row| self.u32(*row) == Some(character))?;
        Some((self.u32(row + 0x20)?, self.u32(row + 0x24)?))
    }

    /// The title's record of a piece (+0x3E24460). `Some(None)`: it has none for this body.
    fn record(&self, body: usize, piece: u32) -> Option<Option<usize>> {
        self.find(PIECES, 0x58, body, piece)
    }

    /// One of the title's tables for the two bodies: its groups, how many, and where its records are.
    fn table(&self, table: usize, body: usize) -> Option<(usize, usize, usize)> {
        let table = self.place(self.base + table)? + 0x30 * body;
        if self.bytes(table + 0x28)? != [1] {
            return None;
        }
        let groups = self.u32(table + 0x18).filter(|n| n.is_power_of_two() && *n <= 1 << 20)? as usize;
        Some((self.place(table + 0x20)?, groups, self.place(table + 0x10)?))
    }

    fn find(&self, table: usize, size: usize, body: usize, piece: u32) -> Option<Option<usize>> {
        let (first, groups, records) = self.table(table, body)?;
        for i in 0..groups.min(64) {
            let group = first + 0xd0 * (((piece >> 7) as usize + i) & (groups - 1));
            let marks: [u8; 16] = self.bytes(group)?;
            for slot in (0..16).filter(|s| marks[*s] == (piece & 0x7f) as u8).map(|s| group + 0x10 + 12 * s) {
                if self.u32(slot)? == piece {
                    return Some(Some(records + size * self.u32(slot + 4)? as usize));
                }
            }
            if marks.contains(&0x80) {
                return Some(None);
            }
        }
        None
    }

    fn many(&self, at: usize, len: usize) -> Option<Vec<u8>> {
        let mut bytes = vec![0; len];
        (at >= 0x1_0000 && at >> 47 == 0 && (self.read)(at, &mut bytes)).then_some(bytes)
    }

    /// All numbers a table has for a body, with their records.
    fn all(&self, table: usize, size: usize, body: usize) -> Option<BTreeMap<u32, usize>> {
        let (first, groups, records) = self.table(table, body)?;
        let bytes = self.many(first, 0xd0 * Some(groups).filter(|n| *n <= 1 << 14)?)?;
        let slots = bytes.chunks_exact(0xd0).flat_map(|group| (0..16).filter(|i| group[*i] & 0x80 == 0).map(|i| &group[0x10 + 12 * i..]));
        Some(slots.map(|slot| (word(slot, 0), records + size * word(slot, 4) as usize)).collect())
    }

    /// The title's named outfits for a body, by their name's number: a piece or a kit, and its variant (+0x14739B0, +0x3E97634).
    /// An error says what could not be read.
    fn named(&self, body: usize) -> Result<BTreeMap<u32, [u32; 2]>, String> {
        let (groups, first) = (self.u32(self.base + NAMED_GROUPS), self.place(self.base + NAMED));
        let gap = |what: &str| format!("the title's named outfits: {what} ({groups:?} groups at {first:x?})");
        let (Some(first), Some(count)) = (first, groups.filter(|n| n.is_power_of_two() && *n <= 1 << 20)) else { return Err(gap("no such table")) };
        let (mut all, mut others) = (BTreeMap::new(), 0);
        for from in (0..count as usize).step_by(AT_ONCE) {
            let bytes = self.many(first + 0x210 * from, 0x210 * AT_ONCE.min(count as usize - from)).ok_or_else(|| gap("it cannot be read"))?;
            for slot in bytes.chunks_exact(0x210).flat_map(|group| (0..16).filter(|i| group[*i] & 0x80 == 0).map(|i| &group[0x10 + 0x20 * i..])) {
                if usize::from(slot[0xc] ^ 1) == body {
                    all.insert(word(slot, 0), [word(slot, 0x10), word(slot, 0x14)]);
                } else {
                    others += 1;
                }
            }
        }
        if all.is_empty() { Err(gap(&format!("none for this body, {others} for others"))) } else { Ok(all) }
    }

    /// The classes that are the body itself: skin, head, hair (+0x11D6060). An error says what could not be read.
    fn of_the_body(&self) -> Result<Vec<u32>, String> {
        let (count, first) = (self.u16(self.base + CLASS_COUNT), self.place(self.base + CLASSES));
        let rows = first.zip(count.filter(|n| *n > 0)).and_then(|(first, count)| self.many(first, 0x28 * count));
        let rows = rows.ok_or_else(|| format!("the title's classes of clothes ({count:?} at {first:x?})"))?;
        Ok(rows.chunks_exact(0x28).filter(|row| row[0x20] != 0).map(|row| word(row, 0)).collect())
    }

    /// The clothes of a piece or kit, without what is the body itself; in `all` every number that is in it, kits in kits and the body's too.
    fn clothes(&self, body: usize, piece: u32, skin: &[u32], deep: u32, all: &mut BTreeSet<u32>) -> Result<BTreeSet<u32>, No> {
        all.insert(piece);
        if let Some(record) = self.record(body, piece).ok_or(No::Unread)? {
            let class = self.u32(record + 0x18).ok_or(No::Unread)?;
            return Ok(BTreeSet::from_iter((!skin.contains(&class)).then_some(piece)));
        }
        let kit = self.find(KITS, 0x50, body, piece).ok_or(No::Unread)?.filter(|_| deep > 0).ok_or(No::Record)?;
        let count = self.u32(kit + 0x3c).ok_or(No::Unread)? as usize;
        if !(1..=64).contains(&count) {
            return Err(No::Record);
        }
        let first = self.place(kit + 0x40).ok_or(No::Unread)?;
        let mut clothes = BTreeSet::new();
        for i in 0..count {
            clothes.append(&mut self.clothes(body, self.u32(first + 8 * i).ok_or(No::Unread)?, skin, deep - 1, all)?);
        }
        Ok(clothes)
    }

    /// Whether a piece, or one that it comes from, is paid for. What cannot be read counts as that.
    fn is_paid(&self, body: usize, piece: u32, paid: &HashSet<u32>) -> bool {
        let mut piece = piece;
        for _ in 0..8 {
            if paid.contains(&piece) {
                return true;
            }
            match self.record(body, piece) {
                Some(Some(record)) => match self.u32(record + 4) {
                    Some(0) => return false,
                    Some(from) => piece = from,
                    None => return true,
                },
                Some(None) => return false,
                None => return true,
            }
        }
        true
    }

    /// All that the list may offer a character: the known pieces, then the title's named outfits. Those left out are in it too, so that the others keep
    /// their numbers. The pieces are there whatever becomes of the outfits; what those lack is told.
    fn offers(&self, gear: &[(String, u32)], character: u32, body: usize, paid: &HashSet<u32>) -> (Vec<Known>, Result<String, String>) {
        let mut all = Vec::new();
        for (kind, hash) in gear {
            let other = matches!((kind.rsplit('-').next(), character), (Some("f"), JASON) | (Some("m"), LUCIA));
            let out = if other || self.record(body, *hash).flatten().is_none() {
                Some(Out::OtherBody)
            } else {
                self.is_paid(body, *hash, paid).then_some(Out::Paid)
            };
            let part = Part { hash: *hash, numbers: [0; 3] };
            all.push(Known { kind: kind.clone(), hash: *hash, part, pieces: BTreeSet::from([*hash]), whole: false, out });
        }
        let (skin, named) = match self.of_the_body().and_then(|skin| Ok((skin, self.named(body)?))) {
            Ok(both) => both,
            Err(gap) => return (all, Err(gap)),
        };
        let (mut had, mut outfits, mut unknown, mut unread, names) = (BTreeSet::new(), Vec::new(), 0, 0, named.len());
        // (Each piece is asked about once: many outfits share theirs.)
        let mut asked = HashMap::<u32, bool>::new();
        let mut costs_piece = |piece: u32| *asked.entry(piece).or_insert_with(|| self.is_paid(body, piece, paid));
        // (One of several names of the same clothes may be the one that is paid for.)
        let sold: BTreeSet<[u32; 2]> = named.iter().filter(|(name, _)| paid.contains(name)).map(|(_, what)| *what).collect();
        for (name, [piece, variant]) in named {
            // (Another name for the same clothes, or none for this body: it gets no number either.)
            let mut numbers = BTreeSet::new();
            let pieces = match self.clothes(body, piece, &skin, DEEP, &mut numbers) {
                Ok(pieces) if !pieces.is_empty() => pieces,
                Err(No::Unread) => {
                    unread += 1;
                    continue;
                }
                _ => {
                    unknown += 1;
                    continue;
                }
            };
            if !had.insert([piece, variant]) {
                continue;
            }
            // (Anything in it, a kit in the kit and hair as well.)
            let costs = sold.contains(&[piece, variant]) || numbers.iter().any(|p| costs_piece(*p));
            let part = Part { hash: piece, numbers: [piece, variant, 0] };
            outfits.push(Known { kind: crate::wardrobe::NAMED.to_owned(), hash: name, part, whole: pieces.len() >= WHOLE, pieces, out: costs.then_some(Out::Paid) });
        }
        let found = outfits.len();
        if found > MOST_NAMED {
            // (The largest stay, in the order of their numbers.)
            let mut sizes: Vec<(Reverse<usize>, u32)> = outfits.iter().map(|o| (Reverse(o.pieces.len()), o.hash)).collect();
            sizes.sort_unstable();
            let stay: HashSet<u32> = sizes[..MOST_NAMED].iter().map(|(_, hash)| *hash).collect();
            outfits.retain(|o| stay.contains(&o.hash));
        }
        // (Whole outfits first, then single pieces and small sets.)
        outfits.sort_by_key(|o| (!o.whole, o.hash));
        let told = format!("{names} named outfits for this body, {unknown} of them with nothing this body wears, {found} different ones, {} in the list; {} classes are the body itself", outfits.len(), skin.len());
        let whole = !outfits.is_empty() && unread == 0;
        all.append(&mut outfits);
        (all, if whole { Ok(told) } else { Err(format!("{told}; {unread} could not be read")) })
    }

    /// The tags of a record, each with its first value, for the census.
    fn tags(&self, first: usize, count: usize) -> String {
        let tag = |i: usize| {
            let row = self.many(first + 0x18 * i, 0x18)?;
            let value = (word(&row, 0xc) > 0).then(|| self.u32(word(&row, 0x10) as usize | (word(&row, 0x14) as usize) << 32)).flatten();
            Some(value.map_or(format!("{:08x}", word(&row, 0)), |v| format!("{:08x}={v:08x}", word(&row, 0))))
        };
        (0..count.min(64)).filter_map(tag).collect::<Vec<_>>().join(",")
    }

    /// Everything a body can wear, by number: for names, and for telling the missions' outfits apart later.
    fn whole_census(&self, body: usize, known: &[Known]) -> Option<String> {
        let mut text = String::from("# outfit <number in the list> <name> <piece or kit> <variant> <lock> <its clothes>\n");
        let lock = |hash: u32| self.unlocked(hash).map_or("-", |open| if open { "open" } else { "locked" });
        let mut number = 0;
        for one in known.iter().filter(|one| one.kind == crate::wardrobe::NAMED) {
            number += 1;
            let clothes = one.pieces.iter().map(|p| format!("{p:08x}")).collect::<Vec<_>>().join(",");
            let paid = if one.out == Some(Out::Paid) { " paid" } else { "" };
            let _ = writeln!(text, "outfit {number} {:08x} {:08x} {:08x} {} {clothes}{paid}", one.hash, one.part.hash, one.part.numbers[1], lock(one.hash));
        }
        text.push_str("# kit <number> <tags>\n");
        for (hash, record) in self.all(KITS, 0x50, body)? {
            let _ = writeln!(text, "kit {hash:08x} {}", self.tags(self.u64(record + 0x10)? as usize, self.u16(record + 0x18)?));
        }
        text.push_str("# piece <number> <class> <comes from> <lock> <tags>\n");
        for (hash, record) in self.all(PIECES, 0x58, body)? {
            let (class, from) = (self.u32(record + 0x18)?, self.u32(record + 4)?);
            let _ = writeln!(text, "piece {hash:08x} {class:08x} {from:08x} {} {}", lock(hash), self.tags(self.u64(record + 0x30)? as usize, self.u16(record + 0x38)?));
        }
        Some(text)
    }

    /// A tag of a piece or of the one it comes from (+0x3E47B90).
    fn tagged(&self, body: usize, piece: u32, tag: u32) -> Option<bool> {
        let mut piece = piece;
        for _ in 0..8 {
            let Some(record) = self.record(body, piece)? else { return Some(false) };
            let count = self.u16(record + 0x38).filter(|n| *n <= 256)?;
            if count > 0 {
                let tags = self.place(record + 0x30)?;
                for i in 0..count {
                    if self.u32(tags + 0x18 * i)? == tag {
                        return Some(true);
                    }
                }
            }
            piece = self.u32(record + 4)?;
            if piece == 0 {
                return Some(false);
            }
        }
        None
    }

    /// Whether the title has it unlocked (+0x93E950). Nothing: no entry, so the title does not say.
    fn unlocked(&self, piece: u32) -> Option<bool> {
        let list = self.place(self.base + UNLOCKS)?;
        let size = self.u32(list).filter(|n| n.is_power_of_two() && *n <= 1 << 22)?;
        let entries = self.place(list + 8)?;
        for i in 0..size.min(4096) {
            let entry = entries + 16 * ((piece.wrapping_add(i)) & (size - 1)) as usize;
            match self.u32(entry)? {
                0 => return None,
                hash if hash == piece => return self.bytes(self.place(entry + 8)?).map(|[b]| b & 2 != 0),
                _ => {}
            }
        }
        None
    }

    fn mark(&self, body: usize, piece: u32) -> Mark {
        Mark { fits: self.record(body, piece).map(|r| r.is_some()), throwaway: self.tagged(body, piece, THROWAWAY), unlocked: self.unlocked(piece) }
    }
}

/// What happened, for the log.
#[derive(Clone, Debug, PartialEq)]
enum News {
    Mission { on: bool, stories: Option<u32> },
    Character(u32, u64),
    /// Other clothes: what came, what went, whether in a mission.
    Clothes { look: Look, came: Vec<Piece>, went: Vec<Piece>, mission: Option<bool> },
    /// A mission ended: the outfits worn in it that the character did not have on before, and how many pieces of the last one are still on.
    Worn { outfits: usize, still_on: usize, of: usize },
}

/// The decision: looks in, news out.
#[derive(Default)]
struct Watcher {
    mission: Option<bool>,
    look: Option<Look>,
    next: Option<(Look, u32)>,
    before: Option<Look>,
    in_mission: Vec<Look>,
}

impl Watcher {
    fn see(&mut self, mission: Option<bool>, stories: Option<u32>, look: Option<Look>) -> Vec<News> {
        let mut news = Vec::new();
        if let Some(look) = look {
            self.settle(look, mission, &mut news);
        }
        if mission.is_some() && mission != self.mission {
            let was = std::mem::replace(&mut self.mission, mission);
            if mission == Some(true) {
                (self.before, self.in_mission) = (self.look.clone(), Vec::new());
            }
            if was.is_some() || mission == Some(true) {
                news.push(News::Mission { on: mission == Some(true), stories });
            }
            if was == Some(true) {
                let last = self.in_mission.last();
                let on = |piece: &&Piece| self.look.as_ref().is_some_and(|now| now.pieces.contains(piece));
                let still_on = last.map_or(0, |l| l.pieces.iter().filter(on).count());
                news.push(News::Worn { outfits: self.in_mission.len(), still_on, of: last.map_or(0, |l| l.pieces.len()) });
            }
        }
        news
    }

    fn settle(&mut self, look: Look, mission: Option<bool>, news: &mut Vec<News>) {
        if self.look.as_ref() == Some(&look) {
            self.next = None;
            return;
        }
        let seen = self.next.take().filter(|(next, _)| *next == look).map_or(1, |(_, n)| n + 1);
        if seen < SURE {
            self.next = Some((look, seen));
            return;
        }
        let same = self.look.as_ref().filter(|old| (old.character, old.model) == (look.character, look.model));
        if same.is_none() {
            news.push(News::Character(look.character, look.model));
        }
        let old: BTreeSet<Piece> = same.map(|old| old.pieces.iter().cloned().collect()).unwrap_or_default();
        let new: BTreeSet<Piece> = look.pieces.iter().cloned().collect();
        let (came, went) = (new.difference(&old).cloned().collect(), old.difference(&new).cloned().collect());
        if mission == Some(true) && self.before.as_ref().is_some_and(|b| b.character == look.character && b.pieces != look.pieces) && !self.in_mission.iter().any(|l| l.pieces == look.pieces) {
            self.in_mission.push(look.clone());
        }
        news.push(News::Clothes { look: look.clone(), came, went, mission });
        self.look = Some(look);
    }
}

fn say<R: Fn(usize, &mut [u8]) -> bool>(title: &Title<R>, news: &News) {
    match news {
        News::Mission { on, stories } => tracing::info!("outfits: a mission {}; stories waiting: {stories:?}", if *on { "begins" } else { "ends" }),
        News::Character(who, model) => tracing::info!("outfits: the character is {who:08x}, model {model:016x}"),
        News::Clothes { look, came, went, mission } => {
            let marks: Vec<Mark> = look.pieces.iter().map(|p| title.mark(look.body, p.hash)).collect();
            let count = |f: fn(&Mark) -> bool| marks.iter().filter(|m| f(m)).count();
            tracing::info!(
                "outfits: {} pieces on ({} came, {} went), mission {mission:?}, stored outfit {:08x} over {:08x}; throwaway {}, unlocked {}, locked {}, no entry {}",
                look.pieces.len(), came.len(), went.len(), look.worn, look.over,
                count(|m| m.throwaway == Some(true)), count(|m| m.unlocked == Some(true)), count(|m| m.unlocked == Some(false)), count(|m| m.unlocked.is_none())
            );
            for (sign, list) in [("+", came), ("-", went)] {
                for piece in list {
                    let Piece { hash, class, beside: [a, b, c] } = piece;
                    tracing::info!("outfits: {sign} {hash:08x} class {class:08x} beside {a:08x} {b:08x} {c:08x} {:?}", title.mark(look.body, *hash));
                }
            }
        }
        News::Worn { outfits, still_on, of } => tracing::info!("outfits: {outfits} other outfits were worn in that mission; of the last one {still_on} of {of} pieces are still on"),
    }
}

/// Which menus have another state than before: hash, before, now.
fn turned(before: &BTreeMap<u32, u8>, now: &BTreeMap<u32, u8>) -> Vec<(u32, Option<u8>, u8)> {
    now.iter().filter(|(hash, state)| before.get(hash) != Some(state)).map(|(hash, state)| (*hash, before.get(hash).copied(), *state)).collect()
}

/// Lines `kind hash`; everything else is passed over.
pub(crate) fn candidates(text: &str) -> Vec<(String, u32)> {
    let line = |line: &str| {
        let (kind, hash) = line.split_once(' ')?;
        Some((kind.to_owned(), u32::from_str_radix(hash.trim(), 16).ok().filter(|h| *h != 0)?))
    };
    text.lines().filter_map(line).collect()
}

/// By kind: how many there are, fit this body, are throwaway, are unlocked, are locked.
fn census(list: &[(String, u32)], mark: impl Fn(u32) -> Mark) -> BTreeMap<String, [usize; 5]> {
    let mut all: BTreeMap<String, [usize; 5]> = BTreeMap::new();
    for (kind, hash) in list {
        let m = mark(*hash);
        let row = all.entry(kind.clone()).or_default();
        for (n, yes) in row.iter_mut().zip([true, m.fits == Some(true), m.throwaway == Some(true), m.unlocked == Some(true), m.unlocked == Some(false)]) {
            *n += usize::from(yes);
        }
    }
    all
}

/// `outfits-census.txt`, if there is none yet.
fn census_once(home: &Path, census: impl FnOnce() -> Option<String>) {
    let file = home.join("outfits-census.txt");
    if file.exists() {
        return;
    }
    let Some(text) = census() else { return tracing::warn!("outfits: the census cannot be read") };
    match std::fs::write(&file, &text) {
        Ok(()) => tracing::info!("outfits: census: {} lines in {}", text.lines().count(), file.display()),
        Err(e) => tracing::warn!("outfits: the census is not written: {e}"),
    }
}

/// A thread of its own, once a second. `read` copies memory of our own process and says whether all of it could be read; `home` holds `settings.ini`.
pub(crate) fn start(base: usize, home: &Path, read: impl Fn(usize, &mut [u8]) -> bool + Send + 'static) {
    let list = crate::wardrobe::wanted();
    if !list && !std::env::var("LARP_X_OUTFITS").is_ok_and(|v| v.trim() == "look") {
        return;
    }
    let own = std::fs::read_to_string(home.join("gear-candidates.txt")).ok();
    let gear = candidates(own.as_deref().unwrap_or(if list { crate::wardrobe::KNOWN } else { "" }));
    let home = home.to_owned();
    let run = move || {
        let Some(title) = Title::known(base, read) else {
            tracing::warn!("outfits: off, the title is not as it is known");
            return;
        };
        tracing::info!("outfits: looking only, nothing is changed; {} pieces of gear to ask about", gear.len());
        if list {
            crate::wardrobe::begin(&home, &gear);
        }
        // (`offered`: for whom all is known; `partly`: for whom at least something is.)
        let (mut turn, mut offered, mut partly, mut known, mut told) = (0u32, None, None, Vec::new(), String::new());
        let shop = paid::Shop::known(base, &title.read);
        if list && shop.is_none() {
            tracing::warn!("outfits: nothing is offered: the title's tables of what is paid for are not as they are known");
        }
        let mut paid: Option<HashSet<u32>> = None;
        let mut watcher = Watcher::default();
        let mut bodies = BTreeSet::new();
        let (mut menus, mut lines) = (None, 0);
        loop {
            // (The list is to come soon after the title's menu, and go with it.)
            for _ in 0..5 {
                std::thread::sleep(EVERY / 5);
                if let Some(state) = crate::wardrobe::menu().filter(|_| list).and_then(|hash| title.menu(hash)) {
                    crate::wardrobe::menu_is(state, watcher.look.is_some());
                }
            }
            // (So that the title's outfits menu can be told: it is the one that turns when the player opens it.)
            if lines < MENU_LINES
                && let Some(now) = title.menus()
            {
                let changes = menus.as_ref().map(|before| turned(before, &now)).unwrap_or_default();
                for (hash, was, is) in changes.into_iter().take(MENU_LINES - lines) {
                    lines += 1;
                    tracing::info!("outfits: menu {hash:08x}: {was:?} -> {is}");
                }
                menus = Some(now);
            }
            let stories = title.stories();
            for news in watcher.see(title.mission(), stories, title.look()) {
                say(&title, &news);
            }
            if list {
                let part = |p: &Piece| crate::wardrobe::Part { hash: p.hash, numbers: p.beside };
                crate::wardrobe::seen(watcher.mission, stories, watcher.look.as_ref().map(|l| (l.character, l.pieces.iter().map(part).collect())));
                if let Some((who, body)) = watcher.look.as_ref().map(|l| (l.character, l.body)).filter(|(_, body)| title.record(*body, 1).is_some()) {
                    // (And again every minute: the tables may fill up, or grow, long after the start.)
                    if turn.is_multiple_of(if paid.is_none() { 10 } else { 60 }) {
                        if let Some((all, things)) = shop.as_ref().and_then(|shop| shop.paid())
                            && paid.as_ref() != Some(&all)
                        {
                            tracing::info!("outfits: {} of {things} things are paid for, or go with something that is: those stay out", all.len());
                            (paid, offered, partly) = (Some(all), None, None);
                        }
                        if paid.is_none() && turn.is_multiple_of(300) {
                            tracing::warn!("outfits: nothing is offered as long as it cannot be read what is paid for");
                        }
                    }
                    // (Which there are does not change, only for another character. As long as some of it cannot be read it is asked for again.)
                    let now = Some((who, body));
                    let asks = offered != now && (partly != now || turn.is_multiple_of(if turn < 120 { 10 } else { 60 }));
                    if let Some(paid) = paid.as_ref().filter(|_| asks) {
                        let began = std::time::Instant::now();
                        let (all, outfits) = title.offers(&gear, who, body, paid);
                        let says = match &outfits {
                            Ok(says) => format!("outfits: {says}"),
                            Err(gap) => format!("outfits: not all of them are offered so far: {gap}"),
                        };
                        if told != says {
                            tracing::info!("{says}; {} ms to find out", began.elapsed().as_millis());
                            told = says;
                        }
                        (partly, known) = (now, all);
                        if outfits.is_ok() {
                            offered = now;
                            census_once(&home, || title.whole_census(body, &known));
                        }
                    }
                    // (What is unlocked changes seldom: every half minute.)
                    if partly == now && (asks || turn.is_multiple_of(30)) {
                        crate::wardrobe::offer(&known, |hash| title.unlocked(hash));
                        crate::wardrobe::leave_out(|hash| paid.as_ref().is_some_and(|paid| title.is_paid(body, hash, paid)));
                    }
                }
                turn = turn.wrapping_add(1);
            }
            // (Once for each of the two bodies, and only when its table is there.)
            if let Some(body) = watcher.look.as_ref().map(|l| l.body).filter(|b| !gear.is_empty() && !bodies.contains(b) && title.record(*b, 1).is_some()) {
                bodies.insert(body);
                for (kind, [all, fit, throwaway, unlocked, locked]) in census(&gear, |hash| title.mark(body, hash)) {
                    tracing::info!("outfits: gear {kind}, body {body}: {all} asked, {fit} fit, {throwaway} throwaway, {unlocked} unlocked, {locked} locked");
                }
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("outfits".into()).spawn(run) {
        tracing::warn!("outfits: no thread: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const BASE: usize = 0x1_4000_0000;
    const JACKET: u32 = 0x1111_1181;
    const SUIT: u32 = 0x2222_2201;

    /// A made-up title: bytes by their address.
    #[derive(Default)]
    struct Made(RefCell<HashMap<usize, u8>>, std::cell::Cell<[usize; 2]>);

    impl Made {
        fn put(&self, at: usize, bytes: &[u8]) {
            self.0.borrow_mut().extend(bytes.iter().enumerate().map(|(i, b)| (at + i, *b)));
        }

        fn n(&self, at: usize, n: u32) {
            self.put(at, &n.to_le_bytes());
        }

        fn p(&self, at: usize, to: usize) {
            self.put(at, &to.to_le_bytes());
        }

        fn title(&self) -> Option<Title<impl Fn(usize, &mut [u8]) -> bool + '_>> {
            Title::known(BASE, |at: usize, out: &mut [u8]| {
                // (Between those two places all is there: what nobody wrote is 0x80, an empty slot of a table.)
                let (all, [from, to]) = (self.0.borrow(), self.1.get());
                out.iter_mut().enumerate().all(|(i, b)| all.get(&(at + i)).copied().or((from..to).contains(&(at + i)).then_some(0x80)).map(|v| *b = v).is_some())
            })
        }

        fn wear(&self, pieces: &[u32]) {
            self.n(0x50_0000 + 0x160, pieces.len() as u32);
            for (i, hash) in pieces.iter().enumerate() {
                let (chunk, what, beside) = (0x51_0000 + 0x1000 * (i / 3), 0x52_0000 + 0x100 * i, 0x53_0000 + 0x100 * i);
                self.p(0x50_0000 + 0x168 + 8 * (i / 3), chunk);
                self.p(chunk + 0x28 * (i % 3), what);
                self.p(chunk + 0x28 * (i % 3) + 8, beside);
                self.n(what + 0x50, *hash);
                self.n(what + 0x54, 7);
                self.put(beside, &[9; 0x14]);
            }
        }

        /// One group of the table of pieces, their records and tags; one unlock list of eight.
        fn whole() -> Made {
            let made = Made::default();
            for (at, code) in CODE {
                made.put(BASE + at, &code.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect::<Vec<_>>());
            }
            // The player: person number 2 of the kind "person", 0x20 kinds of parts.
            made.p(BASE + PLAYER, 0x40_0000);
            made.n(0x40_0000 + 0x9c, 0x6_0002);
            made.p(0x40_0000 + 0x20, 0x41_0000);
            made.put(0x41_0000 + 0x60, &5u64.to_le_bytes());
            made.n(0x41_0000 + 0x264, 0xf6a7_0676);
            made.n(BASE + KINDS, 0x20);
            made.p(BASE + NUMBERS, 0x42_0000);
            made.p(BASE + PLACES, 0x43_0000);
            for (kind, number, first, size) in [(CLOTHES, 1u16, 0x4f_0000, 0x1_0000usize), (CHARACTER, 0, 0x44_0000, 0x100)] {
                made.put(0x42_0000 + 2 * (2 * 0x20 + kind), &number.to_le_bytes());
                made.p(0x43_0000 + 16 * kind, first);
                made.p(0x43_0000 + 16 * kind + 8, size);
            }
            made.p(0x44_0000 + 0x58, 0x45_0000);
            made.n(0x45_0000, 0xc0de);
            // Two rows of stored outfits, the second is ours.
            made.p(BASE + ROWS, 0x46_0000);
            made.put(BASE + ROW_COUNT, &2u16.to_le_bytes());
            made.n(0x46_0000, 0xabc);
            made.n(0x46_0000 + ROW, 0xc0de);
            made.n(0x46_0000 + ROW + 0x20, 1);
            made.n(0x46_0000 + ROW + 0x24, 0);
            // The table of pieces.
            made.p(BASE + PIECES, 0x47_0000);
            made.p(0x47_0000 + 0x10, 0x48_0000);
            made.n(0x47_0000 + 0x18, 1);
            made.p(0x47_0000 + 0x20, 0x49_0000);
            made.put(0x47_0000 + 0x28, &[1]);
            made.put(0x49_0000, &[0; 0xd0]);
            made.put(0x49_0000, &[0x80; 16]);
            // Piece 0: a jacket; 1: a suit that comes from 2, and 2 is throwaway.
            for (i, (hash, from, tags)) in [(JACKET, 0, vec![5]), (SUIT, 0x33, vec![]), (0x33, 0, vec![5, THROWAWAY])].into_iter().enumerate() {
                made.put(0x49_0000 + i, &[(hash & 0x7f) as u8]);
                made.n(0x49_0010 + 12 * i, hash);
                made.n(0x49_0014 + 12 * i, i as u32);
                let record = 0x48_0000 + 0x58 * i;
                made.n(record + 4, from);
                made.p(record + 0x30, 0x4a_0000 + 0x100 * i);
                made.put(record + 0x38, &(tags.len() as u16).to_le_bytes());
                made.put(0x4a_0000 + 0x100 * i, &[0; 0x30]);
                tags.iter().enumerate().for_each(|(k, tag)| made.n(0x4a_0000 + 0x100 * i + 0x18 * k, *tag));
            }
            // The classes: 9 is the body itself. The kits, a table like that of the pieces: 0x44 holds the jacket and a head, 0x45 that kit and the suit.
            for (i, class) in [2, 3, 9].into_iter().enumerate() {
                made.n(0x48_0000 + 0x58 * i + 0x18, class);
            }
            made.p(BASE + CLASSES, 0x55_0000);
            made.put(BASE + CLASS_COUNT, &2u16.to_le_bytes());
            made.put(0x55_0000, &[0; 0x50]);
            made.n(0x55_0000, 2);
            made.n(0x55_0028, 9);
            made.put(0x55_0048, &[1]);
            made.p(BASE + KITS, 0x56_0000);
            made.p(0x56_0010, 0x56_1000);
            made.n(0x56_0018, 1);
            made.p(0x56_0020, 0x56_2000);
            made.put(0x56_0028, &[1]);
            made.put(0x56_2000, &[0x80; 0xd0]);
            for (i, (kit, pieces)) in [(0x44u32, [JACKET, 0x33]), (0x45, [0x44, SUIT])].into_iter().enumerate() {
                made.put(0x56_2000 + i, &[(kit & 0x7f) as u8]);
                made.n(0x56_2010 + 12 * i, kit);
                made.n(0x56_2014 + 12 * i, i as u32);
                made.put(0x56_1000 + 0x50 * i, &[0; 0x50]);
                made.n(0x56_1000 + 0x50 * i + 0x3c, 2);
                made.p(0x56_1000 + 0x50 * i + 0x40, 0x56_3000 + 0x100 * i);
                pieces.into_iter().enumerate().for_each(|(k, piece)| made.n(0x56_3000 + 0x100 * i + 8 * k, piece));
            }
            // The named outfits: name, body (1: people), piece, variant. The last is an animal's, the one before it names nothing known.
            made.n(BASE + NAMED_GROUPS, 1);
            made.p(BASE + NAMED, 0x57_0000);
            made.put(0x57_0000, &[0; 0x210]);
            made.put(0x57_0000, &[0x80; 16]);
            for (i, [name, people, piece, variant]) in [[0x71, 1, 0x45, 0], [0x70, 1, JACKET, 4], [0x72, 1, JACKET, 4], [0x73, 1, 0x33, 0], [0x74, 1, 0x99, 0], [0x75, 0, JACKET, 0]].into_iter().enumerate() {
                made.put(0x57_0000 + i, &[(name & 0x7f) as u8]);
                [(0, name), (0xc, people), (0x10, piece), (0x14, variant)].into_iter().for_each(|(at, n)| made.n(0x57_0010 + 0x20 * i + at, n));
            }
            // Unlocks: both would like the same place; the jacket is unlocked, the suit is not.
            made.p(BASE + UNLOCKS, 0x4b_0000);
            made.n(0x4b_0000, 8);
            made.p(0x4b_0008, 0x4c_0000);
            made.put(0x4c_0000, &[0; 0x80]);
            for (place, hash, flags) in [(1, JACKET, 6u8), (2, SUIT, 4)] {
                made.n(0x4c_0000 + 16 * place, hash);
                made.p(0x4c_0008 + 16 * place, 0x4d_0000 + 8 * place);
                made.put(0x4d_0000 + 8 * place, &[flags]);
            }
            // Two menus.
            made.p(BASE + MENUS, 0x54_0000);
            made.p(0x54_0020, 0x54_1000);
            made.put(0x54_0028, &2u16.to_le_bytes());
            for (i, state) in [1, 4].into_iter().enumerate() {
                made.n(0x54_1000 + 16 * i, 0x70 + i as u32);
                made.p(0x54_1008 + 16 * i, 0x54_2000 + 0x100 * i);
                made.put(0x54_203a + 0x100 * i, &[state]);
            }
            made.put(BASE + MISSION, &[0]);
            made.p(BASE + RADIO, 0x4e_0000);
            made.n(0x4e_0000 + STORIES, 3);
            made.wear(&[JACKET, 0x99]);
            made
        }
    }

    #[test]
    fn what_is_worn_and_its_marks_are_read() {
        let made = Made::whole();
        let title = made.title().unwrap();
        let look = title.look().unwrap();
        assert_eq!((look.character, look.model, look.body, look.worn, look.over), (0xc0de, 5, 0, 1, 0));
        assert_eq!(look.pieces.iter().map(|p| p.hash).collect::<Vec<_>>(), [0x99, JACKET]);
        assert_eq!((title.mission(), title.stories()), (Some(false), Some(3)));
        assert_eq!(title.mark(0, JACKET), Mark { fits: Some(true), throwaway: Some(false), unlocked: Some(true) });
        // The tag is the one of the piece it comes from.
        assert_eq!(title.mark(0, SUIT), Mark { fits: Some(true), throwaway: Some(true), unlocked: Some(false) });
        assert_eq!(title.mark(0, 0x99), Mark { fits: Some(false), throwaway: Some(false), unlocked: None });
        // The other body's table is not there: nothing is said.
        assert_eq!(title.mark(1, JACKET), Mark { unlocked: Some(true), ..Mark::default() });
    }

    #[test]
    fn outfits_and_pieces_are_offered_with_a_lock_and_without_what_is_paid() {
        let made = Made::whole();
        let title = made.title().unwrap();
        let gear: Vec<(String, u32)> = [("vest-m", JACKET), ("fullsuit-u", SUIT), ("vest-f", JACKET), ("vest-m", 0x99)].map(|(k, h)| (k.to_owned(), h)).to_vec();
        let all = |who, paid: &[u32]| {
            let (all, outfits) = title.offers(&gear, who, 0, &paid.iter().copied().collect());
            assert!(outfits.as_ref().is_ok_and(|told| told.contains("5 named outfits for this body, 2 of them with nothing") && told.contains("2 different ones, 2 in the list")), "{outfits:?}");
            all
        };
        let out = |all: &[Known]| all.iter().map(|k| (k.hash, k.out)).collect::<Vec<_>>();
        // Named: one in order of its number, without a second name for the same, a mere head, one that is unknown, and an animal's.
        let named = [(0x70, None), (0x71, None)];
        let other = Some(Out::OtherBody);
        assert_eq!(out(&all(JASON, &[])), [&[(JACKET, None), (SUIT, None), (JACKET, other), (0x99, other)][..], &named].concat());
        assert_eq!(out(&all(LUCIA, &[])), [&[(JACKET, other), (SUIT, None), (JACKET, None), (0x99, other)][..], &named].concat());
        // The suit comes from 0x33: what is paid for there is paid for here, in the kit too.
        let paid = Some(Out::Paid);
        assert_eq!(out(&all(JASON, &[0x33])), [(JACKET, None), (SUIT, paid), (JACKET, other), (0x99, other), (0x70, None), (0x71, paid)]);
        assert_eq!(out(&all(JASON, &[0x70]))[4..], [(0x70, paid), (0x71, None)]);
        assert_eq!(out(&all(JASON, &[0x45]))[4..], [(0x70, None), (0x71, paid)]);
        // A kit in the kit, and what is the body itself: no less paid for.
        assert_eq!(out(&all(JASON, &[0x44]))[4..], [(0x70, None), (0x71, paid)]);
        made.n(0x56_3108, JACKET);
        assert_eq!(out(&all(JASON, &[]))[4..], [(0x70, None), (0x71, None)]);
        assert_eq!(out(&all(JASON, &[0x33]))[4..], [(0x70, None), (0x71, paid)], "by the head alone");
        made.n(0x56_3108, SUIT);
        // What of an outfit is clothing, and what is asked of the title for it.
        let all = all(JASON, &[]);
        assert_eq!((&all[4].pieces, all[4].part.numbers), (&BTreeSet::from([JACKET]), [JACKET, 4, 0]));
        assert_eq!((&all[5].pieces, all[5].part.numbers, all[5].whole), (&BTreeSet::from([JACKET, SUIT]), [0x45, 0, 0], false));
        // Every number is in the census.
        let census = title.whole_census(0, &all).unwrap();
        assert!(census.contains(&format!("outfit 2 00000071 00000045 00000000 - {JACKET:08x},{SUIT:08x}")), "{census}");
        assert!(census.contains(&format!("piece {SUIT:08x} 00000003 00000033 locked")) && census.contains("kit 00000044"), "{census}");
        assert!(census.contains(&format!("{THROWAWAY:08x}")));
        // A kit that cannot be read just now is asked for again; the others are offered meanwhile.
        made.p(0x56_1050 + 0x40, 0);
        let (some, gap) = title.offers(&gear, JASON, 0, &HashSet::new());
        assert!(some == all[..5] && gap.as_ref().is_err_and(|gap| gap.contains("1 in the list") && gap.contains("1 could not be read")), "{gap:?}");
        made.p(0x56_1050 + 0x40, 0x56_3100);
        // Tables that are not there: the known pieces are offered all the same, and the log says what is missing.
        for (at, says) in [(NAMED, "named outfits"), (CLASSES, "classes of clothes")] {
            let old = made.0.borrow().clone();
            made.p(BASE + at, 0);
            let (some, gap) = title.offers(&gear, JASON, 0, &HashSet::new());
            assert!(some == all[..4] && gap.as_ref().is_err_and(|gap| gap.contains(says)), "{gap:?}");
            *made.0.borrow_mut() = old;
        }
    }

    #[test]
    fn tables_far_larger_than_the_known_ones_are_read_too() {
        let made = Made::whole();
        // 3,000 classes, the body itself among the last; 8,192 groups of named outfits, 5,000 outfits in them, most of them single pieces.
        let title = made.title().unwrap();
        made.put(BASE + CLASS_COUNT, &3000u16.to_le_bytes());
        made.p(BASE + CLASSES, 0x60_0000);
        made.put(0x60_0000, &vec![0; 0x28 * 3000]);
        (0..3000u32).for_each(|i| made.n(0x60_0000 + 0x28 * i as usize, i));
        made.put(0x60_0000 + 0x28 * 9 + 0x20, &[1]);
        made.n(BASE + NAMED_GROUPS, 8192);
        made.p(BASE + NAMED, 0x1000_0000);
        made.1.set([0x1000_0000, 0x1000_0000 + 0x210 * 8192]);
        for i in 0..5000usize {
            let (group, slot) = (0x1000_0000 + 0x210 * (8191 - i % 8192), i % 16);
            made.put(group + slot, &[1]);
            let piece = if i % 10 == 0 { 0x45 } else { JACKET };
            [(0, 0x1_0000 + i as u32), (0xc, 1), (0x10, piece), (0x14, i as u32)].into_iter().for_each(|(at, n)| made.n(group + 0x10 + 0x20 * slot + at, n));
        }
        let (all, told) = title.offers(&[], JASON, 0, &HashSet::new());
        assert!(told.as_ref().is_ok_and(|told| told.contains("5000 different ones, 4000 in the list; 1 classes")), "{told:?}");
        assert_eq!((all.len(), all.iter().filter(|o| o.pieces.len() == 2).count()), (MOST_NAMED, 500), "the larger ones all stay");
        assert!(all.is_sorted_by_key(|o| o.hash));
    }

    #[test]
    fn another_title_is_left_alone_and_bad_memory_is_no_look() {
        for (at, _) in CODE {
            let made = Made::whole();
            let old = made.0.borrow()[&(BASE + at + 1)];
            made.put(BASE + at + 1, &[old ^ 1]);
            assert!(made.title().is_none(), "{at:x}");
        }
        let made = Made::whole();
        let breaks: [&dyn Fn(); 5] = [
            &|| made.p(BASE + PLAYER, 0),
            &|| made.n(0x50_0000 + 0x160, 5000),
            &|| made.p(0x50_0000 + 0x168, 0xdead_0000),
            &|| made.n(BASE + KINDS, 3),
            &|| made.p(0x43_0000 + 16 * CHARACTER, 1),
        ];
        for harm in breaks {
            let whole = made.0.borrow().clone();
            harm();
            assert_eq!(made.title().unwrap().look(), None);
            *made.0.borrow_mut() = whole;
        }
        assert!(made.title().unwrap().look().is_some());
    }

    #[test]
    fn a_suit_put_on_in_a_mission_and_taken_off_again_is_seen() {
        let made = Made::whole();
        let title = made.title().unwrap();
        let mut watcher = Watcher::default();
        let mut see = |mission: u8, pieces: &[u32]| {
            made.put(BASE + MISSION, &[mission]);
            made.wear(pieces);
            watcher.see(title.mission(), title.stories(), title.look())
        };
        assert!(see(0, &[JACKET]).is_empty());
        assert!(matches!(see(0, &[JACKET])[..], [News::Character(0xc0de, 5), News::Clothes { .. }]));
        assert_eq!(see(1, &[JACKET]), [News::Mission { on: true, stories: Some(3) }]);
        // One look alone is nothing (half changed).
        assert!(see(1, &[SUIT, JACKET]).is_empty());
        assert!(see(1, &[SUIT]).is_empty());
        match &see(1, &[SUIT])[..] {
            [News::Clothes { came, went, mission: Some(true), .. }] => assert_eq!((came[0].hash, went[0].hash), (SUIT, JACKET)),
            other => panic!("{other:?}"),
        }
        assert!(see(1, &[SUIT]).is_empty());
        // Taken off before the mission ends: it is still known as worn in it, the own clothes are not.
        see(1, &[JACKET]);
        see(1, &[JACKET]);
        assert_eq!(see(0, &[JACKET]), [News::Mission { on: false, stories: Some(3) }, News::Worn { outfits: 1, still_on: 0, of: 1 }]);
    }

    #[test]
    fn a_game_loaded_in_a_mission_has_no_before() {
        let mut watcher = Watcher::default();
        let look = |hash| Look { character: 1, pieces: vec![Piece { hash, class: 1, beside: [0; 3] }], ..Look::default() };
        assert_eq!(watcher.see(Some(true), None, None), [News::Mission { on: true, stories: None }]);
        watcher.see(Some(true), None, Some(look(1)));
        watcher.see(Some(true), None, Some(look(1)));
        assert_eq!(watcher.see(Some(false), None, None), [News::Mission { on: false, stories: None }, News::Worn { outfits: 0, still_on: 0, of: 0 }]);
        // Not readable is no end.
        assert!(watcher.see(None, None, None).is_empty());
    }

    #[test]
    fn a_menu_that_opens_is_seen() {
        let made = Made::whole();
        let before = made.title().unwrap().menus().unwrap();
        assert_eq!(before, BTreeMap::from([(0x70, 1), (0x71, 4)]));
        made.put(0x54_203a, &[3]);
        let now = made.title().unwrap().menus().unwrap();
        assert_eq!(turned(&before, &now), [(0x70, Some(1), 3)]);
        assert!(turned(&now, &now).is_empty());
        made.put(0x54_0028, &9999u16.to_le_bytes());
        assert_eq!(made.title().unwrap().menus(), None);
    }

    #[test]
    fn the_gear_is_counted_by_kind() {
        let list = candidates("vest 11111181\r\nvest 22222201\n# no\n\ngloves 99\nvest zz\nvest 0\n");
        assert_eq!(list.len(), 3);
        let made = Made::whole();
        let title = made.title().unwrap();
        let all = census(&list, |hash| title.mark(0, hash));
        assert_eq!((all["vest"], all["gloves"]), ([2, 2, 1, 1, 1], [1, 0, 0, 0, 0]));
    }
}
