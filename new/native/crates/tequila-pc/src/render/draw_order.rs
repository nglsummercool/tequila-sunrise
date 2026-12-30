//! `LARP_X_DRAW_ORDER` (unset or `0`: off; `count`): counts what recording draws pipeline by pipeline would save. NOTHING is
//! recorded differently: no draw is held or moved yet. (`depth` and `1`, the switches of the change itself, count too and say so.)
//!
//! The other version of this renderer holds back draws whose order cannot show and records them pipeline by pipeline
//! (`larp-gpu/src/drawsort.rs`). Whether that pays here depends on numbers nobody had: how often the pipeline changes between the draws
//! of one pass, and how many of those changes go when the draws of a stretch stand pipeline by pipeline. These are counted here.
//!
//! A *stretch* is a row of draws that might change places: all of one class ([`class`]), in one list, with the same targets, viewport and
//! scissor, and nothing else recorded between them (a barrier, a query, a dispatch, a clear, a copy). The classes:
//!
//! * depth alone: depth tested by LESS or GREATER (strict or not), nothing reaches a target, no stencil written, no unordered view. Every
//!   draw leaves the nearer of two depths, so what they leave together does not depend on their order.
//! * opaque: depth tested the same way AND written, no blending, no alpha to coverage, stencil passed always. The nearest surface wins
//!   in any order; but of two surfaces at exactly the SAME depth the first wins under a strict test and the last under one that equal
//!   depth passes, and another order may let another one win. That is no proof of the same picture, so the two are counted apart, and
//!   a change that moves them has to be a switch of its own that is tested by pictures. Programs that discard are counted here too
//!   (their binding data does not say so): for a later pass that tests EQUAL they are safe only if they write depth where they keep the
//!   pixel, which the opaque rule asks for anyway. So the opaque numbers are an upper bound.
//!
//! In the order held draws would be recorded in ([`sorted`]) the pipelines come as they first came and the draws of one as they came.
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::OnceLock;


use super::*;

/// Whether draws are counted.
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("LARP_X_DRAW_ORDER").unwrap_or_default();
        match asked.trim() {
            "" | "0" => false,
            "count" => {
                tracing::info!("PC renderer: LARP_X_DRAW_ORDER=count: what recording draws pipeline by pipeline would save is counted; no draw is moved");
                true
            }
            "depth" | "1" => {
                tracing::warn!("PC renderer: LARP_X_DRAW_ORDER={}: this build only counts (as `count`); no draw is moved", asked.trim());
                true
            }
            other => {
                tracing::warn!("PC renderer: LARP_X_DRAW_ORDER={other} is not understood: off");
                false
            }
        }
    })
}

/// In a class: its draws write targets.
pub(super) const COLOUR: u64 = 1 << 63;
/// In a class that writes targets: equal depth passes, the last of two surfaces at the same depth wins.
pub(super) const EQUAL: u64 = 1 << 62;

