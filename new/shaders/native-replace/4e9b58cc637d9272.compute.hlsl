// 4e9b58cc637d9272, compute: CS_WriteRTClassificationResults_71bbdf9d_Wrapped. Sorts the tiles that
// 67353810417f6c19 counted into the lists of their classes: one thread a tile, 1,024 a group (16 console waves of
// 64). Hex numbers in brackets are places in the console listing.
//
// Tiles, words and classes are that program's (0x24-0x274, the same code). Thread 0, if live, loads the group's
// first element of each class from element `group` of table 1 +0x40 (stride 100, 0x1028) and turns the counts by
// class and console wave into sums over the waves before (0xfc8-0x1040). Then each live tile stores, for each of
// its classes, its word in the four components of table 0 +0x780's typed buffer (0x10dc) at element
//   (dword 2 c of table 1 +0x20) + the group's first + the tiles of class c in the group's lower threads,
// so each list is in the order of the tiles. That place is the same here: the sums run over the waves of 32 in
// the order of their threads, and within a wave over its lanes.
//
// The word is the translation's (the crate's wide_tiles): x | y << 8 | flags << 16 (the native readers').
//
// Why it is replaced: as for 67353810417f6c19, about 2,900 group barriers one after another in the translation.
//
// The threads are numbered as the translation numbers them, host wave by host wave as they come to an atomic
// counter: nothing here rests on which SV_GroupIndex the lanes of a wave have.
//
// Thread 0 not live while a later one is (a row that ends exactly at the group's start, with a frame narrower
// than its tiles): the console adds up group memory nobody cleared, and 67353810417f6c19 wrote no counts for the
// group. Here such a group stores nothing.
//
// Binds what b8f3f7979d6bbc50 (its raster twin) binds.

cbuffer UserData : register(b0, space0) { uint4 ud[2]; };   // ud[1].x table 0, .y table 1, .z first group (Other(260))
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

static const uint NULL_SLOT = 999999u;
static const uint HEAP_VIEW_SLOT = 606783u;
static const uint MAX_BYTE = 2147483584u;
static const uint MAX_ELEMENT = 134217727u;

uint list_word(uint table, uint b) { return table_lists.Load(((table + b) >> 5u) << 2u); }
uint view_shift(uint e) { return view_shifts.Load(min(e, 2097151u) << 2u); }

// The classes of a word with bit 0 set, as a mask (0x158-0x274). Bits 22 to 24 hold the second class; bit 25 can
// be set (the constants' two-bit field at 3, 0x1f0) and is no class: the console's loops stop at 25 (0xf90).
uint classes(uint word, uint flags)
{
    uint b10 = (word >> 10u) & 1u;
    bool b11 = ((word >> 11u) & 1u) != 0u;
    uint a;
    if ((word & 2u) != 0u) a = (b10 << 2u) | (b11 ? 9u : 0u);                     // 0x1d4-0x1dc
    else if ((word & 0x8000u) != 0u) a = b11 ? (16u | b10) : (7u + b10);          // 0x1b8-0x1c8
    else a = b11 ? (b10 != 0u ? 15u : 10u) : (b10 != 0u ? 6u : 1u);               // 0x190-0x1a8
    int b = int((flags >> 22u) & 3u);                                             // 0x1f0
    if (((word >> 6u) & 1u) != 0u && ((flags >> 18u) & 1u) != 0u) b = max(b - 1, 0);   // 0x1e4-0x224
    if (((flags >> 7u) & 1u) != 0u) b = min(b + int((word >> 4u) & 1u) + int((word >> 5u) & 1u), 2);   // 0x218-0x244
    return (1u << a) | (1u << (22u + uint(b)));
}

// counts[c * 32 + w]: tiles of class c in host wave w.
groupshared uint counts[25 * 32];
groupshared uint arrived;

