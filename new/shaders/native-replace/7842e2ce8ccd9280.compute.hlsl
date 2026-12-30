// 7842e2ce8ccd9280, compute: CS_EmitCounts_Dynamic_Triangle. One group is 64 triangles of a mesh (group z: the
// mesh), one dispatch a mesh and an emitter. The emitter has up to 16 spheres that move with the mesh. A triangle that
// touches one of them (the first met from a random one on, round the list) emits a number of particles by its
// area: the whole part, and one more by chance for the rest. The program adds the number of all to the emitter's counter
// and writes nothing else.
//
// Why it is replaced: it shares its text with the program that emits. The title's own fills group memory with twelve
// values a sphere, of which the count reads four, and with a record a triangle, which it reads never. The
// translation keeps the order of those stores with 23 group barriers. Here: the four values, one barrier, one sum a
// wave and one add for each wave that has something to add. The sums and tests are the title's, in its order.

cbuffer UserData : register(b0, space0) { uint4 ud[2]; };   // ud[1]: table 0, table 1, emitter, first mesh
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
ByteAddressBuffer view_strides : register(t255, space1);     // low 30 bits 0: the slot holds a constant buffer

static const uint NULL_SLOT = 999999u;
static const uint TITLE_LIMIT = 606782u;
static const uint HEAP_VIEW_SLOT = 606783u;
static const uint MAX_BYTE = 0x7fffffc0u;
static const uint MAX_ELEMENT = 0x7ffffffu;
static const uint SPHERES = 16u;

struct Rows { uint4 r[8]; };
struct View { uint slot; uint shift; };
struct Mesh { uint index_view, vertex_view, stride, first, bone_stride, bone_first, triangles, matrices, remap, remap_first, flags; };

groupshared float4 spheres[SPHERES];                         // centre, radius squared

View table_view(uint table, uint entry)
{
    uint h = table_lists.Load(((table >> 5u) << 2u) + entry * 4u);
    bool heap = (h >> 31u) != 0u;
    View v;
    v.slot = min(heap ? HEAP_VIEW_SLOT : h, NULL_SLOT);
    v.shift = heap ? (h << 4u) : view_shifts.Load(min(h, 0x1fffffu) << 2u);
    return v;
}
View mesh_view(uint h)
{
    View v;
    v.slot = min(h & 0x7ffffffu, TITLE_LIMIT);
    v.shift = view_shifts.Load(v.slot << 2u);
    return v;
}
uint at(View v, uint b) { return min(b, MAX_BYTE - v.shift) + v.shift; }
uint load1(View v, uint b) { ByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; return r.Load(at(v, b)); }
uint2 load2(View v, uint b) { ByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; return r.Load2(at(v, b)); }
uint3 load3(View v, uint b) { ByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; return r.Load3(at(v, b)); }
uint4 load4(View v, uint b) { ByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; return r.Load4(at(v, b)); }
/// A row of the head of a mesh buffer, which the title reads as constants.
uint4 head(View v, uint row)
{
    if ((view_strides.Load(v.slot << 2u) & 0x3fffffffu) != 0u)
    {
        ByteAddressBuffer r = ResourceDescriptorHeap[v.slot];
        return r.Load4(row * 16u + v.shift);
    }
    ConstantBuffer<Rows> c = ResourceDescriptorHeap[v.slot];
    return c.r[row];
}

uint3 corners(Mesh m, uint prim)
{
    View v = mesh_view(m.index_view);
    if ((m.flags & 8u) == 0u)
    {
        Buffer<float4> r = ResourceDescriptorHeap[v.slot];
        uint i = prim * 3u;
        return uint3(asuint(r[min(i, MAX_ELEMENT)].x), asuint(r[min(i + 1u, MAX_ELEMENT)].x), asuint(r[min(i + 2u, MAX_ELEMENT)].x));
    }
    uint2 h = head(v, 0u).xy;
    uint start = ((h.x << 4u) & 0x1ffff0u) | 12u;
    uint t = load1(v, (prim << 2u) + start);
    uint2 d = load2(v, 12u + ((t >> 17u) & 0x7ff0u));
    uint b = ((((d.x << 2u) & 0x10000u) | (d.y & 0xffffu)) << 1u) + start + (h.y << 2u);
    uint3 a = b + uint3((t << 1u) & 254u, (t >> 6u) & 254u, (t >> 13u) & 254u);
    uint3 w = uint3(load1(v, a.x & 0x7ffffffcu), load1(v, a.y & 0x7ffffffcu), load1(v, a.z & 0x7ffffffcu));
    return (w >> ((a & 2u) << 3u)) & 0xffffu;
}

float3 place(Mesh m, View v, uint4 scale, uint4 offset, uint vertex)
{
    uint b = m.first + vertex * m.stride;
    if ((m.flags & 2u) == 0u)
        return asfloat(load3(v, b));
    uint2 w = load2(v, b);
    float x = mad(float(w.y >> 16u), asfloat(scale.z), asfloat(offset.z));
    float y = mad(float((w.x & 255u) | ((w.y & 0xffffu) << 8u)), asfloat(scale.y), asfloat(offset.y));
    float z = mad(float(w.x >> 8u), asfloat(scale.x), asfloat(offset.x));
    return offset.w == 0u ? float3(x, y, z) : offset.w == 1u ? float3(y, x, z) : float3(z, y, x);
}

