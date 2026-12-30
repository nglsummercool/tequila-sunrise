// (tequila-sunrise) DLSS's picture, larger than the engine's place for it, made as large as that place and sharpened in the same go (src/render/shrink.rs).
// What the engine does behind its upscaler (bloom, the last picture, the blur for its interface) then runs at the size of the window and not at 2.25
// times it.
//
//   dxc -T cs_6_6 -E measure -Fo shrink_measure.dxil shrink.hlsl
//   dxc -T cs_6_6 -E shrink -Fo shrink.dxil shrink.hlsl
//
// The mean is of light as the screen shows it, so that the picture is what it would be with the engine's tone curve at the large size and the mean
// behind it: the engine's curve comes later here, and leaves light as it is up to where the screen's own end comes near, then bends it (one glint in a
// dark pixel would light it whole otherwise). So the texels go through a curve of that kind, and their mean back through it: in a plain place nothing
// changes. Where it bends goes by how bright the picture is as a whole (`measure`), for the numbers are the scene's light before the engine's exposure.
cbuffer C : register(b0) {
    // The size of the place, and of the larger picture.
    uint2 to, from;
    // How strongly RCAS sharpens, 0 to 1; how many times the middle brightness the curve begins to bend at. Its end is twice as bright.
    float sharp, high;
};
Texture2D<float4> picture : register(t0);
Texture2D<float> middle : register(t1);
RWTexture2D<float4> made : register(u0);
SamplerState stretch : register(s0);

float3 sound(float3 c) {
    return float3(c.r > 0.0 ? min(c.r, 65504.0) : 0.0, c.g > 0.0 ? min(c.g, 65504.0) : 0.0, c.b > 0.0 ? min(c.b, 65504.0) : 0.0);
}

float most(float3 c) {
    return max(c.r, max(c.g, c.b));
}

// The middle of the picture's brightness, of 32 by 32 places in it: the mean of its logarithm.
groupshared int sum;
RWTexture2D<float> told : register(u0);
[numthreads(32, 32, 1)] void measure(uint2 at : SV_DispatchThreadID, uint i : SV_GroupIndex) {
    if (i == 0)
        sum = 0;
    GroupMemoryBarrierWithGroupSync();
    float m = most(sound(picture.SampleLevel(stretch, (at + 0.5) / 32.0, 0.0).rgb));
    InterlockedAdd(sum, int(log2(clamp(m, 1e-5, 65504.0)) * 1024.0));
    GroupMemoryBarrierWithGroupSync();
    if (i == 0)
        told[uint2(0, 0)] = exp2(sum / (1024.0 * 1024.0));
}

// What light of the brightness `m` is multiplied by on its way through the curve that is straight up to `knee` and ends at twice that; and back.
float4 bent(float4 m, float knee) {
    float4 over = max(m - knee, 0.0);
    return (min(m, knee) + knee * over / (knee + over)) / max(m, 1e-9);
}

float straight(float m, float knee) {
    float over = max(m - knee, 0.0);
    return min((min(m, knee) + knee * over / max(knee - over, knee * 1e-6)) / max(m, 1e-9), 65504.0 / max(m, 1e-9));
}

// The mean of the texels under pixel `p` of the place: two across and two down, at one and a half or two texels a pixel.
float4 mean(int2 p, float2 by, float knee) {
    float2 first = clamp(p, 0, int2(to) - 1) * by, t = floor(first);
    float2 one = t + 1.0 - first, two = min(first + by - t - 1.0, 1.0);
    int2 a = int2(t);
    float4 t0 = picture[a], t1 = picture[a + int2(1, 0)], t2 = picture[a + int2(0, 1)], t3 = picture[a + int2(1, 1)];
    float3 c0 = sound(t0.rgb), c1 = sound(t1.rgb), c2 = sound(t2.rgb), c3 = sound(t3.rgb);
    float4 w = float4(one.x * one.y, two.x * one.y, one.x * two.y, two.x * two.y) / (by.x * by.y);
    float covers = dot(w, float4(t0.a, t1.a, t2.a, t3.a));
    w *= bent(float4(most(c0), most(c1), most(c2), most(c3)), knee);
    float3 c = c0 * w.x + c1 * w.y + c2 * w.z + c3 * w.w;
    return float4(c * straight(most(c), knee), covers);
}

