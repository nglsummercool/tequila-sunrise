//! Both masks of the lamps' ray-traced shadows, put together by the card (or `TEQUILA_TEST_WARP=1`), against the same worked out here with fractions.
use super::super::lamps_join::CLEANS_SECOND;
use super::*;
use crate::engine::lamp_shadows::tests as title;
use crate::render::testgpu::committed;

/// Where the masks are in what is handed about: as in [`crate::engine::lamp_shadows::Masks`].
const FIRST_MAP: usize = 0;
const FIRST_ATLAS: usize = 1;
const SECOND_ATLAS: usize = 2;
const SECOND_MAP: usize = 3;
const ATLAS: usize = 4;
const UNTOUCHED: u8 = 0xab;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

/// A picture: its size in texels and the bytes of one.
type Of = ([u32; 2], u32);

struct Sheet {
    d: Desk,
    program: usize,
    objects: [usize; 5],
    of: [Of; 5],
}

impl Sheet {
    /// `tiles`: of a map; `places`: across and down, of the three atlases.
    fn new(name: &str, tiles: [u32; 2], places: [[u32; 2]; 3]) -> Option<Sheet> {
        if std::env::var_os("TEQUILA_TEST_WARP").is_some() && std::env::var("TEQUILA_D3D_DEBUG").is_ok_and(|v| v == "1") {
            let mut debug: Option<ID3D12Debug1> = None;
            // SAFETY: a plain question, in front of the first device.
            unsafe { D3D12GetDebugInterface(&mut debug).map(|()| debug.unwrap().EnableDebugLayer()) }.expect("the debug layer");
        }
        let code = compiled("cs_6_0", "[numthreads(1, 1, 1)] void main() {}")?;
        let data = Data::of(COMPUTE).written();
        let mut d = Desk::new(name, &[(CLEANS_SECOND[0], 3, 0, data, code)], &[Object { programs: vec![(5, CLEANS_SECOND[0])], parts: vec![] }])?;
        let layouts = [d.layout(127, &[], &[], &[]), d.layout(23, &[], &[], &[])];
        let program = d.m.take(0x130);
        put(program + 0xe8, layouts);
        put(program + 0x108, [0u8, 1, 0xff, 0xff]);
        put(program + 0x112, [4u8, 1]);
        put(program + 0x120, 1usize);
        let [a, b, to] = places.map(|p| (p.map(|n| 8 * n), 1));
        let of = [(tiles, 4), a, b, (tiles, 4), to];
        let objects = of.map(|([w, h], bytes)| api::plain([3, 0, 0, 0, w, 0, h, 1 | 1 << 16, if bytes == 4 { 42 } else { 62 }, 1, 0, 0, UNORDERED, 0], 0));
        objects.iter().for_each(|&o| assert!(d.r.texture(o, true).is_some()));
        Some(Sheet { d, program, objects, of })
    }

    fn copies(&self, i: usize, bytes: &ID3D12Resource, into: bool) {
        let ([w, h], each) = self.of[i];
        let tex = self.d.r.textures.get(self.objects[i]).unwrap();
        let format = DXGI_FORMAT(if each == 4 { 42 } else { 62 });
        self.d.gpu.copy_rows(&tex.resource, bytes, format, [w, h], (w * each).next_multiple_of(256), into);
    }

    fn put(&self, i: usize, texels: &[u8]) {
        let ([w, h], each) = self.of[i];
        let (row, pitch) = ((w * each) as usize, (w * each).next_multiple_of(256) as usize);
        let mut rows = vec![0u8; pitch * h as usize];
        texels.chunks(row).zip(rows.chunks_mut(pitch)).for_each(|(from, to)| to[..row].copy_from_slice(from));
        let buffer = committed(&self.d.gpu.device, D3D12_HEAP_TYPE_DEFAULT, rows.len() as u64, D3D12_RESOURCE_FLAG_NONE);
        self.d.gpu.write_buffer(&buffer, 0, &rows);
        self.copies(i, &buffer, true);
    }

    fn get(&self, i: usize) -> Vec<u8> {
        let ([w, h], each) = self.of[i];
        let (row, pitch) = ((w * each) as usize, (w * each).next_multiple_of(256) as usize);
        let buffer = committed(&self.d.gpu.device, D3D12_HEAP_TYPE_DEFAULT, (pitch * h as usize) as u64, D3D12_RESOURCE_FLAG_NONE);
        self.copies(i, &buffer, false);
        self.d.gpu.read_buffer(&buffer, 0, (pitch * h as usize) as u64).chunks(pitch).flat_map(|r| r[..row].to_vec()).collect()
    }

