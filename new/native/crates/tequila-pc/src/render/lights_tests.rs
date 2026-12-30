//! The distant lights ([`super::super::lights`]) make the same picture whether the card reads them where they lie or in a copy of its own.
use super::*;

const FIRST: u64 = 0x7_0000_0000;
const APART: u64 = 0x2_0000;
const LEN: u64 = 0x1_7a60;
const BUFFERS: usize = 6;
/// As in the title's program: the first words say where the rest lies (here: at the very end, so that a copy that is too short shows).
const SHOWS_ROW: &str = "
    cbuffer W : register(b0) { uint4 w[1]; };
    ByteAddressBuffer lights : register(t2, space1);
    struct O { float4 at : SV_Position; float4 colour : TEXCOORD0; };
    O main(uint v : SV_VertexID, uint i : SV_InstanceID) {
        uint c = lights.Load(lights.Load(4) + 4 * i);
        float2 p = float2(i, w[0].x) + float2(v == 1 || v == 2 || v == 4, v == 2 || v == 4 || v == 5);
        O o;
        o.at = float4(p.x / 4 - 1, 1 - p.y / 4, 0.5, 1);
        o.colour = float4(c & 255, c >> 8 & 255, c >> 16 & 255, c >> 24) / 255.0;
        return o;
    }";
const AS_IT_IS: &str = "float4 main(float4 at : SV_Position, float4 colour : TEXCOORD0) : SV_Target { return colour; }";

