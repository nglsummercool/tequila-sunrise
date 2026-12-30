//! What Direct3D takes of the sides the tracker can write: one barrier a list, and whether the list closes. (Nothing is run.)
//!
//! A refused barrier says nothing when it is recorded: the whole list is lost at its end, and with it everything drawn in it (run 54: a stage
//! whose access had been left out, as `(DEPTH_STENCIL | PIXEL_SHADING, SHADER_RESOURCE)`).
use std::collections::HashSet;

use windows::core::Interface;

use super::*;
use crate::render::testgpu::Gpu;
use crate::render::textures::{DEPTH, Shape, TARGET, Textures, UNORDERED};

/// `D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE`.
const DENIED: u32 = 8;
const STAGES: [u32; 11] = [0x1, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x200, 0x400, 0x800, 0x1000];
const UAV: u32 = 0x10;
const SRV: u32 = 0x80;

fn trial(gpu: &Gpu) -> Trial<'_> {
    Trial { device: &gpu.device, kind: D3D12_COMMAND_LIST_TYPE_DIRECT, open: None }
}

/// Every kind of texture the title has, by its flags, and the layouts one can have.
fn kinds(textures: &Textures) -> Vec<(&'static str, Arc<Tex>, Vec<Layout>)> {
    let make = |format, flags| Arc::new(textures.make(Shape { dimension: 3, width: 64, height: 64, depth: 1, mips: 1, format, samples: 1, flags }).expect("a texture"));
    let depths = || vec![Layout::Home, Layout::Depth, Layout::DepthRead];
    vec![
        ("target", make(28, TARGET), vec![Layout::Home, Layout::Target]),
        ("written", make(28, UNORDERED), vec![Layout::Home, Layout::Written]),
        ("both", make(28, TARGET | UNORDERED), vec![Layout::Home, Layout::Target, Layout::Written]),
        ("depth", make(40, DEPTH), depths()),
        ("depth and stencil", make(20, DEPTH), depths()),
        ("depth no shader reads", make(40, DEPTH | DENIED), depths()),
    ]
}

/// Every union of these.
fn unions(bits: &[u32]) -> Vec<u32> {
    (1..1u32 << bits.len()).map(|n| bits.iter().enumerate().filter(|(i, _)| n >> i & 1 != 0).fold(0, |all, (_, b)| all | b)).collect()
}

fn is(b: &D3D12_TEXTURE_BARRIER) -> ([u32; 2], [u32; 2]) {
    ([b.SyncBefore.0 as u32, b.SyncAfter.0 as u32], [b.AccessBefore.0 as u32, b.AccessAfter.0 as u32])
}

/// Direct3D refuses a side for a stage that does nothing of what it names, and for that alone. (An access without a stage it takes: there we are
/// stricter, as nobody knows whom the card waits for then.)
#[test]
fn what_can_be_said_of_a_texture_at_home_is_what_direct3d_takes() {
    let Some(gpu) = Gpu::get() else { return };
    let textures = Textures::new(&gpu.device).expect("textures");
    let mut trial = trial(&gpu);
    let (_, tex, _) = &kinds(&textures)[1];
    let resource = Interface::as_raw(&tex.resource) as usize;
    let (mut taken, mut refused) = (0, 0);
    for sync in unions(&STAGES) {
        for access in unions(&[SRV, 0x400, 0x800]) {
            // (Written by hand: [`side`] would not let it by.)
            let mut b = barrier(resource, Layout::Home, Layout::Written, None, Who::default());
            (b.SyncBefore, b.AccessBefore) = (D3D12_BARRIER_SYNC(sync as i32), D3D12_BARRIER_ACCESS(access as i32));
            let takes = trial.takes(&[], &[b]).expect("a list");
            assert_eq!(takes, idle_stages(sync, access) == 0, "stages {sync:x}, accesses {access:x}");
            assert!(takes || !says_at_home((sync, access)), "stages {sync:x}, accesses {access:x}");
            *if takes { &mut taken } else { &mut refused } += 1;
        }
    }
    println!("{taken} sides taken, {refused} refused");
    assert!(taken > 100 && refused > 10_000);
}