uint bone(Mesh m, View v, View bits, uint head0, uint vertex)
{
    uint i = 0u;
    if (int(m.bone_first) >= 0)
    {
        uint wide = (head0 >> 17u) & 0xfffu;
        if ((head0 >> 30u) & 1u)
        {
            if ((head0 >> 29u) & 1u)
                i = wide;
            else
            {
                uint a = m.bone_first + (vertex << (wide & 31u));
                i = (load1(v, a & ~3u) >> ((a << 3u) & 24u)) & (wide != 0u ? 0xffffu : 255u);
            }
        }
        else
        {
            i = load1(v, m.bone_first + vertex * m.bone_stride);
            i = m.bone_stride == 4u ? (i & 255u) : m.bone_stride == 8u ? (i & 0xffffu) : i;
        }
    }
    if (m.remap != 0xffffffffu)
    {
        uint k = m.remap_first + i;
        uint w = load1(bits, m.remap + ((k >> 2u) & 1020u));
        uint low = w & 0xffffu;
        uint bit = 1u << (k & 15u);
        i = k & ~4095u;
        if (low & bit)
            i |= (w >> 16u) + countbits(low & (bit - 1u)) + 1u;
    }
    return m.matrices + (uint(float(i)) & 4095u);
}
float3 moved(View matrices, uint i, float3 p)
{
    float4 a = asfloat(load4(matrices, i * 48u)), b = asfloat(load4(matrices, i * 48u + 16u)), c = asfloat(load4(matrices, i * 48u + 32u));
    return float3(mad(a.z, p.z, mad(a.y, p.y, a.x * p.x)) + a.w, mad(b.z, p.z, mad(b.y, p.y, b.x * p.x)) + b.w, mad(c.z, p.z, mad(c.y, p.y, c.x * p.x)) + c.w);
}

float dots(float3 a, float3 b) { return mad(a.z, b.z, mad(a.x, b.x, a.y * b.y)); }
uint mix24(uint a, uint b, uint c) { return (a & 0xffffffu) * (b & 0xffffffu) + c; }
uint seeded(uint x) { return mix24(0xc083c5u, x, 0x3c6ef35fu); }

/// Whether the sphere `s` touches the triangle; `n` its normal, `e0` to `e2` its edges, `l` their lengths squared.
bool touches(float4 s, float3 p0, float3 p1, float3 p2, float3 n, float nn, float3 e0, float3 e1, float3 e2, float3 l)
{
    float3 a = p0 - s.xyz, b = p1 - s.xyz, c = p2 - s.xyz;
    float d = mad(a.z, n.z, mad(a.x, n.x, a.y * n.y));
    float aa = dots(a, a), ab = dots(a, b), bb = dots(b, b), bc = dots(b, c), cc = dots(c, c), ac = dots(a, c);
    float k0 = ab - aa, k1 = bc - bb, k2 = ac - cc;
    float3 q0 = mad(l.x, a, -(k0 * e0)), q1 = mad(l.y, b, -(k1 * e1)), q2 = mad(l.z, c, -(k2 * e2));
    float3 r0 = mad(l.x, c, -q0), r1 = mad(l.y, a, -q1), r2 = mad(l.z, b, -q2);
    // All of it without a branch: the threads of a wave part ways too often for a way out to pay.
    bool clear = and(aa > s.w, and(ab > aa, ac > aa));
    clear = or(clear, d * d > nn * s.w);
    clear = or(clear, and(bb > s.w, and(ab > bb, bc > bb)));
    clear = or(clear, and(cc > s.w, and(ac > cc, bc > cc)));
    clear = or(clear, and(dots(q0, q0) > l.x * l.x * s.w, 0.0f < dots(q0, r0)));
    clear = or(clear, and(dots(q1, q1) > l.y * l.y * s.w, 0.0f < dots(q1, r1)));
    clear = or(clear, and(dots(q2, q2) > l.z * l.z * s.w, 0.0f < dots(q2, r2)));
    return !clear;
}