/// Which draws a pipeline's might change places with: those of the same number. 0: none. `targets`: how many it draws to. `writes`: a
/// program of it writes through an unordered view.
pub(super) fn class(d: &D3D12_DEPTH_STENCIL_DESC1, blend: &D3D12_BLEND_DESC, targets: u32, format: DXGI_FORMAT, writes: bool) -> u64 {
    // Without a depth format there is no test, whatever the state says: the last draw wins, not the nearest.
    if writes || format == DXGI_FORMAT_UNKNOWN || !d.DepthEnable.as_bool() || d.DepthBoundsTestEnable.as_bool() {
        return 0;
    }
    let (direction, equal) = match d.DepthFunc {
        D3D12_COMPARISON_FUNC_LESS => (1, 0),
        D3D12_COMPARISON_FUNC_LESS_EQUAL => (1, EQUAL),
        D3D12_COMPARISON_FUNC_GREATER => (2, 0),
        D3D12_COMPARISON_FUNC_GREATER_EQUAL => (2, EQUAL),
        _ => return 0,
    };
    let faces = [&d.FrontFace, &d.BackFace];
    let stencil = d.StencilEnable.as_bool();
    let keeps = |op: D3D12_STENCIL_OP| op == D3D12_STENCIL_OP_KEEP;
    let writes_stencil = stencil
        && d.StencilWriteMask != 0
        && faces.iter().any(|f| !(keeps(f.StencilFailOp) && keeps(f.StencilDepthFailOp) && keeps(f.StencilPassOp)));
    let count = (targets as usize).min(8);
    let target = |i: usize| &blend.RenderTarget[if blend.IndependentBlendEnable.as_bool() { i } else { 0 }];
    let reaches = (0..count).fold(0u32, |all, i| all | (u32::from(target(i).RenderTargetWriteMask) & 15) << (4 * i));
    if reaches == 0 {
        // Strict or not makes no difference to the depth left. Stencil may be tested, but nothing that might move writes it.
        return if writes_stencil { 0 } else { direction };
    }
    let opaque = !blend.AlphaToCoverageEnable.as_bool() && (0..count).all(|i| !target(i).BlendEnable.as_bool() && !target(i).LogicOpEnable.as_bool());
    if !opaque || d.DepthWriteMask != D3D12_DEPTH_WRITE_MASK_ALL {
        return 0;
    }
    // The nearest surface's stencil too, if every draw writes it, the same bits, wherever it wins.
    if stencil
        && !faces.iter().all(|f| {
            f.StencilFunc == D3D12_COMPARISON_FUNC_ALWAYS && keeps(f.StencilDepthFailOp) && (keeps(f.StencilPassOp) || f.StencilPassOp == D3D12_STENCIL_OP_REPLACE)
        })
    {
        return 0;
    }
    let passes = |f: &D3D12_DEPTH_STENCILOP_DESC| u64::from(f.StencilPassOp == D3D12_STENCIL_OP_REPLACE);
    let stencil_bits = if writes_stencil { u64::from(d.StencilWriteMask) << 16 | passes(faces[0]) << 9 | passes(faces[1]) << 10 } else { 0 };
    COLOUR | equal | direction | (count as u64) << 4 | u64::from(stencil) << 8 | u64::from(reaches) << 24 | stencil_bits
}

/// Depth alone, opaque with a strict test, opaque where equal depth passes.
fn kind(class: u64) -> usize {
    if class & COLOUR == 0 {
        0
    } else if class & EQUAL == 0 {
        1
    } else {
        2
    }
}

/// What ended a stretch.
pub(super) const LIST: usize = 0;
pub(super) const BARRIER: usize = 1;
pub(super) const QUERY: usize = 2;
pub(super) const DISPATCH: usize = 3;
pub(super) const CLEAR: usize = 4;
pub(super) const COPY: usize = 5;
pub(super) const TARGETS: usize = 6;
pub(super) const VIEWPORT: usize = 7;
pub(super) const SCISSOR: usize = 8;
pub(super) const KIND: usize = 9;
pub(super) const STAYS: usize = 10;
pub(super) const FULL: usize = 11;
const WHYS: [&str; 12] = [
    "another list",
    "a barrier",
    "a query",
    "a dispatch",
    "a clear",
    "a copy",
    "other targets",
    "another viewport",
    "another scissor",
    "a draw of another class",
    "a draw that keeps its place",
    "no more room",
];

/// Most draws of one stretch.
const MOST: usize = 8192;

/// What the draws of a stretch have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) class: u64,
    pub(super) list: u64,
    /// How many calls with barriers the recorder had made after the draw's own.
    pub(super) barriers: u64,
    /// How many queries were open.
    pub(super) asking: usize,
    pub(super) targets: ([usize; 9], u32),
    pub(super) viewport: [u32; 6],
    pub(super) scissor: [i32; 4],
}

impl Key {
    fn differs(&self, now: &Key) -> Option<usize> {
        [
            (self.list != now.list, LIST),
            (self.barriers != now.barriers, BARRIER),
            (self.asking != now.asking, QUERY),
            (self.targets != now.targets, TARGETS),
            (self.viewport != now.viewport, VIEWPORT),
            (self.scissor != now.scissor, SCISSOR),
            (self.class != now.class, KIND),
        ]
        .into_iter()
        .find_map(|(differs, why)| differs.then_some(why))
    }
}