    /// The title's cleaning of the second mask, and its list ends.
    fn cleans(&mut self) {
        self.d.set(at::PROGRAM, self.program);
        self.d.raise(engine::table_bits(0) | engine::table_bits(1));
        // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
        unsafe { self.d.rec.dispatch([1, 1, 1], None) };
        self.d.rec.end();
    }

    /// Tiles of every kind, and bytes for the atlases. (Of the one that is written: a byte that would be seen.)
    fn fill(&self, dice: &mut Dice) -> [Vec<u8>; 5] {
        let places = |i: usize| self.of[i].0[0] / 8 * (self.of[i].0[1] / 8);
        let mut tiles = |atlas: usize| -> Vec<u8> {
            let count = self.of[FIRST_MAP].0.iter().product::<u32>();
            let tile = |dice: &mut Dice| match dice.next() % 12 {
                0 | 1 => 0,
                2 | 3 => 255,
                4 | 5 => dice.next() % 256,
                6 => 256 + places(atlas) + dice.next() % 3,
                7 => u32::MAX,
                _ => 256 + dice.next() % places(atlas),
            };
            (0..count).flat_map(|_| tile(dice).to_le_bytes()).collect()
        };
        let maps = [tiles(FIRST_ATLAS), tiles(SECOND_ATLAS)];
        let mut bytes = |i: usize| (0..self.of[i].0.iter().product::<u32>()).map(|_| dice.next() as u8).collect::<Vec<u8>>();
        let atlases = [bytes(FIRST_ATLAS), bytes(SECOND_ATLAS)];
        let [first_map, second_map] = maps;
        let [first_atlas, second_atlas] = atlases;
        let all = [first_map, first_atlas, second_atlas, second_map, vec![UNTOUCHED; self.of[ATLAS].0.iter().product::<u32>() as usize]];
        all.iter().enumerate().for_each(|(i, texels)| self.put(i, texels));
        all
    }

    fn all(&self) -> [Vec<u8>; 5] {
        std::array::from_fn(|i| self.get(i))
    }

    /// The texels of a place of an atlas.
    fn place<'a>(&self, all: &'a [Vec<u8>; 5], i: usize, place: u32) -> impl Iterator<Item = u8> + 'a {
        let row = self.of[i].0[0];
        let corner = place / (row / 8) * 8 * row + place % (row / 8) * 8;
        (0..64).map(move |n| all[i][(corner + n / 8 * row + n % 8) as usize])
    }

    /// What the card made of `before` is what it should be. How many tiles have texels, and how many of those found no room.
    fn compares(&self, before: &[Vec<u8>; 5], how: u32) -> [usize; 2] {
        let after = self.all();
        for i in [FIRST_MAP, FIRST_ATLAS, SECOND_ATLAS] {
            assert!(after[i] == before[i], "what is only read ({i}) stays as it was");
        }
        let places = |i: usize| self.of[i].0[0] / 8 * (self.of[i].0[1] / 8);
        let tile = |all: &[Vec<u8>; 5], i: usize, n: usize| u32::from_le_bytes(all[i][4 * n..][..4].try_into().unwrap());
        let both = |a: f64, b: f64| if how & 2 != 0 { a.min(b) } else { (a / 255.0 * b).round() };
        let first = |byte: u8| {
            let v = f64::from(byte >> 2) / 63.0;
            (255.0 * if how & 1 != 0 { v * v } else { v }).round()
        };
        let (mut taken, mut without) = (vec![false; places(ATLAS) as usize], 0);
        for n in 0..before[FIRST_MAP].len() / 4 {
            let (a, b, is) = (tile(before, FIRST_MAP, n), tile(before, SECOND_MAP, n), tile(&after, SECOND_MAP, n));
            let b = if b >= 256 + places(SECOND_ATLAS) { 255 } else { b };
            if a >= 256 + places(FIRST_ATLAS) {
                assert_eq!(is, a, "a tile the first pass has nothing for");
            } else if a == 0 || b == 0 {
                assert_eq!(is, 0);
            } else if a < 256 && b < 256 {
                assert_eq!(is, both(a.into(), b.into()) as u32, "{a} {b}");
            } else if is < 256 {
                without += 1;
                assert_eq!(is, both(a.min(255).into(), b.min(255).into()) as u32, "no room: {a} {b}");
            } else {
                let place = is - 256;
                assert!(!std::mem::replace(&mut taken[place as usize], true), "place {place} has two tiles");
                let firsts: Vec<f64> = if a < 256 { vec![a.into(); 64] } else { self.place(before, FIRST_ATLAS, a - 256).map(first).collect() };
                let seconds: Vec<f64> = if b < 256 { vec![b.into(); 64] } else { self.place(before, SECOND_ATLAS, b - 256).map(f64::from).collect() };
                for (i, texel) in self.place(&after, ATLAS, place).enumerate() {
                    assert_eq!(f64::from(texel), both(firsts[i], seconds[i]), "texel {i} of {a} {b}, how {how}");
                }
            }
        }
        let count = taken.iter().filter(|t| **t).count();
        assert!(taken[..count].iter().all(|t| *t), "places are taken from the first on");
        for place in count as u32..places(ATLAS) {
            assert!(self.place(&after, ATLAS, place).all(|t| t == UNTOUCHED), "place {place} is nobody's");
        }
        [count, without]
    }

    fn quiet(&self) {
        let said = self.d.gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }
}

