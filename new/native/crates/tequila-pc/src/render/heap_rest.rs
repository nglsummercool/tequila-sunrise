//! `LARP_X_HEAP_REST=<n>` (tequila-sunrise; unset, `0` or `1`: off): the heap of the hybrid decals is tidied up in every n-th frame (2 to 16) and not in each.
//!
//! At the head of every frame one group of `CS_DefragHeap_ComputeRelocations` ([`WALK`]) walks over all blocks of that heap, looks for used ones that would
//! fit further down, and writes a list of moves and how many there are: three words that `CS_RelocateVfxStartIndexLocation` ([`MOVES`]), the dispatch right
//! behind it, takes its groups from. Nothing runs beside the walk: 41 us of the graphics queue on the average of 38 marked frames (runs 59 to 68, RTX 5080),
//! 138 at most. In all 38 there was nothing to move. Nobody else reads the list or the three words (42 maps).
//!
//! So both are left out in the frames between: the heap stays as it is, whole and right, and is tidied a few frames later. What gives blocks back
//! (`CS_DefragHeap_ProcessFreeRequests`) goes on in every frame. BOTH OR NEITHER: the moves alone would take the last walk's list once more.
//!
//! The first [`LEARNS`] walks are only watched. Whatever is not as expected (a walk without moves behind it, moves without a walk in front, moves that do
//! not come from the count) has both run as always for the rest of the run, which the log says once. Nothing is written into the title's memory.
use std::sync::{Mutex, OnceLock, PoisonError};

pub(super) const WALK: u64 = 0x0238_4a60_fda6_f2d0;
pub(super) const MOVES: u64 = 0x339d_476c_267c_03c7;
const LEARNS: u32 = 300;

#[derive(Default)]
struct Rule {
    walks: u32,
    left_out: u32,
    /// The last walk's moves have not come yet.
    waits: bool,
    /// The last walk was left out.
    left: bool,
    off: Option<&'static str>,
}

impl Rule {
    /// A walk comes; `true`: leave it out. `plain`: it has the one group it always has.
    fn walk(&mut self, every: u32, plain: bool) -> bool {
        if self.off.is_none() {
            if self.waits {
                self.off = Some("a walk had no moves behind it");
            } else if !plain {
                self.off = Some("a walk had other groups than one");
            }
        }
        self.walks = self.walks.wrapping_add(1);
        self.waits = true;
        self.left = self.off.is_none() && self.walks > LEARNS && !self.walks.is_multiple_of(every);
        self.left_out += u32::from(self.left);
        self.left
    }

    /// Moves come; `true`: leave them out. (Never by themselves: those of a walk that was left out, whatever else is wrong.)
    fn moves(&mut self, counted: bool) -> bool {
        if self.off.is_none() {
            if !self.waits {
                self.off = Some("moves had no walk in front");
            } else if !counted {
                self.off = Some("moves do not hang on their count");
            }
        }
        self.waits = false;
        self.left
    }
}

static RULE: Mutex<Rule> = Mutex::new(Rule { walks: 0, left_out: 0, waits: false, left: false, off: None });

fn every() -> u32 {
    static ASKED: OnceLock<u32> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let every = std::env::var("LARP_X_HEAP_REST").ok().and_then(|v| v.trim().parse().ok()).filter(|n| (2..=16).contains(n)).unwrap_or(0);
        if every != 0 {
            tracing::info!("PC renderer: LARP_X_HEAP_REST={every}: the decals' heap is to be tidied in one frame of {every}");
        }
        every
    })
}

/// The dispatch of this program is to be left out.
#[inline]
pub(super) fn leaves(program: Option<u64>, groups: [u32; 3], indirect: bool) -> bool {
    let every = every();
    if every == 0 || !matches!(program, Some(WALK | MOVES)) {
        return false;
    }
    let mut rule = RULE.lock().unwrap_or_else(PoisonError::into_inner);
    let was = rule.off;
    let left = if program == Some(WALK) { rule.walk(every, !indirect && groups == [1; 3]) } else { rule.moves(indirect) };
    if was.is_none()
        && let Some(why) = rule.off
    {
        tracing::warn!("PC renderer: the decals' heap is tidied in every frame again: {why}");
    }
    left
}

/// For the log.
pub(super) fn line() -> String {
    if every() == 0 {
        return String::new();
    }
    let rule = RULE.lock().unwrap_or_else(PoisonError::into_inner);
    let state = rule.off.unwrap_or(if rule.walks <= LEARNS { "still watching" } else { "on" });
    format!("; the decals' heap: tidied {} times, left alone {} times ({state})", rule.walks - rule.left_out, rule.left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many frames of a walk and its moves each: (walks that ran, moves that ran). A walk and its moves always go the same way.
    fn frames(rule: &mut Rule, n: u32, every: u32) -> (u32, u32) {
        (0..n).fold((0, 0), |(walks, moves), _| {
            let (walk, move_) = (!rule.walk(every, true), !rule.moves(true));
            assert_eq!(walk, move_);
            (walks + u32::from(walk), moves + u32::from(move_))
        })
    }

    #[test]
    fn the_first_ones_are_watched_and_then_one_of_n_runs() {
        let mut rule = Rule::default();
        assert_eq!(frames(&mut rule, LEARNS, 4), (LEARNS, LEARNS));
        assert_eq!(frames(&mut rule, 400, 4), (100, 100));
        assert_eq!((rule.left_out, rule.off), (300, None));
    }

    #[test]
    fn what_is_not_as_expected_ends_it_and_never_takes_an_old_list() {
        // A walk without moves behind it: the next walk runs, and so do its moves.
        let mut rule = Rule::default();
        frames(&mut rule, LEARNS + 1, 4);
        assert!(rule.walk(4, true));
        assert!(!rule.walk(4, true) && !rule.moves(true) && rule.off.is_some());
        assert_eq!(frames(&mut rule, 40, 4), (40, 40));
        // Moves without a walk in front, after a walk that was left out: they would take the old list, so not even they run.
        rule = Rule::default();
        frames(&mut rule, LEARNS + 1, 4);
        assert!(rule.moves(true) && rule.off.is_some());
        assert_eq!(frames(&mut rule, 40, 4), (40, 40));
        // Moves that do not hang on the count, and a walk of another size.
        rule = Rule::default();
        frames(&mut rule, LEARNS + 1, 4);
        assert!(rule.walk(4, true) && rule.moves(false) && rule.off.is_some());
        rule = Rule::default();
        frames(&mut rule, LEARNS + 1, 4);
        assert!(!rule.walk(4, false) && rule.off.is_some());
    }
}
