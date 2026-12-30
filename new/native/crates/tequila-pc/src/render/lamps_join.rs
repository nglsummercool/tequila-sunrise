//! The masks of the lamps' ray-traced shadows become one: what the title traces above Low in a second pass (hair, and what is not in the scene of rays)
//! gets into the light ([`crate::engine::lamp_shadows`] has why, and hands the light the result).
//!
//! Behind the dispatch that cleans the second mask, in the same list: `scan` goes over both maps and writes the joined one over the second pass's (nobody
//! reads that but the light, and it is cleared before it is traced again), and puts the tiles that have texels of their own into a list; `resolve` writes
//! those. The first pass's map and atlas are only read: the next frame's rays look at them.
//!
//! After `crates/pengvin-gpu/src/rt_shadow_unpack.rs` of PengVIn 0.3.1 (GPL-3.0-or-later), a port of the passes of Hufflez's Linux build; what is changed
//! in the programs stands in `shaders/lamps_join.hlsl`.
use std::sync::OnceLock;
use std::sync::atomic::AtomicU8;

use super::*;
use crate::engine::lamp_shadows::{self, Masks};
use crate::render::decode::pc_format;
use crate::render::rays::own_buffer;
use crate::render::textures::Shape;

/// `CS_DenoiseShadowMaskLDS`, the sixteenth pass of the title's effect `shadowmask`: with ray-traced lamp shadows it runs for the second pass alone (the
/// first has the eighteenth, `CS_DenoiseShadowMaskPoissonDisc`). It writes plain light, `round(255 v)`. So does its twin `CS_DenoiseShadowMask`, the
/// seventeenth, which is taken as well.
pub(super) const CLEANS_SECOND: [u64; 2] = [0xa7ea_75e2_653e_54d1, 0x04e3_6794_ef6f_df63];

/// The programs that write and read the first pass's atlas. A folder's that are all there hold plain light in it, the pack's its root.
const FIRST: [u64; 9] = [
    0x07c9_3bfb_77fe_cebb, 0x0e64_f14f_ae06_0d04, 0x002e_93a6_cc2a_a355, 0x96cc_b14e_f981_fd85, 0xdbdb_f362_9872_7135, 0xb1eb_5db3_61c1_0621, 0xc078_2359_1d4c_66c0,
    0xe6ac_855a_4cdd_b16d, 0xeb9a_057a_81d1_8c42,
];
static PLAIN: AtomicBool = AtomicBool::new(false);

/// The renderer's programs come from a folder first: `there` tells which.
pub(in crate::render) fn folder_has(there: impl Fn(u64) -> bool) {
    if FIRST.into_iter().all(there) {
        PLAIN.store(true, Relaxed);
    }
}

const CODE: [&[u8]; 3] =
    [include_bytes!("../../shaders/lamps_join_begin.dxil"), include_bytes!("../../shaders/lamps_join_scan.dxil"), include_bytes!("../../shaders/lamps_join_resolve.dxil")];
/// Texels of a tile's side; tiles of a side that a group of `scan` looks at; groups of `resolve`, which share the list among them.
const TILE: u32 = 8;
const GROUP: u32 = 16;
const GROUPS: u32 = 4096;
/// Places the list has (PengVIn saw 294,912 with the PS5 Pro's settings), and its bytes.
const ROOM: u32 = 1 << 20;
const BYTES: u64 = 16 + 8 * ROOM as u64;

const WHOLE_NUMBERS: [u32; 2] = [42, 62];

struct Passes {
    signature: ID3D12RootSignature,
    parts: [ID3D12PipelineState; 3],
    list: ID3D12Resource,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Passes {}
// SAFETY: as above.
unsafe impl Sync for Passes {}

impl Passes {
    fn new(device: &ID3D12Device) -> Result<Passes, String> {
        // SAFETY: plain creations; programs of ours, whose root signature stands in each of them.
        unsafe {
            let signature: ID3D12RootSignature = device.CreateRootSignature(0, CODE[0]).map_err(err("the root signature that joins the lamps' shadows"))?;
            let make = |bytes: &[u8]| {
                let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                    ..Default::default()
                };
                let made = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc);
                std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
                made.map_err(err("a program that joins the lamps' shadows"))
            };
            let parts = [make(CODE[0])?, make(CODE[1])?, make(CODE[2])?];
            Ok(Passes { signature, parts, list: own_buffer(device, BYTES)? })
        }
    }
}

