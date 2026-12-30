// CS_PrescalarizeLightLoop, written out by hand from its translation: for every tile the lights that touch any of its
// depth slices, as twelve words of 32 lights, without those that this kind of pixel does not take.
//
// The title walks slice by slice, word by word, light by light and waits for one read after another (its list lives in
// registers picked by number, which the translation had to answer with first-lane loops). A word is the OR over the
// slices, and whether a light is left out does not depend on the slice: so here all words are fetched together, joined,
// and every light left is looked up once, many at a time.
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };  // ud[1].y the table, ud[1].z the views' shifts
cbuffer Scene : register(b128, space1) { uint4 scene[178]; };
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer Frame : register(t128, space1);
ByteAddressBuffer Lights : register(t0, space2);
Buffer<float4> Clusters : register(t1, space2);
Texture2D<float4> Least : register(t2, space2);
Texture2D<uint4> Most : register(t3, space2);

static const uint NULL_SLOT = 999999u, MAX_BYTE = 0x7fffffc0u;

uint slot(uint entry) { return min(table_lists.Load(((ud[1].y >> 5u) << 2u) + (entry << 2u)) & 0x0fffffffu, NULL_SLOT); }

// The bits of word w between the least and the most light, with the title's own arithmetic.
uint between(uint w, uint least, int count)
{
    const uint from = uint(clamp(int(least - (w << 5u)), 0, 31));
    const int n = min(count, int(32u - from));
    return n == 32 ? ~0u : ((1u << (uint(n) & 31u)) - 1u) << (from & 31u);
}

uint4 row(uint at)
{
    return uint4(asuint(Clusters[min(at, 134217727u)].x), asuint(Clusters[min(at + 1u, 134217727u)].x),
                 asuint(Clusters[min(at + 2u, 134217727u)].x), asuint(Clusters[min(at + 3u, 134217727u)].x));
}

[numthreads(8, 8, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID)
{
    const uint2 at = group.xy * 8u + thread.xy;
    Texture2D<float4> Slices = ResourceDescriptorHeap[slot(2u)];
    uint wide, high, levels;
    Slices.GetDimensions(0u, wide, high, levels);
    // the title takes the size from the view's packed words: 16 bits each
    if (at.x >= (((wide - 1u) & 0xffffu) + 1u) || at.y >= (((high - 1u) & 0xffffu) + 1u)) return;

    // everything that needs no answer first
    uint left = asuint(Slices.Load(int3(at, 0)).x);
    const uint least = asuint(Least.Load(int3(at, 0)).x), most = Most.Load(int3(at, 0)).x;
    Texture2D<uint4> Kinds = ResourceDescriptorHeap[slot(3u)];
    const uint kind = Kinds.Load(int3(at >> 1u, 0)).x;
    const uint2 grid = Frame.Load2(1296u + ((ud[1].z & 3u) << 2u));
    RWTexture3D<float4> Out = ResourceDescriptorHeap[slot(4u)];
    const float none = asfloat(0xffffffffu);
    if (left == 0u) { Out[uint3(at, 0u)] = none; return; }

    const uint lights_shift = (ud[1].z >> 28u) & 12u;
    const bool choose = (kind & 21u) != 16u && (scene[3].w & 1u) == 1u;
    const uint outs = ((kind & 4u) != 0u ? 1u << 21u : 0u) | ((kind & 16u) == 0u ? 1u << 17u : 0u) | ((kind & 1u) != 0u ? 1u << 26u : 0u);
    const uint first = min(least >> 5u, 11u), last = min(most >> 5u, 11u), base = grid.y * (at.y >> 2u) + grid.y * (at.x >> 2u) * grid.x;
    const int count = int(1u - least + most);

    uint4 word[3] = { uint4(0, 0, 0, 0), uint4(0, 0, 0, 0), uint4(0, 0, 0, 0) };
    if (first <= last)
    {
        [loop] for (uint round = 0u; round < 32u && left != 0u; round++)
        {
            const uint a = (base + firstbitlow(left)) * 13u + 1u;
            left &= left - 1u;
            [unroll] for (uint g = 0u; g < 3u; g++) if (first <= g * 4u + 3u && g * 4u <= last) word[g] |= row(a + g * 4u);
        }
        uint4 rest[3];
        uint any_left = 0u;
        {
            [unroll] for (uint g = 0u; g < 3u; g++)
            {
                [unroll] for (uint i = 0u; i < 4u; i++) { const uint w = g * 4u + i; word[g][i] &= w < first || w > last ? 0u : between(w, least, count); }
                rest[g] = choose ? word[g] : 0u;
                any_left |= rest[g].x | rest[g].y | rest[g].z | rest[g].w;
            }
        }
        [loop] for (uint turn = 0u; turn < 32u && any_left != 0u; turn++)
        {
            any_left = 0u;
            [unroll] for (uint g = 0u; g < 3u; g++) if ((rest[g].x | rest[g].y | rest[g].z | rest[g].w) != 0u)
            {
                const uint4 bit = rest[g] & (0u - rest[g]);   // one light of every word
                uint4 taken;
                [unroll] for (uint i = 0u; i < 4u; i++)
                {
                    const uint light = (g * 4u + i) * 32u + (firstbitlow(rest[g][i]) & 31u);
                    taken[i] = bit[i] == 0u ? 0u : Lights.Load(min(light * 512u + 24u + lights_shift, MAX_BYTE)) & outs;
                }
                word[g] ^= select((countbits(taken) & 1u) != 0u, bit, 0u);
                rest[g] ^= bit;
                any_left |= rest[g].x | rest[g].y | rest[g].z | rest[g].w;
            }
        }
    }
    const uint4 all = word[0] | word[1] | word[2];
    if ((all.x | all.y | all.z | all.w) == 0u) { Out[uint3(at, 0u)] = none; return; }
    Out[uint3(at, 0u)] = asfloat((first & 0xffffu) | (last << 16u));
    [unroll] for (uint g = 0u; g < 3u; g++) [unroll] for (uint i = 0u; i < 4u; i++) Out[uint3(at, g * 4u + i + 1u)] = asfloat(word[g][i]);
}