/// Of one stretch: its draws, and how often the pipeline and the root signature are set anew among them as they came and pipeline by
/// pipeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stretch {
    pub(super) draws: u64,
    pub(super) pipes: [u64; 2],
    pub(super) signatures: [u64; 2],
}

pub(super) struct Ended {
    pub(super) why: usize,
    pub(super) class: u64,
    pub(super) stretch: Stretch,
}

/// The stretch a recorder is in.
#[derive(Default)]
pub(super) struct Held {
    key: Option<Key>,
    /// Something else was recorded since the last draw of the stretch.
    other: Option<usize>,
    /// The pipelines of the stretch by the order they first came in, and of each draw which and its root signature.
    places: HashMap<usize, u32>,
    pipes: Vec<u32>,
    signatures: Vec<usize>,
    /// Of the last draw: the list, the pipeline and its class, the root signature.
    list: u64,
    last: (usize, u64),
    signature: usize,
    /// Not given in yet: draws of any kind, and those the pipeline and the root signature were set anew for.
    all: [u64; 3],
}

/// How often a value differs from the one before it (the first does).
fn changes<T: PartialEq>(all: impl Iterator<Item = T>) -> u64 {
    let mut last = None;
    let mut n = 0;
    for v in all {
        if last.as_ref() != Some(&v) {
            n += 1;
        }
        last = Some(v);
    }
    n
}

/// The order the draws of a stretch would be recorded in: `pipes` says of each draw which of `distinct` pipelines it has, numbered as they
/// first came. Pipeline by pipeline, the draws of one in the order they came.
pub(super) fn sorted(pipes: &[u32], distinct: usize) -> Vec<u32> {
    let mut first = vec![0u32; distinct + 1];
    for &p in pipes {
        first[p as usize + 1] += 1;
    }
    for i in 0..distinct {
        first[i + 1] += first[i];
    }
    let mut order = vec![0u32; pipes.len()];
    for (i, &p) in pipes.iter().enumerate() {
        order[first[p as usize] as usize] = i as u32;
        first[p as usize] += 1;
    }
    order
}

impl Held {
    /// Something that is no draw is recorded.
    #[inline]
    pub(super) fn other(&mut self, why: usize) {
        if self.key.is_some() && self.other.is_none() {
            self.other = Some(why);
        }
    }

    /// A draw was recorded with `pipe` and `signature`. `now`: what it may share a stretch by; `None`: it keeps its place. Gives the
    /// stretch that ended ahead of it.
    pub(super) fn drew(&mut self, now: Option<Key>, pipe: usize, signature: usize) -> Option<Ended> {
        let why = match (&self.key, &now) {
            (None, _) => None,
            (Some(_), _) if self.other.is_some() => self.other,
            (Some(_), None) => Some(STAYS),
            (Some(was), Some(now)) => was.differs(now).or((self.pipes.len() >= MOST).then_some(FULL)),
        };
        let ended = why.map(|why| self.end(why));
        self.other = None;
        if let Some(now) = now {
            self.key = Some(now);
            let next = self.places.len() as u32;
            self.pipes.push(*self.places.entry(pipe).or_insert(next));
            self.signatures.push(signature);
        }
        ended
    }

    fn end(&mut self, why: usize) -> Ended {
        let order = sorted(&self.pipes, self.places.len());
        let stretch = Stretch {
            draws: self.pipes.len() as u64,
            pipes: [changes(self.pipes.iter().copied()), self.places.len() as u64],
            signatures: [changes(self.signatures.iter().copied()), changes(order.iter().map(|&i| self.signatures[i as usize]))],
        };
        let class = self.key.take().map_or(0, |k| k.class);
        self.places.clear();
        self.pipes.clear();
        self.signatures.clear();
        Ended { why, class, stretch }
    }
}

