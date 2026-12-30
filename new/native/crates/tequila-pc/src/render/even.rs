//! `LARP_X_EVEN=1` (tequila-sunrise): programs that say their addresses are whole, where they are.
//!
//! The title's programs read bytes two to four words at a time, and say of nearly every such read that its address is a multiple of four, no more. Then NVIDIA's
//! driver makes a read of its own of each word (measured: 256,000 threads with 24 rounds of four such reads take 131 us
//! as they are and 36 us where they say sixteen; the same answers). They have to say so little because a view begins on sixteen bytes and the rest of its address,
//! nought to twelve bytes, is added by the program out of a word the recorder sets ([`super::plan::Source::RawShifts`]). In play that word is nought for nearly all.
//!
//! So such a program has a twin made of the very same code without that addition, which says of each read what can then be proven of it. It lies in the folder
//! `even` beside the programs of `LARP_PC_RENDER_SWAP`, by the digest of the code it was made of, so that it can stand for no other. A draw or dispatch runs with
//! the twin when none of its views has a rest (what the twin says is true then, whatever else it reads) and with the program itself otherwise. Both have one root
//! signature: all that changes is the state.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::Interface;

use super::desc::Pipeline;
use super::pack::Code;
use super::pipelines::Made;
use super::recorder::Renderer;

/// The form of a twin: this and the form of the program itself.
pub(super) const EVEN: u8 = 0x80;

fn folder() -> Option<PathBuf> {
    std::env::var_os("LARP_PC_RENDER_SWAP").map(|f| PathBuf::from(f).join("even"))
}

/// The digests there is a twin for.
fn twins() -> &'static HashSet<u128> {
    static TWINS: OnceLock<HashSet<u128>> = OnceLock::new();
    TWINS.get_or_init(|| {
        if std::env::var("LARP_X_EVEN").ok().as_deref().map(str::trim) != Some("1") {
            return HashSet::new();
        }
        let files = folder().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten();
        files.filter_map(|f| u128::from_str_radix(f.file_name().to_str()?.strip_suffix(".dxil")?, 16).ok()).collect()
    })
}

pub(super) fn asked() -> bool {
    !twins().is_empty()
}

/// Whether a list that begins now runs twins.
pub(super) fn goes() -> bool {
    asked() && super::sides::held("even") != Some(false)
}

/// The twin of a program's code.
pub(super) fn of(code: &[u8]) -> Option<Code> {
    let digest = super::first::digest(code).filter(|d| twins().contains(d))?;
    super::pack::file(&folder()?.join(format!("{digest:032x}.dxil"))).inspect_err(|e| tracing::warn!("PC renderer: an even program: {e}")).ok()
}

/// What a pipeline knows of its twin.
#[derive(Default)]
pub(super) struct Twin {
    asked: AtomicBool,
    made: OnceLock<Option<Arc<Made>>>,
}

/// The twin of `made`, if there is one now. The first time it is only asked for, by the description `of` gives: a thread of its own finds out and has it made.
#[inline]
pub(super) fn twin<'a>(r: &Arc<Renderer>, made: &'a Made, of: impl FnOnce() -> Option<(Pipeline, bool)>) -> Option<&'a Made> {
    if let Some(known) = made.even.made.get() {
        let twin = known.as_ref()?;
        return r.programs.pipelines.want(twin).then_some(&**twin);
    }
    if !made.even.asked.load(Relaxed) && !made.even.asked.swap(true, Relaxed) {
        ask(r, made, of());
    }
    None
}

struct Asked {
    r: Arc<Renderer>,
    twin: Arc<Twin>,
    of: Pipeline,
    quad: bool,
    /// What it has to have in common with the pipeline itself: the root signature, how its groups go together.
    like: (usize, u32, bool),
}

fn like(made: &Made) -> (usize, u32, bool) {
    (made.signature.as_ref().map_or(0, |s| s.as_raw() as usize), made.paired, made.halved)
}

#[cold]
fn ask(r: &Arc<Renderer>, made: &Made, of: Option<(Pipeline, bool)>) {
    static TO: OnceLock<Option<Mutex<Sender<Asked>>>> = OnceLock::new();
    let Some((of, quad)) = of.filter(|(of, _)| of.form & EVEN == 0) else {
        let _ = made.even.made.set(None);
        return;
    };
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<Asked>();
        let finds = move || {
            for a in from {
                let twin = a.r.programs.pipelines.prepare(&Pipeline { form: a.of.form | EVEN, ..a.of }, a.quad);
                let good = twin.failed().is_none() && like(&twin) == a.like;
                (if good { &COUNTS.made } else { &COUNTS.none }).fetch_add(1, Relaxed);
                let _ = a.twin.made.set(good.then_some(twin));
            }
        };
        std::thread::Builder::new().name("pc-even".into()).spawn(finds).ok().map(|_| Mutex::new(to))
    });
    if let Some(to) = to {
        let _ = to.lock().unwrap_or_else(|e| e.into_inner()).send(Asked { r: r.clone(), twin: made.even.clone(), of, quad, like: like(made) });
    }
}

#[derive(Default)]
struct Counts {
    made: AtomicU64,
    none: AtomicU64,
    /// Draws and dispatches with a twin, and those that had one but a view with a rest.
    ran: [AtomicU64; 2],
    odd: AtomicU64,
}

static COUNTS: Counts = Counts { made: AtomicU64::new(0), none: AtomicU64::new(0), ran: [const { AtomicU64::new(0) }; 2], odd: AtomicU64::new(0) };

/// What a list ran with twins: draws, dispatches, and those whose views had a rest.
pub(super) fn ran(of: [u32; 3]) {
    if of != [0; 3] {
        COUNTS.ran[0].fetch_add(of[0].into(), Relaxed);
        COUNTS.ran[1].fetch_add(of[1].into(), Relaxed);
        COUNTS.odd.fetch_add(of[2].into(), Relaxed);
    }
}

/// For the log.
pub(super) fn line() -> String {
    if !asked() {
        return String::new();
    }
    let n = |v: &AtomicU64| v.load(Relaxed);
    let c = &COUNTS;
    format!(
        "; even programs: {} draws and {} dispatches ran with twins, {} had a view that begins between; of {} files {} pipelines have twins and {} have none",
        n(&c.ran[0]),
        n(&c.ran[1]),
        n(&c.odd),
        twins().len(),
        n(&c.made),
        n(&c.none)
    )
}
