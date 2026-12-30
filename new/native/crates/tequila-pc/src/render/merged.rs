//! `LARP_X_GROUPS_MERGED=1` (tequila-sunrise; unset or `0`: off): four or eight of the title's small groups of threads run as one of the card's.
//!
//! The card starts some two groups in a nanosecond, whatever they do: a pass over the picture in groups of 8x8 has 57,600 of them at 2560x1440, and its
//! start alone takes 28 us. In groups four times as large it is 7. The folder has such a form of some programs (`<hash>.compute-merged.dxil`): the same
//! code, with the number of the group and of the thread worked out of the larger group's, waves that hold the same threads as before, and memory of
//! its own in the group for each of the title's.
//!
//! The usual form stays, and runs wherever the numbers of groups do not divide, where the card reads them, where another form is asked for, and until
//! this one is compiled. Everything but the dispatch itself goes on by the title's numbers.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::super::pack::MERGED;

/// The programs, rising, and how many of the title's groups one of theirs does across and down. The files are made for these numbers.
const ALL: &[(u64, [u32; 2])] = &[
    (0x2918_22a2_79c0_7067, [2, 2]),
    (0x348e_1e8c_414c_7eca, [2, 2]),
    (0x34d8_8edf_583f_3778, [2, 2]),
    (0x4e65_e428_0be4_7b4b, [2, 2]),
    (0x4fcf_2601_5f70_eecf, [8, 1]),
    (0x66d8_f8f6_a74f_eddb, [8, 1]),
    (0x6802_9c67_dca0_1425, [2, 2]),
    (0x7c90_a988_1676_50a1, [4, 1]),
    (0x7f28_08ba_4a8c_e8ad, [8, 1]),
    (0x914e_8614_1fa3_b37f, [2, 2]),
    (0x9809_b8d9_65b0_4935, [2, 2]),
    (0x9e09_6a11_11c6_faaa, [2, 2]),
    (0xa1e5_63ed_5a21_7ebb, [2, 4]),
    (0xa25e_d0e3_d4d5_21ba, [2, 2]),
    (0xa521_527a_eacc_fb0e, [2, 2]),
    (0xa7ee_ed06_46be_1ab7, [4, 1]),
    (0xb2ef_a9e5_3e9a_a087, [8, 1]),
    (0xba4e_20a2_fd34_8338, [8, 1]),
    (0xbdf4_38d5_731d_36cc, [2, 2]),
    (0xbfad_8c67_43ac_5977, [2, 2]),
    (0xcb6a_dcc6_da26_13ff, [8, 1]),
    (0xda2f_dff4_709c_3189, [8, 1]),
    (0xe10b_afd8_8a74_67ad, [2, 2]),
    (0xe306_0eb5_95e4_972e, [4, 1]),
    (0xf64b_ac83_df2e_a939, [4, 1]),
    (0xf802_d53d_2688_5280, [2, 1]),
    (0xfd46_5200_3220_8bed, [2, 1]),
    (0xffdb_4344_5541_c981, [8, 1]),
];

/// Some are there, and it is not the old way's turn (self-test `groups`).
#[inline]
pub(super) fn on() -> bool {
    there() && !super::super::sides::before("groups")
}

/// Asked for, and the folder has some.
pub(in crate::render) fn there() -> bool {
    !wanted().is_empty()
}

fn asked() -> bool {
    std::env::var("LARP_X_GROUPS_MERGED").is_ok_and(|v| v.trim() == "1")
}

/// The pipelines it takes, by hash and form: of the programs whose file is there and that the tuner leaves alone.
pub(in crate::render) fn wanted() -> &'static [(u64, u8)] {
    static THERE: OnceLock<Vec<(u64, u8)>> = OnceLock::new();
    THERE.get_or_init(look)
}

fn look() -> Vec<(u64, u8)> {
    let folder = std::env::var_os("LARP_PC_RENDER_SWAP").filter(|f| asked() && !f.is_empty()).map(std::path::PathBuf::from);
    let Some(folder) = folder else { return Vec::new() };
    // (A program the tuner tries has its own forms judged against the usual one: that one has to stay as it is.)
    let tune = std::env::var("LARP_X_TUNE").is_ok_and(|v| v.trim() == "1");
    let files = if tune { std::fs::read_dir(folder.join("tune")).ok() } else { None };
    let tries: Vec<String> = files.into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().to_ascii_lowercase()).collect();
    let there = |hash: u64| folder.join(format!("{hash:016x}.compute-merged.dxil")).is_file() && !tries.iter().any(|name| name.starts_with(&format!("{hash:016x}.")));
    let all: Vec<_> = ALL.iter().filter(|(hash, _)| there(*hash)).map(|&(hash, _)| (hash, MERGED)).collect();
    tracing::info!("PC renderer: LARP_X_GROUPS_MERGED=1: {} of {} programs have a form with larger groups in the folder", all.len(), ALL.len());
    all
}

/// How many of the title's groups one of the program's larger ones does, where these numbers of groups divide by it.
#[inline]
pub(super) fn by(hash: u64, groups: [u32; 3]) -> Option<[u32; 2]> {
    let (_, by) = ALL[ALL.binary_search_by_key(&hash, |a| a.0).ok()?];
    divides(groups, by).then_some(by)
}

