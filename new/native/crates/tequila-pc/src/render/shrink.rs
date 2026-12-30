//! (tequila-sunrise) DLSS makes a picture larger than the engine asked for, and a program of ours the mean of it in the engine's place (`shaders/shrink.hlsl`).
//! `LARP_X_SHRINK=1.5` (or 2) in the place of `LARP_SUPERSAMPLING`: with that the engine itself makes the larger picture, and all it does behind its
//! upscaler (the glow of bright things, the last picture, the blur under its interface) runs at 2.25 times the window's pixels, to be made smaller at
//! the very end. Here it is told of the window's size and draws, for the same mode of the upscaler, the same number of pixels as with that; DLSS gets
//! the same picture and makes the same large one of it, into a texture of ours, and behind that the engine goes on as at the window's own size.
//!
//! What goes by the part of the output that is drawn is told the part of the larger one: the places within a pixel ([`places_for`]), the level of the
//! textures ([`part_of_larger`], [`marked`]). For DLSS and Ray Reconstruction only; with another upscaler all is as without it.
//!
//! `LARP_X_SHRINK_STEPS=1`: the larger picture belongs to the mode `native` alone. Without it `native`, `ultra quality` and `quality` all draw as much as
//! the window has (1.5 times 0.77 or 0.667 is no less), so that a step down there changes nothing at all. With it every mode draws the part it says of
//! the window's size, and DLSS makes the window's size of that, as without a larger picture: fewer pixels, and none for the large one.
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::passes::{Is, Pass, plain, texture, turn};
use super::textures::Tex;

const MEASURE: &[u8] = include_bytes!("../../shaders/shrink_measure.dxil");
const SHRINK: &[u8] = include_bytes!("../../shaders/shrink.dxil");
/// Where the curve towards the screen's end begins to bend, in times of the middle brightness of the picture (which the engine's exposure brings to
/// about 0.18 of white).
const HIGH: f32 = 8.0;
/// How many pixels a group of the program makes, in each direction.
const BLOCK: u32 = 16;

/// It could not be done once, so it is not from then on.
static BROKEN: AtomicBool = AtomicBool::new(false);

/// The factors the program can do: two texels under a pixel each way, no more.
fn factor_of(text: &str) -> Option<f32> {
    match text.trim() {
        "1.5" => Some(1.5),
        "2" | "2.0" => Some(2.0),
        _ => None,
    }
}

/// How much larger DLSS makes it, across and down; none: as large as the engine asked. (With [`steps`] it goes by what the engine draws now, not by what
/// is wished: both change together, at the engine's reset.)
pub(super) fn factor() -> Option<f32> {
    goes(asked(), steps(), super::upscaler::draws_whole).filter(|_| !BROKEN.load(Relaxed))
}

/// `LARP_X_SHRINK_STEPS=1`: only where the engine draws as much as the window has.
fn steps() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_X_SHRINK_STEPS").is_ok_and(|v| v.trim() == "1"))
}

fn goes(factor: Option<f32>, steps: bool, whole: impl FnOnce() -> bool) -> Option<f32> {
    factor.filter(|_| !steps || whole())
}

/// The same as the start script says, whether it can be done or not.
fn asked() -> Option<f32> {
    static ASKED: OnceLock<Option<f32>> = OnceLock::new();
    let asked = *ASKED.get_or_init(|| {
        let said = std::env::var("LARP_X_SHRINK").ok()?;
        let factor = factor_of(&said);
        match factor {
            Some(f) => tracing::info!("upscaler: DLSS makes a picture {f} times as wide and high as the engine's, and it is made smaller right behind it (LARP_X_SHRINK)"),
            None if ["", "0", "1", "off"].contains(&said.trim()) => {}
            None => tracing::warn!("LARP_X_SHRINK={said}: only 1.5 and 2 can be done, so it is off"),
        }
        factor
    });
    asked.filter(|_| once())
}

/// Not where the engine itself already makes more than the window shows (`supersampling`, in the menu or from the start script): both together would be
/// 2.25 times as many pixels once more.
fn once() -> bool {
    let twice = crate::settings::larger_than_the_window().is_some();
    if twice {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("upscaler: the engine's own picture is larger than the window already, so LARP_X_SHRINK stays out"));
    }
    !twice
}

/// The size DLSS makes for a place of the engine's of the size `output`. (None where that is no whole number, or more than a texture holds.)
fn larger_by(factor: Option<f32>, output: [u32; 2]) -> Option<[u32; 2]> {
    let factor = factor?;
    let large = output.map(|n| n as f32 * factor);
    (large.iter().all(|n| n.fract() == 0.0 && *n <= 16384.0) && !output.contains(&0)).then(|| large.map(|n| n as u32))
}

pub(super) fn larger(output: [u32; 2]) -> Option<[u32; 2]> {
    larger_by(factor(), output)
}

/// The part of the engine's output that is drawn, for `part` of the larger one. (Also once the larger one could not be made: as many pixels are drawn
/// then, and DLSS makes the window's size of them. More than the engine's output is never drawn.)
pub(super) fn part_of_ours(part: f32) -> f32 {
    part_with(asked(), steps(), part)
}

