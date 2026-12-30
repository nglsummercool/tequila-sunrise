//! How full the engine's own rooms for the scene of rays get: read where the scene's structures of instances are built, once a scene, never written.
//! The engine asks before each thing it takes whether there is room, and leaves the thing out of the scene if not (384 things that move at the level
//! high and below, 1,024 at ultra). Nobody says so; this line does. (Read a little early or late a number can be too small, never too large.)
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use crate::title::get;

/// The level the scene was laid out for (`bvh_quality`), and whether its rooms are the larger ones.
const LEVEL: usize = 0x6AD_E5BC;
const LARGE: usize = 0x842_07D8;
/// The scene's object, and in it what the level decides besides the rooms: whether some things are kept from moving (1 at high; nobody writes it at
/// ultra, so it is 0 only if the engine began with ultra), and how far "near" reaches in metres (48 at high, 64 at ultra).
const SCENE: usize = 0x852_7DC8;
const KEPT_STILL: usize = 0x140 + 0x160;
const NEAR: usize = 0x140 + 0x164;
/// What, how many this frame, how many there may be (0: by [`LARGE`], 384 or 1,024).
const ROOMS: [(&str, usize, usize); 7] = [
    ("things that move", 0x840_D8EC, 0),
    ("their structures", 0x840_DC50, 0),
    ("their corners", 0x840_D90C, 0x842_07DC),
    ("corners of strands", 0x840_D8F0, 0x842_07E8),
    ("numbers of strands", 0x840_D8F4, 0x842_07EC),
    ("meshes that move", 0x840_C804, 0x840_C800),
    ("records of hits", 0x840_644C, 0x840_6448),
];

pub(super) struct Rooms {
    most: [AtomicU32; ROOMS.len()],
    full: [AtomicU64; ROOMS.len()],
    of: [AtomicU32; ROOMS.len()],
    looked: AtomicU64,
    level: AtomicU32,
    still: AtomicU32,
    near: AtomicU32,
}

pub(super) static ROOMS_OF_RAYS: Rooms = Rooms {
    most: [const { AtomicU32::new(0) }; ROOMS.len()],
    full: [const { AtomicU64::new(0) }; ROOMS.len()],
    of: [const { AtomicU32::new(0) }; ROOMS.len()],
    looked: AtomicU64::new(0),
    level: AtomicU32::new(0),
    still: AtomicU32::new(0),
    near: AtomicU32::new(0),
};

impl Rooms {
    /// # Safety
    /// `base` is where the engine's program lies.
    pub(super) unsafe fn look(&self, base: usize) {
        // SAFETY: the caller's; plain variables of the engine's, only read.
        let (level, by_flag) = unsafe { (get::<u32>(base + LEVEL), if get::<u8>(base + LARGE) != 0 { 1024 } else { 384 }) };
        self.level.store(level, Relaxed);
        self.looked.fetch_add(1, Relaxed);
        // SAFETY: as above; the object is made once and stays.
        unsafe {
            let scene: usize = get(base + SCENE);
            if scene != 0 {
                self.still.store(get::<u8>(scene + KEPT_STILL).into(), Relaxed);
                self.near.store(get::<f32>(scene + NEAR).to_bits(), Relaxed);
            }
        }
        for (i, &(_, now, of)) in ROOMS.iter().enumerate() {
            // SAFETY: as above.
            let (now, of) = unsafe { (get::<u32>(base + now), if of == 0 { by_flag } else { get::<u32>(base + of) }) };
            self.of[i].store(of, Relaxed);
            self.most[i].fetch_max(now, Relaxed);
            if of != 0 && now >= of {
                self.full[i].fetch_add(1, Relaxed);
            }
        }
    }

