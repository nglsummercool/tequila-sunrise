//! Reads of the title's memory that cannot fault.

/// Our own memory, which the title's is; a bad address only fails.
pub(crate) fn own(at: usize, bytes: &mut [u8]) -> bool {
    use windows_sys::Win32::System::{Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess};
    let mut got = 0;
    // SAFETY: room for as many bytes as are asked for.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_mut_ptr().cast(), bytes.len(), &mut got) != 0 && got == bytes.len() }
}