// AMD's RCAS for light as in sharpen.hlsl (its licence stands there), with the same numbers.
float4 to_work(float3 c) {
    float m = most(c);
    return float4(m > 0.0 ? c * (sqrt(log2(1.0 + m) / 16.0) / m) : 0.0, m);
}

float3 from_work(float3 t, float limit) {
    t = max(t, 0.0);
    float tm = most(t);
    if (tm <= 1e-7)
        return 0.0;
    float u = min(tm, 1.0);
    float m = min(min(exp2(u * u * 16.0) - 1.0, limit * 1.25 + 0.25), 65504.0);
    return t * (m / tm);
}

float3 rcas(float3 b, float3 d, float3 e, float3 f, float3 h) {
    static const float3 LUMA = float3(0.25, 0.5, 0.25);
    float bL = dot(b, LUMA), dL = dot(d, LUMA), eL = dot(e, LUMA), fL = dot(f, LUMA), hL = dot(h, LUMA);
    float hi = max(max(max(bL, dL), max(fL, hL)), eL), lo = min(min(min(bL, dL), min(fL, hL)), eL);
    float nz = 1.0 - 0.5 * saturate(abs(0.25 * (bL + dL + fL + hL) - eL) / max(hi - lo, 1e-5));
    float3 mn = min(min(b, d), min(f, h)), mx = max(max(b, d), max(f, h));
    float3 each = max(-min(mn, e) / max(4.0 * mx, 1e-5), (1.0 - max(mx, e)) / min(4.0 * mn - 4.0, -1e-5));
    float lobe = max(-0.1875, min(most(each), 0.0)) * sharp * nz;
    return (lobe * (b + d + f + h) + e) / (4.0 * lobe + 1.0);
}

static const uint SIDE = 16, WIDE = SIDE + 2;
groupshared float4 tile[WIDE * WIDE];

[numthreads(SIDE, SIDE, 1)] void shrink(uint2 at : SV_DispatchThreadID, uint2 group : SV_GroupID, uint2 own : SV_GroupThreadID, uint i : SV_GroupIndex) {
    float2 by = float2(from) / float2(to);
    float knee = max(middle[uint2(0, 0)] * high, 1e-6);
    float4 mid = mean(at, by, knee);
    float3 c = mid.rgb;
    [branch] if (sharp > 0.0) {
        tile[(own.y + 1) * WIDE + own.x + 1] = to_work(c);
        // (The row and column beside the group, a side of it for each of the first four rows of threads.)
        if (i < 4 * SIDE) {
            uint side = i / SIDE, k = i % SIDE + 1;
            uint2 cell = side == 0 ? uint2(k, 0) : side == 1 ? uint2(k, WIDE - 1) : side == 2 ? uint2(0, k) : uint2(WIDE - 1, k);
            tile[cell.y * WIDE + cell.x] = to_work(mean(int2(group * SIDE + cell) - 1, by, knee).rgb);
        }
        GroupMemoryBarrierWithGroupSync();
        uint n = (own.y + 1) * WIDE + own.x + 1;
        float4 b = tile[n - WIDE], d = tile[n - 1], e = tile[n], f = tile[n + 1], h = tile[n + WIDE];
        c = from_work(rcas(b.rgb, d.rgb, e.rgb, f.rgb, h.rgb), max(max(max(b.a, d.a), max(f.a, h.a)), e.a));
    }
    if (all(at < to))
        made[at] = float4(c, mid.a);
}
