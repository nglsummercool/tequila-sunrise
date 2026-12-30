//! NVIDIA's frame recorder (`ngfx-capture`) in the process: one starts the game under it to save one frame that can be replayed without the
//! game (tequila-sunrise, after the classic version's `recorder_guard.rs`). Without its library in the process nothing here does more than ask for it once.
//!
//! It asks how many planes a format has with the version of its own headers (621). The runtime in `D3D12\` is 620 and refuses a caller newer than
//! itself; the recorder takes that for no planes, and saves no texture's contents. So it is made to name 620, at the four places it asks.
//!
//! And it knows one of the two ways to show the card memory of the process. `OpenExistingHeapFromAddress1`, which the renderer takes (some bytes at an
//! address), is "an incompatibility" to it, and it ends the process at the first buffer made there. `OpenExistingHeapFromAddress` it records, but that
//! opens a whole allocation of Windows'. So under the recorder each piece ([`crate::system::pieces`]) is an allocation of its own ([`own`]).
use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Device3, ID3D12Device13, ID3D12Heap};
use windows::Win32::System::Memory::{MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE, MEM_REPLACE_PLACEHOLDER, MEM_RESERVE, MEM_RESERVE_PLACEHOLDER, PAGE_READWRITE, VIRTUAL_ALLOCATION_TYPE, VIRTUAL_FREE_TYPE, VirtualAlloc2, VirtualFree};
use windows::core::Interface;

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, VirtualProtect, VirtualQuery};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// `mov dword [rsp + 0x20], 621` in the library of 2026.4.1, by where it lies.
const ASKS: [usize; 4] = [0x3b_9129, 0x3b_cdbe, 0x3e_6f49, 0x3e_a4c7];
const ASK: [u8; 8] = [0xc7, 0x44, 0x24, 0x20, 0x6d, 0x02, 0x00, 0x00];
/// The low byte of 620.
const AS: u8 = 0x6c;

fn library() -> usize {
    static BASE: OnceLock<usize> = OnceLock::new();
    // SAFETY: a name with an end; the library stays as long as the process does.
    *BASE.get_or_init(|| unsafe { GetModuleHandleA(c"ngfx-capture-interception.dll".as_ptr().cast()) } as usize)
}

/// Whether the recorder follows this process.
pub(crate) fn here() -> bool {
    library() != 0
}

/// Before the device is made, when nobody asks yet. How many of the four places name the runtime now: all or none.
pub(crate) fn before_the_device() -> usize {
    if !here() {
        return 0;
    }
    let done = name_the_runtime(library());
    if done == ASKS.len() {
        tracing::info!("NVIDIA's frame recorder follows this process; it asks about formats as runtime 620");
    } else {
        tracing::warn!("NVIDIA's frame recorder follows this process and is not the version known: its frames may have no textures");
    }
    done
}

/// How the addresses are reserved that pieces are put into: under the recorder so that each piece can take the place of a part of them.
pub(crate) fn reserve() -> VIRTUAL_ALLOCATION_TYPE {
    if here() { MEM_RESERVE | MEM_RESERVE_PLACEHOLDER } else { MEM_RESERVE }
}

/// Memory behind whole pages of 64 KiB of a range that was reserved by [`reserve`] under the recorder: an allocation of its own.
pub(crate) fn own(at: usize, bytes: usize) -> bool {
    let mut m = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: a question; then a part of a range of ours in which nothing is yet is parted from the rest, and memory takes its place.
    unsafe {
        if VirtualQuery(at as *const _, &mut m, size_of_val(&m)) == 0 || m.State == MEM_COMMIT || m.RegionSize < bytes {
            return false;
        }
        let whole = m.AllocationBase as usize == at && m.RegionSize == bytes;
        let part = VIRTUAL_FREE_TYPE(MEM_RELEASE.0 | MEM_PRESERVE_PLACEHOLDER.0);
        if !whole && VirtualFree(at as *mut c_void, bytes, part).is_err() {
            return false;
        }
        let kind = MEM_RESERVE | VIRTUAL_ALLOCATION_TYPE(MEM_COMMIT) | MEM_REPLACE_PLACEHOLDER;
        !VirtualAlloc2(None, Some(at as *const c_void), bytes, kind, PAGE_READWRITE.0, None).is_null()
    }
}