/// `join` itself, with each way of putting them together, frame after frame, and an atlas that is too small.
#[test]
fn the_card_joins_both_masks_as_reckoned() {
    let mut dice = Dice(0x1234_5678_9abc_def1);
    // (A map that is no whole number of groups; rows of places that are no power of two.)
    for (tiles, places, full) in [([75, 41], [[40, 32], [24, 50], [64, 40]], false), ([32, 32], [[16, 16], [16, 16], [9, 11]], true), ([1, 1], [[1, 1], [1, 1], [1, 1]], false)] {
        let Some(mut sheet) = Sheet::new("lamps joined", tiles, places) else { return };
        let mut title = title::Image::new(sheet.objects);
        // (The pack's programs: the first mask's atlas has the root, and the product counts: 1. The others go past the title.)
        for how in [1, 0, 2, 3, 1, 0] {
            let before = sheet.fill(&mut dice);
            if how == 1 {
                title.arm(true);
                sheet.cleans();
                assert!(title.takes_joined(), "{}", sheet.d.r.line());
            } else {
                title.put(title::SECOND, 0);
                sheet.d.rec.end();
                assert!(sheet.joins_only(how));
                title.put(title::SECOND, 1);
            }
            let [count, without] = sheet.compares(&before, how);
            if tiles != [1, 1] {
                assert!(count > 90 && (without > 0) == full, "{count} {without}");
            }
            sheet.quiet();
        }
        sheet.d.quiet();
    }
}

impl Sheet {
    /// The dispatch of the title's with nothing to join behind it, and in the same list what [`Recorder::joins_lamps`] would do, in another way.
    fn joins_only(&mut self, how: u32) -> bool {
        self.d.set(at::PROGRAM, self.program);
        self.d.raise(engine::table_bits(0) | engine::table_bits(1));
        let [first_map, first_atlas, second_atlas, second_map, atlas] = self.objects;
        let masks = crate::engine::lamp_shadows::Masks { first_map, first_atlas, second_atlas, second_map, atlas };
        // SAFETY: as in [`Self::cleans`].
        let done = unsafe {
            self.d.rec.dispatch([1, 1, 1], None);
            self.d.rec.join(&masks, how)
        };
        self.d.rec.end();
        done.is_ok()
    }
}

