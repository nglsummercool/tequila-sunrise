//! The larger picture made smaller: the sizes and parts it goes by, the numbers on the card against the same reckoned here, and what it costs.
use super::super::testgpu::{Gpu, committed};
use super::*;

const HALVES: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;

/// [`place`] and [`record`] for a test that has no texture of the engine's.
pub(in super::super) fn place_of(device: &ID3D12Device, large: [u32; 2]) -> ID3D12Resource {
    place_for(device, HALVES, large).unwrap()
}

pub(in super::super) fn smaller(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, from: (&ID3D12Resource, [u32; 2]), out: (&ID3D12Resource, DXGI_FORMAT), size: [u32; 2], sharp: f32) {
    record_into(device, list, from, out, size, sharp);
}

#[test]
fn sizes_and_parts_go_by_the_larger_picture() {
    assert_eq!([factor_of("1.5"), factor_of(" 2 "), factor_of("1"), factor_of("3"), factor_of("x")], [Some(1.5), Some(2.0), None, None, None]);
    let by = |f, size| larger_by(f, size);
    assert_eq!([by(Some(1.5), [2560, 1440]), by(Some(2.0), [1920, 1080]), by(None, [2560, 1440])], [Some([3840, 2160]), Some([3840, 2160]), None]);
    // (No whole number, larger than a texture, nothing at all.)
    assert_eq!([by(Some(1.5), [2561, 1440]), by(Some(2.0), [16000, 900]), by(Some(2.0), [0, 900])], [None; 3]);
    // The menu's "quality", two thirds of 2160 lines, is all of 1440, and no mode draws more than the engine's picture.
    if asked() == Some(1.5) {
        assert_eq!([part_of_ours(2.0 / 3.0), part_of_ours(1.0), part_of_ours(0.5)], [1.0, 1.0, 0.75]);
    } else {
        assert_eq!(part_of_ours(0.5), 0.5);
    }
    // What the engine marks for all of 1440 lines becomes what it marks for two thirds of 2160, and none gets below its least.
    assert!((mark_by(Some(1.5), -1.0) + 1.585).abs() < 1e-3);
    assert_eq!([mark_by(Some(1.5), -1.9), mark_by(Some(2.0), 0.0), mark_by(Some(2.0), 0.5), mark_by(None, -1.0), mark_by(Some(1.5), -2.5)], [-2.0, 0.0, 0.5, -1.0, -2.5]);
}

fn half(f: f32) -> u16 {
    let f = f.clamp(0.0, 65504.0);
    if f < 6.103_515_6e-5 { (f * 16_777_216.0).round() as u16 } else { (((f.to_bits() + 0x1000) >> 13) - 0x1_C000) as u16 }
}

fn number(h: u16) -> f32 {
    if h & 0x7C00 == 0 { f32::from(h & 0x3FF) / 16_777_216.0 } else { f32::from_bits((u32::from(h & 0x7FFF) + 0x1_C000) << 13) }
}

/// A picture of light like a street at evening: slopes, hard edges aslant, thin wires, noise, lamps and glints far above white.
fn street([w, h]: [u32; 2], x: u32, y: u32) -> [f32; 3] {
    let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
    let hash = |a: u32, b: u32| {
        let n = (a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77)).wrapping_mul(0xC2B2_AE3D);
        ((n ^ n >> 15) & 0xFFFF) as f32 / 65535.0
    };
    let mut l = 0.05 + 0.4 * v * v + 0.02 * hash(x / 3, y / 3);
    if (x * 3 + y * 7) / 160 % 2 == 0 {
        l *= 0.25;
    }
    if (x * 5 + y * 2) % 97 < 3 {
        l = 0.01;
    }
    let mut c = [l, l * (0.8 + 0.2 * u), l * (1.1 - 0.4 * u)];
    let (cx, cy) = (x / 120 * 120 + 60, y / 120 * 120 + 60);
    let far = ((x as f32 - cx as f32).powi(2) + (y as f32 - cy as f32).powi(2)).sqrt();
    if hash(cx, cy) > 0.6 && far < 9.5 {
        c = [40.0, 26.0, 9.0];
    }
    if hash(x, y ^ 0x5555) > 0.9995 {
        c = [90.0; 3];
    }
    c
}