/// Since the start. Of all draws: how many, and for how many the pipeline and the root signature were set anew.
static ALL: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// Of each kind of stretch: stretches, draws, pipelines set as they came and pipeline by pipeline, root signatures the same.
static SUMS: [[AtomicU64; 6]; 3] = [const { [const { AtomicU64::new(0) }; 6] }; 3];
/// What ended the stretches: how often, and the draws they had.
static ENDS: [[AtomicU64; 2]; 12] = [const { [const { AtomicU64::new(0) }; 2] }; 12];

fn give_in(all: [u64; 3], ended: Option<&Ended>) {
    for (sum, n) in ALL.iter().zip(all) {
        sum.fetch_add(n, Relaxed);
    }
    let Some(e) = ended else { return };
    let s = &e.stretch;
    for (sum, n) in SUMS[kind(e.class)].iter().zip([1, s.draws, s.pipes[0], s.pipes[1], s.signatures[0], s.signatures[1]]) {
        sum.fetch_add(n, Relaxed);
    }
    ENDS[e.why][0].fetch_add(1, Relaxed);
    ENDS[e.why][1].fetch_add(s.draws, Relaxed);
}

/// For the renderer's line; nothing where nothing is counted.
pub(super) fn line() -> String {
    if !on() {
        return String::new();
    }
    let [draws, pipes, signatures] = ALL.each_ref().map(|n| n.load(Relaxed));
    let mut line = format!(
        "; draw order (LARP_X_DRAW_ORDER, counted only, since the start): of {draws} draws {pipes} set another pipeline and {signatures} another root signature; \
         draws that might be held, in stretches, pipelines set as they came -> pipeline by pipeline (root signatures the same):"
    );
    for (name, sums) in ["depth alone", "opaque, strict test", "opaque, equal depth passes"].iter().zip(&SUMS) {
        let [stretches, draws, before, after, roots_before, roots_after] = sums.each_ref().map(|n| n.load(Relaxed));
        let _ = write!(line, " {name}: {draws} in {stretches}, {before} -> {after} ({roots_before} -> {roots_after});");
    }
    line.push_str(" stretches ended by");
    let mut ends: Vec<(usize, [u64; 2])> = ENDS.iter().map(|e| e.each_ref().map(|n| n.load(Relaxed))).enumerate().collect();
    ends.sort_by_key(|e| std::cmp::Reverse(e.1[0]));
    for (why, [times, draws]) in ends.into_iter().filter(|e| e.1[0] != 0) {
        let _ = write!(line, " {}: {times} ({draws} draws),", WHYS[why]);
    }
    line
}

/// Whether a program of the plan writes through an unordered view.
fn writes(plan: &Plan) -> bool {
    plan.stages.iter().any(|s| !s.uavs.is_empty() || !s.root_uavs.is_empty() || s.pool.is_some() || s.structures.iter().any(|v| v.places.is_some()))
}

impl Recorder {
    /// A draw with `made` was recorded just now: pipeline, root signature, targets and fixed state are as the list has them.
    pub(super) fn order_drew(&mut self, made: &Made) {
        let (pipe, signature, list) = (self.state, self.sets[0].signature, self.number);
        let o = &mut self.order;
        let anew = o.list != list;
        o.all[0] += 1;
        o.all[1] += u64::from(anew || o.last.0 != pipe);
        o.all[2] += u64::from(anew || o.signature != signature);
        if o.last.0 != pipe {
            let class = made.graphics().map_or(0, |g| class(&g.depth, &g.blend, g.targets.NumRenderTargets, g.depth_format, writes(&made.plan)));
            o.last = (pipe, class);
        }
        (o.list, o.signature) = (list, signature);
        let class = o.last.1;
        let now = match self.targets_of {
            Some(targets) if class != 0 => Some(Key {
                class,
                list,
                barriers: u64::from(self.tracker.counts.emitted),
                asking: self.asking.len(),
                targets,
                viewport: self.fixed.viewport.unwrap_or_default(),
                scissor: self.fixed.scissor.unwrap_or_default(),
            }),
            _ => None,
        };
        let ended = self.order.drew(now, pipe, signature);
        if ended.is_some() || self.order.all[0] >= 256 {
            give_in(std::mem::take(&mut self.order.all), ended.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self, below: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) % below
        }
    }

