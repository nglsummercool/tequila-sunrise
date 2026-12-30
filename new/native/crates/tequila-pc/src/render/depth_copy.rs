//! `LARP_X_DEPTH_COPY=1` (tequila-sunrise; unset or `0`: off): where the title copies a lamp's shadow map with a program, the card copies it.
//!
//! `CS_DepthCopy` ([`PROGRAM`]) brings the still half of a lamp's shadow map to where the things that move are drawn over it: every texel of whole slices, one
//! to one. Direct3D has no depth that shaders write, so here that took three steps: the map's old depth to its twin (for nothing: all of it is written over),
//! the program, and the twin back to the depth. At night that is 0.05 to 0.09 ms in front of the last step (marks of runs 59 to 67). One copy from depth to
//! depth does the same, and the target never leaves home.
//!
//! The title says of all targets of a stretch at once that shaders write them, and mostly in front of the lamps' culls, which stand before the copies. So
//! the maps went to their twins there (it is in the culls' time in every trace), and leaving out what one dispatch does not need would not help. They stay
//! at home as long as what comes writes buffers only ([`BUFFERS_ONLY`], [`Tracker::twins_wait`]) or is such a copy ([`Tracker::stays_for_copy`]). Anything
//! else, draws too, finds them where the title said ([`Tracker::others`]).
//!
//! Only where nothing is left open ([`slices`]): both are 16-bit depth of one size, a power of two, with one level; the program's scale is one over that
//! size to the bit; its groups cover all of it; the slices are there. Anything else runs as the title says. `LARP_PC_RENDER_HAND_ALL=1` and the turns of
//! `depth` ([`sides`](super::super::sides)) have it run as before too.
use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;

use super::*;

/// `CS_DepthCopy`.
pub(super) const PROGRAM: u64 = 0xec98_2aaa_dc62_3a49;
/// The culls in front of it, read in the pack: what they write by a view of their own or by one they look up are buffers, all of it.
const BUFFERS_ONLY: [u64; 3] = [0x9146_291b_38ea_9ce1, 0x764c_a63d_aec9_c616, 0x87bf_9e3f_2bf2_f052];

/// Depth on its way to where shaders write it may stay at home in front of this dispatch.
#[inline]
pub(super) fn holds(program: Option<u64>) -> bool {
    program.is_some_and(|p| BUFFERS_ONLY.contains(&p))
}

/// So many texels each way a group writes.
const GROUP: u32 = 32;
/// `DXGI_FORMAT_R16_TYPELESS`, and `DXGI_FORMAT_R16_UNORM` as which shaders see it.
const DEPTH_16: u32 = 53;
const PLAIN_16: u32 = 56;

#[cfg(test)]
thread_local! {
    /// As if it was asked for, or not, for what this thread records.
    pub(super) static TESTED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Asked for, and it is not the old way's turn (self-test `maps`).
#[inline]
pub(super) fn on() -> bool {
    asked() && !super::super::sides::before("maps")
}

pub(in crate::render) fn asked() -> bool {
    #[cfg(test)]
    if let Some(on) = TESTED.get() {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_X_DEPTH_COPY").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("PC renderer: LARP_X_DEPTH_COPY=1: the shadow maps of lamps that a program copies are to be copied by the card itself");
        }
        on
    })
}

/// Dispatches in whose place a copy went, how many slices, how many of them needed no wait of their own; and those that ran after all.
static COPIED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static RAN: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
pub(super) fn copied() -> u64 {
    COPIED[0].load(Relaxed)
}

/// For the log.
pub(super) fn line() -> String {
    if !asked() {
        return String::new();
    }
    let [copied, slices, beside] = COPIED.each_ref().map(|n| n.load(Relaxed));
    format!("; {copied} dispatches that copy depth went as copies ({slices} slices, {beside} without a wait), {} ran as they are", RAN.load(Relaxed))
}

/// One side of such a copy: what the texture is like, and what the view shows of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    size: [u64; 2],
    format: u32,
    mips: u32,
    samples: u32,
    /// The view's format; whether red is the texture's red; the first level and plane it shows, its first slice and how many.
    seen: u32,
    in_order: bool,
    level: u32,
    plane: u32,
    slices: [u32; 2],
}

