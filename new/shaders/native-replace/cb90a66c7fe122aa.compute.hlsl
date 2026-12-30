// Skinning of one vertex a thread (CSComputeSkinning...Velocity): DEFORM = cb90a66c7fe122aa, RIGID = 8f9eb68d0c6dd5cf, neither = 3cf39f4495b908d0.

cbuffer UserData : register(b0, space0) { uint4 ud[3]; };   // 1.zw first piece, pieces; 2.xy flags, place of the bend; 2.w first group
ByteAddressBuffer view_shifts : register(t253, space1);
ByteAddressBuffer bones  : register(t0, space2);     // 48 bytes a bone: three rows
ByteAddressBuffer pieces : register(t1, space2);     // 176 bytes a piece
ByteAddressBuffer extra  : register(t2, space2);     // bone remaps, object matrices
ByteAddressBuffer views  : register(t3, space2);
ByteAddressBuffer cages  : register(t4, space2);
ByteAddressBuffer actors : register(t5, space2);
Buffer<float4> cells     : register(t6, space2);
Buffer<float4> offsets   : register(t7, space2);
ByteAddressBuffer table_lists : register(t252, space1);
#define SHIFT ud[2].z

#define NEAR(a, s) ((a) + (s))   // multiples of 16: adding 0 to 12 cannot wrap

// Raw views begin 0 to 3 dwords early; an address past the end stays past the end.
uint At(uint a, uint s) { return min(a, 0x7fffffc0u - s) + s; }

float Guard(float x, float y) { return x == 0.0 ? 0.0 : x * y; }
float Fold(float v, float s) { return (0.0 <= v ? -s : s) + v; }
float Neg(float s) { return asfloat(asuint(s) ^ 0x80000000u); }

uint Remap(uint b, uint at, uint s)
{
    const uint word = extra.Load(At(((b >> 2) & 1020u) + at, s));
    const uint bit = 1u << (b & 15u), low = word & 0xffffu;
    const uint page = b & 0xfffff000u;
    return (low & bit) != 0u ? ((((word >> 16) + countbits(low & (bit - 1u))) + 1u) | page) : page;
}

struct Rows { float4 x, y, z; };
Rows Bone(uint b, uint base, uint s)
{
    const uint a = ((b & 4095u) + base) * 48u;
    Rows r;
    r.x = asfloat(bones.Load4(NEAR(a, s)));
    r.y = asfloat(bones.Load4(NEAR(a + 16u, s)));
    r.z = asfloat(bones.Load4(NEAR(a + 32u, s)));
    return r;
}
void Add(inout Rows m, uint b, uint base, uint s, float w)
{
    const Rows r = Bone(b, base, s);
    m.x = mad(r.x, w, m.x); m.y = mad(r.y, w, m.y); m.z = mad(r.z, w, m.z);
}
bool Turns(Rows m) { return m.x.x != 0.0 && m.y.y != 0.0 && m.z.z != 0.0; }
float3 Turn(Rows m, float3 v) { return float3(mad(m.x.z, v.z, mad(m.x.y, v.y, v.x * m.x.x)), mad(m.y.z, v.z, mad(m.y.y, v.y, v.x * m.y.x)), mad(m.z.z, v.z, mad(m.z.y, v.y, v.x * m.z.x))); }
float3 Place(Rows m, float3 p) { return Turn(m, p) + float3(m.x.w, m.y.w, m.z.w); }

