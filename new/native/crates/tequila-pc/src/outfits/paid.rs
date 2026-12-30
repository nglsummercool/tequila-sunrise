//! What is bought with real money or comes with an edition or a membership: the list leaves it out altogether, that is not ours to open.
//!
//! The title tells it in two ways: a tag of the thing (it takes such a thing away again when it is not paid for), and its table of purchases with the
//! awards they bring. Both are only read, each table compared with the title's own code for it first. As long as they cannot be read, nobody can say what
//! is paid for, and then nothing is offered at all. (Found while the title's own wardrobe was read.)
use std::collections::{HashMap, HashSet};

/// The title's list of things, of awards, and what is bought.
const THINGS: usize = 0xabb_75a0;
const AWARDS: usize = 0xabb_81f8;
const BOUGHT: usize = 0x92e_0448;
/// Tags of a thing that goes with a payment: the one it is taken back by, then "unlock_gtaplus", "gtaplus", "entitlement_award", "entitlement".
const TAGS: [u32; 5] = [0xa9c5_4c97, 0x01ba_d7d5, 0x24fb_bfb7, 0x673b_6580, 0x31f2_a56b];
/// Most rows one of the tables is believed to have (its own count has 16 bits).
const MOST: usize = 4096;

/// The title's own code for what is read.
const CODE: [(usize, &str); 17] = [
    // The title's list of things, and a thing's tags.
    (0x20a_075a, "48 8B 0D 3F 6E B1 08 E8 1A E6 A7 FE 48 85 C0 74 29 48 8B 48 08 48 89 0E 8B 48 10"),
    (0x3e9_f2a7, "89 CA 48 8B 0D F0 82 D1 06 E8 CB FA C7 FC 48 85 C0 74 E5 0F B7 48 38 48 85 C9 74 DC 48 8B 50 30 48 FF C9 45 31 C0 42 39 34 C2 0F 94 C0 74 CB 4D 8D 48 01"),
    // The tag of what is taken out of the pockets again when it is not bought ("entitlement_award" is the reason given).
    (0x27c_6bf6, "48 8B 50 30 45 31 C0 42 81 3C C2 97 4C C5 A9"),
    (0x27c_70b9, "C7 84 24 58 02 00 00 80 65 3B 67"),
    // What is bought and the awards it brings.
    (0x1c3_98a0, "48 83 EC 28 48 8B 0D 9D 6B 6A 07 80 79 62 00"),
    (0x2f2_05f0, "48 8B 01 4C 8B 49 08 48 89 C1 E9 01 00 00 00"),
    (0x2f2_0610, "44 0F B7 51 78 4D 85 D2 0F 84 27 01 00 00 4C 8B 59 70 4C 89 D6 4C 89 D8 48 89 F7 48 D1 EF 48 8D 1C 7F 49 89 FE 49 F7 D6 48 8D 5C D8 18 49 01 F6 39 53"),
    (0x2f2_066c, "8B 50 0C 48 85 D2 0F 84 CD 00 00 00 48 8B 78 10 48 C1 E2 02 48 8D 5C 24 44 48 8D 74 24 28 45 31 E4 4C 8D 34 52"),
    (0x2f2_06ba, "42 8B 04 27"),
    // The awards: things, unlocks, pools.
    (0x31_2600, "48 85 C9 74 4C 44 0F B7 41 20 4D 85 C0 74 42 48 8B 49 18 4D 89 C2 4D 89 C1 48 89 C8 49 D1 E9 4D 6B D9 70 42 39 14 18 73 0B 49 F7 D1 4A 8D 44 18 70 4D 01 D1 4D 89 CA 4D 85 C9 7F E0 4D 6B C0 70 4C 01 C1 48 39 C8 74 09 39 10 75 05 48 83 C0 08 C3 31 C0 C3"),
    (0x3e9_edcf, "48 8B 0D 22 94 D1 06 4C 89 C6 E8 22 38 47 FC 48 85 C0 0F 94 C1 85 FF 0F 98 C2 08 CA 75 2F 0F B7 48 20 39 F9 76 27 48 8B 40 18 89 F9 48 8D 0C 49 48 C1 E1 04 8B 14 08 89 16 C5"),
    (0x20a_08ce, "48 8B 0D 23 79 B1 08 89 DA E8 24 1D 27 FE 48 89 C1 31 C0 85 FF 0F 88 B2 00 00 00 48 85 C9 0F 84 A9 00 00 00 0F B7 41 30 39 F8 0F 86 B5 00 00 00 48 8B 41 28 89 F9 31 D2 4D 89 F8 48 8D 0C 49 48 8D 3C C8 8B 07 89 06 0F B7 4F 10"),
    (0x20a_096b, "4C 8B 57 08"),
    (0x20a_0973, "45 8B 5C 0A FC"),
    (0x20a_0988, "48 83 C1 0C"),
    (0x1ce_b8fe, "48 8B 0D F3 C8 EC 08 E8 F6 6C 62 FE 48 89 C7 48 85 C0 74 51 0F B7 57 60"),
    (0x1ce_b92f, "48 8B 47 58 48 8B 0E 89 DA 4D 89 F0 8B 04 98"),
];