/// What the renderer keeps for it.
#[derive(Default)]
pub(super) struct Join {
    passes: OnceLock<Result<Passes, String>>,
    /// What was said already: 1: masks were joined, 2: they could not be.
    said: AtomicU8,
}

/// What the programs are told, or why the masks do not go together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sizes {
    tiles: [u32; 2],
    /// Places in a row and in all: the first atlas, the second, the one that is written.
    places: [[u32; 2]; 3],
}

impl Sizes {
    /// `maps`: the first pass's, the second's; `atlases`: the first's, the second's, the one that is written.
    fn of(maps: [[u32; 2]; 2], atlases: [[u32; 2]; 3]) -> Result<Sizes, String> {
        let places = atlases.map(|[w, h]| [w / TILE, (w / TILE).saturating_mul(h / TILE)]);
        if maps[0] != maps[1] || maps[0].contains(&0) || places.iter().any(|p| p[1] == 0) {
            return Err(format!("sizes that do not go together: maps {maps:?}, atlases {atlases:?}"));
        }
        if places[2][1] > ROOM {
            return Err(format!("an atlas of {:?} has more places than the list", atlases[2]));
        }
        Ok(Sizes { tiles: maps[0], places })
    }

    fn words(&self, how: u32) -> [u32; 10] {
        let [a, b, to] = self.places;
        [self.tiles[0], self.tiles[1], a[0], a[1], b[0], b[1], to[0], to[1], how, self.groups()]
    }

    fn groups(&self) -> u32 {
        GROUPS.min(self.places[2][1])
    }
}

/// What our programs wrote is there for the next.
fn barrier(list: &ID3D12GraphicsCommandList7) {
    let (sync, access) = (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS);
    let all = D3D12_GLOBAL_BARRIER { SyncBefore: sync, SyncAfter: sync, AccessBefore: access, AccessAfter: access };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &all } };
    // SAFETY: a list of the caller's; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

impl Recorder {
    /// Behind a dispatch of [`CLEANS_SECOND`] (`ran`: it was recorded): both masks are joined, and the light is told whether they are.
    ///
    /// # Safety
    /// The context's thread, right behind the dispatch.
    #[cold]
    pub(super) unsafe fn joins_lamps(&mut self, ran: bool) {
        let how = u32::from(!PLAIN.load(Relaxed)) | u32::from(lamp_shadows::darker()) << 1;
        let done = match lamp_shadows::asks() {
            Some(Ok(_)) if !ran => Err("the program that cleans the second mask was left out".to_owned()),
            Some(Ok(_)) if raw_shadows::asked() => Err("LARP_RAW_SHADOWS leaves the first mask in another form".to_owned()),
            // SAFETY: the caller's.
            Some(Ok(masks)) => unsafe { self.join(&masks, how) }.map(|sizes| Some((masks, sizes))),
            Some(Err(why)) => Err(why.to_owned()),
            None => Ok(None),
        };
        lamp_shadows::joined(matches!(done, Ok(Some(_))));
        let first = |bit: u8| self.r.lamps.said.fetch_or(bit, Relaxed) & bit == 0;
        match done {
            Ok(Some((masks, sizes))) if first(1) => {
                tracing::info!("PC renderer: the lamps' ray-traced shadows of both passes are joined: {sizes:?}, how {how} ({masks:x?})");
            }
            Err(why) if first(2) => tracing::warn!("PC renderer: the lamps' ray-traced shadows of the second pass stay out of the light, as the title has it: {why}"),
            _ => {}
        }
    }