    /// Numbers pipelines as they first come.
    fn placed(raw: &[u64]) -> (Vec<u32>, usize) {
        let mut seen: Vec<u64> = Vec::new();
        let pipes = raw
            .iter()
            .map(|p| {
                seen.iter().position(|s| s == p).unwrap_or_else(|| {
                    seen.push(*p);
                    seen.len() - 1
                }) as u32
            })
            .collect();
        (pipes, seen.len())
    }

    #[test]
    fn held_draws_stand_pipeline_by_pipeline_and_keep_their_order_in_each() {
        let mut rng = Lcg(7);
        for _ in 0..300 {
            let (n, most) = (rng.next(400) as usize, 1 + rng.next(14));
            let raw: Vec<u64> = (0..n).map(|_| 100 + rng.next(most)).collect();
            let (pipes, distinct) = placed(&raw);
            let order = sorted(&pipes, distinct);
            // Every draw once: each is recorded with what it came with.
            let mut once = order.clone();
            once.sort_unstable();
            assert!(once.iter().copied().eq(0..n as u32));
            // Each pipeline is set once, in the order they first came.
            let by: Vec<u32> = order.iter().map(|&i| pipes[i as usize]).collect();
            assert!(by.windows(2).all(|w| w[0] <= w[1]));
            assert_eq!(changes(by.iter().copied()), distinct as u64);
            // The draws of one pipeline keep their order.
            assert!(order.windows(2).all(|w| pipes[w[0] as usize] != pipes[w[1] as usize] || w[0] < w[1]));
        }
    }

    #[test]
    fn stretches_end_where_a_plain_recording_has_something_between() {
        let mut rng = Lcg(11);
        let classes = [0, 1, 1, 1, COLOUR | 1, COLOUR | EQUAL | 1];
        for _ in 0..200 {
            let mut held = Held::default();
            let mut key = Key { class: 1, list: 1, barriers: 0, asking: 0, targets: ([0; 9], 1), viewport: [0; 6], scissor: [0; 4] };
            // The plain recording: rows of draws with nothing between them and one key.
            let (mut rows, mut row, mut row_key, mut between): (Vec<Vec<u64>>, Vec<u64>, Option<Key>, bool) = (Vec::new(), Vec::new(), None, false);
            let mut ended: Vec<Stretch> = Vec::new();
            for _ in 0..rng.next(600) {
                match rng.next(40) {
                    0 => key.barriers += 1,
                    1 => key.targets.0[0] = rng.next(2) as usize,
                    2 => key.viewport[2] = rng.next(2) as u32,
                    3 => key.scissor[0] = rng.next(2) as i32,
                    4 => key.list += 1,
                    5 => key.asking = rng.next(2) as usize,
                    6 => {
                        held.other([DISPATCH, CLEAR, COPY][rng.next(3) as usize]);
                        between = row_key.is_some();
                    }
                    _ => {
                        key.class = classes[rng.next(6) as usize];
                        let (pipe, now) = (500 + rng.next(9), (key.class != 0).then_some(key));
                        if row_key.is_some() && (between || now != row_key) {
                            rows.push(std::mem::take(&mut row));
                            row_key = None;
                        }
                        between = false;
                        if now.is_some() {
                            row_key = now;
                            row.push(pipe);
                        }
                        ended.extend(held.drew(now, pipe as usize, pipe as usize / 3).map(|e| e.stretch));
                    }
                }
            }
            assert_eq!(ended.len(), rows.len());
            for (stretch, row) in ended.iter().zip(&rows) {
                let (pipes, distinct) = placed(row);
                assert_eq!(stretch.draws, row.len() as u64);
                assert_eq!(stretch.pipes, [changes(pipes.iter().copied()), distinct as u64]);
                assert!(stretch.pipes[1] <= stretch.pipes[0] && stretch.signatures[1] <= stretch.pipes[1]);
            }
        }
    }