/// Opens memory of the process for the card: `bytes` at `at`, by whichever way there is. Under the recorder they have to be a whole allocation.
///
/// # Safety
/// Whole committed pages of 64 KiB, which stay as long as the heap does.
pub(crate) unsafe fn open(device: &ID3D12Device, at: usize, bytes: usize) -> windows::core::Result<ID3D12Heap> {
    // SAFETY: the caller's word.
    unsafe {
        if !here() {
            return device.cast::<ID3D12Device13>()?.OpenExistingHeapFromAddress1(at as *const c_void, bytes);
        }
        let heap: ID3D12Heap = device.cast::<ID3D12Device3>()?.OpenExistingHeapFromAddress(at as *const c_void)?;
        if heap.GetDesc().SizeInBytes == bytes as u64 { Ok(heap) } else { Err(E_INVALIDARG.into()) }
    }
}

fn name_the_runtime(base: usize) -> usize {
    if ASKS.iter().any(|rva| read(base + rva) != Some(ASK)) {
        return 0;
    }
    ASKS.iter().filter(|rva| write(base + **rva + 4, AS)).count()
}

fn read(at: usize) -> Option<[u8; 8]> {
    let mut m = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: a question; then bytes of a page that is there and, being the library's code or a test's own memory, can be read.
    unsafe {
        let there = VirtualQuery(at as *const _, &mut m, size_of_val(&m)) != 0 && m.State == MEM_COMMIT && at + 8 <= m.BaseAddress as usize + m.RegionSize;
        there.then(|| (at as *const [u8; 8]).read_unaligned())
    }
}

fn write(at: usize, value: u8) -> bool {
    let mut before = 0;
    // SAFETY: the byte was read as part of the code known; its page gets its protection back.
    unsafe {
        if VirtualProtect(at as *const _, 1, PAGE_EXECUTE_READWRITE, &mut before) == 0 {
            return false;
        }
        (at as *mut u8).write_volatile(value);
        VirtualProtect(at as *const _, 1, before, &mut before);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 1);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorder_names_the_runtime_at_all_four_places_or_none() {
        let mut code = vec![0u8; 0x3e_b000];
        ASKS.iter().for_each(|&rva| code[rva..rva + 8].copy_from_slice(&ASK));
        let mut other = code.clone();
        other[ASKS[2] + 4] = 0x70;
        let kept = other.clone();
        assert_eq!(name_the_runtime(other.as_ptr() as usize), 0, "one place of another version");
        assert!(other == kept, "nothing written");
        assert_eq!(name_the_runtime(code.as_mut_ptr() as usize), 4);
        ASKS.iter().for_each(|&rva| assert_eq!(code[rva..rva + 8], [0xc7, 0x44, 0x24, 0x20, 0x6c, 0x02, 0x00, 0x00]));
        assert_eq!(code.iter().filter(|b| **b != 0).count(), 4 * 6);
    }

    #[test]
    fn a_piece_is_an_allocation_of_its_own_wherever_it_lies() {
        const MIB: usize = 1 << 20;
        let kind = MEM_RESERVE | MEM_RESERVE_PLACEHOLDER;
        let base = |at: usize| {
            let mut m = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: a question about an address.
            unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) };
            (m.AllocationBase as usize, m.RegionSize, m.State == MEM_COMMIT)
        };
        // SAFETY: new addresses, let go at the end; what is written lies in memory put there.
        unsafe {
            let at = VirtualAlloc2(None, None, 8 * MIB, kind, windows::Win32::System::Memory::PAGE_NOACCESS.0, None) as usize;
            assert_ne!(at, 0);
            // One in the middle, its neighbours, the end, the beginning, and what is left between.
            for (from, len) in [(3, 1), (4, 2), (7, 1), (0, 2), (2, 1), (6, 1)] {
                let (from, len) = (at + from * MIB, len * MIB);
                assert!(own(from, len), "{from:x}");
                assert_eq!(base(from), (from, len, true));
                (from as *mut u8).write(1);
                assert!(!own(from, len), "it is there already");
            }
            for from in [0, 2, 3, 4, 6, 7] {
                assert_eq!(((at + from * MIB) as *const u8).read(), 1, "another piece took nothing from it");
                VirtualFree((at + from * MIB) as *mut c_void, 0, MEM_RELEASE).unwrap();
            }
        }
    }

    #[test]
    fn without_the_recorder_there_is_nothing_to_do() {
        assert!(!here());
        assert_eq!(before_the_device(), 0);
        assert_eq!(reserve(), MEM_RESERVE);
    }
}
