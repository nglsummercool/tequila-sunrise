//! How often a script asked for something that is not there and got an answer all the same ([`crate::script_guard`], [`crate::script_null`]), for
//! whoever watches the story (`tequila-pc`'s `story.rs`). Two plain numbers: they are counted while a fault is handled.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static COUNT: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU32 = AtomicU32::new(0);

pub(crate) fn one_more() {
    COUNT.fetch_add(1, Relaxed);
}

/// The number of the script it was.
pub(crate) fn by(script: u32) {
    LAST.store(script, Relaxed);
}

/// How often so far, and the number of the last script that was known.
pub fn script_slips() -> (u32, u32) {
    (COUNT.load(Relaxed), LAST.load(Relaxed))
}
