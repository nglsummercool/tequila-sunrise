// 8dd8d739047fe557, compute: CS_GenerateShaderBinOffsets. One thread a bin (bin 64 gid + i, bin < n), a bin the rays or
// hits of one shader record. For the counts a and, where the constants ask for them, b: it writes each bin's offset
// (the running sum of the counts before it in the group, from a range the group takes off a counter with one atomic),
// and for each bin in use it raises its shader's group count to the bin's, and puts the bin into that shader's list.
//
// Why it is replaced: the translation stands two host waves in for one console wave, one wave operation after another,
// and meets at up to 34 group barriers on the way. Here the threads number the two waves (one barrier), each wave leaves
// its sums (one), one thread takes the ranges (one). The lists need none of the sums, so they go out before the wait.
//
// Order. The counters' ranges between groups, and the places of the bins within one shader's list, are the atomics'
// order in the translation too. A bin's offset within its group's range is the same.
//
// Table 0: +0x480 the shader records (116 bytes a bin, the shader's number in the top 10 bits). Table 1: +0x0 the counts
// b, +0x20 the counts a, +0x40 the two counters, +0x60 the lists of b, +0x80 the group counts of a, +0xa0 the offsets
// of b, +0xc0 the group counts of b, +0xe0 the offsets of a, +0x100 the lists of a.

cbuffer UserData : register(b0, space0) { uint4 ud[3]; };
// ud[1]: table 0, table 1, shaders (the last two bins have shaders of their own), rays a thread group;
// ud[2]: whether there are counts b, bins, first group (Other(260)), bits 30-31: dwords t0's view begins early
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
ByteAddressBuffer records : register(t0, space2);
Buffer<float4> counts_b : register(t1, space2);
Buffer<float4> counts_a : register(t2, space2);

static const uint NULL_SLOT = 999999u;
static const uint MAX_BYTE = 2147483584u;
static const uint MAX_ELEMENT = 134217727u;

groupshared uint g_arrived;
groupshared uint2 g_sums[2];
groupshared uint2 g_base;

uint shift_of(uint slot) { return view_shifts.Load(min(slot, 2097151u) << 2u); }

// ceil(count / size) as the console works it out: a reciprocal and two corrections (a size of 0 gives what it gives there).
uint groups_of(uint count, uint size)
{
    uint r = uint(4294966784.0f * (1.0f / float(size)));
    uint v = size + count - 1u, minus = 0u - size;
    r += uint((uint64_t(r) * uint64_t(minus * r)) >> 32u);
    uint q = uint((uint64_t(v) * uint64_t(r)) >> 32u);
    uint rest = v - q * size;
    if (size <= rest) { q += 1u; rest -= size; }
    return size <= rest ? q + 1u : q;
}

void into_list(uint args_slot, uint args_shift, uint list_slot, uint shader, uint count, uint bin)
{
    RWByteAddressBuffer args = ResourceDescriptorHeap[min(args_slot, NULL_SLOT)];
    RWBuffer<float4> list = ResourceDescriptorHeap[min(list_slot, NULL_SLOT)];
    uint at, last = MAX_BYTE - args_shift;
    args.InterlockedMax(min(shader << 5u, last) + args_shift, groups_of(count, ud[1].w));
    args.InterlockedAdd(min((shader << 5u) + 4u, last) + args_shift, 1u, at);
    list[min(at + shader * ud[2].y, MAX_ELEMENT)] = asfloat(bin).xxxx;
}

[WaveSize(32)]
[numthreads(64, 1, 1)]
void main(uint3 group_id : SV_GroupID)
{
    uint lane = WaveGetLaneIndex();
    uint table = (ud[1].y >> 5u) << 2u;
    uint4 s0 = table_lists.Load4(table);
    uint4 s1 = table_lists.Load4(table + 16u);
    uint list_a = table_lists.Load(table + 32u);
    uint shift_counter = shift_of(s0.z), shift_a = shift_of(s1.x), shift_b = shift_of(s1.z);

    g_arrived = 0u;
    GroupMemoryBarrierWithGroupSync();
    uint w = 0u;
    if (lane == 0u)
        InterlockedAdd(g_arrived, 1u, w);
    w = WaveReadLaneFirst(w) & 1u;

    uint bins = ud[2].y, bin = ((group_id.x + ud[2].z) << 6u) + (w << 5u) + lane, e = min(bin, MAX_ELEMENT);
    bool live = bin < bins, two = ud[2].x != 0u;
    uint2 n = 0u;
    if (live)
    {
        n.x = asuint(counts_a[e].x);
        if (two)
            n.y = asuint(counts_b[e].x);
    }
    uint2 before = WavePrefixSum(n), sum = WaveActiveSum(n);
    if (lane == 0u)
        g_sums[w] = sum;

    if ((n.x | n.y) != 0u)
    {
        uint shader;
        if (bin == bins - 1u)
            shader = ud[1].z - 1u;
        else if (bin == bins - 2u)
            shader = ud[1].z - 2u;
        else
        {
            uint early = (ud[2].w >> 28u) & 12u;
            shader = records.Load(min(bin * 116u, MAX_BYTE - early) + early) >> 22u;
        }
        if (n.x != 0u)
            into_list(s1.x, shift_a, list_a, shader, n.x, bin);
        if (n.y != 0u)
            into_list(s1.z, shift_b, s0.w, shader, n.y, bin);
    }
    GroupMemoryBarrierWithGroupSync();

    if (w == 1u)
        before += g_sums[0];
    if (w == 0u && lane == 0u)
    {
        RWByteAddressBuffer counter = ResourceDescriptorHeap[min(s0.z, NULL_SLOT)];
        uint2 all = g_sums[0] + g_sums[1], base = 0u;
        counter.InterlockedAdd(shift_counter, all.x, base.x);
        if (two)
            counter.InterlockedAdd(shift_counter + 4u, all.y, base.y);
        g_base = base;
    }
    GroupMemoryBarrierWithGroupSync();

    if (live)
    {
        before += g_base;
        RWBuffer<float4> offsets_a = ResourceDescriptorHeap[min(s1.w, NULL_SLOT)];
        offsets_a[e] = asfloat(before.x).xxxx;
        if (two)
        {
            RWBuffer<float4> offsets_b = ResourceDescriptorHeap[min(s1.y, NULL_SLOT)];
            offsets_b[e] = asfloat(before.y).xxxx;
        }
    }
}
