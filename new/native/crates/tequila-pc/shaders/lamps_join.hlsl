// The lamps' ray-traced shadows of both passes in one mask (src/render/lamps_join.rs).
//
//   dxc -HV 2018 -T cs_6_0 -E <entry> -Fo lamps_join_<entry>.dxil lamps_join.hlsl   (begin, scan, resolve)
//
// After `scan.comp` and `resolve.comp` of PengVIn 0.3.1 (crates/pengvin-gpu/src/rt_shadow_composite, GPL-3.0-or-later), which are ports of
// `rt_local_shadow_tile_scan.comp` and `rt_local_shadow_resolve.comp` of Hufflez's Linux build. Changed here: HLSL for Direct3D 12, the layout the
// first pass has in this port, the list's groups go by a constant, and a tile of the second pass that names no place in its atlas leaves the light on.
//
// A mask is a map of 8x8 tiles and an atlas of bytes. A tile below 256 is that light / 255 all over; from 256 on it is a place in the atlas, counted
// along rows of `pitch` places.
#define RS "RootConstants(num32BitConstants=10, b0), DescriptorTable(SRV(t0, numDescriptors=3, flags=DESCRIPTORS_VOLATILE|DATA_VOLATILE)," \
           "UAV(u0, numDescriptors=2, flags=DESCRIPTORS_VOLATILE)), UAV(u2)"
cbuffer Set : register(b0) {
    // The maps' size in tiles.
    uint2 tiles;
    // Places in a row, and in all: the first pass's atlas, the second's, the one that is written.
    uint first_pitch, first_places, second_pitch, second_places, pitch, places;
    // Bit 0: the first pass's atlas holds the root of the light (the pack's own programs). Bit 1: the darker of both, not their product.
    uint how;
    // Groups of `resolve`.
    uint groups;
};
Texture2D<uint> first_map : register(t0);
Texture2D<uint> first_atlas : register(t1);
Texture2D<uint> second_atlas : register(t2);
// The second pass's map; the joined one behind `scan`.
RWTexture2D<uint> map : register(u0);
RWTexture2D<uint> atlas : register(u1);
// How many tiles have texels of their own; from byte 16 on what each is of: the first pass's tile, the second's.
RWByteAddressBuffer list : register(u2);

uint both(uint a, uint b) { return (how & 2) != 0 ? min(a, b) : (a * b + 127) / 255; }

// `round(63 v) << 2 | class`, or `round(63 sqrt(v)) << 2 | class`: v in 255ths.
uint light(uint byte) {
    uint v = byte >> 2 & 63;
    return (how & 1) != 0 ? (v * v * 255 + 1984) / 3969 : (v * 255 + 31) / 63;
}

uint2 corner(uint place, uint row) { return uint2(place % row, place / row) * 8; }

[RootSignature(RS)]
[numthreads(1, 1, 1)]
void begin() { list.Store(0, 0); }

[RootSignature(RS)]
[numthreads(16, 16, 1)]
void scan(uint3 id : SV_DispatchThreadID) {
    uint2 at = id.xy;
    if (any(at >= tiles)) return;
    uint a = first_map[at];
    uint b = map[at];
    uint to;
    if (a >= 256 + first_places) {
        to = a;
    } else {
        if (b >= 256 + second_places) b = 255;
        if (a == 0 || b == 0) {
            to = 0;
        } else if (a < 256 && b < 256) {
            to = both(a, b);
        } else {
            uint n;
            list.InterlockedAdd(0, 1, n);
            if (n < places) {
                list.Store2(16 + 8 * n, uint2(a, b));
                to = 256 + n;
            } else {
                to = both(min(a, 255), min(b, 255));
            }
        }
    }
    map[at] = to;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void resolve(uint3 group : SV_GroupID, uint3 at : SV_GroupThreadID) {
    uint count = min(list.Load(0), places);
    for (uint n = group.x; n < count; n += groups) {
        uint2 of = list.Load2(16 + 8 * n);
        uint a = of.x < 256 ? of.x : light(first_atlas[corner(of.x - 256, first_pitch) + at.xy]);
        uint b = of.y < 256 ? of.y : second_atlas[corner(of.y - 256, second_pitch) + at.xy];
        atlas[corner(n, pitch) + at.xy] = both(a, b);
    }
}