/// (What is asked for is read from the environment once: so a process of its own draws the new way.)
#[test]
fn distant_lights_look_the_same_from_the_cards_own_memory() {
    const NEAR: &str = "LARP_X_LIGHTS";
    let near = std::env::var(NEAR).is_ok_and(|v| v == "1");
    if !near {
        let name = module_path!().split_once("::").unwrap().1.to_owned() + "::distant_lights_look_the_same_from_the_cards_own_memory";
        let run = std::process::Command::new(std::env::current_exe().unwrap()).args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"]).env(NEAR, "1").output().unwrap();
        let says = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success() && says.contains("1 passed"), "{says}");
        println!("{says}");
    }
    let (Some(rows), Some(pixels), Some(picture)) = (compiled("vs_6_0", SHOWS_ROW), compiled("ps_6_0", AS_IT_IS), compiled("cs_6_0", READS_PICTURE)) else { return };
    const NUMBERS: u8 = 5;
    let a = u32::from(TABLE_A);
    let of_rows = || Data { words: vec![[0, u32::from(NUMBERS), FROM_CONSTANTS, 0]], roots: [vec![], vec![2], vec![]], ..Data::of(VERTEX) }.written();
    let programs = [
        (super::super::lights::LIGHTS, 1, 0, of_rows(), rows.clone()),
        (0x51, 1, 0, of_rows(), rows),
        (0x52, 2, 0, Data::of(PIXEL).written(), pixels),
        (0x54, 3, 0, Data { srvs: vec![[0, a, 0, 2]], roots: [vec![], vec![], vec![ROOT_UAV]], ..Data::of(COMPUTE) }.written(), picture),
    ];
    let of = |program: u64| {
        let mut o = drawing(3, 0x52, true);
        o.programs[0] = (0, program);
        o.parts.retain(|p| p.0 != 12);
        o
    };
    let Some(mut d) = Desk::new("lights", &programs, &[of(super::super::lights::LIGHTS), of(0x51), Object { programs: vec![(5, 0x54)], parts: vec![] }]) else { return };
    let [lights, other] = [1usize, 2].map(|object| {
        let p = d.m.take(0x40);
        put(p + 0x1d, 0x80u8);
        put(p + 0x38, object);
        p
    });
    let layout = d.m.take(0x90);
    put(layout + 0x50, [0xffu8; 4]);
    put(layout + 0x56, [NUMBERS, 1]);
    put(layout + 0x58, [2u8, 1]);
    put(layout + 0x80, lights);
    d.set(at::LAYOUT, layout);
    let of_dispatches = d.layout(1, &[(6, 0)], &[], &[]);
    let compute = d.m.take(0x130);
    put(compute + 0xe8, of_dispatches);
    put(compute + 0x108, [TABLE_A, 0xff, 0xff, 0xff]);
    put(compute + 0x112, [ROOT_UAV, 1]);
    put(compute + 0x120, 3usize);
    d.set(Pipe::Compute.values().3, RESULTS);
    let shape = |format, flags| [3, 0, 0, 0, 8, 0, 8, 1 | 1 << 16, format, 1, 0, 0, flags, 0u32];
    let [colour, depth] = [(28, TARGET), (40, DEPTH)].map(|(format, flags)| api::plain(shape(format, flags), 0));
    let (onto, deep) = (d.onto(0, colour, false, None), d.onto(0, depth, true, None));
    d.r.views.own(30, colour, &shape(28, TARGET), None, false);
    d.set(at::TARGETS, onto);
    d.set(at::TARGET_COUNT, 1u32);
    d.set(at::DEPTH, deep);
    d.set(at::VIEWPORT, [0f32, 0.0, 8.0, 8.0, 0.0, 1.0]);
    d.set(at::SCISSOR, [0i32, 0, 8, 8]);
    d.set(at::TOPOLOGY, 4u8);
    let address = |b: usize| FIRST + APART * b as u64;
    for b in 0..=BUFFERS {
        d.r.space.hold(address(b), LEN).expect("memory");
        d.write(address(b), &[7, (LEN - 32) as u32]);
    }
    let barrier = |d: &mut Desk, from: u32, to: u32| {
        let record = d.m.take(64);
        put(record + 0x10, [from, to]);
        put(record + 0x18, colour);
        put(record + 0x20, [u32::MAX, 0, 0, 0, 0, 0]);
        let b = engine::GRAPHICS_BLOCK;
        d.set(b + block::GROUPS, [1u32, 1]);
        d.set(b + block::GROUPS + 8, record);
        d.set(b + block::GROUP_COUNT, 1u32);
    };
    let word = |round: usize, b: usize, i: usize| (0xff00_0000 | (round * 37 + 11 * b + 3 * i) as u32 & 0xff | ((b * 40 + i) as u32) << 8 | ((round * 5 + 7 * i) as u32 & 0xff) << 16, 4 * i);
    let (constants, shader) = (Pipe::Graphics.values().1, Pipe::Graphics.values().2);
    let (mut lit, mut copied_at_most) = (0u64, 0u64);
    for round in 0..120usize {
        // Which buffer each of the eight rows shows; one is another program's ([`BUFFERS`]). The same first one brings others behind it from round to round, and
        // some come twice in a list, with the other program between.
        let shows: [usize; 8] = match round % 4 {
            0 => [0, 1, 2, BUFFERS, 0, 1, 3, 2],
            1 => [0, 1, BUFFERS, 1, 0, 2, 3, 3],
            2 => [3, 4, 5, BUFFERS, 5, 3, 0, 4],
            _ => [0, 4, 1, 5, BUFFERS, 0, 2, 3],
        };
        let write = |d: &Desk, b: usize| {
            let row: Vec<u32> = (0..8).map(|i| word(round, b, i).0).collect();
            d.write(address(b) + LEN - 32, &row);
        };
        // (Every other buffer is written before its draws are recorded, the rest only before the list is given away.)
        (0..=BUFFERS).filter(|b| b % 2 == 0).for_each(|b| write(&d, b));
        for (y, &b) in shows.iter().enumerate() {
            d.set(at::PIPELINE, if b == BUFFERS { other } else { lights });
            d.raise(engine::PIPELINE | engine::TARGETS);
            d.set(constants, y as u32);
            d.set(shader, address(b));
            // SAFETY: the context is as the engine leaves it before a draw, and this is its thread.
            unsafe { d.rec.draw(Work::Vertices { count: 6, instances: 8, first: 0 }) };
            lit += u64::from(b != BUFFERS);
        }
        (0..=BUFFERS).filter(|b| b % 2 == 1).for_each(|b| write(&d, b));
        copied_at_most += BUFFERS as u64;
        barrier(&mut d, 2, 6);
        d.set(at::PROGRAM, compute);
        d.bind(0, 6, d.record(30));
        d.raise(engine::table_bits(0));
        // SAFETY: as above.
        unsafe { d.rec.dispatch([1, 1, 1], None) };
        let got = d.results(64);
        barrier(&mut d, 6, 2);
        d.rec.tell();
        d.r.frame();
        for (y, &b) in shows.iter().enumerate() {
            let want: Vec<u32> = (0..8).map(|i| word(round, b, i).0).collect();
            assert_eq!(got[8 * y..8 * y + 8], want, "round {round}, row {y}, buffer {b}, near: {near}");
        }
    }
    assert_eq!((d.count(|c| &c.draws), d.count(|c| &c.left_out)), (960, 0), "{} | {}", d.r.line(), d.gpu.complaints().join(" | "));
    let line = super::super::lights::line();
    println!("near: {near}{line}");
    if near {
        assert!(line.contains(&format!("{lit} draws read the card's own memory")) && line.contains(" 0 draws as before"), "{line}");
        let copied: u64 = line.split("memory, ").nth(1).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap();
        assert!(copied >= 4 * 120 && copied <= copied_at_most, "{line}");
    } else {
        assert!(line.is_empty(), "{line}");
    }
    d.quiet();
}
