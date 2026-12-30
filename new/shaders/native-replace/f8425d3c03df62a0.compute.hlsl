// CS_MatMulAlignedOperation: product += A x B in halves, one block of 256 of the inner size a pass. Written out by hand from
// the title's translation; same words out, bit for bit: the same order of arithmetic (`precise`), and the running sums
// rounded to halves after every second step as the title does.
//
// A group makes 64 rows by 64 columns, a thread 4 by 4 of them. Both tiles stand in group memory as floats, opened from
// halves once when they are read and not in every step.
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };       // ud[1].x: the table
cbuffer Constants : register(b128, space1) { uint4 c[2]; };     // where product, A and B start (in 8 halves); rows, inner size, columns, block
ByteAddressBuffer table_lists : register(t252, space1);

static const uint NULL_SLOT = 999999u, MAX_ELEMENT = 134217727u;
RWBuffer<uint4> view(uint h) { return ResourceDescriptorHeap[min(h & 0x0fffffffu, NULL_SLOT)]; }

groupshared float4 tile_a[64][16], tile_b[64][16];              // 32 KB, the most a group may have

[numthreads(16, 16, 1)]
void main(uint3 group : SV_GroupID, uint3 id : SV_GroupThreadID)
{
    const uint rows = c[1].x, depth = c[1].y, columns = c[1].z, from = c[1].w << 8u;
    const uint until = min(from + 256u, depth);
    const uint row = (group.x << 6u) + (id.y << 2u), column = (group.y << 6u) + (id.x << 2u);
    const uint3 list = table_lists.Load3((ud[1].x >> 5u) << 2u);        // B, product, A
    const bool wide = column < columns;
    float4 sum[4] = { (float4)0.0f, (float4)0.0f, (float4)0.0f, (float4)0.0f };
    uint r;
    if (from < until)
    {
        RWBuffer<uint4> a = view(list.z), b = view(list.x);
        uint k = from;
        for (uint tile = 0u; tile < 4u && k < until; tile++)
        {
            for (r = 0u; r < 4u; r++)
            {
                uint4 x = 0u, y = 0u;
                if (k + (id.x << 2u) < depth && row + r < rows) x = a[min((k + (id.x << 2u) + depth * (row + r) + (c[0].y << 3u)) >> 2u, MAX_ELEMENT)] & 0xffffu;
                if (k + (id.y << 2u) + r < depth && wide) y = b[min(((k + (id.y << 2u) + r) * columns + column + (c[0].z << 3u)) >> 2u, MAX_ELEMENT)] & 0xffffu;
                tile_a[(id.y << 2u) + r][id.x] = f16tof32(x);
                tile_b[(id.y << 2u) + r][id.x] = f16tof32(y);
            }
            GroupMemoryBarrierWithGroupSync();
            for (uint pair = 0u; pair < 16u; pair += 2u)
                [unroll] for (uint i = pair; i < pair + 2u; i++)
                {
                    const float4 b0 = tile_b[i * 4u][id.x], b1 = tile_b[i * 4u + 1u][id.x], b2 = tile_b[i * 4u + 2u][id.x], b3 = tile_b[i * 4u + 3u][id.x];
                    [unroll] for (r = 0u; r < 4u; r++)
                    {
                        const float4 v = tile_a[(id.y << 2u) + r][i];
                        precise float4 s = mad(v.xxxx, b0, v.y * b1) + mad(v.zzzz, b2, v.w * b3) + sum[r];
                        sum[r] = s;
                        if ((i & 1u) != 0u) sum[r] = f16tof32(f32tof16(sum[r]));
                    }
                }
            GroupMemoryBarrierWithGroupSync();
            k += 64u;
        }
    }
    RWBuffer<uint4> product = view(list.y);
    if (wide)
        for (r = 0u; r < 4u; r++)
            if (row + r < rows)
            {
                const uint at = min((columns * (row + r) + column + (c[0].x << 3u)) >> 2u, MAX_ELEMENT);
                product[at] = f32tof16(f16tof32(product[at] & 0xffffu) + sum[r]);
            }
}