fn part_with(factor: Option<f32>, steps: bool, part: f32) -> f32 {
    factor.filter(|_| !steps).map_or(part, |f| (part * f).min(1.0))
}

/// The other way.
pub(super) fn part_of_larger(part: f32) -> f32 {
    factor().map_or(part, |f| part / f)
}

/// For how wide a picture the places within a pixel are counted, for one `output` wide.
pub(super) fn places_for(output: u32) -> u32 {
    factor().map_or(output, |f| (output as f32 * f) as u32)
}

/// The engine's mark on a sampler (`mip_bias`): log2 of the part it draws less one, at least -2. It knows only its own output.
pub(super) fn marked(second: f32) -> f32 {
    mark_by(factor().filter(|_| super::upscaler::is_dlss()), second)
}

fn mark_by(factor: Option<f32>, second: f32) -> f32 {
    match factor {
        Some(f) if second < 0.0 => (second - f.log2()).max(-2.0).min(second),
        _ => second,
    }
}

struct Made {
    measure: Pass,
    shrink: Pass,
    /// One number: the middle brightness of the picture.
    middle: ID3D12Resource,
}

#[derive(Default)]
struct All {
    made: Option<Made>,
    large: Option<(ID3D12Resource, [u32; 2], DXGI_FORMAT)>,
    /// Those that lists on their way may still use.
    left: Vec<(Instant, ID3D12Resource)>,
    said: bool,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for All {}

static ALL: Mutex<Option<All>> = Mutex::new(None);

fn made(device: &ID3D12Device) -> Result<Made, String> {
    Ok(Made { measure: Pass::new(device, MEASURE, 6, 2, 1)?, shrink: Pass::new(device, SHRINK, 6, 2, 1)?, middle: texture(device, [1, 1], DXGI_FORMAT_R32_FLOAT)? })
}

/// Makes the programs before a picture needs them. (If it fails, the first picture says so.)
pub(super) fn ahead(device: &ID3D12Device) {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    if factor().is_some() && all.made.is_none() {
        all.made = made(device).ok();
    }
}

/// The texture of ours for a picture of the size `large`, at home, for one that belongs into `out`.
pub(super) fn place(device: &ID3D12Device, out: &Tex, large: [u32; 2]) -> Result<ID3D12Resource, String> {
    place_for(device, plain(DXGI_FORMAT(out.format as i32)), large).inspect_err(|why| off(why))
}

/// From now on DLSS makes the size the engine asks for.
pub(super) fn off(why: &str) {
    BROKEN.store(true, Relaxed);
    tracing::warn!("upscaler: the larger picture is left out from now on: {why}");
}

fn place_for(device: &ID3D12Device, format: DXGI_FORMAT, large: [u32; 2]) -> Result<ID3D12Resource, String> {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    all.left.retain(|(since, _)| since.elapsed() < Duration::from_secs(5));
    if all.made.is_none() {
        all.made = Some(made(device)?);
    }
    if let Some((texture, ..)) = all.large.take_if(|(_, size, of)| *size != large || *of != format) {
        all.left.push((Instant::now(), texture));
    }
    if all.large.is_none() {
        all.large = Some((texture(device, large, format)?, large, format));
    }
    all.large.as_ref().map(|l| l.0.clone()).ok_or_else(|| "no texture".into())
}

/// Makes what programs have just written into `from` ([`place`]), of the size `large`, into `out`, which programs write next: smaller, and sharpened so
/// strongly. `from` is at home afterwards.
pub(super) fn record(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, from: &ID3D12Resource, large: [u32; 2], out: &Tex, size: [u32; 2], sharp: f32) {
    record_into(device, list, (from, large), (&out.resource, plain(DXGI_FORMAT(out.format as i32))), size, sharp);
}

fn record_into(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, (from, large): (&ID3D12Resource, [u32; 2]), out: (&ID3D12Resource, DXGI_FORMAT), size: [u32; 2], sharp: f32) {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    turn(list, from, Is::Written, Is::Read);
    if let Some(made) = &mut all.made {
        let constants = [size[0], size[1], large[0], large[1], sharp.clamp(0.0, 1.0).to_bits(), HIGH.to_bits()];
        let number = DXGI_FORMAT_R32_FLOAT;
        turn(list, &made.middle, Is::Home, Is::Written);
        made.measure.run(device, list, &constants, &[Some((from, out.1)), None], &[(&made.middle, number)], [1, 1]);
        turn(list, &made.middle, Is::Written, Is::Read);
        made.shrink.run(device, list, &constants, &[Some((from, out.1)), Some((&made.middle, number))], &[out], size.map(|s| s.div_ceil(BLOCK)));
        turn(list, &made.middle, Is::Read, Is::Home);
        if !std::mem::replace(&mut all.said, true) {
            tracing::info!("upscaler: {}x{} made to {}x{} right behind it, sharpened at {sharp:.1}", large[0], large[1], size[0], size[1]);
        }
    }
    turn(list, from, Is::Read, Is::Home);
}

#[cfg(test)]
#[path = "shrink_tests.rs"]
pub(super) mod tests;
