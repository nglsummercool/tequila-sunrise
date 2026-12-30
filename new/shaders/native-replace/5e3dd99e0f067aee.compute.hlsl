// 5e3dd99e0f067aee, compute: CS_Emit_Dynamic_Model_AttachMesh_Skinned. One group is 64 triangles of a mesh (group z: the mesh), one dispatch
// a mesh and an emitter: particles thrown off burning and hit bodies. A triangle that touches one of the emitter's up to 16 spheres
// asks for particles as 7842e2ce8ccd9280 counts them; the group takes places for the sum from the emitter's counter, the threads
// share the particles out among themselves, and each particle reads its triangle again and writes 96 bytes.
//
// Why it is replaced: the title's own is one program of 10,800 instructions for two console lanes a thread. Its search for triangles
// takes three quarters of its time, and all of it runs in the many registers which the rare particle needs. Here: the search of the
// count (one lane a thread, one barrier), the way out for a group without a particle, and the particle by itself. The order in
// which triangles, particles and threads are matched is the title's: 32 threads do that for the 64 lanes.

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

static const uint NONE = 0xffffffffu;
groupshared float4 spheres[SPHERES];                         // centre, radius squared
groupshared float3 wide_up[SPHERES], wide_down[SPHERES];     // what a distance counts for on either side of the centre
groupshared uint hit[2];                                     // the triangles that emit, a bit each
groupshared uint wanted, taken, total, first_slot;           // particles: asked for, given out, room for, place of the first
groupshared uint prim_of[64], left[64];                      // the triangles that emit, in order: their number, particles still to come
groupshared uint give_from[64], give_number[64];             // what each thread makes next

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

uint bone_number(Mesh m, View v, View bits, uint head0, uint vertex)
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
    return i;
}
uint bone(Mesh m, View v, View bits, uint head0, uint vertex) { return m.matrices + (uint(float(bone_number(m, v, bits, head0, vertex))) & 4095u); }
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

/// A buffer the title writes: no view of the whole heap for these.
View written_view(uint table, uint entry)
{
    View v = table_view(table, entry);
    v.slot = min(table_lists.Load(((table >> 5u) << 2u) + entry * 4u), NULL_SLOT);
    return v;
}
/// The title's random numbers: 24 bits for a thread's seed and a use's two constants.
uint random24(uint s, uint a, uint b)
{
    uint x = 0xc083c5u * a + s;
    uint y = mix24(0xc083c5u, x, b);
    uint z = mix24(0xc083c5u, (y >> 12u) ^ y, (x >> 12u) ^ x);
    return (z & 0xffffffu) ^ (z >> 12u);
}
bool some(float4 v) { return any(or(0.0f < v, 0.0f > v)); }
float unit(float x, float r) { return x == 0.0f ? 0.0f : x * r; }

/// Word 1 of what table 1 lists seventh.
uint linked() { View v = table_view(ud[1u].y, 7u); ByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; return r.Load(4u + v.shift); }