    #[test]
    fn only_what_cannot_show_its_order_has_a_class() {
        let depth = || D3D12_DEPTH_STENCIL_DESC1 {
            DepthEnable: true.into(),
            DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
            DepthFunc: D3D12_COMPARISON_FUNC_GREATER,
            ..Default::default()
        };
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0].RenderTargetWriteMask = 15;
        let d32 = DXGI_FORMAT_D32_FLOAT;
        // Depth alone: no target, or none that is written.
        assert_eq!(class(&depth(), &blend, 0, d32, false), 2);
        assert_eq!(class(&depth(), &D3D12_BLEND_DESC::default(), 1, d32, false), 2);
        let or_equal = D3D12_DEPTH_STENCIL_DESC1 { DepthFunc: D3D12_COMPARISON_FUNC_LESS_EQUAL, ..depth() };
        assert_eq!(class(&or_equal, &blend, 0, d32, false), 1);
        // Opaque, and which of two surfaces at one depth wins.
        let opaque = class(&depth(), &blend, 1, d32, false);
        assert!(opaque & COLOUR != 0 && opaque & EQUAL == 0);
        assert!(class(&or_equal, &blend, 1, d32, false) & EQUAL != 0);
        assert_ne!(class(&depth(), &blend, 2, d32, false), opaque);
        // What keeps its place.
        assert_eq!(class(&depth(), &blend, 0, DXGI_FORMAT_UNKNOWN, false), 0);
        assert_eq!(class(&depth(), &blend, 0, d32, true), 0);
        for func in [D3D12_COMPARISON_FUNC_EQUAL, D3D12_COMPARISON_FUNC_ALWAYS, D3D12_COMPARISON_FUNC_NOT_EQUAL, D3D12_COMPARISON_FUNC_NEVER] {
            assert_eq!(class(&D3D12_DEPTH_STENCIL_DESC1 { DepthFunc: func, ..depth() }, &blend, 1, d32, false), 0);
        }
        assert_eq!(class(&D3D12_DEPTH_STENCIL_DESC1 { DepthEnable: false.into(), ..depth() }, &blend, 1, d32, false), 0);
        assert_eq!(class(&D3D12_DEPTH_STENCIL_DESC1 { DepthBoundsTestEnable: true.into(), ..depth() }, &blend, 0, d32, false), 0);
        assert_eq!(class(&D3D12_DEPTH_STENCIL_DESC1 { DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO, ..depth() }, &blend, 1, d32, false), 0);
        let mut blended = blend;
        blended.RenderTarget[0].BlendEnable = true.into();
        assert_eq!(class(&depth(), &blended, 1, d32, false), 0);
        let mut covered = blend;
        covered.AlphaToCoverageEnable = true.into();
        assert_eq!(class(&depth(), &covered, 1, d32, false), 0);
        // Stencil: written by depth alone, or tested by what writes targets.
        let mut stencil = D3D12_DEPTH_STENCIL_DESC1 { StencilEnable: true.into(), StencilWriteMask: 255, ..depth() };
        stencil.FrontFace.StencilFunc = D3D12_COMPARISON_FUNC_ALWAYS;
        stencil.BackFace.StencilFunc = D3D12_COMPARISON_FUNC_ALWAYS;
        for f in [&mut stencil.FrontFace, &mut stencil.BackFace] {
            (f.StencilFailOp, f.StencilDepthFailOp, f.StencilPassOp) = (D3D12_STENCIL_OP_KEEP, D3D12_STENCIL_OP_KEEP, D3D12_STENCIL_OP_REPLACE);
        }
        assert_eq!(class(&stencil, &blend, 0, d32, false), 0);
        assert!(class(&stencil, &blend, 1, d32, false) & COLOUR != 0);
        stencil.FrontFace.StencilFunc = D3D12_COMPARISON_FUNC_EQUAL;
        assert_eq!(class(&stencil, &blend, 1, d32, false), 0);
    }
}