struct Bench {
    gpu: Gpu,
    made: Made,
    from: ID3D12Resource,
    to: ID3D12Resource,
    large: [u32; 2],
    size: [u32; 2],
}

impl Bench {
    fn new(large: [u32; 2], size: [u32; 2], of: impl Fn(u32, u32) -> [f32; 3]) -> Option<(Bench, Vec<[f32; 3]>)> {
        let gpu = Gpu::get()?;
        let pitch = (large[0] * 8).next_multiple_of(256);
        let mut bytes = vec![0u8; (pitch * large[1]) as usize];
        let mut all = Vec::new();
        for y in 0..large[1] {
            for x in 0..large[0] {
                let c = of(x, y).map(half);
                let at = (y * pitch + x * 8) as usize;
                for (i, n) in c.into_iter().chain([0x3C00]).enumerate() {
                    bytes[at + 2 * i..at + 2 * i + 2].copy_from_slice(&n.to_le_bytes());
                }
                all.push(c.map(number));
            }
        }
        let upload = committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, bytes.len() as u64, D3D12_RESOURCE_FLAG_NONE);
        gpu.write_buffer(&upload, 0, &bytes);
        let [from, to] = [large, size].map(|s| texture(&gpu.device, s, HALVES).unwrap());
        gpu.copy_rows(&from, &upload, HALVES, large, pitch, true);
        let made = made(&gpu.device).unwrap();
        Some((Bench { gpu, made, from, to, large, size }, all))
    }

    fn record(&mut self, l: &ID3D12GraphicsCommandList7, sharp: f32) {
        let constants = [self.size[0], self.size[1], self.large[0], self.large[1], sharp.to_bits(), HIGH.to_bits()];
        let number = DXGI_FORMAT_R32_FLOAT;
        turn(l, &self.made.middle, Is::Home, Is::Written);
        self.made.measure.run(&self.gpu.device, l, &constants, &[Some((&self.from, HALVES)), None], &[(&self.made.middle, number)], [1, 1]);
        turn(l, &self.made.middle, Is::Written, Is::Read);
        self.made.shrink.run(&self.gpu.device, l, &constants, &[Some((&self.from, HALVES)), Some((&self.made.middle, number))], &[(&self.to, HALVES)], self.size.map(|s| s.div_ceil(BLOCK)));
        turn(l, &self.made.middle, Is::Read, Is::Home);
    }

    fn picture(&self, texture: &ID3D12Resource) -> Vec<[f32; 4]> {
        let pitch = (self.size[0] * 8).next_multiple_of(256);
        let back = committed(&self.gpu.device, D3D12_HEAP_TYPE_DEFAULT, u64::from(pitch * self.size[1]), D3D12_RESOURCE_FLAG_NONE);
        self.gpu.copy_rows(texture, &back, HALVES, self.size, pitch, false);
        let got = self.gpu.read_buffer(&back, 0, u64::from(pitch * self.size[1]));
        let at = |x: u32, y: u32| [0, 2, 4, 6].map(|i| (y * pitch + x * 8 + i) as usize).map(|i| number(u16::from_le_bytes([got[i], got[i + 1]])));
        (0..self.size[1]).flat_map(|y| (0..self.size[0]).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect()
    }
}

fn most(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2])
}

/// The texels under a pixel and how much of it each covers.
fn under(large: [u32; 2], size: [u32; 2], x: u32, y: u32) -> Vec<(usize, f32)> {
    let by = [large[0] as f32 / size[0] as f32, large[1] as f32 / size[1] as f32];
    let [fx, fy] = [x as f32 * by[0], y as f32 * by[1]];
    let part = |first: f32, by: f32, t: u32| ((first + by).min(t as f32 + 1.0) - first.max(t as f32)).max(0.0);
    let mut all = Vec::new();
    for ty in fy as u32..(fy + by[1]).ceil() as u32 {
        for tx in fx as u32..(fx + by[0]).ceil() as u32 {
            all.push(((ty * large[0] + tx) as usize, part(fx, by[0], tx) * part(fy, by[1], ty) / (by[0] * by[1])));
        }
    }
    all
}