/// Particle `number` of `total`: from triangle `prim`, by the thread whose seed is `h`.
void particle(Mesh m, uint mesh, uint prim, uint number, uint h, uint entries, View emitters, View meshes)
{
    uint record = ud[1u].z * 1420u;
    // where on the triangle
    const float S = asfloat(0x37800080u);                    // 1 / 65535
    uint a = 0xa85303ffu + h * 0x915f77f5u;
    uint b = 0xb43f8a20u + a * 0x915f77f5u;
    uint c = ((a >> 16u) ^ a) + ((b >> 16u) ^ b) * 0x915f77f5u;
    a = 0xde475386u + ((c >> 16u) ^ c) * 0x915f77f5u;
    b = 0x22e0122bu + a * 0x915f77f5u;
    c = 61u ^ (((a >> 16u) ^ a) + ((b >> 16u) ^ b) * 0x915f77f5u);
    c = (c << 3u) + c;
    c = ((c >> 4u) ^ c) * 0x27d4eb2du;
    c = (c >> 15u) ^ c;
    float low = float(c & 0xffffu), high = float(c >> 16u);
    bool over = 1.0f < S * (low + high);
    float3 at3;
    at3.x = over ? mad(-S, low, 1.0f) : S * low;
    at3.y = over ? mad(-S, high, 1.0f) : S * high;
    at3.z = (1.0f - at3.x) - at3.y;
    uint kind = load1(emitters, record + 12u);
    if ((kind & 4u) != 0u) at3 = asfloat(0x3eaaaaabu).xxx;

    uint3 v = corners(m, prim);
    View vertices = mesh_view(m.vertex_view), bits = table_view(ud[1u].x, 86u), matrices = table_view(ud[1u].x, 5u);
    uint4 scale = 0u, offset = 0u;
    if ((m.flags & 2u) != 0u) { scale = head(vertices, 7u); offset = head(vertices, 6u); }
    uint head0 = (m.flags & 24u) == 24u ? head(mesh_view(m.index_view), 0u).x : 0u;
    float3 p[3], q[3];                                       // the corners as they lie in the mesh, and moved by their bones
    bool moving = true;                                      // no bone's first row is all zeroes
    [unroll] for (uint i = 0u; i < 3u; i++)
    {
        p[i] = place(m, vertices, scale, offset, v[i]);
        uint k = (m.matrices + (bone_number(m, vertices, bits, head0, v[i]) & 4095u)) * 48u;
        float4 x = asfloat(load4(matrices, k)), y = asfloat(load4(matrices, k + 16u)), z = asfloat(load4(matrices, k + 32u));
        q[i] = float3(mad(x.z, p[i].z, mad(x.y, p[i].y, x.x * p[i].x)) + x.w, mad(y.z, p[i].z, mad(y.y, p[i].y, y.x * p[i].x)) + y.w, mad(z.z, p[i].z, mad(z.y, p[i].y, z.x * p[i].x)) + z.w);
        moving = moving && some(x);
    }
    float3 own = mad(p[2], at3.zzz, mad(p[1], at3.yyy, p[0] * at3.x)), now = mad(q[2], at3.zzz, mad(q[1], at3.yyy, q[0] * at3.x));
    float3 d = q[1] - q[0], e = q[2] - q[0];
    float3 n = float3(mad(e.z, d.y, -(e.y * d.z)), mad(e.x, d.z, -(e.z * d.x)), mad(e.y, d.x, -(e.x * d.y)));
    float r = rsqrt(mad(n.z, n.z, mad(n.x, n.x, n.y * n.y)));
    n = float3(unit(n.x, r), unit(n.y, r), unit(n.z, r));

    // into the world, a random step along the normal
    float4 mx = asfloat(load4(meshes, mesh * 164u + 68u)), my = asfloat(load4(meshes, mesh * 164u + 84u)), mz = asfloat(load4(meshes, mesh * 164u + 100u));
    float3 out_ = float3(mad(n.z, mx.z, mad(n.x, mx.x, n.y * mx.y)), mad(n.z, my.z, mad(n.x, my.x, n.y * my.y)), mad(n.z, mz.z, mad(n.x, mz.x, n.y * mz.y)));
    const float T = asfloat(0x33800000u);                    // 2^-24
    uint s = seeded(h);
    float4 way = asfloat(load4(emitters, record + 400u));
    float step = mad(T * (way.w - way.z), float(random24(s, 0xb6abeau, 0x47b6abeau)), way.z);
    float3 place_ = float3(
        mad(step, out_.x, mad(now.x, mx.x, mad(now.y, mx.y, mad(now.z, mx.z, mx.w)))),
        mad(step, out_.y, mad(now.x, my.x, mad(now.y, my.y, mad(now.z, my.z, my.w)))),
        mad(step, out_.z, mad(now.x, mz.x, mad(now.y, mz.y, mad(now.z, mz.z, mz.w)))));

    // inside any sphere, each side of its centre with a width of its own?
    bool within = false;
    if (moving)
    {
        float3 o = m.matrices == 0xffffffffu || (kind & 16u) != 0u ? own : now;
        for (uint k = 0u; k < min(entries, 4096u); k++)
        {
            uint w = min(k, SPHERES - 1u);
            float3 f = o - spheres[w].xyz;
            float3 g = mad(wide_up[w] - wide_down[w], select(0.0f > f, 1.0f, 0.0f), wide_down[w]) * f;
            if (mad(g.z, g.z, mad(g.x, g.x, g.y * g.y)) < spheres[w].w) { within = true; break; }
        }
    }

    uint link = linked(), tag = 0xffffffu;
    if (link != 0xffffffffu)
    {
        uint w = load1(table_view(ud[1u].x, 47u), link << 2u);
        tag = w < 0x1000000u ? (w & 0xffff0000u) | (link & 0xffffu) : w;
    }

    // its speed
    float2 fast = asfloat(load2(emitters, record + 328u));
    float speed = mad(T * float(random24(s, 0xbaca12u, 0x4dbaca12u)), fast.y - fast.x, fast.x);
    float3 to = asfloat(load3(emitters, record + 344u)) * speed;
    float ll = mad(to.z, to.z, mad(to.x, to.x, to.y * to.y)), l = 0.0f;
    float3 dir = float3(0.0f, 0.0f, 1.0f);
    if (asfloat(0x38d1b717u) <= ll)
    {
        float k = rsqrt(ll);
        l = sqrt(ll); dir = float3(unit(to.x, k), unit(to.y, k), unit(to.z, k));
    }
    uint how = load1(emitters, record + 600u);
    float3 face = (how & 0x4000u) == 0u ? out_ : l * dir;

    float2 life = asfloat(load2(emitters, record + 312u));
    float lives = mad(T * float(random24(s, 0x7b4dd7u, 0x4e7b4dd7u)), life.y - life.x, life.x);
    float age;
    if ((how & 512u) == 0u)
    {
        float2 span = asfloat(load2(emitters, record + 392u));
        float part = float(number) == 0.0f ? 0.0f : float(number) * (1.0f / float(total));
        age = asfloat(load1(emitters, record + 552u)) * mad(span.y, part, span.x);
    }
    else
        age = (T * lives) * float(random24(s, 0x3bd19cu, 0x4f3bd19cu));
    uint look = uint(floor(mad(T * float(random24(s, 0xfc5561u, 0x4ffc5561u)), way.y - way.x, way.x + 0.5f)));
    uint3 marks = load3(emitters, record + 1240u);

    View particles = written_view(ud[1u].y, 13u);
    RWByteAddressBuffer o = ResourceDescriptorHeap[particles.slot];
    uint t = (first_slot + number) * 96u;
    o.Store3(at(particles, t), asuint(place_));
    o.Store3(at(particles, t + 12u), asuint(place_));
    o.Store3(at(particles, t + 24u), asuint(face));
    o.Store4(at(particles, t + 36u), uint4(asuint(dir), asuint(l)));
    o.Store4(at(particles, t + 52u), uint4((mesh & 255u) | ((prim << 8u) & 0xffff00u) | 0x7f000000u, h, 0u, asuint(lives)));
    o.Store2(at(particles, t + 68u), uint2(asuint(age), (look << 8u) | look));
    o.Store4(at(particles, t + 76u), uint4(marks.x | (within ? 16u : 8u), marks.yz, tag));
    o.Store(at(particles, t + 92u), load1(emitters, record + 616u));
}