    /// `how`: as in `shaders/lamps_join.hlsl`. Nothing is recorded where it fails.
    ///
    /// # Safety
    /// As [`Self::joins_lamps`].
    pub(super) unsafe fn join(&mut self, masks: &Masks, how: u32) -> Result<Sizes, String> {
        let r = self.shared();
        if self.open.is_none() {
            return Err("no list is open".into());
        }
        let [map, bytes] = WHOLE_NUMBERS;
        // (In the order of the programs' table: three are read, two are written.)
        let objects = [
            ("the first map", masks.first_map, map),
            ("the first atlas", masks.first_atlas, bytes),
            ("the second atlas", masks.second_atlas, bytes),
            ("the second map", masks.second_map, map),
            ("the atlas for both", masks.atlas, bytes),
        ];
        let mut all = Vec::with_capacity(objects.len());
        for (i, (name, object, format)) in objects.into_iter().enumerate() {
            let written = i > 2;
            let Some(What::Texture { desc, .. }) = resources::what(object) else { return Err(format!("{name} is no texture")) };
            // (One that is only written may not be made yet.)
            let Some(tex) = self.r.texture(object, written) else { return Err(format!("{name} is not on the card")) };
            let t = &tex.title;
            let words = if written { [format, 4, 0, 0, 0, 0, 0, 0, 0, 0] } else { [format, 4, D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, 0, 0, 1, 0, 0, 0, 0] };
            let flat = t.dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D.0 as u32 && (t.slices(), t.mips, t.samples) == (1, 1, 1) && !tex.depth();
            let shows = tex.view(Some(&words), written).is_some_and(|(w, _)| w[0] == format);
            if !flat || !shows || pc_format(t.format) != format || !tex.fits(&Shape::of(&desc)) {
                return Err(format!("{name} is another texture than expected: {t:?}, on the card {}, flags {:#x}", tex.format, tex.flags));
            }
            if all.iter().any(|(other, ..): &(Arc<Tex>, _, _, _)| other.id == tex.id) {
                return Err(format!("{name} is one of the others"));
            }
            all.push((tex, object, desc, words));
        }
        let size = |i: usize| [all[i].0.title.width as u32, all[i].0.title.height];
        let sizes = Sizes::of([size(0), size(3)], [size(1), size(2), size(4)])?;
        let passes = r.lamps.passes.get_or_init(|| Passes::new(&r.device)).as_ref().map_err(Clone::clone)?;

        if let Some(touch) = self.touch() {
            touch.ours = true;
        }
        let first = self.ring_slots(all.len() as u32);
        for (i, (tex, object, desc, words)) in all.iter().enumerate() {
            r.views.own(first + i as u32, *object, desc, Some(words), i > 2);
            if i > 2 { self.tracker.visit_written(tex, Range::whole(tex)) } else { self.tracker.visit(tex, Range::whole(tex)) }
        }
        self.tracker.memory();
        let list = self.held_list();
        self.tracker.emit(&list);
        let words = sizes.words(how);
        // SAFETY: an open list with the views' heap; the textures are where the programs find and write them; a buffer and programs that live as long as the
        // renderer.
        unsafe {
            list.SetComputeRootSignature(&passes.signature);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, r.views.card(first));
            list.SetComputeRootUnorderedAccessView(2, passes.list.GetGPUVirtualAddress());
            let [w, h] = sizes.tiles.map(|n| n.div_ceil(GROUP));
            for (part, [x, y]) in passes.parts.iter().zip([[1, 1], [w, h], [sizes.groups(), 1]]) {
                list.SetPipelineState(part);
                list.Dispatch(x, y, 1);
                barrier(&list);
            }
        }
        for (tex, ..) in &all {
            self.tracker.after_visit(tex, Range::whole(tex));
        }
        all[3..].iter().for_each(|(tex, ..)| still::other(tex.id));
        self.tracker.memory();
        self.worked = true;
        // (The pipeline and the arguments are set anew for the engine's next work.)
        self.state = 0;
        self.sets[1].anew(0);
        Ok(sizes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_that_do_not_go_together_are_refused() {
        let maps = [[320, 180]; 2];
        // (As many places as PengVIn saw with the PS5 Pro's settings.)
        let sizes = Sizes::of(maps, [[4096, 4608]; 3]).unwrap();
        assert_eq!(sizes.words(1), [320, 180, 512, 294_912, 512, 294_912, 512, 294_912, 1, GROUPS]);
        assert_eq!(Sizes::of(maps, [[64, 64], [64, 64], [72, 88]]).unwrap().groups(), 99);
        for (maps, atlases) in [
            ([[320, 180], [320, 181]], [[4096, 4608]; 3]),
            ([[0, 180]; 2], [[4096, 4608]; 3]),
            (maps, [[4096, 4608], [7, 4608], [4096, 4608]]),
            (maps, [[64, 64], [64, 64], [16384, 32776]]),
        ] {
            assert!(Sizes::of(maps, atlases).is_err(), "{maps:?} {atlases:?}");
        }
    }
}