#[test]
fn the_card_makes_the_mean_it_should_and_sharpens_as_the_program_for_one_picture() {
    for (large, size) in [([960u32, 540u32], [640u32, 360u32]), ([640, 360], [320, 180])] {
        let Some((mut b, all)) = Bench::new(large, size, |x, y| street(large, x, y)) else { return };
        let run = |b: &mut Bench, sharp: f32| {
            let gpu = Gpu { device: b.gpu.device.clone(), queue: b.gpu.queue.clone() };
            gpu.run(|l| {
                turn(l, &b.from, Is::Home, Is::Read);
                turn(l, &b.to, Is::Home, Is::Written);
                b.record(l, sharp);
                turn(l, &b.from, Is::Read, Is::Home);
                turn(l, &b.to, Is::Written, Is::Home);
            });
            b.picture(&b.to)
        };
        let plain = run(&mut b, 0.0);
        // The middle brightness as the program takes it, of 32 by 32 places between the texels.
        let texel = |x: i64, y: i64| all[(y.clamp(0, i64::from(large[1]) - 1) * i64::from(large[0]) + x.clamp(0, i64::from(large[0]) - 1)) as usize];
        let mut sum = 0.0f64;
        for j in 0..32 {
            for i in 0..32 {
                let (x, y) = ((i as f32 + 0.5) / 32.0 * large[0] as f32 - 0.5, (j as f32 + 0.5) / 32.0 * large[1] as f32 - 0.5);
                let (tx, ty, fx, fy) = (x.floor() as i64, y.floor() as i64, x.fract(), y.fract());
                let c = [0, 1, 2].map(|k| {
                    texel(tx, ty)[k] * (1.0 - fx) * (1.0 - fy) + texel(tx + 1, ty)[k] * fx * (1.0 - fy) + texel(tx, ty + 1)[k] * (1.0 - fx) * fy + texel(tx + 1, ty + 1)[k] * fx * fy
                });
                sum += f64::from(most(c).clamp(1e-5, 65504.0).log2());
            }
        }
        let middle = (sum / 1024.0).exp2() as f32;
        let knee = middle * HIGH;
        let bent = |m: f32| if m <= knee { 1.0 } else { (knee + knee * (m - knee) / m) / m };
        let straight = |m: f32| if m <= knee { 1.0 } else { ((knee + knee * (m - knee) / (2.0 * knee - m).max(knee * 1e-6)) / m).min(65504.0 / m) };
        let (mut worst, mut n) = (0.0f32, 0);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let mut s = [0.0f32; 3];
                for (i, part) in under(large, size, x, y) {
                    let q = part * bent(most(all[i]));
                    s = [0, 1, 2].map(|k| s[k] + all[i][k] * q);
                }
                let back = straight(most(s));
                let got = plain[(y * size[0] + x) as usize];
                for k in 0..3 {
                    worst = worst.max((got[k] - s[k] * back).abs() / (s[k] * back).max(1e-3));
                }
                assert_eq!(got[3], 1.0);
                n += 1;
            }
        }
        println!("{large:?} to {size:?}: middle {:.4}, {n} pixels, worst off by {:.4} of its value", middle, worst);
        assert!(worst < 0.01, "{worst}");
        // Sharpened in the same go as by the program for one picture behind it.
        let sharp = run(&mut b, 0.3);
        let mut pass = Pass::new(&b.gpu.device, include_bytes!("../../shaders/rcas_hdr.dxbc"), 4, 1, 1).unwrap();
        let [smaller, twice] = [(); 2].map(|_| texture(&b.gpu.device, size, HALVES).unwrap());
        let gpu = Gpu { device: b.gpu.device.clone(), queue: b.gpu.queue.clone() };
        gpu.run(|l| {
            turn(l, &b.from, Is::Home, Is::Read);
            turn(l, &smaller, Is::Home, Is::Written);
            turn(l, &twice, Is::Home, Is::Written);
            std::mem::swap(&mut b.to, &mut smaller.clone());
            let to = std::mem::replace(&mut b.to, smaller.clone());
            b.record(l, 0.0);
            b.to = to;
            turn(l, &smaller, Is::Written, Is::Read);
            pass.run(&b.gpu.device, l, &[size[0], size[1], 0.3f32.to_bits(), 0], &[Some((&smaller, HALVES))], &[(&twice, HALVES)], size.map(|s| s.div_ceil(8)));
            turn(l, &b.from, Is::Read, Is::Home);
            turn(l, &smaller, Is::Read, Is::Home);
            turn(l, &twice, Is::Written, Is::Home);
        });
        let two = b.picture(&twice);
        let off = sharp.iter().zip(&two).flat_map(|(a, b)| (0..3).map(move |k| (a[k] - b[k]).abs() / b[k].max(1e-2))).fold(0.0f32, f32::max);
        let moved = sharp.iter().zip(&plain).filter(|(a, b)| (a[0] - b[0]).abs() > 0.02 * b[0]).count();
        println!("sharpened: worst off by {off:.4} of its value, {moved} pixels moved by the sharpening");
        assert!(off < 0.02 && moved > 1000, "{off} {moved}");
        assert!(gpu.complaints().is_empty(), "{:?}", gpu.complaints());
    }
}

