//! `LARP_X_TRACE_MARKS=1` (a tool): NVIDIA's GPU Trace (Nsight Graphics) started from inside the program, and one frame written down.
//!
//! The profiler started with `--start-with-ngfx-sdk` waits until the program asks for a trace with `NGFX_GPUTrace_StartTraceD3D12`.
//! `scripts/trace-native.ps1` knows from the log when the scene is the wanted one and sets the event [`TRACE`]; the frame that ends next asks. With
//! [`LIST`] it wants the next frame written down ([`super::sheet`]) into the folder `LARP_X_FRAME_LIST`. The names of the regions are [`super::clock`]'s.
//!
//! Nothing here loads the profiler: without `WarpVizTarget.dll` in the process already this looks at two events once a frame.
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{PCSTR, PCWSTR, s, w};

/// The events the script sets, once for each trace or frame; they reset by themselves.
const TRACE: PCWSTR = w!("Local\\EXP_TRACE_START");
const LIST: PCWSTR = w!("Local\\EXP_LIST_FRAME");

/// The parameters of both calls (the kit's 0.9.2 headers) hold a version alone: the size of the structure and 1 in the upper half.
const VERSION: u32 = 4 | 1 << 16;

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_TRACE_MARKS").is_ok_and(|v| v.trim() == "1"))
}

/// Asks the profiler in this process for `name`. Its answer (0: done), or `None` without the profiler. (Looked up at each call: it may have left.)
fn ask(name: PCSTR) -> Option<i32> {
    // SAFETY: names with a closing zero; the function has this signature in the kit's headers, and gets more room than the version says it may read.
    unsafe {
        let module = GetModuleHandleW(w!("WarpVizTarget.dll")).ok()?;
        let call: unsafe extern "C" fn(*mut c_void) -> i32 = std::mem::transmute(GetProcAddress(module, name)?);
        let mut parameters = [VERSION, 0, 0, 0];
        Some(call(parameters.as_mut_ptr().cast()))
    }
}

/// An event of that name; 0: there is none.
fn event(name: PCWSTR) -> usize {
    // SAFETY: a name with a closing zero.
    unsafe { CreateEventW(None, false, false, name) }.map_or(0, |e| e.0 as usize)
}

fn is_set(event: usize) -> bool {
    // SAFETY: an event of our own, never closed.
    event != 0 && unsafe { WaitForSingleObject(HANDLE(event as *mut c_void), 0) } == WAIT_OBJECT_0
}

/// Once a frame of the engine's, at its end.
pub(super) fn frame() {
    if !on() {
        return;
    }
    static EVENTS: OnceLock<[usize; 2]> = OnceLock::new();
    let [trace, list] = *EVENTS.get_or_init(|| {
        let ready = ask(s!("NGFX_GPUTrace_InitializeTraceActivityD3D12"));
        let events = [event(TRACE), event(LIST)];
        tracing::info!("trace marks: profiler ready: {ready:?} (Some(0): yes, None: it is not in this process); events there: {}", !events.contains(&0));
        events
    });
    if is_set(trace) {
        let before = std::time::Instant::now();
        let answer = ask(s!("NGFX_GPUTrace_StartTraceD3D12"));
        tracing::info!("trace marks: asked for a trace: {answer:?} (Some(0): begun) after {:.1} ms", before.elapsed().as_secs_f64() * 1e3);
    }
    if is_set(list)
        && let Some(folder) = std::env::var_os("LARP_X_FRAME_LIST").filter(|f| !f.is_empty())
    {
        static N: AtomicU32 = AtomicU32::new(1);
        let to = PathBuf::from(folder).join(format!("frame-{}", N.fetch_add(1, Relaxed)));
        tracing::info!("trace marks: the next frame is written down as {}", to.display());
        super::sheet::ask(&to);
    }
}