    pub(super) fn line(&self) -> String {
        let mut text = format!("the scene of rays: level {} of 3 (kept still: {}, near: {} m), looked at {} times; at the most",
            self.level.load(Relaxed), self.still.load(Relaxed), f32::from_bits(self.near.load(Relaxed)), self.looked.load(Relaxed));
        for (i, (what, ..)) in ROOMS.iter().enumerate() {
            let (most, of, full) = (self.most[i].load(Relaxed), self.of[i].load(Relaxed), self.full[i].load(Relaxed));
            text.push_str(&format!("{} {most} of {of} {what}", if i == 0 { "" } else { "," }));
            if full != 0 {
                text.push_str(&format!(" (FULL {full} times: things were left out)"));
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put<T>(at: usize, value: T) {
        // SAFETY: memory of the test's own.
        unsafe { (at as *mut T).write_unaligned(value) };
    }

    #[test]
    fn a_full_room_is_said_and_the_most_stays() {
        // (Noughts the system only backs where something is written.)
        let memory = vec![0u8; 0x852_8000];
        let base = memory.as_ptr() as usize;
        let rooms = Rooms {
            most: [const { AtomicU32::new(0) }; ROOMS.len()],
            full: [const { AtomicU64::new(0) }; ROOMS.len()],
            of: [const { AtomicU32::new(0) }; ROOMS.len()],
            looked: AtomicU64::new(0),
            level: AtomicU32::new(0),
            still: AtomicU32::new(0),
            near: AtomicU32::new(0),
        };
        put(base + LEVEL, 2u32);
        put(base + 0x842_07DC, 0x30_0000u32);
        // SAFETY: as large as the last variable needs.
        unsafe {
            for moving in [70u32, 384, 12] {
                put(base + 0x840_D8EC, moving);
                rooms.look(base);
            }
        }
        let line = rooms.line();
        assert!(line.contains("level 2 of 3 (kept still: 0, near: 0 m), looked at 3 times"), "{line}");
        assert!(line.contains("at the most 384 of 384 things that move (FULL 1 times"), "{line}");
        assert!(line.contains(" 0 of 3145728 their corners,"), "{line}");
        // Ultra: the same number is no longer full.
        put(base + LARGE, 1u8);
        put(base + 0x840_D8EC, 500u32);
        // SAFETY: as above.
        unsafe { rooms.look(base) };
        assert!(rooms.line().contains("500 of 1024 things that move (FULL 1 times"), "{}", rooms.line());
    }

    /// The engine's own two functions run here (they only store): what each level gets, against what was read in the listing.
    #[test]
    #[ignore = "needs the game's program (TEQUILA_TEST_PROGRAM)"]
    fn what_each_level_lays_out() {
        let base = crate::engine::program_tests::lay_out().base;
        // The object of the scene, with the table at +0x140.
        let scene = Box::into_raw(vec![0u8; 0x1000].into_boxed_slice()) as *mut u8 as usize;
        put(base + 0x852_7DC8, scene);
        // SAFETY: a program laid out for the test; the functions store numbers and call nothing outside it.
        let (sizes, table): (unsafe extern "system" fn(u32), unsafe extern "system" fn(u32)) =
            unsafe { (std::mem::transmute(base + 0x325_E740), std::mem::transmute(base + 0x5C1_37B0)) };
        let mut tables = Vec::new();
        for level in 0..4u32 {
            // (As the object is made: noughts.)
            // SAFETY: the test's own memory.
            unsafe { std::ptr::write_bytes(scene as *mut u8, 0, 0x1000) };
            // SAFETY: as above.
            unsafe {
                if level != 1 && level != 2 {
                    sizes(level);
                }
                table(level);
                if level == 3 {
                    assert_eq!(get::<u8>(base + LARGE), 1);
                    assert_eq!([0x842_07DCusize, 0x842_07E8, 0x842_07EC].map(|at| get::<u32>(base + at)), [0x60_0000, 0x10_0000, 0x10_0000]);
                    assert_eq!(get::<u64>(base + 0x842_07E0), 700 << 20);
                }
            }
            // SAFETY: the test's own memory, kept for good.
            tables.push((0..0x168).map(|i| unsafe { get::<u8>(scene + 0x140 + i) }).collect::<Vec<u8>>());
        }
        // From high to ultra while it runs: what high kept still stays so. The level only counts whole from a start.
        // SAFETY: as above.
        unsafe {
            table(2);
            table(3);
            assert_eq!((get::<u8>(scene + KEPT_STILL), get::<f32>(scene + NEAR)), (1, 64.0));
        }
        let differ: Vec<usize> = (0..0x168).filter(|&i| tables[2][i] != tables[3][i]).collect();
        // The level itself, one switch, and one distance: 48 against 64.
        assert_eq!(differ.iter().map(|i| i & !3).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>(), [0x128, 0x160, 0x164], "{differ:x?}");
        let float = |level: usize, at: usize| f32::from_le_bytes(tables[level][at..at + 4].try_into().unwrap());
        assert_eq!((float(2, 0x164), float(3, 0x164)), (48.0, 64.0));
        assert_eq!((tables[2][0x160], tables[3][0x160]), (1, 0));
        assert_eq!((float(2, 0x40), float(3, 0x40), float(2, 0xE4), float(3, 0xE4)), (600.0, 600.0, 250.0, 250.0));
    }
}
