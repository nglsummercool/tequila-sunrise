// 63381c3250b287fa, compute: CS_SpatialFilter_Std, the spatial filter of the ray traced reflections (one ray a pixel in,
// each pixel borrows the rays of up to N others whose surface lies in its plane, weighted by its own lobe).
//
// Written from the translation's listing; with the title's taps and no cap it gives the same u1 to the bit and the same
// u0 to 6e-5 (build/slow-ten/filters). What is different on purpose:
// - All pixels of a frame use the SAME turn of the tap pattern, the next frame another (golden steps). The title hashes
//   a turn a pixel: neighbours then read texels all over the disc and the cache holds nothing. Noise is the same,
//   because the rays that are read are still others for every pixel.
// - A borrowed ray counts at most TAP_CAP own rays. Its weight is lobe / stored density and has no upper end: a ray from
//   the thin edge of a neighbour's lobe could outweigh all others (sparkle in one frame, a lasting error in the mean).
// - The four reads of a tap go out together.
//
// Interface: b0 user data (ud[2].z first group, ud[2].w the byte offsets of the raw buffers), .cbvs, .srvs, .tsrvs, .tuavs.
cbuffer CbUd : register(b0, space0) { uint4 ud[3]; };
cbuffer CbMain : register(b128, space1) { uint4 cm[33]; };
cbuffer CbView : register(b129, space1) { uint4 cv[26]; };
ByteAddressBuffer camBuf : register(t129, space1);
ByteAddressBuffer expBuf : register(t128, space1);
Texture2D<float4> hitTex : register(t0, space2);
Texture2D<uint4> metaTex : register(t1, space2);
Texture2D<uint4> dirTex : register(t2, space2);
Texture2D<float4> rayZTex : register(t3, space2);
Texture2D<float4> lightTex : register(t4, space2);
Texture2D<float4> sceneExpTex : register(t5, space2);
Texture2D<float4> depthATex : register(t6, space2);
Texture2D<float4> depthBTex : register(t7, space2);
Buffer<float4> tileBuf : register(t8, space2);
Texture2D<float4> maskTex : register(t9, space2);
Texture2D<float4> normTex : register(t10, space2);
RWTexture2D<float4> outLight : register(u0, space2);
RWTexture2D<float4> outHit : register(u1, space2);
SamplerState s0 : register(s0, space0);
static const float FAR = 10000.0f;
static const float TAP_CAP = 2.0f; // the most a borrowed ray weighs; an own ray weighs up to 1
static const float TINY = 1.17549435e-38f;
static float3 gK0, gK1, gK2; static float2 gInv; static uint gScale; static float2 gFull;
// a product that is 0 where the first factor is 0, whatever the other is (console rule)
float zmul(float a, float b) { return a == 0.0f ? 0.0f : a * b; }
float3 zmul3(float3 a, float b) { return select(a == 0.0f, 0.0f, a * b); }
float3 octDecode(uint w) {
    float2 e = mad(0.000488400517f.xx, float2(float(w & 4095u), float((w >> 12) & 4095u)), -1.0f);
    float z = 1.0f - abs(e.x) - abs(e.y); float t = saturate(-z);
    return float3(e + select(e >= 0.0f, -t, t), z);
}
float3 viewRay(float2 px) { // px: position in full pixels, centre included
    float u = mad(px.x + px.x, gInv.x, -1.0f), v = mad(-(px.y + px.y), gInv.y, 1.0f);
    return float3(mad(gK0.x, u, mad(gK0.y, v, gK0.z)), mad(gK1.x, u, mad(gK1.y, v, gK1.z)), mad(gK2.x, u, mad(gK2.y, v, gK2.z)));
}
float lum(float3 c) { return mad(0.0721f, c.z, mad(0.2125f, c.x, 0.7154f * c.y)); }
// the point a reflected ray hits, unfolded through the surface of the ray's own pixel; s: that surface point
void rayPoint(uint m, int2 p, float z, float hit, out float3 s, out float3 q) {
    float2 px = float2(p * gScale + uint2((m >> 24) & 1u, (m >> 25) & 1u)) + 0.5f;
    float3 d = viewRay(px); float r = rsqrt(dot(d, d));
    float3 n = octDecode(m); n *= rsqrt(max(dot(n, n), TINY));
    s = z * d; q = s + hit * (r * d - (2.0f * dot(d * r, n)) * n);
}
float3 unpackDir(uint w) {
    float e = exp2(float(int(w >> 27) - 24));
    float3 v = float3(float(w & 510u), float((w >> 9) & 510u), float((w >> 18) & 510u)) * e;
    return float3((w & 1u) ? -v.x : v.x, ((w >> 9) & 1u) ? -v.y : v.y, ((w >> 18) & 1u) ? -v.z : v.z);
}
void pixel(uint2 p) {
    float2 size = asfloat(cm[0].xy);
    if (any(float2(p) >= size)) return;
    uint2 full = p; float2 ff = float2(p);
    if (size.x != gFull.x) {
        const uint M = 1664525u, A = 1013904223u;
        uint px = uint(round(asfloat(cm[0].z) * gFull.x)) * p.x, py = uint(round(gFull.y * asfloat(cm[0].w))) * p.y;
        uint y1 = A + py * M, x1 = (y1 + px) * M + A, y2 = x1 * M + y1; y2 ^= y2 >> 16;
        uint xx = (x1 >> 16 ^ x1) + y2 * M, yy = xx * M + y2;
        full = uint2(px + (((xx >> 16 ^ xx) + cm[32].x) & 1u), py + (((yy >> 16 ^ yy) + cm[32].y) & 1u)); ff = float2(full);
    }
    float2 c = float2(p) + 0.5f;
    uint4 mask = asuint(maskTex.GatherGreen(s0, asfloat(cm[0].zw) * c));
    uint any4 = mask.x | mask.y | mask.z | mask.w;
    if (any4 == 0u || (mask.x & mask.y & mask.z & mask.w & 4u) != 0u) return;

    float4 nr = normTex.Load(int3(full, 0)); uint3 nb = uint3(255.0f * nr.xyz);
    float3 n = octDecode(nb.x | nb.y << 8 | nb.z << 16); float rn = rsqrt(dot(n, n)); n = select(n == 0.0f, 0.0f, n * rn);
    float rough = nr.w, a = max(0.001f, rough * rough), a2 = a * a;
    float2 fc = ff + 0.5f; float3 d = viewRay(fc);
    uint db = cm[24].z == 0u ? asuint(depthATex.Load(int3(full, 0)).x) : (asuint(depthBTex.Load(int3(full, 0)).x) & 0x7FFFFFFFu);
    uint bias = ud[2].w & 12u; float2 zAB = asfloat(camBuf.Load2(8u + bias));
    float vz = zmul(zAB.x, 1.0f / (zAB.y + 1.0f - asfloat(db)));
    float3 P = vz * d, V = -zmul3(d, rsqrt(dot(d, d)));
    float sg = 0.0f <= n.z ? 1.0f : -1.0f, k = 1.0f / (n.z + sg);
    float bx = zmul(n.y, k) * n.x; // the title's frame around the normal
    float3 Tv = float3(mad(zmul(n.x, k), n.x * sg, -1.0f), bx * sg, n.x * sg), Bv = float3(bx, mad(zmul(n.y, k), n.y, -sg), n.y);
    // kernel axes on the screen
    float2 ax = float2(1.0f, 0.0f), ay = float2(0.0f, 1.0f);
    if (cm[25].w & 1u) {
        float3 q0 = P + Tv, q1 = P + Bv; float4x4 m = asfloat(uint4x4(cv[22], cv[23], cv[24], cv[25]));
        float4 h0 = mad(m[2], q0.z, mad(m[1], q0.y, m[0] * q0.x)) + m[3], h1 = mad(m[2], q1.z, mad(m[1], q1.y, m[0] * q1.x)) + m[3];
        float i0 = 1.0f / h0.w, i1 = 1.0f / h1.w;
        float2 e0 = float2(mad(zmul(h0.x, i0), 0.5f, 0.5f) * gFull.x, mad(zmul(h0.y, i0), -0.5f, 0.5f) * gFull.y) - fc;
        float2 e1 = float2(mad(zmul(h1.x, i1), 0.5f, 0.5f) * gFull.x, mad(zmul(h1.y, i1), -0.5f, 0.5f) * gFull.y) - fc;
        ax = e0 * rsqrt(max(dot(e0, e0), TINY)); ay = e1 * rsqrt(max(dot(e1, e1), TINY));
    }
    float3 VL = float3(dot(V, Tv), dot(V, Bv), dot(V, n));
    float wide = saturate(zmul(rough, 1.0f / asfloat(cm[31].z)));
    float rad = asfloat(cm[0].z) * gFull.x * mad(asfloat(cm[7].w) - asfloat(cm[7].z), wide, asfloat(cm[7].z));
    uint cnt = asfloat(cm[0].w) <= rad ? uint(mad(asfloat(cm[7].y) - 2.0f, wide, 2.0f)) : 0u;
    float tone = asfloat(cm[25].x) * sceneExpTex.Load(int3(0, 0, 0)).x;
    float2 ex = asfloat(expBuf.Load2((ud[2].w & 3u) << 2));
    int2 ip = int2(c);
    uint m0 = metaTex.Load(int3(ip, 0)).x; float2 hit0 = hitTex.Load(int3(ip, 0)).xy; float z0 = rayZTex.Load(int3(ip, 0)).x;
    float NV = max(0.0001f, VL.z), NV2 = NV * NV;
    float hit = FAR, W = 0.0f; float3 L = 0.0f;
    if ((m0 & 0x20000000u) == 0u) {
        hit = 0.0f <= hit0.x ? hit0.x : FAR; W = 1.0f; float hs = cnt ? FAR : hit;
        if (cnt) {
            hs = min(FAR, hit); if (m0 == 0xFFFFFFFFu) hs = 0.0f;
            hit = hs; W = 1.0f;
            if (0.0f < hs) {
                float3 s, q; rayPoint(m0, ip, z0, hs, s, q);
                float gv = mad(sqrt(mad(a2 * mad(-NV, NV, 1.0f), 1.0f / NV2, 1.0f)) - 1.0f, 0.5f, 1.0f);
                float3 l = q - P; l = zmul3(l, rsqrt(dot(l, l))); float NL = max(0.0001f, dot(l, n));
                float gl = sqrt(mad(a2 * mad(-NL, NL, 1.0f), 1.0f / (NL * NL), 1.0f)) - 1.0f;
                W = gv == 0.0f ? 0.0f : gv * (1.0f / mad(0.5f, gl, gv));
            }
        }
        float3 r = ex.x * lightTex.Load(int3(ip, 0)).xyz;
        L = zmul(W, 1.0f / mad(lum(r), tone, 1.0f)) * r;
    }
    if (cnt) {
        float inv = 1.0f / float(cnt), iz = 1.0f / vz, sig = asfloat(cm[25].z), Pn = dot(P, n);
        float R = asfloat(cm[0].y) * (0.5f * rad); float k1 = mad(-a, a, 1.0f), gV = sqrt(mad(NV2, k1, a2)); int2 lim = int2(size);
        // one turn for the frame: golden steps, over 1024 frames
        float fr = float(cm[24].x & 1023u), turn = frac(fr * 0.618033989f), turn2 = frac(fr * 0.754877666f);
        cnt = min(cnt, 4096u);
        for (uint i = 0u; i < cnt; ++i) {
            // equal-area square to disc
            float2 e = float2(frac((float(i) + turn) * inv), frac(float(i) * 0.618033989f + turn2)) * 2.0f - 1.0f;
            bool xw = abs(e.x) > abs(e.y); float an = xw ? 0.785398185f * zmul(e.y, 1.0f / e.x) : mad(zmul(e.x, 1.0f / e.y), -0.785398185f, 1.57079637f);
            float2 cs; sincos(an, cs.y, cs.x); cs *= xw ? e.x : e.y;
            int2 tp = int2(mad(float2(mad(cs.y, ay.x, cs.x * ax.x), mad(cs.y, ay.y, cs.x * ax.y)), R, c));
            if ((tp.x | tp.y) < 0 || any(tp >= lim)) continue;
            uint tm = metaTex.Load(int3(tp, 0)).x;
            float2 th = hitTex.Load(int3(tp, 0)).xy; float tz = rayZTex.Load(int3(tp, 0)).x; float3 tl = lightTex.Load(int3(tp, 0)).xyz;
            if (tm == 0xFFFFFFFFu || (tm & 0x20000000u)) continue;
            float3 s, q; rayPoint(tm, tp, tz, min(0.0f <= th.x ? th.x : FAR, hit), s, q);
            float3 l = q - P; l *= rsqrt(max(dot(l, l), TINY));
            float NLr = dot(l, n), NL = max(0.0001f, NLr);
            float3 lh = float3(dot(l, Tv), dot(l, Bv), NLr) + VL; float NH = max(0.0001f, rsqrt(max(dot(lh, lh), TINY)) * lh.z);
            float D = a * (1.0f / mad(NH * a, NH * a, mad(-NH, NH, 1.0f))); D *= D;
            float G = 0.5f * (1.0f / mad(sqrt(mad(NL * NL, k1, a2)), NV, gV * NL));
            float pd = zmul(abs(dot(s, n) - Pn), iz);
            float w = max(0.0f, D * (0.318309873f * (th.y != 0.0f ? 1.0f / th.y : 0.0f)) * G * saturate(NL)); w = zmul(w, exp2(-(pd * pd) * sig));
            if (!(0.0f < w)) continue;
            w = min(w, TAP_CAP);
            tl *= ex.x; if (!any(tl != 0.0f)) continue;
            W += w; L += w * (tl * (1.0f / mad(lum(tl), tone, 1.0f)));
        }
    }
    float3 o = 0.0f; bool lit = 0.0f < W;
    if (lit) { o = zmul3(L, 1.0f / W); o = ex.y * zmul3(o, 1.0f / mad(-lum(o), tone, 1.0f)); if (!any(o != 0.0f)) o = 1e-5f; }
    // direction of the ray; a pixel whose own ray hit nothing takes a neighbour's
    float3 dir; float hd = hit;
    if (hit == FAR) {
        float3 nd = 0.0f; [loop] for (int x = -1; x <= 1; ++x) { float t = FAR; [loop] for (int y = -1; y <= 1; ++y) { t = FAR; if (x | y) {
            uint m = metaTex.Load(int3(ip + int2(x, y), 0)).x; if ((m & 0x20000000u) == 0u) { float h = hitTex.Load(int3(ip + int2(x, y), 0)).x; if (0.0f <= h) { if (h < FAR) nd = unpackDir(dirTex.Load(int3(ip + int2(x, y), 0)).x); t = min(FAR, h); } } }
            if (t != FAR) break; } hd = t; if (t != FAR) break; }
        dir = nd;
    } else dir = unpackDir(dirTex.Load(int3(ip, 0)).x);
    uint sh = size.x < gFull.x ? 1u : 0u; uint2 q = p << sh;
    float4 v = float4(o, 0.0f);
    if (mask.x && !(mask.x & 4u)) outLight[uint2(q.x, q.y | sh)] = v;
    if (mask.y && !(mask.y & 4u)) outLight[q | sh] = v;
    if (mask.z && !(mask.z & 4u)) outLight[uint2(q.x | sh, q.y)] = v;
    if (mask.w && !(mask.w & 4u)) outLight[q] = v;
    outHit[p] = float4(lit ? -hd : hd, dir);
}
[numthreads(8, 8, 1)]
void main(uint3 gid : SV_GroupID, uint3 tid : SV_GroupThreadID) {
    gFull = asfloat(cm[3].xy); uint b = ud[2].w & 12u; float4 k0 = asfloat(camBuf.Load4(8u + b)), k1 = asfloat(camBuf.Load4(24u + b)); float3 k2 = asfloat(camBuf.Load3(40u + b));
    gK0 = float3(k0.z, k0.w, k1.x); gK1 = float3(k1.y, k1.z, k1.w); gK2 = k2; gInv = asfloat(camBuf.Load2(76u + b));
    float2 size = asfloat(cm[0].xy); bool half = size.x < gFull.x;
    gScale = (uint(gFull.x) + uint(size.x) - 1u) / max(uint(size.x), 1u);
    uint t = asuint(tileBuf.Load(min(gid.x + ud[2].z, 134217727u)).x); uint2 tile = uint2(t & 65535u, t >> 16);
    if (half) pixel(tile + tid.xy);
    else { tile <<= 1; for (uint i = 0u; i < 4u; ++i) pixel(tile + uint2((i & 1u) << 3, (i >> 1) << 3) + tid.xy); }
}