/// Whatever was said of who was there and who comes, each change of layout of each kind of texture is one Direct3D takes.
#[test]
fn every_change_the_tracker_can_write_is_taken() {
    let Some(gpu) = Gpu::get() else { return };
    let textures = Textures::new(&gpu.device).expect("textures");
    let mut trial = trial(&gpu);
    // (Everything known of a texture since the last wait for everything, in every layout: what is left of it at home is on one side or the other.)
    let accesses = unions(&[0x8, UAV, 0x20, 0x40, SRV, 0x400, 0x800]);
    let mut whos: Vec<Option<Scope>> = vec![None, Some(NOBODY), Some(ANYBODY), Some(READERS)];
    for sync in unions(&STAGES) {
        for &access in &accesses {
            let who = (sync, access);
            whos.extend([Some(who), were_home(who), Some(both(who, READERS))]);
        }
    }
    let (mut lists, mut of) = (0, 0);
    for (name, tex, layouts) in kinds(&textures) {
        let resource = Interface::as_raw(&tex.resource) as usize;
        for (from, to) in layouts.iter().flat_map(|a| layouts.iter().map(move |b| (*a, *b))).filter(|(a, b)| a != b) {
            let mut seen = HashSet::new();
            for who in &whos {
                let b = barrier(resource, from, to, None, Who { before: *who, after: *who });
                of += 1;
                if seen.insert(is(&b)) {
                    lists += 1;
                    let said = is(&b);
                    assert!(trial.takes(&[], &[b]).expect("a list"), "{name}, {from:?} to {to:?}: {said:x?}");
                }
            }
        }
    }
    println!("{of} changes, {lists} different ones, all taken");
}

/// The same for waits for all memory: those of the title's words, those the tracker makes of who was there, and several made one.
#[test]
fn every_wait_is_one_direct3d_takes() {
    let Some(gpu) = Gpu::get() else { return };
    let mut trial = trial(&gpu);
    let few = |bits: &[u32]| -> Vec<u32> { bits.iter().enumerate().flat_map(|(i, a)| bits[i..].iter().map(move |b| a | b)).collect() };
    let done = few(&[0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x1_0000]);
    let mut sides: Vec<Scope> = few(&STAGES).iter().flat_map(|&s| done.iter().chain([&0]).map(move |&a| (s, a))).collect();
    // (The words as they are first: a stage for each access. `ALL` stands alone, as [`Wait::of`] sees to.)
    let has_stage = |w: &Scope| Wait::of([w.0; 2], [w.1; 2]) != Some(Wait::FULL) || w.0 == 1;
    sides.retain(|w| has_stage(w) && (w.0 & 1 == 0 || w.0 == 1));
    let mut lot = 1u64;
    let mut next = |of: usize| {
        lot = lot.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (lot >> 33) as usize % of
    };
    let (mut seen, mut taken, mut wider, mut refused) = (HashSet::new(), 0, Vec::new(), Vec::new());
    for i in 0..100_000 {
        let (a, b) = (if i < sides.len() { i } else { next(sides.len()) }, if (sides.len()..2 * sides.len()).contains(&i) { i - sides.len() } else { next(sides.len()) });
        let ((s0, a0), (s1, a1)) = (sides[a], sides[b]);
        let raw = Wait { sync: [s0, s1], access: [a0, a1] };
        if seen.insert((raw.sync, raw.access)) {
            // What is left as it was said is taken so; and behind "anything" nothing is made wider than it has to be. (Vertices, indices and numbers
            // never stay as they were said: shaders read them too, see [`Wait::of`].)
            let takes = trial.takes(&[raw.api()], &[]).expect("a list");
            assert!(!takes || idle_stages(s0, a0) | idle_stages(s1, a1) == 0, "{raw:x?}");
            if (a0 | a1) & (0x1 | 0x4 | 0x200) == 0 && (s0 | s1) & (0x4 | 0x800) == 0 {
                if raw.is_taken() && !takes {
                    refused.push(raw);
                }
                // (What tests write into a depth is always "anything", on purpose.)
                if a1 == 0 && a0 & 0x20 == 0 && takes && !raw.is_taken() {
                    wider.push(raw);
                }
                taken += usize::from(raw.is_taken());
            }
        }
        if let Some(w) = Wait::of(raw.sync, raw.access) && seen.insert((w.sync, w.access)) {
            if !trial.takes(&[w.api()], &[]).expect("a list") {
                refused.push(w);
            }
        }
        if i % 8 == 0 {
            let mut some = Waits::default();
            (0..5).for_each(|_| _ = Wait::of([sides[next(sides.len())].0, 0x10], [0, 0]).map(|w| some.add(w)));
            for _ in 0..5 {
                let ((s0, a0), (s1, a1)) = (sides[next(sides.len())], sides[next(sides.len())]);
                Wait::of([s0, s1], [a0, a1]).into_iter().for_each(|w| some.add(w));
            }
            assert!(trial.takes(&some.api().collect::<Vec<_>>(), &[]).expect("a list"), "{some:x?}");
        }
    }
    println!("{} different waits, {taken} of the title's as they are", seen.len());
    assert!(refused.is_empty(), "{} refused: {:x?}", refused.len(), &refused[..refused.len().min(30)]);
    assert!(wider.is_empty(), "{} wider than need be: {:x?}", wider.len(), &wider[..wider.len().min(30)]);
}

