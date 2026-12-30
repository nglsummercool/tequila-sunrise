//! `LARP_X_ROW_BREAKS=1` (unset or `0`: off; `direct`: only ahead of draws whose groups the processor knows): a row of mesh draws under one pipeline is
//! broken now and then by setting another pipeline and the draws' own again. Nothing else is recorded differently: the same draws in the same order with
//! the same state.
//!
//! An RTX 5080 is slow with mesh draws that follow each other under ONE pipeline with wide outputs: in rows as long as the title's they take 1.2 to 1.5
//! times as long as with another pipeline set in between, in one endless row up to 2.4 times (bench, five of the title's programs in
//! their packed forms). Constants and root views that change do not break such a row; another pipeline does, and it need not draw. But an EMPTY draw
//! right behind a change costs about a quarter of a microsecond, and rows of draws the culling left nothing of get slower if they are broken: with four
//! in five empty the bench LOSES a third. So a row is broken only where [`BEHIND`] groups lie behind the last change, never ahead of a draw known to
//! be empty, and a draw whose groups only the card knows counts for [`UNKNOWN`].
//!
//! Only pipelines with three targets and more, with depth: those with narrow outputs (shadows, depth alone) got dearer in the classic version.
//! It can take turns in play: `LARP_X_SELF_TEST=breaks` (`render::sides`). Whether it pays there, only that says.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// So many groups behind the last change of pipelines make a row worth breaking.
const BEHIND: u32 = 4;
/// What a draw counts for whose groups the card counts.
const UNKNOWN: u32 = 1;
/// The fewest targets of a pipeline that takes part.
pub(super) const TARGETS: u32 = 3;

/// What a draw counts for whose groups the card counts; 0: such draws are left alone. None: nothing is broken in this run.
fn unknown() -> Option<u32> {
    static UNKNOWNS: OnceLock<Option<u32>> = OnceLock::new();
    *UNKNOWNS.get_or_init(|| {
        let says = match std::env::var("LARP_X_ROW_BREAKS").unwrap_or_default().trim() {
            "1" => Some(UNKNOWN),
            "direct" => Some(0),
            _ => None,
        };
        if let Some(unknown) = says {
            tracing::info!("PC renderer: LARP_X_ROW_BREAKS: rows of wide mesh draws are broken by setting their pipeline anew{}", if unknown == 0 { ", ahead of direct ones alone" } else { "" });
        }
        says
    })
}

/// Whether it was asked for at all.
#[inline]
pub(in crate::render) fn asked() -> bool {
    unknown().is_some()
}

/// Whether rows are broken now.
#[inline]
pub(super) fn on() -> bool {
    asked() && !super::super::sides::before("breaks")
}

static DRAWS: AtomicU64 = AtomicU64::new(0);
static BROKEN: AtomicU64 = AtomicU64::new(0);

/// For the log.
pub(super) fn line() -> String {
    if !asked() {
        return String::new();
    }
    format!("; row breaks: {} of {} wide mesh draws had their pipeline set anew", BROKEN.load(Relaxed), DRAWS.load(Relaxed))
}

/// The row of mesh draws a list is in. Pipelines are the addresses of their states.
#[derive(Default)]
pub(super) struct Row {
    own: usize,
    /// The last other pipeline of a mesh draw in this list: it was drawn with, so it is ready, and it stays as long as the list.
    other: usize,
    behind: u32,
}

impl Row {
    /// The next mesh draw: its pipeline, its groups if the processor knows them, and whether its pipeline takes part. The pipeline to set before the own
    /// one is set again, if the row is to be broken ahead of it.
    pub(super) fn next(&mut self, own: usize, groups: Option<u32>, wide: bool) -> Option<usize> {
        self.goes_on(own, groups, wide, unknown().unwrap_or(0))
    }

    fn goes_on(&mut self, own: usize, groups: Option<u32>, wide: bool, unknown: u32) -> Option<usize> {
        if own != self.own {
            if self.own != 0 {
                self.other = self.own;
            }
            (self.own, self.behind) = (own, 0);
        }
        let breaks = wide && self.behind >= BEHIND && self.other != 0 && groups.unwrap_or(unknown) != 0;
        if breaks {
            self.behind = 0;
        }
        self.behind = self.behind.saturating_add(groups.unwrap_or(unknown));
        if wide {
            DRAWS.fetch_add(1, Relaxed);
            BROKEN.fetch_add(u64::from(breaks), Relaxed);
        }
        breaks.then_some(self.other)
    }

    /// Something else than a mesh draw set a pipeline: the row is broken as it is.
    pub(super) fn ends(&mut self) {
        self.behind = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_broken_behind_four_groups_and_never_without_another_pipeline() {
        let next = |row: &mut Row, own, groups| row.goes_on(own, groups, true, UNKNOWN);
        let mut row = Row::default();
        // The first pipeline of a list has nothing to be broken with.
        assert!((0..9).all(|_| next(&mut row, 1, Some(8)).is_none()));
        // Another one: its first draw follows a change already.
        assert_eq!(next(&mut row, 2, Some(8)), None);
        assert_eq!(next(&mut row, 2, Some(1)), Some(1));
        // (One group behind the break, then two, three, four.)
        assert_eq!([(); 4].map(|_| next(&mut row, 2, Some(1))), [None, None, None, Some(1)]);
        // The card's numbers: every fourth one, or none.
        let begun = || Row { own: 1, ..Row::default() };
        let mut row = begun();
        assert_eq!([(); 9].map(|_| next(&mut row, 2, None)), [None, None, None, None, Some(1), None, None, None, Some(1)]);
        let mut row = begun();
        assert!((0..50).all(|_| row.goes_on(2, None, true, 0).is_none()));
        assert_eq!((row.goes_on(2, Some(9), true, 0), row.goes_on(2, None, true, 0), row.goes_on(2, Some(9), true, 0)), (None, None, Some(1)));
        // Empty draws of the processor's neither count nor are broken off, narrow ones are left alone but fill the row, and what else sets a pipeline ends it.
        let mut row = begun();
        assert!((0..50).all(|_| next(&mut row, 2, Some(0)).is_none()));
        assert_eq!((row.goes_on(2, Some(9), false, 1), next(&mut row, 2, Some(0))), (None, None));
        row.ends();
        assert_eq!((next(&mut row, 2, Some(9)), next(&mut row, 2, Some(9))), (None, Some(1)));
        // Back to the first: the second is the other one now.
        assert_eq!((next(&mut row, 1, Some(9)), next(&mut row, 1, Some(9))), (None, Some(2)));
        assert_eq!((next(&mut row, 1, Some(u32::MAX)), next(&mut row, 1, Some(u32::MAX))), (Some(2), Some(2)));
    }
}