fn u32_at(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]])
}

fn u16_at(row: &[u8], at: usize) -> usize {
    u16::from_le_bytes([row[at], row[at + 1]]).into()
}

fn place_at(row: &[u8], at: usize) -> usize {
    (u64::from(u32_at(row, at)) | u64::from(u32_at(row, at + 4)) << 32) as usize
}

pub(super) struct Shop<'a, R> {
    base: usize,
    read: &'a R,
}

impl<'a, R: Fn(usize, &mut [u8]) -> bool> Shop<'a, R> {
    /// Nothing: this is not the title as it is known.
    pub(super) fn known(base: usize, read: &'a R) -> Option<Shop<'a, R>> {
        let shop = Shop { base, read };
        let same = |(at, code): &(usize, &str)| {
            let code: Vec<u8> = code.split(' ').map_while(|b| u8::from_str_radix(b, 16).ok()).collect();
            shop.rows(base + at, code.len(), 1).is_some_and(|there| there == code)
        };
        CODE.iter().all(same).then_some(shop)
    }

    /// `count` rows of `size` bytes, all of them or nothing.
    fn rows(&self, at: usize, count: usize, size: usize) -> Option<Vec<u8>> {
        let mut rows = vec![0; count * size];
        (count == 0 || (at >= 0x1_0000 && at >> 47 == 0 && (self.read)(at, &mut rows))).then_some(rows)
    }

    /// A table's rows: what `holder` points to has its place at `first` and its length (16 bits) at `count`. An empty one is not there yet; and the title
    /// searches each by halves, so one that is not in order is not what it was taken for.
    fn table(&self, holder: usize, first: usize, count: usize, size: usize) -> Option<Vec<u8>> {
        let holder = place_at(&self.rows(self.base + holder, 1, 8)?, 0);
        let at = place_at(&self.rows(holder.checked_add(first)?, 1, 8)?, 0);
        let n = u16_at(&self.rows(holder.checked_add(count)?, 1, 2)?, 0);
        let rows = self.rows(at, Some(n).filter(|n| *n > 0)?, size)?;
        rows.chunks_exact(size).map(|r| u32_at(r, 0)).is_sorted_by(|a, b| a < b).then_some(rows)
    }

    /// Everything that is paid for, and how many things the title has. Nothing: some of it could not be read, so nobody can tell.
    pub(super) fn paid(&self) -> Option<(HashSet<u32>, usize)> {
        let things = self.table(THINGS, 0x58, 0x60, 0x68)?;
        // (Tags that cannot be read count as those of something paid.)
        let tagged = |r: &&[u8]| self.rows(place_at(r, 0x38), u16_at(r, 0x40), 8).is_none_or(|t| t.chunks_exact(8).any(|tag| TAGS.contains(&u32_at(tag, 0))));
        let mut all: HashSet<u32> = things.chunks_exact(0x68).filter(tagged).map(|r| u32_at(r, 0)).collect();
        let awards = self.table(AWARDS, 0x18, 0x20, 0x70)?;
        let awards: HashMap<u32, &[u8]> = awards.chunks_exact(0x70).map(|r| (u32_at(r, 0), r)).collect();
        let mut next: Vec<u32> = Vec::new();
        for row in self.table(BOUGHT, 0x70, 0x78, 0x18)?.chunks_exact(0x18) {
            let brings = self.rows(place_at(row, 0x10), usize::try_from(u32_at(row, 0xc)).ok().filter(|n| *n <= MOST)?, 12)?;
            next.extend(brings.chunks_exact(12).map(|b| u32_at(b, 0)));
        }
        // (What a purchase brings that no award is known for: nobody can tell what is in it.)
        if let Some(gap) = next.iter().find(|award| !awards.contains_key(award)) {
            static TOLD: std::sync::Once = std::sync::Once::new();
            TOLD.call_once(|| tracing::warn!("outfits: a purchase brings {gap:08x}, which is none of the {} awards: what is paid for cannot be told", awards.len()));
            return None;
        }
        let mut seen = HashSet::new();
        while let Some(hash) = next.pop() {
            // (An award may bring another award.)
            let Some(award) = Some(hash).filter(|h| seen.insert(*h)).and_then(|h| awards.get(&h)) else { continue };
            next.extend(self.rows(place_at(award, 0x20), u16_at(award, 0x28), 0x30)?.chunks_exact(0x30).map(|r| u32_at(r, 0)));
            next.extend(self.rows(place_at(award, 0x60), u16_at(award, 0x68), 4)?.chunks_exact(4).map(|r| u32_at(r, 0)));
            for unlocks in self.rows(place_at(award, 0x30), u16_at(award, 0x38), 0x18)?.chunks_exact(0x18) {
                next.extend(self.rows(place_at(unlocks, 8), u16_at(unlocks, 0x10), 12)?.chunks_exact(12).map(|r| u32_at(r, 0)));
            }
        }
        all.extend(seen);
        Some((all, things.len() / 0x68))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const BASE: usize = 0x1_4000_0000;
    const JACKET: u32 = 0x100;
    const TAGGED: u32 = 0x200;
    const BOUGHT_ONE: u32 = 0x300;
    const IN_A_POOL: u32 = 0x400;
    const BY_UNLOCK: u32 = 0x500;
    const SUIT: u32 = 0x700;

    /// A made-up title: bytes by their address.
    struct Made(RefCell<HashMap<usize, u8>>);

    impl Made {
        fn put(&self, at: usize, bytes: &[u8]) {
            self.0.borrow_mut().extend(bytes.iter().enumerate().map(|(i, b)| (at + i, *b)));
        }

        fn n(&self, at: usize, n: u32) {
            self.put(at, &n.to_le_bytes());
        }

        /// A list: its place at `at`, its length behind it.
        fn list(&self, at: usize, to: usize, count: u32) {
            self.put(at, &to.to_le_bytes());
            self.n(at + 8, count);
        }

        fn whole() -> Made {
            let made = Made(RefCell::default());
            for (at, code) in CODE {
                made.put(BASE + at, &code.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect::<Vec<_>>());
            }
            // The things; one has the tag of what is taken back, behind another tag.
            made.put(BASE + THINGS, &0x10_0000_usize.to_le_bytes());
            made.list(0x10_0058, 0x11_0000, 6);
            for (i, hash) in [JACKET, TAGGED, BOUGHT_ONE, IN_A_POOL, BY_UNLOCK, SUIT].into_iter().enumerate() {
                let row = 0x11_0000 + 0x68 * i;
                made.put(row, &[0; 0x68]);
                made.n(row, hash);
                made.list(row + 0x38, 0x12_0000 + 0x100 * i, 2);
                made.put(0x12_0000 + 0x100 * i, &[1; 16]);
            }
            made.n(0x12_0100 + 8, TAGS[0]);
            // The awards: 10 brings a thing and award 20, 20 brings a pool and an unlock, 30 is the story's.
            made.put(BASE + AWARDS, &0x20_0000_usize.to_le_bytes());
            made.list(0x20_0018, 0x21_0000, 3);
            for (i, id) in [10, 20, 30].into_iter().enumerate() {
                made.put(0x21_0000 + 0x70 * i, &[0; 0x70]);
                made.n(0x21_0000 + 0x70 * i, id);
            }
            made.put(0x22_0000, &[0; 0x90]);
            made.list(0x21_0020, 0x22_0000, 2);
            made.n(0x22_0000, BOUGHT_ONE);
            made.n(0x22_0030, 20);
            made.list(0x21_0070 + 0x60, 0x22_1000, 1);
            made.n(0x22_1000, IN_A_POOL);
            made.list(0x21_0070 + 0x30, 0x22_2000, 1);
            made.put(0x22_2000, &[0; 0x18]);
            made.list(0x22_2008, 0x22_3000, 1);
            made.put(0x22_3000, &[0; 12]);
            made.n(0x22_3000, BY_UNLOCK);
            made.list(0x21_00e0 + 0x20, 0x22_0060, 1);
            made.n(0x22_0060, SUIT);
            // What is bought: one purchase that brings award 10.
            made.put(BASE + BOUGHT, &0x30_0000_usize.to_le_bytes());
            made.list(0x30_0070, 0x31_0000, 1);
            made.put(0x31_0000, &[0; 0x18]);
            made.n(0x31_0000, 77);
            made.n(0x31_000c, 1);
            made.put(0x31_0010, &0x32_0000_usize.to_le_bytes());
            made.put(0x32_0000, &[0; 12]);
            made.n(0x32_0000, 10);
            made
        }

        fn paid(&self) -> Option<Vec<u32>> {
            let read = |at: usize, out: &mut [u8]| {
                let all = self.0.borrow();
                out.iter_mut().enumerate().all(|(i, b)| all.get(&(at + i)).map(|v| *b = *v).is_some())
            };
            let (all, things) = Shop::known(BASE, &read)?.paid()?;
            assert_eq!(things, 6);
            let mut all: Vec<u32> = all.into_iter().filter(|h| *h >= JACKET).collect();
            all.sort_unstable();
            Some(all)
        }
    }

    #[test]
    fn what_is_bought_is_known_and_the_storys_own_is_not_among_it() {
        assert_eq!(Made::whole().paid().unwrap(), [TAGGED, BOUGHT_ONE, IN_A_POOL, BY_UNLOCK]);
        // Any of the tags will do; and tags that are not there count as one.
        for tag in TAGS {
            let made = Made::whole();
            made.n(0x12_0000, tag);
            assert!(made.paid().unwrap().contains(&JACKET), "{tag:x}");
        }
        let made = Made::whole();
        made.put(0x11_0038, &0xdead_0000_usize.to_le_bytes());
        assert!(made.paid().unwrap().contains(&JACKET));
    }

    #[test]
    fn what_cannot_be_read_is_no_answer() {
        let breaks: [&dyn Fn(&Made); 9] = [
            // (A purchase that brings an award nobody has.)
            &|m| m.n(0x32_0000, 11),
            &|m| m.put(BASE + BOUGHT, &[0; 8]),
            &|m| m.n(0x30_0078, 0),
            &|m| m.n(0x31_000c, 5000),
            &|m| m.put(0x31_0010, &0xdead_0000_usize.to_le_bytes()),
            &|m| m.put(0x21_0020, &0xdead_0000_usize.to_le_bytes()),
            &|m| m.put(0x22_2008, &0xdead_0000_usize.to_le_bytes()),
            // (Not in order: it is another table.)
            &|m| m.n(0x11_0000, 0x7fff_ffff),
            &|m| m.put(BASE + CODE[0].0, &[0]),
        ];
        for (i, harm) in breaks.into_iter().enumerate() {
            let made = Made::whole();
            harm(&made);
            assert!(made.paid().is_none(), "{i}");
        }
    }
}