/// The title's words in any order, with targets bound and copies between them: every list closes. (The changes are the title's own way of speaking: a
/// stage for each access, as its layouts have it.)
#[test]
fn whatever_the_title_says_in_whatever_order_the_list_closes() {
    let Some(gpu) = Gpu::get() else { return };
    let textures = Textures::new(&gpu.device).expect("textures");
    let kinds = kinds(&textures);
    // Stages, access, layout, by kind of use; which textures take it.
    let reads = [(0x10, SRV, 6), (0x80, SRV, 6), (0x1000, SRV, 6), (0x90, SRV, 6), (0x8, SRV, 6), (0x200, 0x800, 8), (0x200, 0x400, 7), (0x210, SRV | 0x800, 0), (1, SRV, 6)];
    let depth = [(0x20, 0x20, 4), (0x20, 0x40, 5), (0x20 | 0x10, 0x40 | SRV, 5), (0x20 | 0x80, 0x40 | SRV, 5), (0x20 | 0x1000, 0x40 | SRV, 5)];
    let written = [(0x80, UAV, 3), (0x10, UAV, 3), (0x90, UAV | SRV, 3), (0x1000, UAV, 3)];
    let target = [(0x40, 0x8, 2), (0x40 | 0x10, 0x8 | SRV, 2)];
    let mut lot = 7u64;
    let mut next = |of: usize| {
        lot = lot.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (lot >> 33) as usize % of
    };
    let mut t = Tracker::default();
    let mut forms = HashSet::new();
    // SAFETY: lists of our own that never run.
    unsafe {
        let a: ID3D12CommandAllocator = gpu.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let l: ID3D12GraphicsCommandList7 = gpu.device.CreateCommandList::<_, _, ID3D12GraphicsCommandList>(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a, None).unwrap().cast().unwrap();
        let mut last = [(0u32, NO_ACCESS, UNDEFINED); 6];
        for list in 0..4000 {
            t.enter(true);
            t.exact = true;
            for _ in 0..30 {
                let k = next(kinds.len());
                let (_, tex, layouts) = &kinds[k];
                let mut can: Vec<(u32, u32, u32)> = reads.to_vec();
                can.push((0, NO_ACCESS, UNDEFINED));
                for (layout, these) in [(Layout::Depth, &depth[..]), (Layout::Written, &written), (Layout::Target, &target)] {
                    if layouts.contains(&layout) {
                        can.extend(these.iter().chain(these));
                    }
                }
                let all = Range::whole(tex);
                match next(12) {
                    0 => {
                        t.visit(tex, all);
                        t.emit(&l);
                        t.after_visit(tex, all);
                        t.memory();
                    }
                    1 => t.first(tex, all, false, true),
                    2 | 3 => {
                        let bound: Vec<Bound> = layouts[1..].iter().filter(|x| **x != Layout::Written).map(|x| Bound { tex: tex.clone(), range: all, layout: *x }).collect();
                        if !bound.is_empty() {
                            t.bind(&bound[next(bound.len())..][..1]);
                        }
                        t.emit_said(&l);
                    }
                    4 => t.bind(&[]),
                    5 => t.emit_said(&l),
                    _ => {
                        let comes = can[next(can.len())];
                        let was = std::mem::replace(&mut last[k], comes);
                        let words = Words { sync: [was.0, comes.0], access: [was.1, comes.1], layouts: [was.2, comes.2] };
                        if !t.state_for(tex, all, comes.2 == 3, !matches!(comes.2, 2 | 4), &words) {
                            t.wait(Wait::of(words.sync, words.access).unwrap_or(Wait::FULL));
                        }
                    }
                }
            }
            t.leave();
            t.emit(&l);
            for (_, c) in t.kept.each() {
                forms.extend(c.textures.iter().map(|b| (b.LayoutBefore.0, b.LayoutAfter.0, is(b))));
            }
            if l.Close().is_err() {
                panic!("list {list}: {}", t.refused(&gpu.device, D3D12_COMMAND_LIST_TYPE_DIRECT)[..4].join("\n"));
            }
            a.Reset().unwrap();
            l.Reset(&a, None).unwrap();
            if next(3) == 0 {
                t.segment();
            }
        }
    }
    println!("{} different changes, {:?}", forms.len(), t.counts);
    // (The very ones that were refused come by here: read by tests and by shaders, then changed.)
    assert!(forms.iter().any(|(_, _, (sync, access))| sync[0] == 0x10 && access[0] == SRV) && forms.len() > 60);
}