/// How the picture on the screen compares with that of the longer way: every texel through the tone curve at the large size, then the mean as light.
#[test]
fn the_screen_shows_nearly_what_the_longer_way_shows() {
    let (large, size) = ([1920u32, 1080u32], [1280u32, 720u32]);
    let Some((mut b, all)) = Bench::new(large, size, |x, y| street(large, x, y)) else { return };
    let gpu = Gpu { device: b.gpu.device.clone(), queue: b.gpu.queue.clone() };
    gpu.run(|l| {
        turn(l, &b.from, Is::Home, Is::Read);
        turn(l, &b.to, Is::Home, Is::Written);
        b.record(l, 0.0);
        turn(l, &b.from, Is::Read, Is::Home);
        turn(l, &b.to, Is::Written, Is::Home);
    });
    let ours = b.picture(&b.to);
    let middle = (all.iter().map(|c| f64::from(most(*c).max(1e-5).log2())).sum::<f64>() / all.len() as f64).exp2() as f32;
    let pq = |nits: f32| {
        let p = (nits.clamp(0.0, 10000.0) / 10000.0).powf(0.159_301_76);
        ((0.835_937_5 + 18.851_563 * p) / (1.0 + 18.6875 * p)).powf(78.84375) * 1023.0
    };
    // White at 200 nits where the middle is 0.18 of it, bent towards the screen's 420 from half of that on.
    for (name, peak) in [("a screen of 420 nits", 420.0f32), ("of 1000", 1000.0)] {
        let curve = |l: f32| {
            let n = l / middle * 0.18 * 200.0;
            let knee = peak * 0.5;
            if n < knee { n } else { knee + (peak - knee) * (1.0 - (-(n - knee) / (peak - knee)).exp()) }
        };
        let (mut sums, mut worst, mut far) = ([0.0f64; 2], [0.0f32; 2], [0u32; 2]);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let under = under(large, size, x, y);
                let truth = pq(under.iter().map(|&(i, w)| curve(all[i][1]) * w).sum());
                let linear = curve(under.iter().map(|&(i, w)| all[i][1] * w).sum());
                for (n, got) in [pq(curve(ours[(y * size[0] + x) as usize][1])), pq(linear)].into_iter().enumerate() {
                    let d = (got - truth).abs();
                    sums[n] += f64::from(d);
                    worst[n] = worst[n].max(d);
                    far[n] += u32::from(d > 8.0);
                }
            }
        }
        let n = f64::from(size[0] * size[1]);
        println!("{name}: off by {:.3} of 1023 steps in the mean, {:.0} at most, {:.3} % of the pixels by more than 8 (the plain mean: {:.3}, {:.0}, {:.3} %)", sums[0] / n, worst[0], f64::from(far[0]) / n * 100.0, sums[1] / n, worst[1], f64::from(far[1]) / n * 100.0);
        assert!(sums[0] / n < 2.0);
    }
}