/// At Low, without a second pass, when the scene is not ready, or with masks that are not as expected: nothing is written, and the light has the title's own.
#[test]
fn without_a_second_pass_nothing_is_touched() {
    let mut dice = Dice(77);
    let Some(mut sheet) = Sheet::new("lamps apart", [20, 12], [[16, 16]; 3]) else { return };
    let mut title = title::Image::new(sheet.objects);
    let before = sheet.fill(&mut dice);
    sheet.cleans();
    assert!(!title.takes_joined() && sheet.all() == before, "not installed");
    title.arm(true);
    sheet.cleans();
    assert!(title.takes_joined() && sheet.all() != before, "{}", sheet.d.r.line());
    let before = sheet.fill(&mut dice);
    title.arm(false);
    sheet.cleans();
    assert!(!title.takes_joined() && sheet.all() == before, "the scene was not ready");
    for (at, value, usual) in [(title::TRACED, 0, 1), (title::SECOND, 0, 1), (title::PAIRS, 1, 0)] {
        title.put(at, value);
        title.arm(true);
        sheet.cleans();
        assert!(!title.takes_joined() && sheet.all() == before, "{at:#x}");
        title.put(at, usual);
    }
    // The title's program had no pipeline: what it should have cleaned is not joined.
    title.arm(true);
    sheet.cleans();
    assert!(title.takes_joined());
    let before = sheet.fill(&mut dice);
    title.arm(true);
    let program = std::mem::replace(&mut sheet.program, 0);
    // SAFETY: the context's thread.
    unsafe { sheet.d.rec.joins_lamps(false) };
    sheet.program = program;
    assert!(!title.takes_joined() && sheet.all() == before);
    drop(title);
    // Other sizes, another format, one mask twice.
    let odd = |shape: [u32; 14]| {
        let o = api::plain(shape, 0);
        assert!(sheet.d.r.texture(o, true).is_some());
        o
    };
    let of = |w: u32, h: u32, format: u32, mips: u32| [3, 0, 0, 0, w, 0, h, 1 | mips << 16, format, 1, 0, 0, UNORDERED, 0];
    let bad = [(FIRST_MAP, odd(of(20, 13, 42, 1))), (FIRST_ATLAS, odd(of(128, 128, 61, 1))), (SECOND_ATLAS, odd(of(128, 128, 62, 2))), (ATLAS, odd(of(4, 128, 62, 1))), (ATLAS, sheet.objects[FIRST_ATLAS])];
    for (i, object) in bad {
        let mut masks = sheet.objects;
        masks[i] = object;
        let title = title::Image::new(masks);
        title.arm(true);
        sheet.cleans();
        assert!(!title.takes_joined() && sheet.all() == before, "{i}");
    }
    sheet.quiet();
}

/// What a frame's joining costs the card: so many in one list, by its own clock. (`--ignored`; a map and atlases as large as the PS5 Pro's settings have.)
#[test]
#[ignore = "a measurement"]
fn what_joining_costs() {
    let mut dice = Dice(5);
    let Some(mut sheet) = Sheet::new("lamps cost", [640, 640], [[512, 576]; 3]) else { return };
    let before = sheet.fill(&mut dice);
    // Three kinds of frames: nothing but tiles of one value, as many texels as in the tests, and every tile.
    let of = |f: &dyn Fn(usize) -> u32| (0..640 * 640).flat_map(|n| f(n).to_le_bytes()).collect::<Vec<u8>>();
    let kinds = [("tiles of one value", of(&|_| 255), of(&|_| 200)), ("tiles of every kind", before[FIRST_MAP].clone(), before[SECOND_MAP].clone()), ("texels everywhere", of(&|n| 256 + n as u32 % 294_912), of(&|n| 256 + n as u32 * 7 % 294_912))];
    for (name, first, second) in kinds {
        sheet.put(FIRST_MAP, &first);
        sheet.put(SECOND_MAP, &second);
        let device = sheet.d.gpu.device.clone();
        // SAFETY: plain creations, and a list that is ended below.
        let ms = unsafe {
            let mut heap: Option<ID3D12QueryHeap> = None;
            device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut heap).unwrap();
            let heap = heap.unwrap();
            let to = committed(&device, D3D12_HEAP_TYPE_DEFAULT, 256, D3D12_RESOURCE_FLAG_NONE);
            sheet.d.rec.end();
            sheet.joins_open();
            // (The first one goes past the clock: it makes the programs, and the map it reads is the one that was put there.)
            let list = sheet.d.rec.held_list();
            list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            for _ in 0..TIMES {
                sheet.joins_open();
            }
            sheet.d.rec.tracker.emit(&list);
            list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &to, 0);
            drop(list);
            sheet.d.rec.end();
            let ticks: Vec<u64> = sheet.d.gpu.read_buffer(&to, 0, 16).chunks(8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).collect();
            (ticks[1] - ticks[0]) as f64 / sheet.d.gpu.queue.GetTimestampFrequency().unwrap() as f64 * 1000.0 / f64::from(TIMES)
        };
        println!("{name}: {ms:.4} ms");
    }
}
const TIMES: u32 = 40;

impl Sheet {
    unsafe fn joins_open(&mut self) {
        let [first_map, first_atlas, second_atlas, second_map, atlas] = self.objects;
        self.d.set(at::PROGRAM, self.program);
        self.d.raise(engine::table_bits(0) | engine::table_bits(1));
        // SAFETY: as in [`Self::cleans`].
        unsafe {
            self.d.rec.dispatch([1, 1, 1], None);
            self.d.rec.join(&crate::engine::lamp_shadows::Masks { first_map, first_atlas, second_atlas, second_map, atlas }, 0).unwrap();
        }
    }
}