impl Shown {
    fn of(tex: &Tex, words: Option<&[u32; 10]>, unordered: bool) -> Option<Shown> {
        let (w, part) = tex.view(words, unordered)?;
        Some(Shown {
            size: [tex.title.width, tex.title.height.into()],
            format: tex.format,
            mips: tex.title.mips,
            samples: tex.title.samples,
            seen: w[0],
            in_order: unordered || (w[2] ^ D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING) & 7 == 0,
            level: part.first_mip,
            plane: part.plane,
            slices: [part.first_slice, part.slices],
        })
    }

    fn fits(&self) -> bool {
        self.format == DEPTH_16 && self.mips == 1 && self.samples <= 1 && self.seen == PLAIN_16 && self.in_order && (self.level, self.plane) == (0, 0)
    }
}

/// What the program does with these groups and constants (one over the size, the first slice it reads and the first it writes, both of the view): the first
/// slice of the textures it reads, the first it writes, and how many. `Err`: not a plain copy of whole slices, and why.
fn slices(groups: [u32; 3], constants: [u32; 4], from: &Shown, to: &Shown) -> Result<[u32; 3], &'static str> {
    if !from.fits() || !to.fits() || from.size != to.size {
        return Err("not two 16-bit depths of one size");
    }
    let [x, y, reads, writes] = constants;
    // (With a power of two the places it reads at are texels' middles to the bit.)
    let one_to_one = |size: u64, scale: u32| size.is_power_of_two() && size <= 16384 && f32::from_bits(scale) == 1.0 / size as f32;
    if !one_to_one(from.size[0], x) || !one_to_one(from.size[1], y) {
        return Err("not texel for texel");
    }
    if (0..2).any(|i| u64::from(groups[i]) * u64::from(GROUP) < to.size[i]) {
        return Err("not all of a slice");
    }
    let place = |shown: &Shown, first: u32| {
        let last = first.checked_add(groups[2])?;
        (groups[2] != 0 && last <= shown.slices[1]).then(|| shown.slices[0] + first)
    };
    match (place(from, reads), place(to, writes)) {
        (Some(from), Some(to)) => Ok([from, to, groups[2]]),
        _ => Err("slices that are not there"),
    }
}

/// A slice of a texture with one level, for a copy.
fn slice_of(tex: &Tex, slice: u32) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: the texture is there for the call; nobody counts it.
        pResource: unsafe { std::mem::transmute_copy(&tex.resource) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: slice },
    }
}

/// Copies `count` slices from `first` on of one texture to those from `into` on of another, in place of a dispatch that would write them. `None`: one of
/// the two is not where it can be copied, and nothing was recorded. Else whether it waited for nothing.
pub(in crate::render) fn copy(tracker: &mut Tracker, list: &ID3D12GraphicsCommandList7, [from, to]: [&Arc<Tex>; 2], [first, into, count]: [u32; 3]) -> Option<bool> {
    let beside = tracker.stays_for_copy(list, from, to)?;
    for i in 0..count {
        // SAFETY: an open list; whole slices of one size and format, both at home, and what wrote or read them is over.
        unsafe { list.CopyTextureRegion(&slice_of(to, into + i), 0, 0, 0, &slice_of(from, first + i), None) };
    }
    tracker.wrote(to);
    tracker.wait(Wait::COPIED);
    Some(beside)
}

impl Recorder {
    /// The dispatch that comes, which is of [`PROGRAM`] and has its arguments, goes as a copy. `false`: it has to run.
    ///
    /// # Safety
    /// As [`Recorder::dispatch`], in front of it.
    pub(super) unsafe fn copies_depth(&mut self, list: &ID3D12GraphicsCommandList7, made: &Made, groups: [u32; 3]) -> bool {
        // SAFETY: the caller's.
        let went = unsafe { self.depth_pair(made, groups) }.and_then(|(from, to, part)| {
            copy(&mut self.tracker, list, [&from, &to], part).map(|beside| (part[2], beside)).ok_or("not where they can be copied")
        });
        match went {
            Ok((count, beside)) => {
                self.worked = true;
                [1, u64::from(count), u64::from(beside)].iter().zip(&COPIED).for_each(|(n, all)| _ = all.fetch_add(*n, Relaxed));
                true
            }
            Err(why) => {
                RAN.fetch_add(1, Relaxed);
                self.r.why_of("a copy of depth by a program", || why.to_owned());
                false
            }
        }
    }