/// (More than a part's groups in a row are left out by D3D12, and with larger groups they would not be: those run as before.)
fn divides(groups: [u32; 3], by: [u32; 2]) -> bool {
    groups.iter().all(|&n| n != 0 && n <= super::PART) && groups[0] % by[0] == 0 && groups[1] % by[1] == 0
}

/// Dispatches that went in larger groups, and groups the card did not have to start.
static WENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

pub(super) fn went(groups: [u32; 3], [across, down]: [u32; 2]) {
    let all = groups.iter().map(|&n| u64::from(n)).product::<u64>();
    WENT[0].fetch_add(1, Relaxed);
    WENT[1].fetch_add(all - all / u64::from(across * down), Relaxed);
}

/// For the log.
pub(super) fn line() -> String {
    if !there() {
        return String::new();
    }
    let [went, saved] = WENT.each_ref().map(|n| n.load(Relaxed));
    format!("; {went} dispatches in larger groups, {saved} groups fewer to start")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_rise_and_do_a_few_groups_each() {
        assert!(ALL.is_sorted_by(|a, b| a.0 < b.0));
        assert!(ALL.iter().all(|(_, [x, y])| matches!(x * y, 2 | 4 | 8)));
    }

    #[test]
    fn only_numbers_that_divide_go_in_larger_groups() {
        assert!(divides([320, 180, 1], [2, 2]) && divides([57_600, 1, 1], [8, 1]) && divides([40, 23, 17], [4, 1]));
        assert!(!divides([240, 135, 1], [2, 2]) && !divides([57_601, 1, 1], [8, 1]) && !divides([0, 2, 1], [2, 2]) && !divides([65_536, 1, 1], [8, 1]));
    }

    /// The numbers of groups worked out for these at 2560x1440 (from the sizes of what they write): a row they do not divide by would never be used, and nothing would say so.
    #[test]
    fn the_titles_own_numbers_go_in_larger_groups() {
        for (hash, groups, larger) in [
            (0xffdb_4344_5541_c981, [57_600, 1, 1], [8, 1]),
            (0x348e_1e8c_414c_7eca, [320, 180, 1], [2, 2]),
            (0xa1e5_63ed_5a21_7ebb, [320, 360, 1], [2, 4]),
            (0xf802_d53d_2688_5280, [320, 180, 1], [2, 1]),
            (0x34d8_8edf_583f_3778, [82, 46, 8], [2, 2]),
            (0x6802_9c67_dca0_1425, [320, 180, 1], [2, 2]),
            (0xe10b_afd8_8a74_67ad, [54, 30, 17], [2, 2]),
            (0x914e_8614_1fa3_b37f, [54, 30, 17], [2, 2]),
        ] {
            assert_eq!(by(hash, groups), Some(larger), "{hash:016x}");
        }
        assert_eq!(by(0xa1e5_63ed_5a21_7ebb, [320, 270, 1]), None);
    }

    /// The loader takes every program of the folder `TEQUILA_TEST_FOLDER` in the place it is meant for (nothing of it goes to the card).
    #[test]
    #[ignore = "needs the pack of the game's programs and a folder"]
    fn every_program_of_a_folder_is_taken() {
        use super::super::super::{desc::Stage, pack::Pack};
        let of = |name: &str| std::path::PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} is not set")));
        let folder = of("TEQUILA_TEST_FOLDER");
        let pack = Pack::open(&of("TEQUILA_TEST_PACK")).unwrap().with_others(Some(folder.clone()));
        let mut taken = 0;
        for file in std::fs::read_dir(&folder).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.ends_with(".known.txt") {
                continue;
            }
            let [hash, form, "dxil"] = name.split('.').collect::<Vec<_>>()[..] else { panic!("{name}") };
            let hash = u64::from_str_radix(hash, 16).unwrap();
            let code = match form {
                "compute" => pack.program(hash, Stage::Compute).unwrap().code,
                "pixel" => pack.program(hash, Stage::Pixel).unwrap().code,
                "quad-mask-pixel" => pack.program(hash, Stage::Quad).unwrap().code,
                "pixel-packed" => pack.packed(hash, Stage::Pixel).unwrap(),
                "quad-mask-pixel-packed" => pack.packed(hash, Stage::Quad).unwrap(),
                "compute-merged" => {
                    assert!(ALL.iter().any(|(h, _)| *h == hash), "{name} has no line in the table");
                    pack.second(hash, Stage::Compute, MERGED).unwrap().unwrap().code
                }
                // (Asks for LARP_X_KNOWN=1 and LARP_PC_RENDER_SWAP, the same folder.)
                "compute-known" => {
                    assert!(super::super::known::wanted().iter().any(|(h, _)| *h == hash), "{name} is not asked for");
                    pack.second(hash, Stage::Compute, super::super::super::pack::KNOWN).unwrap().unwrap().code
                }
                _ => panic!("{name}"),
            };
            assert_eq!(code[..], std::fs::read(&path).unwrap()[..], "{name}");
            taken += 1;
        }
        println!("{taken} programs taken");
        assert!(taken > 0);
    }
}
