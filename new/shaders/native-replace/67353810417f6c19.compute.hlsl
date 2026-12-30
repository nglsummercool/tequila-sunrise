// 67353810417f6c19, compute: CS_CalcRTClassificationListCounts_71bbdf9d_Wrapped. For each run of 1,024 tiles of
// 16 x 16 pixels (one group; 16 console waves of 64) it counts how many tiles fall in each of the 25 classes of
// the lighting gathers, and writes the 25 counts. Hex numbers in brackets are places in the console listing.
//
// A tile gid = (group << 10) + thread is live when 16 x and 16 y lie inside the two floats at bytes 68 and 72 of
// table 1 +0x0 (0xc4-0xf4) and gid < k.y (0x104); it reads its word, element 2 k.y + gid of table 0 +0x780's
// typed buffer (0x110, 0x128). k = table 1 +0x60's constants. A tile with bit 0 of the word set has two classes
// (0x158-0x248), see classes(). Thread 0, if its own tile is live (0x134, 0x268), writes the group's counts to
// element `group` of table 1 +0x40 (stride 100, 0x1050-0x1228). The program writes nothing else.
//
// Why it is replaced: the console holds its counts in group memory by wave of 64 (0xf38-0xf94) and thread 0
// clears 800 dwords and sums them in a loop of 25 x 16 (0xfac-0x1018). For a host of 32-lane waves the
// translation makes the two halves of a console wave meet at a barrier of the whole group around each of those
// accesses: about 2,800 group barriers one after another, whatever the load. Counts are sums, so no order of
// threads or waves is needed: each wave adds its own count of a class with one atomic.
//
// Binds what b8f3f7979d6bbc50 and eae3498e6553afa8 (the raster twins of this pair) bind.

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

groupshared uint counts[25];

[WaveSize(32)]
[numthreads(1024, 1, 1)]
void main(uint3 group_id : SV_GroupID, uint t : SV_GroupIndex)
{
    uint table0 = ud[1u].x;
    uint table1 = ud[1u].y;
    uint group = group_id.x + ud[1u].z;

    if (t < 25u)
        counts[t] = 0u;

    uint ce = list_word(table1, 96u);
    bool ce_heap = (ce >> 31u) != 0u;
    ByteAddressBuffer cv = ResourceDescriptorHeap[min(ce_heap ? HEAP_VIEW_SLOT : ce, NULL_SLOT)];
    uint3 k = cv.Load3(min(ce_heap ? (ce << 4u) : 0u, MAX_BYTE));
    uint se = list_word(table1, 0u);
    ByteAddressBuffer sv = ResourceDescriptorHeap[min(se, NULL_SLOT)];
    float2 edge = asfloat(sv.Load2(68u + view_shift(se)));

    // The console's reciprocal and its two corrections (0x4c-0xc4) give the exact quotient; with no tiles in a
    // row there is none, and the row length is zero only with no tiles at all.
    uint width = max(k.z, 1u);
    uint first = group << 10u;
    uint gid = first + t;
    uint2 xy = uint2(gid % width, gid / width);
    bool live = edge.x > float(xy.x << 4u) && edge.y > float(xy.y << 4u) && gid < k.y;
    uint2 xy0 = uint2(first % width, first / width);
    bool live0 = edge.x > float(xy0.x << 4u) && edge.y > float(xy0.y << 4u) && first < k.y;

    uint mask = 0u;
    if (live)
    {
        RWBuffer<float4> words = ResourceDescriptorHeap[min(list_word(table0, 1920u), NULL_SLOT)];
        uint word = asuint(words[min((k.y << 1u) + gid, MAX_ELEMENT)].x);
        if ((word & 1u) != 0u)
            mask = classes(word, k.x) & 0x1ffffffu;
    }
    GroupMemoryBarrierWithGroupSync();

    uint left = WaveActiveBitOr(mask);
    while (left != 0u)
    {
        uint c = firstbitlow(left);
        left &= left - 1u;
        uint n = WaveActiveCountBits((mask & (1u << c)) != 0u);
        if (WaveIsFirstLane())
            InterlockedAdd(counts[c], n);
    }
    GroupMemoryBarrierWithGroupSync();

    if (t < 25u && live0)
    {
        uint be = list_word(table1, 64u);
        uint bs = view_shift(be);
        RWByteAddressBuffer bv = ResourceDescriptorHeap[min(be, NULL_SLOT)];
        bv.Store(min(group * 100u + (t << 2u), MAX_BYTE - bs) + bs, counts[t]);
    }
}