    /// What it reads, what it writes, and which slices ([`slices`]).
    unsafe fn depth_pair(&mut self, made: &Made, groups: [u32; 3]) -> Result<(Arc<Tex>, Arc<Tex>, [u32; 3]), &'static str> {
        let views = |runs: &[Run]| -> Vec<(u8, u32)> { runs.iter().flat_map(|run| &run.views).map(|(_, v)| (v.slot, v.entry)).collect() };
        let [stage] = made.plan.stages.as_slice() else { return Err("more than one program") };
        let (&[ref constants], &[reads], &[writes]) = (stage.cbvs.as_slice(), views(&stage.srvs).as_slice(), views(&stage.uavs).as_slice()) else {
            return Err("other bindings than expected");
        };
        let r = self.shared();
        // SAFETY: the caller's: records the engine wrote, constants the card would read.
        unsafe {
            let (Some(Says::Constant { address, size: 16.. }), Some(Says::Shader { resource: from, desc: seen }), Some(Says::Unordered { resource: to, desc: written })) =
                (self.says(Pipe::Compute, constants.slot, constants.entry), self.says(Pipe::Compute, reads.0, reads.1), self.says(Pipe::Compute, writes.0, writes.1))
            else {
                return Err("other views than expected");
            };
            let (Some(from), Some(to)) = (r.textures.get(from.object), r.textures.get(to.object)) else { return Err("a texture we do not have") };
            if from.id == to.id || from.title.dimension != 3 || to.title.dimension != 3 || !from.depth() || !to.depth() || !to.has_beside() || to.planes != 1 {
                return Err("not from one depth to another");
            }
            let (Some(shown), Some(over)) = (Shown::of(&from, seen.as_ref(), false), Shown::of(&to, written.as_ref(), true)) else { return Err("a view we do not have") };
            let mut words = [0u32; 4];
            if !r.space.read(r.space.title_address(address), words.as_mut_ptr().cast(), 16) {
                return Err("constants without memory");
            }
            Ok((from, to, slices(groups, words, &shown, &over)?))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: Shown = Shown { size: [1024; 2], format: DEPTH_16, mips: 1, samples: 1, seen: PLAIN_16, in_order: true, level: 0, plane: 0, slices: [0, 1] };

    fn scale(size: u32, first: [u32; 2]) -> [u32; 4] {
        let s = (1.0 / size as f32).to_bits();
        [s, s, first[0], first[1]]
    }

    #[test]
    fn only_whole_slices_texel_for_texel_are_copied() {
        let plain = scale(1024, [0, 0]);
        assert_eq!(slices([32, 32, 1], plain, &MAP, &MAP), Ok([0, 0, 1]));
        // Slices are counted from where the views begin.
        let (a, b) = (Shown { slices: [2, 3], ..MAP }, Shown { slices: [1, 6], ..MAP });
        assert_eq!(slices([32, 32, 2], scale(1024, [1, 4]), &a, &b), Ok([3, 5, 2]));
        assert!(slices([32, 32, 3], scale(1024, [1, 0]), &a, &b).is_err(), "one more than the view it reads has");
        assert!(slices([32, 32, 2], scale(1024, [0, 5]), &a, &b).is_err(), "one more than the view it writes has");
        assert!(slices([32, 32, 0], plain, &MAP, &MAP).is_err());
        assert!(slices([32, 32, 1], scale(1024, [u32::MAX, 0]), &MAP, &MAP).is_err());
        // Another scale (by one step of the number too), fewer groups, another size on one side.
        assert!(slices([32, 32, 1], scale(512, [0, 0]), &MAP, &MAP).is_err());
        assert!(slices([32, 32, 1], [plain[0] + 1, plain[1], 0, 0], &MAP, &MAP).is_err());
        assert!(slices([32, 32, 1], [plain[0], plain[1] - 1, 0, 0], &MAP, &MAP).is_err());
        assert!(slices([31, 32, 1], plain, &MAP, &MAP).is_err());
        assert!(slices([32, 31, 1], plain, &MAP, &MAP).is_err());
        let not_a_power = Shown { size: [768; 2], ..MAP };
        assert!(slices([24, 24, 1], scale(768, [0, 0]), &not_a_power, &not_a_power).is_err());
        for other in [
            Shown { size: [1024, 512], ..MAP },
            Shown { format: 39, ..MAP },
            Shown { mips: 2, ..MAP },
            Shown { samples: 4, ..MAP },
            Shown { seen: 57, ..MAP },
            Shown { in_order: false, ..MAP },
            Shown { level: 1, ..MAP },
            Shown { plane: 1, ..MAP },
        ] {
            assert!(slices([32, 32, 1], plain, &other, &MAP).is_err() && slices([32, 32, 1], plain, &MAP, &other).is_err(), "{other:?}");
        }
    }
}