[WaveSize(32)]
[numthreads(1024, 1, 1)]
void main(uint3 group_id : SV_GroupID)
{
    uint table0 = ud[1u].x;
    uint table1 = ud[1u].y;
    uint group = group_id.x + ud[1u].z;
    uint lane = WaveGetLaneIndex();

    arrived = 0u;
    GroupMemoryBarrierWithGroupSync();
    uint w = 0u;
    if (lane == 0u)
        InterlockedAdd(arrived, 1u, w);
    w = WaveReadLaneFirst(w) & 31u;
    uint t = (w << 5u) + lane;

    uint ce = list_word(table1, 96u);
    bool ce_heap = (ce >> 31u) != 0u;
    ByteAddressBuffer cv = ResourceDescriptorHeap[min(ce_heap ? HEAP_VIEW_SLOT : ce, NULL_SLOT)];
    uint3 k = cv.Load3(min(ce_heap ? (ce << 4u) : 0u, MAX_BYTE));
    uint se = list_word(table1, 0u);
    ByteAddressBuffer sv = ResourceDescriptorHeap[min(se, NULL_SLOT)];
    float2 edge = asfloat(sv.Load2(68u + view_shift(se)));

    uint width = max(k.z, 1u);
    uint first = group << 10u;
    uint gid = first + t;
    uint2 xy = uint2(gid % width, gid / width);
    bool live = edge.x > float(xy.x << 4u) && edge.y > float(xy.y << 4u) && gid < k.y;
    uint2 xy0 = uint2(first % width, first / width);
    bool live0 = edge.x > float(xy0.x << 4u) && edge.y > float(xy0.y << 4u) && first < k.y;

    RWBuffer<float4> words = ResourceDescriptorHeap[min(list_word(table0, 1920u), NULL_SLOT)];
    uint word = 0u;
    uint mask = 0u;
    if (live && live0)
    {
        word = asuint(words[min((k.y << 1u) + gid, MAX_ELEMENT)].x);
        if ((word & 1u) != 0u)
            mask = classes(word, k.x) & 0x1ffffffu;
    }

    // A tile has one class below 22 and one from 22 on, or none: below[0] and below[1] are the wave's lanes under
    // this one in each. Lane c keeps the wave's count of class c.
    uint of_wave = WaveActiveBitOr(mask);
    uint2 below = 0u;
    uint mine = 0u;
    uint left = of_wave;
    while (left != 0u)
    {
        uint c = firstbitlow(left);
        left &= left - 1u;
        bool in_c = (mask & (1u << c)) != 0u;
        uint n = WaveActiveCountBits(in_c);
        uint under = WavePrefixCountBits(in_c);
        if (lane == c) mine = n;
        if (in_c) { if (c < 22u) below.x = under; else below.y = under; }
    }
    if (lane < 25u)
        counts[(lane << 5u) + w] = mine;
    GroupMemoryBarrierWithGroupSync();

    if (of_wave == 0u)
        return;
    left = of_wave;
    while (left != 0u)
    {
        uint c = firstbitlow(left);
        left &= left - 1u;
        uint before = WaveActiveSum(lane < w ? counts[(c << 5u) + lane] : 0u);
        if ((mask & (1u << c)) != 0u) { if (c < 22u) below.x += before; else below.y += before; }
    }

    if (mask != 0u)
    {
        uint be = list_word(table1, 64u);
        uint bs = view_shift(be);
        RWByteAddressBuffer bv = ResourceDescriptorHeap[min(be, NULL_SLOT)];
        uint fe = list_word(table1, 32u);
        uint fs = view_shift(fe);
        RWByteAddressBuffer fv = ResourceDescriptorHeap[min(fe, NULL_SLOT)];
        float4 value = asfloat((xy.x | (xy.y << 8u) | ((word << 16u) & 0xffff0000u)).xxxx);
        uint2 of_tile = uint2(firstbitlow(mask), firstbithigh(mask));
        for (uint i = 0u; i < 2u; i += 1u)
        {
            uint c = of_tile[i];
            if (c < (i == 0u ? 22u : 25u) && (i == 0u || c >= 22u))
            {
                uint at = fv.Load((c << 3u) + fs) + bv.Load(min(group * 100u + (c << 2u), MAX_BYTE - bs) + bs) + below[i];
                words[min(at, MAX_ELEMENT)] = value;
            }
        }
    }
}