[WaveSize(32)]
[numthreads(64, 1, 1)]
void main(uint3 group_id : SV_GroupID, uint lane : SV_GroupIndex)
{
    uint record = ud[1u].z * 1420u;
    uint mesh = ud[1u].w + group_id.z;
    uint prim = (group_id.x << 6u) + lane;

    View emitters = table_view(ud[1u].y, 3u);
    View meshes = table_view(ud[1u].y, 1u);
    View counts = table_view(ud[1u].y, 5u);
    ByteAddressBuffer mesh_count = ResourceDescriptorHeap[counts.slot];
    // Zero past the end: no triangles then.
    uint h2 = table_lists.Load(((ud[1u].y >> 5u) << 2u) + 20u);
    bool inside = mesh < mesh_count.Load((h2 >> 31u) != 0u ? (h2 << 4u) : 0u);

    uint entries = load1(emitters, record + 544u);
    if (lane < min(entries, SPHERES))
    {
        View list = table_view(ud[1u].y, 0u);
        float4 s = asfloat(load4(list, ((ud[1u].z << 4u) + lane) * 40u));
        float4 x = asfloat(load4(meshes, mesh * 164u + 116u)), y = asfloat(load4(meshes, mesh * 164u + 132u)), z = asfloat(load4(meshes, mesh * 164u + 148u));
        spheres[lane] = float4(mad(s.x, x.x, mad(s.y, x.y, mad(s.z, x.z, x.w))), mad(s.x, y.x, mad(s.y, y.y, mad(s.z, y.z, y.w))), mad(s.x, z.x, mad(s.y, z.y, mad(s.z, z.z, z.w))), s.w * s.w);
    }
    GroupMemoryBarrierWithGroupSync();

    uint n = 0u;
    uint4 r0 = load4(meshes, mesh * 164u), r1 = load4(meshes, mesh * 164u + 48u);
    if (inside && prim < r1.x && entries != 0u)
    {
        uint2 bones = load2(meshes, mesh * 164u + 24u);
        Mesh m;
        m.index_view = r0.x; m.vertex_view = r0.y; m.stride = r0.z; m.first = r0.w;
        m.bone_stride = bones.x; m.bone_first = bones.y;
        m.triangles = r1.x; m.matrices = r1.y; m.remap = r1.z; m.remap_first = r1.w;
        m.flags = load1(meshes, mesh * 164u + 64u);

        uint3 v = corners(m, prim);
        View vertices = mesh_view(m.vertex_view);
        uint4 scale = 0u, offset = 0u;
        if ((m.flags & 2u) != 0u) { scale = head(vertices, 7u); offset = head(vertices, 6u); }
        float3 p0 = place(m, vertices, scale, offset, v.x), p1 = place(m, vertices, scale, offset, v.y), p2 = place(m, vertices, scale, offset, v.z);
        if (m.matrices != 0xffffffffu && (load1(emitters, record + 12u) & 16u) == 0u)
        {
            uint head0 = (m.flags & 24u) == 24u ? head(mesh_view(m.index_view), 0u).x : 0u;
            View bits = table_view(ud[1u].x, 86u), matrices = table_view(ud[1u].x, 5u);
            p0 = moved(matrices, bone(m, vertices, bits, head0, v.x), p0);
            p1 = moved(matrices, bone(m, vertices, bits, head0, v.y), p1);
            p2 = moved(matrices, bone(m, vertices, bits, head0, v.z), p2);
        }

        float3 e0 = p1 - p0, e1 = p2 - p1, e2 = p0 - p2, f = p2 - p0;
        float3 l = float3(dots(e0, e0), dots(e1, e1), dots(e2, e2));
        float3 cr = float3(mad(f.z, e0.y, -(f.y * e0.z)), mad(f.x, e0.z, -(f.z * e0.x)), mad(f.y, e0.x, -(f.x * e0.y)));
        float nn = mad(cr.z, cr.z, mad(cr.x, cr.x, cr.y * cr.y));

        uint seed = load1(emitters, record + 608u) + prim;
        uint k = seed % entries;
        uint steps = min(entries, 4096u);
        for (uint i = 0u; i < steps; i++)
        {
            if (touches(spheres[min(k, SPHERES - 1u)], p0, p1, p2, cr, nn, e0, e1, e2, l))
            {
                float area = sqrt(mad(cr.x, cr.x, mad(cr.z, cr.z, cr.y * cr.y))) * 0.5f;
                area = (asuint(area) & 0x7f800000u) != 0x7f800000u ? area : 0.0f;
                float amount = area * asfloat(load1(emitters, record + 564u));
                float rest = frac(amount);
                rest = rest >= 1.0f ? 0.99999994f : rest;
                uint a = seeded(k), b = seeded(prim), c = mix24(b, a, seeded(seed));
                uint d = mix24(c, a, b), e = mix24(c, d, a);
                float chance = 5.9604644775390625e-8f * float(mix24((d >> 12u) ^ d, (e >> 12u) ^ e, (c >> 12u) ^ c) & 0xffffffu);
                n = uint(floor(amount)) + (chance < rest ? 1u : 0u);
                break;
            }
            k = k + 1u < entries ? k + 1u : 0u;
        }
    }

    uint sum = WaveActiveSum(n);
    if (sum != 0u && WaveIsFirstLane())
    {
        uint h = table_lists.Load(((ud[1u].y >> 5u) << 2u) + 16u);
        uint shift = (h >> 31u) != 0u ? (h << 4u) : view_shifts.Load(min(h, 0x1fffffu) << 2u);
        RWByteAddressBuffer counters = ResourceDescriptorHeap[min(h, NULL_SLOT)];
        uint before;
        counters.InterlockedAdd(min(ud[1u].z << 2u, MAX_BYTE - shift) + shift, sum, before);
    }
}