void Skin(uint vertex, uint piece, uint4 who)
{
    const uint s1 = (SHIFT >> 26) & 12u, s2 = (SHIFT >> 24) & 12u, s0 = (SHIFT >> 28) & 12u;

    const uint h = piece * 176u;
    const uint4 h0 = pieces.Load4(NEAR(h, s1));              // position, normal: offset, step
    const uint4 h1 = pieces.Load4(NEAR(h + 16u, s1));        // tangent, bones
    const uint2 h4 = pieces.Load2(NEAR(h + 56u, s1));        // first bone, output view
    const float2 h8 = asfloat(pieces.Load2(NEAR(h + 88u, s1)));
    uint4 h2 = 0u; uint2 h3 = 0u, h5 = 0u, h7 = 0u; uint h6 = 0u, object = 0u;
    {
        h2 = pieces.Load4(NEAR(h + 32u, s1));        // weights, second bones
        h3 = pieces.Load2(NEAR(h + 48u, s1));        // second weights
        h5 = pieces.Load2(NEAR(h + 96u, s1));        // remap, one bone for all
        h6 = pieces.Load(NEAR(h + 116u, s1));
        object = pieces.Load(NEAR(h + 124u, s1));
        h7 = pieces.Load2(NEAR(h + 168u, s1));       // view, first bone of the frame before
    }
    const uint n = vertex - who.x;
    const uint slot = min(who.z & 0x7ffffffu, 606782u);
    const uint vs = view_shifts.Load(slot << 2);
    ByteAddressBuffer vb = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];

    const uint remap = (uint)asfloat(h5.x);
    const uint bone_add = (uint)asfloat(h6);

    // Everything the vertex buffer holds for this vertex, asked for together.
    const bool one = asfloat(h5.y) > 0.0 || asfloat(h5.y) < 0.0;
    const bool plain = h0.y == 12u;
    const uint a_pos = n * h0.y + h0.x;
    const uint a_nrm = At(n * h0.w + h0.z, vs);
    const uint2 pos_xy = vb.Load2(At(a_pos, vs));
    const uint nrm = vb.Load(a_nrm);
    const uint a_bone = n * h1.w + h1.z;
    const uint bone_at = one ? a_bone & 0xfffffffcu : a_bone;
    uint bone_word = 0u, weight_word = 0u;
    {
        bone_word = vb.Load(one && h1.w == 0u ? a_nrm : At(bone_at, vs));
        weight_word = vb.Load(one ? a_nrm : At(n * h2.y + h2.x, vs));
    }
    const uint tangent_word = vb.Load(h1.y == 0u ? a_nrm : At(n * h1.y + h1.x, vs));

    float3 p;
    [branch]
    if (plain)
    {
        p = asfloat(uint3(pos_xy, vb.Load(At(a_pos, vs) + 8u)));
    }
    else
    {
        const uint4 from = vb.Load4(96u + vs);
        const float3 step = asfloat(vb.Load3(112u + vs));
        const float x = mad(float(pos_xy.x >> 8), step.x, asfloat(from.x));
        const float y = mad(float((pos_xy.x & 255u) | ((pos_xy.y & 255u) << 8) | (((pos_xy.y >> 8) & 255u) << 16)), step.y, asfloat(from.y));
        const float z = mad(float(pos_xy.y >> 16), step.z, asfloat(from.z));
        p = from.w == 0u ? float3(z, y, x) : from.w == 1u ? float3(y, z, x) : float3(x, y, z);
    }

    // Normal and tangent.
    float3 N, T; float side;
    [branch]
    if (h1.y != 0u)
    {
        N = mad(asfloat(0x3b002008u), float3(uint3(nrm, nrm >> 10, nrm >> 20) & 1023u), -1.0);
        T = mad(asfloat(0x3b002008u), float3(uint3(tangent_word, tangent_word >> 10, tangent_word >> 20) & 1023u), -1.0);
        side = 0x3fffffffu < tangent_word ? 1.0 : -1.0;
    }
    else
    {
        side = ((nrm >> 30) & 1u) == 1u ? -1.0 : 1.0;
        [branch]
        if ((int)nrm < 0)
        {
            const float x = mad(asfloat(0x3b002008u), float(nrm & 1023u), -1.0), y = mad(asfloat(0x3b002008u), float((nrm >> 10) & 1023u), -1.0);
            const float z = (1.0 - abs(x)) - abs(y);
            const float s = saturate(-z);
            const float Y = Fold(y, s), X = Fold(x, s);
            const float turn = mad(float((nrm >> 20) & 1023u), asfloat(0x3bc9422cu), asfloat(0xc0490fdbu));
            const float r = rsqrt(mad(z, z, mad(X, X, Y * Y)));
            N.z = Guard(z, r); N.y = Guard(Y, r); N.x = Guard(X, r);
            const float t = mad(turn, asfloat(0x3e22f983u), -trunc(asfloat(0x3e22f983u) * turn));
            const float up = 0.0 <= N.z ? 1.0 : -1.0;
            const float a = (t - round(t)) * asfloat(0x40c90fdbu);
            const float sn = sin(a), cs = cos(a);
            const float ux = up * N.x, q = 1.0 / mad(r, z, up);
            const float ys = N.y * sn, yq = Guard(N.y, q);
            const float xy = yq * N.x;
            const float xx = mad(Guard(N.x, q), ux, -1.0);
            const float xys = xy * sn;
            T.x = mad(xx, cs, -xys);
            T.y = mad(up * xy, cs, -(mad(yq, N.y, -up) * sn));
            T.z = mad(ux, cs, -ys);
        }
        else
        {
            const float x = mad(asfloat(0x3c008081u), float(nrm & 255u), -1.0), y = mad(asfloat(0x3c008081u), float((nrm >> 8) & 255u), -1.0);
            const float u = mad(asfloat(0x3c810204u), float((nrm >> 16) & 127u), -1.0), v = mad(asfloat(0x3c810204u), float((nrm >> 23) & 127u), -1.0);
            const float z = (1.0 - abs(x)) - abs(y), w = (1.0 - abs(u)) - abs(v);
            const float s = saturate(-z), t = saturate(-w);
            const float Y = Fold(y, s), V = Fold(v, t), X = Fold(x, s), U = Fold(u, t);
            const float r = rsqrt(max(mad(z, z, mad(X, X, Y * Y)), asfloat(0x00800000u)));
            const float q = rsqrt(mad(w, w, mad(U, U, V * V)));
            N = float3(X * r, Y * r, r * z);
            T = float3(Guard(U, q), Guard(V, q), Guard(w, q));
        }
    }

    float3 at = p, last = p;
    {
    // Bones and weights.
    uint4 b0, b1 = 0u; float4 w0, w1 = 0.0; bool more = false;
    [branch]
    if (one)
    {
        const uint b = h1.w != 0u ? (bone_word >> ((a_bone << 3) & 24u)) & (h1.w == 2u ? 0xffffu : 255u) : h1.z;
        b0 = uint4(b + bone_add, 0u, 0u, 0u); w0 = float4(1.0, 0.0, 0.0, 0.0);
    }
    else
    {
        w0 = asfloat(0x3b808081u) * float4(uint4(weight_word, weight_word >> 8, weight_word >> 16, weight_word >> 24) & 255u);
        b0 = uint4(bone_word, bone_word >> 8, bone_word >> 16, bone_word >> 24) & 255u;
        const uint a = At(a_bone, vs);
        [branch]
        if (h1.w == 8u) { const uint c = vb.Load(a + 4u); b0 = uint4(bone_word & 0xffffu, bone_word >> 16, c & 0xffffu, c >> 16); }
        else if (h1.w == 16u) { b0 = uint4(bone_word, vb.Load3(a + 4u)); }
        b0 += bone_add;
        more = h2.w != 0u;
        [branch]
        if (more)
        {
            const uint c = vb.Load(At(n * h3.y + h3.x, vs));
            w1 = asfloat(0x3b808081u) * float4(uint4(c, c >> 8, c >> 16, c >> 24) & 255u);
            const uint d = At(n * h2.w + h2.z, vs);
            [branch]
            if (h2.w == 16u) b1 = vb.Load4(d);
            else if (h2.w == 8u) { const uint2 e = vb.Load2(d); b1 = uint4(e.x & 0xffffu, e.x >> 16, e.y & 0xffffu, e.y >> 16); }
            else { const uint e = vb.Load(d); b1 = uint4(e, e >> 8, e >> 16, e >> 24) & 255u; }
            b1 += bone_add;
        }
    }
    [branch]
    if (remap != 0xffffffffu)
    {
        b0 = uint4(Remap(b0.x, remap, s2), Remap(b0.y, remap, s2), Remap(b0.z, remap, s2), Remap(b0.w, remap, s2));
        [branch]
        if (more) b1 = uint4(Remap(b1.x, remap, s2), Remap(b1.y, remap, s2), Remap(b1.z, remap, s2), Remap(b1.w, remap, s2));
    }

    // This frame's matrix and the last one's, side by side.
    const uint now = h4.x, before = (uint)asfloat(h7.y);
    Rows m = Bone(b0.x, now, s0), k = Bone(b0.x, before, s0);
    m.x *= w0.x; m.y *= w0.x; m.z *= w0.x; k.x *= w0.x; k.y *= w0.x; k.z *= w0.x;
    [branch]
    if (w0.y != 0.0)
    {
        Add(m, b0.y, now, s0, w0.y); Add(k, b0.y, before, s0, w0.y);
        [branch]
        if (w0.z != 0.0)
        {
            Add(m, b0.z, now, s0, w0.z); Add(k, b0.z, before, s0, w0.z);
            [branch]
            if (w0.w != 0.0)
            {
                Add(m, b0.w, now, s0, w0.w); Add(k, b0.w, before, s0, w0.w);
                [branch]
                if (more && w1.x != 0.0)
                {
                    Add(m, b1.x, now, s0, w1.x); Add(k, b1.x, before, s0, w1.x);
                    [branch]
                    if (w1.y != 0.0)
                    {
                        Add(m, b1.y, now, s0, w1.y); Add(k, b1.y, before, s0, w1.y);
                        [branch]
                        if (w1.z != 0.0)
                        {
                            Add(m, b1.z, now, s0, w1.z); Add(k, b1.z, before, s0, w1.z);
                            [branch]
                            if (w1.w != 0.0) { Add(m, b1.w, now, s0, w1.w); Add(k, b1.w, before, s0, w1.w); }
                        }
                    }
                }
            }
        }
    }

    bool turned = true;        // false: the cage has already moved it
    // Dents: the vertex sits in a cell of the car's cage, whose eight corners are moved.
    bool fits = false;
    at = 0.0;
    turned = false;
    [branch]
    if (0.0 < mad(m.x.z, m.x.z, mad(m.x.x, m.x.x, m.x.y * m.x.y)))
    {
        const uint actor = (actors.Load(((ud[2].y & 0xffffffu) * 48u + 36u) + ((SHIFT >> 18) & 12u)) >> 16) * 1580u;
        const uint s4 = (SHIFT >> 20) & 12u;
        const uint moved = cages.Load(actor + 1540u + s4);
        turned = true;
        [branch]
        if (moved != 0xffffffffu)
        {
            const bool in_cage = h8.y > 0.0 || h8.y < 0.0;
            uint2 cell = 0u;
            [branch]
            if (in_cage) cell = vb.Load2(At((uint)mad(h8.y, float(n), float((uint)h8.x)), vs));
            [branch]
            if ((cell.x & 0x8000u) == 0u)
            {
                const uint cage = cages.Load(actor + 1548u + s4);
                [branch]
                if ((cell.x & 0xffffu) < asuint(cells[min(cage, 0x7ffffffu)].w))
                {
                    turned = false;
                    #define CELL(i) cells[min((i), 0x7ffffffu)]
                    #define MOVE(i) offsets[min(moved + (i), 0x7ffffffu)]
                    const uint2 e = asuint(CELL(cage + 1u).xy);
                    const uint4 pair = asuint(CELL(e.y + cage + (cell.x & 0xffffu)));
                    const uint4 lo = pair & 0xffffu, hi = pair >> 16;
                    const float4 o0 = MOVE(lo.x);
                    [branch]
                    if (!(asuint(o0.x) == 0xffffffffu || ((int)asuint(o0.w) < 0 && bone_add == 0u)))
                    {
                        const float3 o1 = MOVE(hi.x).xyz, o2 = MOVE(lo.y).xyz, o3 = MOVE(hi.y).xyz, o4 = MOVE(lo.z).xyz, o5 = MOVE(hi.z).xyz, o6 = MOVE(lo.w).xyz, o7 = MOVE(hi.w).xyz;
                        const uint rest = e.x + cage;
                        const float3 r0 = CELL(rest + lo.x).xyz, r1 = CELL(rest + hi.x).xyz, r2 = CELL(rest + lo.y).xyz, r3 = CELL(rest + hi.y).xyz;
                        const float3 r4 = CELL(rest + lo.z).xyz, r5 = CELL(rest + hi.z).xyz, r6 = CELL(rest + lo.w).xyz, r7 = CELL(rest + hi.w).xyz;
                        float3x3 K = float3x3(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
                        [branch]
                        if (object != 0xffffffffu)
                        {
                            K[0] = asfloat(extra.Load3(At(object + 64u, s2))); K[1] = asfloat(extra.Load3(At(object + 80u, s2))); K[2] = asfloat(extra.Load3(At(object + 96u, s2)));
                        }
                        const float3 at_in = float3(float(cell.x >> 16), float(cell.y & 0xffffu), float(cell.y >> 16));
                        const float3 f = asfloat(0x37800080u) * at_in, b = mad(-asfloat(0x37800080u), at_in, 1.0);
                        const float c46 = b.y * b.x, c47 = b.x * f.y, c55 = f.z * b.x, c58 = b.y * f.x, c77 = f.z * f.x, c79 = f.y * f.x, c99 = b.z * b.x, c05 = b.z * f.x;
                        const float3 S = mad(o7, c79 * f.z, mad(o6, c79 * b.z, mad(o5, c77 * b.y, mad(o4, c58 * b.z, mad(o3, c47 * f.z, mad(o2, c47 * b.z, mad(o1, c55 * b.y, o0.xyz * (c46 * b.z))))))));
                        const float3 m0 = o0.xyz + r0, m1 = o1 + r1, m2 = o2 + r2, m3 = o3 + r3, m4 = o4 + r4, m5 = o5 + r5, m6 = o6 + r6, m7 = o7 + r7;
                        const float d14 = b.y * b.z, d19 = b.y * f.z, d27 = b.z * f.y, d30 = f.y * f.z;
                        const float3 RX = mad(r7 - r3, d30, mad(r6 - r2, d27, mad(r5 - r1, d19, (r4 - r0) * d14)));
                        const float3 RY = mad(r7 - r5, c77, mad(r6 - r4, c05, mad(r3 - r1, c55, (r2 - r0) * c99)));
                        const float3 RZ = mad(r7 - r6, c79, mad(r5 - r4, c58, mad(r3 - r2, c47, (r1 - r0) * c46)));
                        const float3 MX = mad(m7 - m3, d30, mad(m6 - m2, d27, mad(m5 - m1, d19, (m4 - m0) * d14)));
                        const float3 MY = mad(m7 - m5, c77, mad(m6 - m4, c05, mad(m3 - m1, c55, (m2 - m0) * c99)));
                        const float3 MZ = mad(m7 - m6, c79, mad(m5 - m4, c58, mad(m3 - m2, c47, (m1 - m0) * c46)));
                        const float a48 = mad(RZ.y, RY.x, -(RY.y * RZ.x)), a63 = mad(RZ.z, RY.y, -(RY.z * RZ.y)), a73 = mad(RX.z, RY.x, -(RY.z * RX.x));
                        const float a77 = mad(RY.z, RZ.x, -(RZ.z * RY.x)), a81 = mad(RX.z, RZ.y, -(RZ.z * RX.y)), a83 = mad(RY.z, RX.y, -(RX.z * RY.y));
                        const float a85 = mad(RZ.z, RX.x, -(RX.z * RZ.x)), a87 = mad(RX.y, RZ.x, -(RZ.y * RX.x)), a90 = mad(RY.y, RX.x, -(RX.y * RY.x));
                        const float D = 1.0 / mad(a48, RX.z, mad(a63, RX.x, -(mad(RZ.z, RY.x, -(RY.z * RZ.x)) * RX.y)));
                        const float3 F0 = mad(Guard(a83, D), MZ, mad(Guard(a81, D), MY, Guard(a63, D) * MX));
                        const float3 F1 = mad(Guard(a73, D), MZ, mad(Guard(a85, D), MY, Guard(a77, D) * MX));
                        const float3 F2 = mad(Guard(a90, D), MZ, mad(Guard(a87, D), MY, Guard(a48, D) * MX));
                        const float b54 = mad(F2.y, F1.x, -(F2.x * F1.y)), b56 = mad(F1.z, F0.y, -(F1.y * F0.z)), b61 = mad(F2.z, F1.y, -(F2.y * F1.z));
                        const float b64 = mad(F2.z, F0.x, -(F2.x * F0.z)), b66 = mad(F2.x, F1.z, -(F2.z * F1.x)), b70 = mad(F2.y, F0.z, -(F2.z * F0.y));
                        const float b75 = mad(F2.x, F0.y, -(F2.y * F0.x)), b79 = mad(F1.x, F0.z, -(F1.z * F0.x)), b81 = mad(F1.y, F0.x, -(F1.x * F0.y));
                        const float E = 1.0 / mad(b54, F0.z, mad(b61, F0.x, -(mad(F2.z, F1.x, -(F2.x * F1.z)) * F0.y)));
                        const float3 G0 = float3(Guard(b61, E), Guard(b66, E), Guard(b54, E)), G1 = float3(Guard(b70, E), Guard(b64, E), Guard(b75, E)), G2 = float3(Guard(b56, E), Guard(b79, E), Guard(b81, E));
                        const float3 H0 = mad(K[0].z, G2, mad(K[0].y, G1, G0 * K[0].x)), H1 = mad(K[1].z, G2, mad(K[1].y, G1, G0 * K[1].x)), H2 = mad(K[2].z, G2, mad(K[2].y, G1, G0 * K[2].x));
                        N = mad(N.z, H2, mad(N.y, H1, H0 * N.x)); T = mad(T.z, H2, mad(T.y, H1, H0 * T.x));
                        N *= rsqrt(max(mad(N.z, N.z, mad(N.x, N.x, N.y * N.y)), asfloat(0x00800000u)));
                        T *= rsqrt(max(mad(T.z, T.z, mad(T.x, T.x, T.y * T.y)), asfloat(0x00800000u)));
                        at = mad(S.z, K[2], mad(S.y, K[1], S.x * K[0])) + p;
                    }
                }
            }
        }
        if (turned)
        {
            fits = Turns(m);
            at = fits ? Place(m, p) : 0.0;
        }
    }
    [branch]
    if (fits)
    {
        N = Turn(m, N); T = Turn(m, T);
        N *= rsqrt(max(mad(N.z, N.z, mad(N.x, N.x, N.y * N.y)), asfloat(0x00800000u)));
        T *= rsqrt(max(mad(T.z, T.z, mad(T.x, T.x, T.y * T.y)), asfloat(0x00800000u)));
    }

    // The object's own matrix.
    float3 q = p;
    const bool placed = object != 0xffffffffu;
    [branch]
    if (placed)
    {
        const float3 X = asfloat(extra.Load3(At(object, s2))), Y = asfloat(extra.Load3(At(object + 16u, s2)));
        const float3 Z = asfloat(extra.Load3(At(object + 32u, s2))), W = asfloat(extra.Load3(At(object + 48u, s2)));
        T = mad(T.z, Z, mad(T.y, Y, X * T.x));
        N = mad(N.z, Z, mad(N.y, Y, X * N.x));
        at = mad(Z, at.z, mad(Y, at.y, mad(X, at.x, W)));
        q = mad(Z, p.z, mad(Y, p.y, X * p.x)) + W;
    }
    last = Turns(k) ? Place(k, q) : at;
    [branch]
    if (!turned)
    {
        uint2 marks = uint2(0x3f800000u, 0u); float4 r0 = float4(1.0, 0.0, 0.0, 0.0), r1 = float4(0.0, 1.0, 0.0, 0.0), r2 = float4(0.0, 0.0, 1.0, 0.0);
        [branch]
        if (object != 0xffffffffu)
        {
            const uint4 a = extra.Load4(At(object + 128u, s2)); marks = a.xy; r0 = asfloat(a);
            r1 = asfloat(extra.Load4(At(object + 144u, s2))); r2 = asfloat(extra.Load4(At(object + 160u, s2)));
        }
        last = at;
        if ((marks.x & 1u) == 0u)
        {
            const float3 b = float3(m.x.w, m.y.w, m.z.w);
            float3 e;
            e.x = mad(m.z.x, at.z, mad(m.y.x, at.y, at.x * m.x.x)) - mad(m.z.x, b.z, mad(m.y.x, b.y, b.x * m.x.x));
            e.y = mad(m.z.y, at.z, mad(m.y.y, at.y, at.x * m.x.y)) - mad(m.z.y, b.z, mad(m.y.y, b.y, b.x * m.x.y));
            e.z = mad(m.z.z, at.z, mad(m.y.z, at.y, at.x * m.x.z)) - mad(m.z.z, b.z, mad(m.y.z, b.y, b.x * m.x.z));
            last = Place(k, e);
        }
        if ((marks.y & 1u) == 1u)
        {
            const float3 l = last;
            last = float3(mad(r0.z, l.z, mad(r0.y, l.y, l.x * r0.x)) + r0.w, mad(r1.z, l.z, mad(r1.y, l.y, l.x * r1.x)) + r1.w, mad(r2.z, l.z, mad(r2.y, l.y, l.x * r2.x)) + r2.w);
        }
    }

    }
    // The normal as an octahedron, the tangent as an angle around it.
    const float inv = 1.0 / ((abs(N.y) + abs(N.x)) + abs(N.z));
    const float fold = saturate(Guard(N.z, -inv));
    const float ex = mad(N.x, inv, 0.0 <= Guard(N.x, inv) ? fold : -fold);
    const float ey = mad(N.y, inv, 0.0 <= Guard(N.y, inv) ? fold : -fold);
    const float ez = (1.0 - abs(ex)) - abs(ey);
    const float es = saturate(-ez);
    const float Y = Fold(ey, es), X = Fold(ex, es);
    const float r = rsqrt(mad(ez, ez, mad(X, X, Y * Y)));
    const float ny = Guard(Y, r), nx = Guard(X, r);
    const float up = 0.0 <= Guard(ez, r) ? 1.0 : -1.0;
    const float ux = up * nx, iz = 1.0 / mad(r, ez, up);
    const float yz = Guard(ny, iz), xy = yz * nx;
    const float c = min(max(mad(T.z, ux, mad(T.x, mad(Guard(nx, iz), ux, -1.0), T.y * (up * xy))), -1.0), 1.0);
    const float root = sqrt(1.0 - abs(c));
    const float poly = mad(abs(c), mad(abs(c), mad(abs(c), asfloat(0xbc996e30u), asfloat(0x3d981627u)), asfloat(0xbe593484u)), asfloat(0x3fc90da4u));
    const float sine = mad(T.z, ny, mad(T.x, xy, T.y * mad(yz, ny, -up)));
    const float angle = 0.0 > c ? mad(-root, poly, asfloat(0x40490fdbu)) : root * poly;
    const float turn = mad(1023.0, saturate(mad(0.0 > sine ? asfloat(0x3e22f983u) : asfloat(0xbe22f983u), angle, 0.5)), 0.5);
    const uint packed = (((uint)mad(1023.0, saturate(mad(ex, 0.5, 0.5)), 0.5) | (0.0 > side ? 0xc0000000u : 0x80000000u))
        | ((uint)mad(1023.0, saturate(mad(ey, 0.5, 0.5)), 0.5) << 10)) | ((uint)turn << 20);

    const uint to = (who.w & 0xffffffu) + vertex;
    const uint entry = to * (h4.y >> 24);
    const uint list = table_lists.Load(((ud[1].y >> 5) << 2) + 28u);
    RWByteAddressBuffer positions = ResourceDescriptorHeap[(int)list < 0 ? 606783u : min(list, 999999u)];
    const uint su = (int)list < 0 ? list << 4 : view_shifts.Load(min(list, 2097151u) << 2);
    positions.Store3(At(to * 12u, su), asuint(at));
    RWBuffer<float4> frames = ResourceDescriptorHeap[NonUniformResourceIndex(min(h4.y & 0xffffffu, 606782u))];
    frames[min(entry, 0x7ffffffu)] = asfloat(packed).xxxx;
    if (0x1ffffffu < h4.y)
    {
        const uint s3 = (SHIFT >> 22) & 12u;
        const uint v0 = ((uint)asfloat(h7.x) << 1) << 6, v1 = (((uint)asfloat(h7.x) << 1) | 1u) << 6;
        #define VIEW(a) asfloat(views.Load3(min((a) + s3, 0x7fffffc0u)))
        const float3 A3 = VIEW(v0 + 48u), A0 = VIEW(v0), A1 = VIEW(v0 + 16u), A2 = VIEW(v0 + 32u);
        const float3 B0 = VIEW(v1), B1 = VIEW(v1 + 16u), B3 = VIEW(v1 + 48u), B2 = VIEW(v1 + 32u);
        const float3 v = mad(-B2, last.z, mad(-B1, last.y, mad(-B0, last.x, mad(A2, at.z, mad(A1, at.y, mad(A0, at.x, A3))))) - B3);
        const float3 g = min(max(abs(v), 0.0), 65408.0);
        const uint top = 0x7f800000u & (0x7804000u + asuint(max(max(max(asfloat(0x37800000u), g.x), g.y), g.z)));
        const uint3 e = asuint(asfloat(top) + g);
        const uint o = ((((!(0.0 <= v.x) ? 1u : 0u) | (0.0 <= v.y ? 0u : 512u)) | (0.0 <= v.z ? 0u : 0x40000u)) | (510u & e.x))
            | (0xfffbfc00u & (((e.z << 18) | ((top << 4) + 0x10000000u)) | (e.y << 9)));
        frames[min(entry + 1u, 0x7ffffffu)] = asfloat(o).xxxx;
    }
}

[numthreads(32, 1, 1)]
void main(uint3 group : SV_GroupID, uint thread : SV_GroupThreadID)
{
    const uint vertex = ((group.x + ud[2].w) << 5) + thread;
    const uint s1 = (SHIFT >> 26) & 12u;
    // The piece this vertex is in: the first that holds it. Four are asked for at a time.
    const uint count = min(ud[1].w, 4096u);
    uint piece = 0xffffffffu;
    for (uint i = 0u; i < count; i += 1u)
    {
        const uint2 a = pieces.Load2(NEAR((i + ud[1].z) * 176u + 64u, s1));
        if (a.x <= vertex && a.x + a.y > vertex) { piece = i + ud[1].z; break; }
    }
    if (piece == 0xffffffffu) return;
    const uint4 who = pieces.Load4(NEAR(piece * 176u + 64u, s1));     // first vertex, vertices, vertex buffer, first vertex written
    Skin(vertex, piece, who);
}