/// To measure, not a check: what it costs at the player's size, beside RCAS alone at that size (what runs there without the larger picture).
#[test]
#[ignore = "to measure"]
fn what_the_smaller_picture_costs() {
    let (large, size) = ([3840u32, 2160u32], [2560u32, 1440u32]);
    let Some((mut b, _)) = Bench::new(large, size, |x, y| street(large, x, y)) else { return };
    let gpu = Gpu { device: b.gpu.device.clone(), queue: b.gpu.queue.clone() };
    let mut heap: Option<ID3D12QueryHeap> = None;
    // SAFETY: a plain creation.
    unsafe { gpu.device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut heap) }.unwrap();
    let queries = heap.unwrap();
    let back = committed(&gpu.device, D3D12_HEAP_TYPE_READBACK, 256, D3D12_RESOURCE_FLAG_NONE);
    // SAFETY: a queue that lives.
    let rate = unsafe { gpu.queue.GetTimestampFrequency() }.unwrap() as f64;
    let mut rcas = Pass::new(&gpu.device, include_bytes!("../../shaders/rcas_hdr.dxbc"), 4, 1, 1).unwrap();
    let other = texture(&gpu.device, size, HALVES).unwrap();
    let mut took: Vec<Vec<f64>> = vec![Vec::new(); 3];
    for round in 0..60 {
        for (n, all) in took.iter_mut().enumerate() {
            gpu.run(|l| {
                turn(l, &b.from, Is::Home, Is::Read);
                turn(l, &b.to, Is::Home, Is::Written);
                turn(l, &other, Is::Home, Is::Read);
                // SAFETY: an open list; the queries live until it has run.
                unsafe { l.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0) };
                for _ in 0..4 {
                    match n {
                        0 => b.record(l, 0.0),
                        1 => b.record(l, 0.3),
                        _ => rcas.run(&gpu.device, l, &[size[0], size[1], 0.3f32.to_bits(), 0], &[Some((&other, HALVES))], &[(&b.to, HALVES)], size.map(|s| s.div_ceil(8))),
                    }
                    turn(l, &b.to, Is::Written, Is::Written);
                }
                // SAFETY: as above.
                unsafe {
                    l.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                    l.ResolveQueryData(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
                }
                turn(l, &b.from, Is::Read, Is::Home);
                turn(l, &b.to, Is::Written, Is::Home);
                turn(l, &other, Is::Read, Is::Home);
            });
            let mut at = std::ptr::null_mut();
            // SAFETY: a buffer of 256 bytes whose work is over.
            let words = unsafe {
                back.Map(0, None, Some(&mut at)).unwrap();
                let words = at.cast::<[u64; 2]>().read();
                back.Unmap(0, None);
                words
            };
            if round >= 10 {
                all.push((words[1] - words[0]) as f64 / rate * 1e6 / 4.0);
            }
        }
    }
    for (name, mut all) in ["smaller", "smaller and sharpened", "RCAS alone at 2560x1440"].into_iter().zip(took) {
        all.sort_by(f64::total_cmp);
        println!("SHRINK {name}: {:.1} us (least {:.1})", all[all.len() / 2], all[0]);
    }
}

/// Every mode of the menu at a window of 2560x1440: what is drawn, and what DLSS makes of it.
#[test]
fn with_steps_a_lower_mode_draws_less_and_only_native_is_made_larger() {
    let of = |steps: bool, mode: f32| {
        let part = part_with(Some(1.5), steps, mode);
        (part, larger_by(goes(Some(1.5), steps, || part >= 0.999), [2560, 1440]))
    };
    const LARGE: Option<[u32; 2]> = Some([3840, 2160]);
    // Without: the three upper ones are one and the same.
    assert_eq!([of(false, 1.0), of(false, 0.77), of(false, 2.0 / 3.0)], [(1.0, LARGE); 3]);
    assert_eq!(of(false, 0.5), (0.75, LARGE));
    // With: each its own part, and the window's size of it.
    assert_eq!(of(true, 1.0), (1.0, LARGE));
    for mode in [0.77, 2.0 / 3.0, 0.58, 0.5, 1.0 / 3.0] {
        assert_eq!(of(true, mode), (mode, None));
    }
    // Nothing asked for: nothing changes.
    assert_eq!((part_with(None, true, 0.77), goes(None, true, || true)), (0.77, None));
}
