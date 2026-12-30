//! The title's ray-traced reflections with a ray for every pixel at every quality (tequila-sunrise; `LARP_FULL_REFLECTIONS=on`).
//!
//! Below its highest quality the title traces the reflections of solid things, of glass and of water on half the grid each way: one ray for four
//! pixels. Its quality table says so by three words a level. The highest level has noughts there, and the lower ones get them here. No other cost of
//! the highest level comes with it. Found by Beer, by way of larp-more-better and @freyandere (VODKA #5090), GPL-3.0-or-later.
//!
//! Two things go with a full grid: the title's large filters have to stay on ([`super::ultra`] sees to it: the small ones are for half a grid), and
//! the water's filter runs with the title's list for half the grid, a quarter of the groups it needs. [`water`] says where the right one lies.
//! (Nerr, larp-nerr f73e22b, by way of aqu1nex, VODKA #533.)

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// The quality table, its levels, and in each the three words: solid things, glass, water.
const TABLE: usize = 0x06B4_D760;
const LEVEL: usize = 0x100;
const GRID: usize = 0x20;
const HALF: [u8; 12] = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
const FULL: [u8; 12] = [0; 12];

static ON: AtomicBool = AtomicBool::new(false);

/// Every level traces on the full grid.
#[inline]
pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}

/// `LARP_FULL_REFLECTIONS_SMALL=1`: the title's small filters with a full grid, as in mk0 (run 51: reflections in the river went with the screen).
pub(crate) fn small_filters() -> bool {
    static SMALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SMALL.get_or_init(|| wanted(std::env::var("LARP_FULL_REFLECTIONS_SMALL").ok().as_deref()))
}

fn wanted(said: Option<&str>) -> bool {
    said.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// Where to write [`FULL`]: in every level below the highest. `None`: the table is not the one we know.
fn places(table: &[u8]) -> Option<[usize; 3]> {
    let is = |level: usize, grid: &[u8]| table.get(level * LEVEL + GRID..level * LEVEL + GRID + grid.len()) == Some(grid);
    ((0..3).all(|level| is(level, &HALF)) && is(3, &FULL)).then(|| [0, 1, 2].map(|level| level * LEVEL + GRID))
}

/// Changes the title's table if it is asked for.
///
/// # Safety
/// The program of this build is mapped at `base`, for good, and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    if !wanted(std::env::var("LARP_FULL_REFLECTIONS").ok().as_deref()) {
        return;
    }
    // SAFETY: the table is in the program, by contract, and nobody writes it now.
    let table = unsafe { std::slice::from_raw_parts((base + TABLE) as *const u8, 4 * LEVEL) };
    let Some(all) = places(table) else {
        tracing::warn!("full reflections: the title's quality table is not the one we know; it stays as it is");
        return;
    };
    for (done, at) in all.iter().enumerate() {
        // SAFETY: as above; the bytes are compared.
        if let Err(why) = unsafe { larp_loader::patch(base + TABLE + at, &HALF, &FULL) } {
            tracing::warn!("full reflections: not at every quality: {why}");
            for at in &all[..done] {
                // SAFETY: as above.
                _ = unsafe { larp_loader::patch(base + TABLE + at, &FULL, &HALF) };
            }
            return;
        }
    }
    ON.store(true, Relaxed);
    tracing::info!("full reflections: a ray for every pixel at every quality");
}

/// The water's filter (`CS_TemporalResolve2_Water`), and where it has the rays' light and what it writes: the table's entries.
pub(crate) const WATER: u64 = 0x9A33_A94E_2820_9A2F;
pub(crate) const TRACED: u32 = 13;
pub(crate) const WRITTEN: u32 = 16;
/// The small one the title takes instead without its large ones ([`super::ultra`]). (Found by what run 51 drew with; it was thought to be cdaa46da.)
pub(crate) const WATER_FULL: u64 = 0x441C_0B39_40DD_FA2D;
/// So many bytes in front of the list for half the grid lies the one for the full grid.
const APART: u64 = 64;

/// Where the water's filter finds how many groups it needs. `address`: of the list the title names, `offset` bytes into its buffer; `traced` and
/// `written`: the sizes of what the filter reads and writes; `most`: groups it can run with. `None`: the title's own is right.
pub(crate) fn water(address: u64, offset: u32, traced: (u64, u32), written: (u64, u32), most: u32) -> Option<u64> {
    let tiles = written.0.div_ceil(16) * u64::from(written.1.div_ceil(16));
    let fits = tiles * 4 <= u64::from(most);
    let full = traced == written && traced.0 != 0 && traced.1 != 0;
    let at = (full && fits && offset.is_multiple_of(4) && u64::from(offset) >= APART).then(|| address - APART);
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let now = 1 + (traced.0 << 48 ^ u64::from(traced.1) << 32 ^ written.0 << 16 ^ u64::from(written.1)) + u64::from(at.is_some());
    if SEEN.swap(now, Relaxed) != now {
        tracing::info!("water reflections: traced {traced:?}, written {written:?}: the filter runs over {}", if at.is_some() { "the full grid" } else { "the title's own list" });
    }
    at
}

/// The title runs [`WATER_FULL`] with the list `offset` bytes into its buffer: said once.
pub(crate) fn runs_full(offset: u32) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::warn!("water reflections: the title's small filter runs, its list {offset} bytes into the buffer; on a full grid it knows one ray of four");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_grids_of_the_table_we_know_change() {
        let mut table = [0xA5u8; 4 * LEVEL];
        assert_eq!(places(&table), None);
        for level in 0..4 {
            table[level * LEVEL + GRID..][..12].copy_from_slice(if level < 3 { &HALF } else { &FULL });
        }
        assert_eq!(places(&table), Some([0x20, 0x120, 0x220]));
        assert_eq!(places(&table[..3 * LEVEL]), None);
        table[LEVEL + GRID] = 0;
        assert_eq!(places(&table), None);
        assert!(wanted(Some(" On ")) && !wanted(Some("off")) && !wanted(None));
    }

    #[test]
    fn the_filter_gets_the_full_list_only_for_a_full_grid() {
        let (full, half) = ((1968, 1104), (984, 552));
        assert_eq!(water(4160, 64, full, full, 65535), Some(4096));
        assert_eq!(water(4160, 64, half, full, 65535), None);
        assert_eq!(water(4096, 0, full, full, 65535), None, "nothing lies in front of it");
        assert_eq!(water(4160, 66, full, full, 65535), None);
        assert_eq!(water(4160, 64, (0, 0), (0, 0), 65535), None);
        // (3840 by 2160 is more than one dispatch has.)
        assert_eq!(water(4160, 64, (3840, 2160), (3840, 2160), 65535), None);
    }
}