[WaveSize(32)]
[numthreads(64, 1, 1)]
void main(uint3 group_id : SV_GroupID, uint lane : SV_GroupIndex)
{
    uint record = ud[1u].z * 1420u;
    uint mesh = ud[1u].w + group_id.z;
    uint prim = (group_id.x << 6u) + lane;

    View emitters = table_view(ud[1u].y, 9u);
    View meshes = table_view(ud[1u].y, 3u);
    View counts = table_view(ud[1u].y, 16u);
    ByteAddressBuffer mesh_count = ResourceDescriptorHeap[counts.slot];
    // Zero past the end: no triangles then.
    uint h2 = table_lists.Load(((ud[1u].y >> 5u) << 2u) + 64u);
    bool inside = mesh < mesh_count.Load((h2 >> 31u) != 0u ? (h2 << 4u) : 0u);
    if (lane == 0u) { hit[0] = 0u; hit[1] = 0u; wanted = 0u; }

    uint entries = load1(emitters, record + 544u);
    if (lane < min(entries, SPHERES))
    {
        View list = table_view(ud[1u].y, 1u);
        float4 s = asfloat(load4(list, ((ud[1u].z << 4u) + lane) * 40u));
        float4 x = asfloat(load4(meshes, mesh * 164u + 116u)), y = asfloat(load4(meshes, mesh * 164u + 132u)), z = asfloat(load4(meshes, mesh * 164u + 148u));
        spheres[lane] = float4(mad(s.x, x.x, mad(s.y, x.y, mad(s.z, x.z, x.w))), mad(s.x, y.x, mad(s.y, y.y, mad(s.z, y.z, y.w))), mad(s.x, z.x, mad(s.y, z.y, mad(s.z, z.z, z.w))), s.w * s.w);
    }
    GroupMemoryBarrierWithGroupSync();

    uint n = 0u;
    uint4 r0 = load4(meshes, mesh * 164u), r1 = load4(meshes, mesh * 164u + 48u);
    uint2 bones = load2(meshes, mesh * 164u + 24u);
    Mesh m;
    m.index_view = r0.x; m.vertex_view = r0.y; m.stride = r0.z; m.first = r0.w;
    m.bone_stride = bones.x; m.bone_first = bones.y;
    m.triangles = r1.x; m.matrices = r1.y; m.remap = r1.z; m.remap_first = r1.w;
    m.flags = load1(meshes, mesh * 164u + 64u);
    if (inside && prim < r1.x && entries != 0u && int(m.flags) >= 0)
    {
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


    if (n != 0u)
    {
        InterlockedOr(hit[lane >> 5u], 1u << (lane & 31u));
        InterlockedAdd(wanted, n);
    }
    GroupMemoryBarrierWithGroupSync();
    uint2 hits = uint2(hit[0], hit[1]);
    if (any(hits != 0u))
    {
        // The triangles that emit, one after another.
        uint triangles = countbits(hits.x) + countbits(hits.y);
        if (n != 0u)
        {
            uint below = (1u << (lane & 31u)) - 1u;
            uint i = lane < 32u ? countbits(hits.x & below) : countbits(hits.x) + countbits(hits.y & below);
            prim_of[i] = prim; left[i] = n;
        }
        if (lane == 0u)
        {
            // Places for all of them, as far as the emitter has room.
            uint2 room = load2(table_view(ud[1u].y, 8u), ud[1u].z * 12u);
            Buffer<float4> alive = ResourceDescriptorHeap[min(table_lists.Load(((ud[1u].y >> 5u) << 2u) + 24u), NULL_SLOT)];
            uint most = (room.x - room.y) + asuint(alive[min(ud[1u].z, MAX_ELEMENT)].x);
            View counters = written_view(ud[1u].y, 14u);
            RWByteAddressBuffer o = ResourceDescriptorHeap[counters.slot];
            uint before;
            o.InterlockedAdd(at(counters, ud[1u].z << 2u), wanted, before);
            total = wanted + before > most ? (most >= before ? most - before : 0u) : wanted;
            first_slot = room.y + before;
            taken = 0u;
        }
        if (lane < min(entries, SPHERES))
        {
            View list = table_view(ud[1u].y, 1u);
            uint b = ((ud[1u].z << 4u) + lane) * 40u;
            wide_down[lane] = asfloat(load3(list, b + 16u)); wide_up[lane] = asfloat(load3(list, b + 28u));
        }
        GroupMemoryBarrierWithGroupSync();
        uint h = load1(emitters, record + 608u) + prim;
        h = 61u ^ (h ^ (h >> 16u)); h = (h << 3u) + h; h = ((h >> 4u) ^ h) * 0x27d4eb2du; h = (h >> 15u) ^ h;
        uint2 start = uint2(lane, lane + 32u) % triangles, from = start;
        bool2 on = total != 0u;
        for (uint turn = 0u; turn < 4096u; turn++)
        {
            // Each lane takes a particle from its triangle, or from the next one down that has any left, and a number for it. Threads 0 to 31
            // do it for two lanes each, step by step as the title does: so each particle comes from the same triangle and lane.
            if (lane < 32u)
            {
                uint2 was = 0u, number = NONE;
                if (on.x) InterlockedAdd(left[from.x], 0xffffffffu, was.x);
                if (on.y) InterlockedAdd(left[from.y], 0xffffffffu, was.y);
                bool2 look = and(on, int2(was) < 1), gone = false;
                for (uint k = 0u; k < 4096u && WaveActiveAnyTrue(any(look)); k++)
                {
                    from = select(look, select(int2(from) < 1, triangles, from) - 1u, from);
                    if (look.x) InterlockedAdd(left[from.x], 0xffffffffu, was.x);
                    if (look.y) InterlockedAdd(left[from.y], 0xffffffffu, was.y);
                    gone = select(look, from == start, gone);
                    look = and(look, and(int2(was) < 1, from != start));
                }
                on = and(on, !gone);
                if (on.x) InterlockedAdd(taken, 1u, number.x);
                if (on.y) InterlockedAdd(taken, 1u, number.y);
                on = and(on, number < total);
                give_from[lane] = from.x; give_number[lane] = on.x ? number.x : NONE;
                give_from[lane + 32u] = from.y; give_number[lane + 32u] = on.y ? number.y : NONE;
            }
            GroupMemoryBarrierWithGroupSync();
            if (give_number[lane] != NONE)
                particle(m, mesh, prim_of[give_from[lane]], give_number[lane], h, entries, emitters, meshes);
            // Every place given away: nobody can get another.
            bool done = taken >= total;
            GroupMemoryBarrierWithGroupSync();
            if (done) break;
        }
    }
}