/// What the log says of a list that does not close names the barrier that is to blame.
#[test]
fn the_barrier_a_list_was_lost_for_is_named() {
    let Some(gpu) = Gpu::get() else { return };
    let textures = Textures::new(&gpu.device).expect("textures");
    let (_, tex, _) = &kinds(&textures)[3];
    let mut t = Tracker::default();
    let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
    gpu.run(|l| {
        t.enter(true);
        t.bind(&[Bound { tex: tex.clone(), range: Range::whole(tex), layout: Layout::Depth }]);
        t.emit_said(l);
        t.leave();
        t.emit(l);
        assert_eq!(t.kept.all, 2);
        let says = t.refused(&gpu.device, kind);
        assert!(says[0].starts_with("none of the 2 calls") && says.len() == 3 && says[1].contains("flags 2 layout 0>") && says[1].starts_with("call 0: "), "{says:#?}");
        // As the build of run 54 wrote it.
        let mut b = barrier(Interface::as_raw(&tex.resource) as usize, Layout::Home, Layout::Depth, None, Who::default());
        (b.SyncBefore, b.AccessBefore) = (D3D12_BARRIER_SYNC(0x30), D3D12_BARRIER_ACCESS(0x80));
        t.kept.keep(Call { waits: vec![Wait::FULL.api()], textures: vec![b] });
        let says = t.refused(&gpu.device, kind);
        assert_eq!(says.len(), 4, "{says:#?}");
        assert!(says[0].starts_with(&format!("Direct3D refuses, in call 2: tex{} 64x64 format 40", tex.id)) && says[0].contains("stages 30>20 accesses 80>20"), "{says:#?}");
    });
    // (A long list keeps its last ones, with their numbers.)
    t.enter(true);
    (0..Kept::MOST + 9).for_each(|_| t.kept.keep(Call { waits: vec![Wait::FULL.api()], textures: Vec::new() }));
    let numbers: Vec<_> = t.kept.each().map(|(n, _)| n).collect();
    assert_eq!((numbers.len(), numbers[0], *numbers.last().unwrap()), (Kept::MOST, 9, Kept::MOST + 8));
}
