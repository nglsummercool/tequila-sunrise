// CS_ClusterLightsWorldSpace, for a group that is mostly alone on the card: the title lets the 64 threads of a group walk
// all lights that touch it, one after the other. Here every light is tested against the group at once, and 4 teams of 64
// threads share the ones that touch; a team takes every 4th. The tests themselves are the title's, in its order.
cbuffer B0_0 : register(b0, space0) { uint4 b0_0_d[2]; };       // [1].y the table, [1].w the views' shifts
cbuffer B128 : register(b128, space1) { uint4 b128_d[257]; };
ByteAddressBuffer t252 : register(t252, space1);
ByteAddressBuffer t1 : register(t1, space2);    // the frame
Buffer<float4> t3 : register(t3, space2);       // the light cache's cells
Buffer<float4> t2 : register(t2, space2);       // two rows a light: ball, cone
ByteAddressBuffer t0 : register(t0, space2);    // the lights' records
#define TEAMS 4u
groupshared uint g_count, g_touch[256], g_word[512];
uint ubfe(uint w, uint o, uint v) { return (v >> o) & ((1u << w) - 1u); }
// The eight cells around a point, read at once; one that lies outside reads cell 0 and is not used.
float corner(uint2 n, uint ring, uint a, uint b, uint c)
{
    const bool in_ = (int)(a | b | c) >= 0 && a < n.x && c < n.x && b < n.y;
    return t3.Load(in_ ? min(n.y * c + b + n.y * a * n.x + n.x * ring * n.x * n.y, 134217727u) : 0u).x;
}
// What the test of a light reads of its record.
struct Lamp { float4 place, turn; float length_; float4 rest; float cut; };
Lamp lamp_of(uint at, uint shift)
{
    Lamp l;
    l.place = asfloat(t0.Load4(min(at + shift, 2147483584u)));
    l.turn = asfloat(t0.Load4(min(at + 16u + shift, 2147483584u)));
    l.length_ = asfloat(t0.Load(min(at + 44u + shift, 2147483584u)));
    l.rest = asfloat(t0.Load4(min(at + 60u + shift, 2147483584u)));
    l.cut = asfloat(t0.Load(min(at + 92u + shift, 2147483584u)));
    return l;
}

// Whether light `at` (byte place of its record) reaches the cell: ~0 or 0.
uint reaches(uint v2969, uint shift, float v2096, float v2092, float v2094, float v2081, float v2782, bool v2986)
{
    const bool v2813 = true;
    const uint4 v3 = b0_0_d[1u];
    const uint v2966 = 0u, v2960 = 0u, v2961 = 0u, v2962 = 0u, v2963 = 0u;
    const Lamp lamp = lamp_of(v2969, shift);
    float v3044 = (float)0;
    float v3045 = (float)0;
    float v3046 = (float)0;
    uint v3164 = (uint)0;
    uint v3322 = (uint)0;
    uint v3330 = (uint)0;
    uint v3360 = (uint)0;
    uint v3387 = (uint)0;
    uint v3388 = (uint)0;
    uint v3389 = (uint)0;
    uint v3425 = (uint)0;
    uint v3431 = (uint)0;
    uint v3444 = (uint)0;
    uint v3445 = (uint)0;
    uint v3454 = (uint)0;
    uint v3455 = (uint)0;
    uint v3456 = (uint)0;
    uint v3457 = (uint)0;
    uint v3458 = (uint)0;
    float3 v2977 = lamp.turn.yzw;
    bool v2985 = ((asuint(v2977.y) & 2097152u) == 0u);
    if (select(v2985, (!v2813), select(v2813, v2986, true))) {
        v3454 = v2966;
        v3455 = v2960;
        v3456 = v2961;
        v3457 = v2962;
        v3458 = v2963;
    } else {
        float v2992 = f16tof32((asuint(v2977.x) >> 16u));
        float4 v2998 = lamp.place;
        uint v3004 = (asuint(v2977.y) & 0xc0000000u);
        float v3005 = f16tof32(asuint(v2977.x));
        float v3007 = f16tof32(asuint(v2977.y));
        float v3010 = rsqrt(max(mad(v3007, v3007, mad(v3005, v3005, (v2992 * v2992))), 1.1754944e-38));
        float v3011 = (v3010 * v3005);
        float v3012 = (v3010 * v2992);
        float v3013 = (v3010 * v3007);
        uint v3014 = (asuint(v2998.w) >> 16u);
        if ((v3004 == 0x80000000u)) {
            float v3024 = lamp.length_;
            float v3031 = mad(v3013, (v2094 - v2998.z), mad(v3011, (v2096 - v2998.x), (v3012 * (v2092 - v2998.y))));
            float v3033 = f16tof32((asuint(v3024.x) >> 16u));
            float v3035 = (v3033 * (-0.5));
            float v3039 = max(min(v3031, v3035), min(max(v3031, v3035), (v3033 * 0.5)));
            float v3040 = mad(v3039, v3011, v2998.x);
            float v3041 = mad(v3039, v3012, v2998.y);
            float v3042 = mad(v3039, v3013, v2998.z);
            v3044 = v3040;
            v3045 = v3042;
            v3046 = v3041;
        } else {
            v3044 = v2998.x;
            v3045 = v2998.z;
            v3046 = v2998.y;
        }
        float v3053 = ((v2096 - v2081) - v2998.x);
        float v3054 = ((v2092 - v2081) - v2998.y);
        float v3056 = ((v2094 - v2081) - v2998.z);
        float v3058 = ((v2081 + v2096) - v2998.x);
        float v3060 = ((v2081 + v2092) - v2998.y);
        float v3062 = ((v2081 + v2094) - v2998.z);
        if ((v3004 == 1073741824u)) {
            float v3068 = (v2092 - v2998.y);
            float v3069 = (v2096 - v2998.x);
            float v3070 = f16tof32(v3014);
            float v3071 = (v3070 + v2782);
            float v3080 = ((-f16tof32((asuint(v2977.z) >> 16u))) * (1.0 / f16tof32((asuint(v2977.z) & 65535u))));
            float v3081 = (v2094 - v2998.z);
            float v3083 = mad((-v3080), v3080, 1.0);
            float v3084 = mad(v3013, v3081, mad(v3011, v3069, (v3012 * v3068)));
            bool v3086 = (v3084 <= v3071);
            float v3087 = (-v3084);
            bool v3090 = ((-v2782) <= v3084);
            bool v3096 = (v2782 >= mad(sqrt(mad(v3087, v3084, mad(v3081, v3081, mad(v3069, v3069, (v3068 * v3068))))), v3080, (-(sqrt(v3083) * v3084))));
            bool v3098 = (!v2986);
            bool v3102 = (v3096 & (v3090 & (v3086 & (v2985 | v3098))));
            bool v3107 = (v3096 & (v3090 & (v3086 & select(v2985, v2813, (v2813 & v3098)))));
            float v3110 = select(v3102, select(((v3012 >= 0.0) & v3107), v3060, v3054), 0.0);
            float v3121 = mad(v3013, select(v3102, select(((v3013 >= 0.0) & v3107), v3062, v3056), v3071), select(v3102, mad(v3011, select(((v3011 >= 0.0) & v3107), v3058, v3053), (v3012 * v3110)), v3110));
            bool v3125 = select(v2985, false, v2986);
            if (select((v3102 & ((0.0 < v3121) & v3107)), v3125, true)) {
                v3164 = 0u;
            } else {
                float v3135 = mad(v3013, (v2998.z - v2094), mad(v3011, (v2998.x - v2096), (v3012 * (v2998.y - v2092))));
                float v3145 = max(0.0, (abs(mad(v3012, v3135, v3068)) - v2081));
                float v3146 = max(0.0, (abs(mad(v3011, v3135, v3069)) - v2081));
                float v3147 = max(0.0, (abs(mad(v3013, v3135, v3081)) - v2081));
                float v3153 = mad(v3013, v3147, mad(v3011, v3146, (v3012 * v3145)));
                uint v3161 = select((((v3083 * (v3070 * v3070)) >= mad((-v3153), v3153, mad(v3147, v3147, mad(v3146, v3146, (v3145 * v3145))))) & select(v2985, v2813, (v2813 & (!v2986)))), 0xffffffffu, 0u);
                v3164 = v3161;
            }
            if (select((0xffffffffu == v3164), v3125, true)) {
                v3322 = 0u;
            } else {
                float v3168 = mad(v3087, v3012, v3068);
                float v3169 = mad(v3087, v3011, v3069);
                float v3170 = mad(v3087, v3013, v3081);
                uint v3174 = ((v3.w >> 28u) & 12u);
                float v3177 = lamp.cut;
                float v3183 = lamp.rest.z;
                float v3187 = mad(v3170, v3170, mad(v3169, v3169, (v3168 * v3168)));
                float v3190 = rsqrt(max(v3187, 1.1754944e-38));
                float v3194 = f16tof32((asuint(v3183.x) >> 16u));
                float v3196 = (f16tof32(asuint(v3183.x)) + (-v3194));
                float v3197 = min(v2782, sqrt(v3187));
                float v3202 = mad(v3197, (-(v3190 * v3168)), v2092);
                float v3204 = mad(v3197, (-(v3190 * v3169)), v2096);
                float v3206 = mad(v3197, (-(v3190 * v3170)), v2094);
                float v3207 = (v3202 - v2998.y);
                float v3208 = (v3204 - v2998.x);
                float v3209 = (v3206 - v2998.z);
                float v3212 = mad(v3013, v3209, mad(v3011, v3208, (v3012 * v3207)));
                float v3213 = (-v3212);
                float v3214 = mad(v3213, v3012, v3207);
                float v3216 = (-f16tof32((asuint(v3177.x) >> 16u)));
                float v3218 = mad(v3213, v3011, v3208);
                float v3219 = mad(v3213, v3013, v3209);
                float v3223 = f16tof32(asuint(v3177.x));
                float v3225 = saturate((max(0.0, (v3212 + v3216)) * v3223));
                float v3233 = saturate((mad((v3196 * (v3225 * v3225)), mad((-2.0), v3225, 3.0), v3194) * sqrt(mad(v3219, v3219, mad(v3218, v3218, (v3214 * v3214))))));
                if ((!(0.0 >= mad((-(v3233 * v3233)), mad(v3233, (-2.0), 3.0), 1.0)))) {
                    v3322 = 0xffffffffu;
                } else {
                    float v3247 = (mad(v3012, v2782, (-v2998.y)) + v3202);
                    float v3248 = (mad(v3011, v2782, (-v2998.x)) + v3204);
                    float v3249 = (mad(v3013, v2782, (-v2998.z)) + v3206);
                    float v3252 = mad(v3013, v3249, mad(v3011, v3248, (v3012 * v3247)));
                    float v3253 = (-v3252);
                    float v3254 = mad(v3253, v3012, v3247);
                    float v3255 = mad(v3253, v3011, v3248);
                    float v3256 = mad(v3253, v3013, v3249);
                    float v3264 = saturate((v3223 * max(0.0, (v3252 + v3216))));
                    float v3270 = saturate((mad((v3196 * (v3264 * v3264)), mad((-2.0), v3264, 3.0), v3194) * sqrt(mad(v3256, v3256, mad(v3255, v3255, (v3254 * v3254))))));
                    float v3275 = (v2782 * v3011);
                    float v3276 = (v2782 * v3012);
                    float v3277 = (v2782 * v3013);
                    if ((!(0.0 >= mad((-(v3270 * v3270)), mad(v3270, (-2.0), 3.0), 1.0)))) {
                        v3322 = 0xffffffffu;
                    } else {
                        float v3284 = ((v3202 - v3276) - v2998.y);
                        float v3285 = ((v3204 - v3275) - v2998.x);
                        float v3286 = ((v3206 - v3277) - v2998.z);
                        float v3289 = mad(v3013, v3286, mad(v3011, v3285, (v3012 * v3284)));
                        float v3290 = (-v3289);
                        float v3291 = mad(v3290, v3012, v3284);
                        float v3293 = mad(v3290, v3011, v3285);
                        float v3294 = mad(v3290, v3013, v3286);
                        float v3299 = saturate((v3223 * max(0.0, (v3289 + v3216))));
                        float v3307 = saturate((mad((v3196 * (v3299 * v3299)), mad((-2.0), v3299, 3.0), v3194) * sqrt(mad(v3294, v3294, mad(v3293, v3293, (v3291 * v3291))))));
                        uint v3317 = select(((0.0 < mad((-(v3307 * v3307)), mad(v3307, (-2.0), 3.0), 1.0)) & select(v2985, v2813, (v2813 & (!v2986)))), 0xffffffffu, 0u);
                        v3322 = v3317;
                    }
                }
            }
            uint v3328 = select(((0xffffffffu == v3322) & select(v2985, v2813, (v2813 & (!v2986)))), 1u, 0u);
            v3330 = v3328;
        } else {
            v3330 = 1u;
        }
        bool v3332 = select(v2985, false, v2986);
        if (select((0u != v3330), v3332, true)) {
            v3360 = 0u;
        } else {
            float v3344 = max(0.0, (abs((v2092 - v3046)) - v2081));
            float v3345 = max(0.0, (abs((v2096 - v3044)) - v2081));
            float v3346 = max(0.0, (abs((v2094 - v3045)) - v2081));
            float v3349 = f16tof32(v3014);
            uint v3357 = select(((mad(v3346, v3346, mad(v3345, v3345, (v3344 * v3344))) <= (v3349 * v3349)) & select(v2985, v2813, (v2813 & (!v2986)))), 0xffffffffu, 0u);
            v3360 = v3357;
        }
        bool v3361 = (0xffffffffu == v3360);
        uint v3368 = select((v3361 & select(v2985, v2813, (v2813 & (!v2986)))), 1u, 0u);
        if (select(((ubfe(1u, 24u, asuint(v2977.y)) == 1u) & v3361), v3332, true)) {
            v3444 = asuint(v3054);
            v3445 = v3368;
        } else {
            bool v3373 = (ubfe(1u, 27u, asuint(v2977.y)) == 1u);
            float v3379 = lamp.rest.x;
            if ((asuint(v3379.x) > 16777215u)) {
                uint v3385 = (asuint(v3379.x) >> 24u);
                v3387 = 0u;
                v3388 = 0u;
                v3389 = 1u;
                [loop] while (true) {
                    uint v3391 = (v3388 + 1u);
                    uint v3395 = ((v3.w >> 28u) & 12u);
                    float4 v3399 = asfloat(t0.Load4((min((v2969 + ((v3388 << 5u) + 144u)), (2147483584u - v3395)) + v3395)));
                    bool v3408 = select(v2985, v2813, (v2813 & (!v2986)));
                    bool v3409 = (v3373 & v3408);
                    bool v3410 = select(v3373, false, v3408);
                    float v3421 = mad(v3399.x, select(select((v3399.x >= 0.0), v3410, v3409), v3058, v3053), mad(v3399.y, select(select((v3399.y >= 0.0), v3410, v3409), v3060, v3054), mad(v3399.z, select(select((v3399.z >= 0.0), v3410, v3409), v3062, v3056), v3399.w)));
                    v3425 = (select(((0.0 < v3421) & v3408), 1u, 0u) & v3389);
                    uint v3426 = (v3387 + 1u);
                    if (((v3391 >= v3385) | (v3426 >= 4096u))) {
                        break;
                    } else {
                        v3387 = v3426;
                        v3388 = v3391;
                        v3389 = v3425;
                        continue;
                    }
                }
                v3431 = v3425;
            } else {
                v3431 = 1u;
            }
            bool v3435 = select(v2985, v2813, (v2813 & (!v2986)));
            uint v3439 = select(((0u != v3431) & v3435), 1u, 0u);
            uint v3441 = select((v3373 & v3435), select((0u == v3431), 1u, 0u), v3439);
            v3444 = v3439;
            v3445 = v3441;
        }
        uint v3451 = select(((0u != v3445) & select(v2985, v2813, (v2813 & (!v2986)))), 0xffffffffu, 0u);
        v3454 = v3451;
        v3455 = v3444;
        v3456 = asuint(v3056);
        v3457 = asuint(v3058);
        v3458 = asuint(v3060);
    }
    return v3454;
}

// x: 128 when the cell counts for the planes; y: 1 when it lies in the region that the cache covers.
uint2 flags_of(uint4 v2054, float v2071, float v2081, float v2096, float v2092, float v2094)
{
    const uint4 v3 = b0_0_d[1u];
    const float v2046 = 0.0;
    uint v2125 = (uint)0;
    uint v2126 = (uint)0;
    uint v2127 = (uint)0;
    uint v2128 = (uint)0;
    uint v2129 = (uint)0;
    uint v2139 = (uint)0;
    uint v2140 = (uint)0;
    uint v2141 = (uint)0;
    uint v2157 = (uint)0;
    uint v2275 = (uint)0;
    uint v2276 = (uint)0;
    uint v2314 = (uint)0;
    uint v2315 = (uint)0;
    uint v2352 = (uint)0;
    uint v2353 = (uint)0;
    uint v2389 = (uint)0;
    uint v2390 = (uint)0;
    uint v2428 = (uint)0;
    uint v2429 = (uint)0;
    uint v2466 = (uint)0;
    uint v2467 = (uint)0;
    uint v2503 = (uint)0;
    uint v2504 = (uint)0;
    uint v2540 = (uint)0;
    uint v2541 = (uint)0;
    uint v2542 = (uint)0;
    uint v2556 = (uint)0;
    uint v2557 = (uint)0;
    uint v2558 = (uint)0;
    uint v2559 = (uint)0;
    uint v2560 = (uint)0;
    uint v2578 = (uint)0;
    uint v2582 = (uint)0;
    uint v2583 = (uint)0;
    uint v2584 = (uint)0;
    uint v2585 = (uint)0;
    uint v2586 = (uint)0;
    uint v2587 = (uint)0;
    uint v2588 = (uint)0;
    uint v2589 = (uint)0;
    uint v2607 = (uint)0;
    uint v2608 = (uint)0;
    uint v2609 = (uint)0;
    uint v2666 = (uint)0;
    uint v2667 = (uint)0;
    uint v2699 = (uint)0;
    uint v2700 = (uint)0;
    uint v2732 = (uint)0;
    uint v2733 = (uint)0;
    bool v2739 = (bool)0;
    uint v2747 = (uint)0;
    uint v2748 = (uint)0;
    if (((v2054.x & 65536u) != 0u)) {
        uint v2101 = ((v3.w >> 26u) & 12u);
        float4 v2103 = asfloat(t1.Load4((1668u + v2101)));
        float v2109 = asfloat(t1.Load((1600u + v2101)));
        float v2113 = f16tof32((v2054.y >> 16u));
        float v2114 = f16tof32((v2054.w >> 16u));
        float v2115 = (v2092 - v2081);
        float v2116 = (v2081 + v2094);
        float v2117 = (v2081 + v2096);
        uint v2119 = asuint(mad(v2103.w, v2094, v2103.z));
        uint v2121 = asuint(mad(v2109.x, v2092, v2103.y));
        uint v2123 = asuint(mad(v2109.x, v2096, v2103.x));
        v2125 = 0u;
        v2126 = 0u;
        v2127 = v2121;
        v2128 = v2123;
        v2129 = v2119;
        [loop] while (true) {
            v2139 = (2147483647u & v2128);
            v2140 = (2147483647u & v2127);
            v2141 = (2147483647u & v2129);
            if ((!((abs(asfloat(v2129)) >= 1.0) | ((abs(asfloat(v2127)) >= 1.0) | (abs(asfloat(v2128)) >= 1.0))))) {
                v2157 = 0u;
            } else {
                float v2149 = asfloat(t1.Load((1840u + ((v3.w >> 26u) & 12u))));
                uint v2154 = select(((asuint(v2149.x) + 0xffffffffu) > v2126), 0xffffffffu, 0u);
                v2157 = v2154;
            }
            if ((0xffffffffu == v2157)) {
                uint v3628 = (v2126 + 1u);
                uint v3629 = (v3628 << 4u);
                uint v3633 = ((v3.w >> 26u) & 12u);
                uint v3634 = (2147483584u - v3633);
                float v3637 = asfloat(t1.Load((min((v3629 + 1600u), v3634) + v3633)));
                float3 v3641 = asfloat(t1.Load3((min((v3629 + 1668u), v3634) + v3633)));
                float v3648 = asfloat(t1.Load((min((v3629 + 1680u), v3634) + v3633)));
                uint v3651 = asuint(mad(v3637.x, v2096, v3641.x));
                uint v3653 = asuint(mad(v3637.x, v2092, v3641.y));
                uint v3655 = asuint(mad(v3648.x, v2094, v3641.z));
                uint v3656 = (v2125 + 1u);
                if ((v3656 < 4096u)) {
                    v2125 = v3656;
                    v2126 = v3628;
                    v2127 = v3653;
                    v2128 = v3651;
                    v2129 = v3655;
                    continue;
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        float v2163 = asfloat(t1.Load((1840u + ((v3.w >> 26u) & 12u))));
        float v2174 = f16tof32((v2054.y & 65535u));
        float v2175 = f16tof32((v2054.z >> 16u));
        uint v2176 = (uint)(float)v2126;
        float v2178 = f16tof32((v2054.z & 65535u));
        float v2180 = f16tof32((v2054.w & 65535u));
        float v2182 = (v2081 + v2092);
        float v2183 = (v2096 - v2081);
        float v2188 = (v2094 - v2081);
        if ((!((1.0 > max(max(asfloat(v2139), asfloat(v2140)), asfloat(v2141))) | ((asuint(v2163.x) + 0xffffffffu) != v2176)))) {
            v2556 = v2127;
            v2557 = v2128;
            v2558 = v2129;
            v2559 = 0u;
            v2560 = 0xffffffffu;
        } else {
            uint v2193 = (v2176 << 4u);
            uint v2195 = ((v3.w >> 26u) & 12u);
            float2 v2197 = asfloat(t1.Load2((1420u + v2195)));
            uint v2203 = (2147483584u - v2195);
            float v2206 = asfloat(t1.Load((min((1440u + v2193), v2203) + v2195)));
            float v2211 = asfloat(t1.Load((min((1520u + v2193), v2203) + v2195)));
            float v2213 = (float)asuint(v2197.x);
            float v2215 = (float)asuint(v2197.y);
            if ((!((v2071 < select((v2211.x == 0.0), 0.0, (v2211.x * (1.0 / v2215)))) & (v2071 < select((v2206.x == 0.0), 0.0, (v2206.x * (1.0 / v2213))))))) {
                v2556 = v2127;
                v2557 = v2128;
                v2558 = v2129;
                v2559 = asuint(v2213);
                v2560 = 0xffffffffu;
            } else {
                uint v2238 = (uint)(int)floor(mad(v2213, mad(asfloat(v2128), 0.5, 0.5), (-0.5)));
                uint v2239 = (uint)(int)floor(mad(v2215, mad(asfloat(v2129), 0.5, 0.5), (-0.5)));
                uint v2240 = (uint)(int)floor(mad(v2213, mad(asfloat(v2127), 0.5, 0.5), (-0.5)));
                const uint2 nv2240 = asuint(v2197);
                const float nearv2240_0 = corner(nv2240, v2176, v2238 + 0u, v2239 + 0u, v2240 + 0u);
                const float nearv2240_1 = corner(nv2240, v2176, v2238 + 0u, v2239 + 1u, v2240 + 0u);
                const float nearv2240_2 = corner(nv2240, v2176, v2238 + 0u, v2239 + 0u, v2240 + 1u);
                const float nearv2240_3 = corner(nv2240, v2176, v2238 + 0u, v2239 + 1u, v2240 + 1u);
                const float nearv2240_4 = corner(nv2240, v2176, v2238 + 1u, v2239 + 0u, v2240 + 0u);
                const float nearv2240_5 = corner(nv2240, v2176, v2238 + 1u, v2239 + 1u, v2240 + 0u);
                const float nearv2240_6 = corner(nv2240, v2176, v2238 + 1u, v2239 + 0u, v2240 + 1u);
                const float nearv2240_7 = corner(nv2240, v2176, v2238 + 1u, v2239 + 1u, v2240 + 1u);
                uint v2241 = (v2239 | v2238);
                if ((!((int)0xffffffffu < (int)(v2241 | v2240)))) {
                    v2275 = 0u;
                    v2276 = 0u;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2239) & (((int)asuint(v2197.x) > (int)v2240) & ((int)asuint(v2197.x) > (int)v2238))))) {
                        v2275 = 0u;
                        v2276 = 0u;
                    } else {
                        uint v2262 = min(((((asuint(v2197.y) * v2240) + v2239) + ((asuint(v2197.y) * v2238) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2263 = nearv2240_0;
                        bool v2267 = (0xffffffffu != asuint(v2263.x));
                        uint v2269 = select(v2267, 1u, 0u);
                        uint v2271 = select((v2267 & (0u != (536739840u & asuint(v2263.x)))), 1u, 0u);
                        v2275 = v2271;
                        v2276 = v2269;
                    }
                }
                uint v2277 = (1u + v2239);
                uint v2278 = (v2277 | v2238);
                if ((!((int)0xffffffffu < (int)(v2278 | v2240)))) {
                    v2314 = v2275;
                    v2315 = v2276;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2277) & (((int)asuint(v2197.x) > (int)v2240) & ((int)asuint(v2197.x) > (int)v2238))))) {
                        v2314 = v2275;
                        v2315 = v2276;
                    } else {
                        uint v2299 = min(((((asuint(v2197.y) * v2240) + v2277) + ((asuint(v2197.y) * v2238) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2300 = nearv2240_1;
                        bool v2303 = (0xffffffffu != asuint(v2300.x));
                        uint v2306 = select(v2303, (1u + v2276), v2276);
                        uint v2310 = select(v2303, (v2275 + (uint)(0u != (536739840u & asuint(v2300.x)))), v2275);
                        v2314 = v2310;
                        v2315 = v2306;
                    }
                }
                uint v2316 = (1u + v2240);
                if ((!((int)0xffffffffu < (int)(v2241 | v2316)))) {
                    v2352 = v2314;
                    v2353 = v2315;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2239) & (((int)asuint(v2197.x) > (int)v2316) & ((int)asuint(v2197.x) > (int)v2238))))) {
                        v2352 = v2314;
                        v2353 = v2315;
                    } else {
                        uint v2337 = min(((((asuint(v2197.y) * v2316) + v2239) + ((asuint(v2197.y) * v2238) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2338 = nearv2240_2;
                        bool v2341 = (0xffffffffu != asuint(v2338.x));
                        uint v2344 = select(v2341, (1u + v2315), v2315);
                        uint v2348 = select(v2341, (v2314 + (uint)(0u != (536739840u & asuint(v2338.x)))), v2314);
                        v2352 = v2348;
                        v2353 = v2344;
                    }
                }
                if ((!((int)0xffffffffu < (int)(v2278 | v2316)))) {
                    v2389 = v2352;
                    v2390 = v2353;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2277) & (((int)asuint(v2197.x) > (int)v2316) & ((int)asuint(v2197.x) > (int)v2238))))) {
                        v2389 = v2352;
                        v2390 = v2353;
                    } else {
                        uint v2374 = min(((((asuint(v2197.y) * v2316) + v2277) + ((asuint(v2197.y) * v2238) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2375 = nearv2240_3;
                        bool v2378 = (0xffffffffu != asuint(v2375.x));
                        uint v2381 = select(v2378, (1u + v2353), v2353);
                        uint v2385 = select(v2378, (v2352 + (uint)(0u != (536739840u & asuint(v2375.x)))), v2352);
                        v2389 = v2385;
                        v2390 = v2381;
                    }
                }
                uint v2391 = (1u + v2238);
                uint v2392 = (v2239 | v2391);
                if ((!((int)0xffffffffu < (int)(v2392 | v2240)))) {
                    v2428 = v2389;
                    v2429 = v2390;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2239) & (((int)asuint(v2197.x) > (int)v2240) & ((int)asuint(v2197.x) > (int)v2391))))) {
                        v2428 = v2389;
                        v2429 = v2390;
                    } else {
                        uint v2413 = min(((((asuint(v2197.y) * v2240) + v2239) + ((asuint(v2197.y) * v2391) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2414 = nearv2240_4;
                        bool v2417 = (0xffffffffu != asuint(v2414.x));
                        uint v2420 = select(v2417, (1u + v2390), v2390);
                        uint v2424 = select(v2417, (v2389 + (uint)(0u != (536739840u & asuint(v2414.x)))), v2389);
                        v2428 = v2424;
                        v2429 = v2420;
                    }
                }
                uint v2430 = (v2277 | v2391);
                if ((!((int)0xffffffffu < (int)(v2430 | v2240)))) {
                    v2466 = v2428;
                    v2467 = v2429;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2277) & (((int)asuint(v2197.x) > (int)v2240) & ((int)asuint(v2197.x) > (int)v2391))))) {
                        v2466 = v2428;
                        v2467 = v2429;
                    } else {
                        uint v2451 = min(((((asuint(v2197.y) * v2240) + v2277) + ((asuint(v2197.y) * v2391) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2452 = nearv2240_5;
                        bool v2455 = (0xffffffffu != asuint(v2452.x));
                        uint v2458 = select(v2455, (1u + v2429), v2429);
                        uint v2462 = select(v2455, (v2428 + (uint)(0u != (536739840u & asuint(v2452.x)))), v2428);
                        v2466 = v2462;
                        v2467 = v2458;
                    }
                }
                if ((!((int)0xffffffffu < (int)(v2392 | v2316)))) {
                    v2503 = v2466;
                    v2504 = v2467;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2239) & (((int)asuint(v2197.x) > (int)v2316) & ((int)asuint(v2197.x) > (int)v2391))))) {
                        v2503 = v2466;
                        v2504 = v2467;
                    } else {
                        uint v2488 = min(((((asuint(v2197.y) * v2316) + v2239) + ((asuint(v2197.y) * v2391) * asuint(v2197.x))) + (((asuint(v2197.x) * v2176) * asuint(v2197.x)) * asuint(v2197.y))), 134217727u);
                        float4 v2489 = nearv2240_6;
                        bool v2492 = (0xffffffffu != asuint(v2489.x));
                        uint v2495 = select(v2492, (1u + v2467), v2467);
                        uint v2499 = select(v2492, (v2466 + (uint)(0u != (536739840u & asuint(v2489.x)))), v2466);
                        v2503 = v2499;
                        v2504 = v2495;
                    }
                }
                uint v2505 = (v2430 | v2316);
                if ((!((int)0xffffffffu < (int)v2505))) {
                    v2540 = v2503;
                    v2541 = v2504;
                    v2542 = v2505;
                } else {
                    if ((!(((int)asuint(v2197.y) > (int)v2277) & (((int)asuint(v2197.x) > (int)v2316) & ((int)asuint(v2197.x) > (int)v2391))))) {
                        v2540 = v2503;
                        v2541 = v2504;
                        v2542 = v2505;
                    } else {
                        uint v2520 = ((asuint(v2197.y) * v2391) * asuint(v2197.x));
                        float4 v2526 = nearv2240_7;
                        bool v2529 = (0xffffffffu != asuint(v2526.x));
                        uint v2532 = select(v2529, (1u + v2504), v2504);
                        uint v2536 = select(v2529, (v2503 + (uint)(0u != (536739840u & asuint(v2526.x)))), v2503);
                        v2540 = v2536;
                        v2541 = v2532;
                        v2542 = v2520;
                    }
                }
                float v2544 = (float)(v2541 & 255u);
                uint v2552 = select(((8.0 > v2544) | (((8.0 <= v2544) & (0u == v2540)) | (v2540 != v2541))), 0xffffffffu, 0u);
                v2556 = v2540;
                v2557 = v2541;
                v2558 = v2542;
                v2559 = v2277;
                v2560 = v2552;
            }
        }
        if ((0xffffffffu == v2560)) {
            v2578 = 0u;
        } else {
            bool v2570 = ((v2180 <= v2188) & ((v2113 <= v2115) & (v2174 <= v2183)));
            uint v2575 = select((v2570 & ((v2114 >= v2116) & ((v2175 >= v2182) & ((v2178 >= v2117) & v2570)))), 0xffffffffu, 0u);
            v2578 = v2575;
        }
        uint v2580 = select((0xffffffffu == v2578), 1u, 0u);
        v2582 = asuint(v2180);
        v2583 = asuint(v2188);
        v2584 = asuint(v2183);
        v2585 = v2580;
        v2586 = v2556;
        v2587 = v2557;
        v2588 = v2558;
        v2589 = v2559;
    } else {
        v2582 = asuint(v2046);
        v2583 = 0u;
        v2584 = 0u;
        v2585 = 0u;
        v2586 = 0u;
        v2587 = 0u;
        v2588 = 0u;
        v2589 = 0u;
    }
    if (((v2054.x & 131072u) != 0u)) {
        uint v2594 = (v2054.x & 65535u);
        if ((v2594 != 0u)) {
            float v2598 = (v2096 - v2081);
            float v2600 = (v2092 - v2081);
            float v2601 = (v2094 - v2081);
            float v2602 = (v2081 + v2096);
            float v2604 = (v2081 + v2092);
            float v2605 = (v2081 + v2094);
            v2607 = 0u;
            v2608 = 0u;
            v2609 = 1u;
            [loop] while (true) {
                uint v2610 = (v2608 << 2u);
                uint4 v2617 = b128_d[(((v2610 << 4u) + 4u) >> 4u)];
                float v2628 = asfloat(b128_d[(v2610 & 268435455u)].x);
                float v2631 = mad(asfloat(v2617.y), select((asfloat(v2617.y) >= 0.0), v2604, v2600), mad(asfloat(v2617.z), select((asfloat(v2617.z) >= 0.0), v2605, v2601), asfloat(v2617.w)));
                float v2633 = mad(v2628, select((v2628 >= 0.0), v2602, v2598), v2631);
                if ((0.0 < v2633)) {
                    uint v2638 = (v2610 | 1u);
                    uint4 v2645 = b128_d[(((v2638 << 4u) + 4u) >> 4u)];
                    float v2656 = asfloat(b128_d[(v2638 & 268435455u)].x);
                    bool v2657 = (v2656 >= 0.0);
                    float v2659 = mad(asfloat(v2645.y), select((asfloat(v2645.y) >= 0.0), v2604, v2600), mad(asfloat(v2645.z), select((asfloat(v2645.z) >= 0.0), v2605, v2601), asfloat(v2645.w)));
                    uint v2660 = select(v2657, asuint(v2602), asuint(v2598));
                    uint v2664 = select((0.0 < mad(v2656, select(v2657, v2602, v2598), v2659)), 0xffffffffu, 0u);
                    v2666 = v2664;
                    v2667 = v2660;
                } else {
                    v2666 = 0u;
                    v2667 = asuint(v2633);
                }
                if ((0xffffffffu == v2666)) {
                    uint v2671 = (v2610 | 2u);
                    uint4 v2678 = b128_d[(((v2671 << 4u) + 4u) >> 4u)];
                    float v2689 = asfloat(b128_d[(v2671 & 268435455u)].x);
                    bool v2690 = (v2689 >= 0.0);
                    float v2692 = mad(asfloat(v2678.y), select((asfloat(v2678.y) >= 0.0), v2604, v2600), mad(asfloat(v2678.z), select((asfloat(v2678.z) >= 0.0), v2605, v2601), asfloat(v2678.w)));
                    uint v2693 = select(v2690, asuint(v2602), asuint(v2598));
                    uint v2697 = select((0.0 < mad(v2689, select(v2690, v2602, v2598), v2692)), 0xffffffffu, 0u);
                    v2699 = v2697;
                    v2700 = v2693;
                } else {
                    v2699 = 0u;
                    v2700 = v2667;
                }
                if ((0xffffffffu == v2699)) {
                    uint v2704 = (v2610 | 3u);
                    uint4 v2711 = b128_d[(((v2704 << 4u) + 4u) >> 4u)];
                    float v2722 = asfloat(b128_d[(v2704 & 268435455u)].x);
                    bool v2723 = (v2722 >= 0.0);
                    float v2725 = mad(asfloat(v2711.y), select((asfloat(v2711.y) >= 0.0), v2604, v2600), mad(asfloat(v2711.z), select((asfloat(v2711.z) >= 0.0), v2605, v2601), asfloat(v2711.w)));
                    uint v2726 = select(v2723, asuint(v2602), asuint(v2598));
                    uint v2730 = select((0.0 < mad(v2722, select(v2723, v2602, v2598), v2725)), 0xffffffffu, 0u);
                    v2732 = v2730;
                    v2733 = v2726;
                } else {
                    v2732 = 0u;
                    v2733 = v2700;
                }
                uint v2736 = (v2608 + 1u);
                v2739 = ((0u != v2609) & (!(0xffffffffu == v2732)));
                uint v2740 = select(v2739, 1u, 0u);
                uint v2741 = (v2607 + 1u);
                if (((v2736 == v2594) | (v2741 >= 4096u))) {
                    break;
                } else {
                    v2607 = v2741;
                    v2608 = v2736;
                    v2609 = v2740;
                    continue;
                }
            }
            uint v2745 = select(v2739, 0u, 128u);
            v2747 = v2745;
            v2748 = v2733;
        } else {
            v2747 = 0u;
            v2748 = v2582;
        }
    } else {
        v2747 = 128u;
        v2748 = v2582;
    }
    return uint2(v2747, v2585);
}

[numthreads(64 * TEAMS, 1, 1)]
void main(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    const uint team = thread >> 6u, cell = thread & 63u;
    [unroll] for (uint c = 0u; c < (512u + 64u * TEAMS - 1u) / (64u * TEAMS); c++) { const uint i = thread + c * 64u * TEAMS; if (i < 512u) g_word[i] = 0u; }
    if (thread == 0u) g_count = 0u;
    const uint4 user = b0_0_d[1];
    const uint shift = (user.w >> 26u) & 12u, light_shift = (user.w >> 28u) & 12u;
    const uint slot = t252.Load(((user.y >> 5u) << 2u) + 8u);
    const float3 frame = asfloat(t1.Load3(1756u + shift));      // the middle of the rings
    const uint2 sizes = t1.Load2(1772u + shift);                // cells an axis, lights
    const float reach = asfloat(t1.Load(1784u + shift));
    GroupMemoryBarrierWithGroupSync();

    const uint n = sizes.x, lights = sizes.y;
    const uint3 first = group * 4u;
    const uint ring = first.z / n;
    const uint3 corner_ = uint3(first.xy, first.z - ring * n);
    const float turn = (float)(1u << (ring & 31u)), inv = 1.0 / (float)(int)n, unit_ = 0.03125 * reach;
    const float wide = mad(unit_, turn, unit_ * turn), v2071 = wide == 0.0 ? 0.0 : inv * wide, v2081 = 0.5 * v2071;

    #define WRAP(z) ((z) >= n ? (z) - n : (z))
    // The cells that a finer ring covers already are left out; the lights are tested around the first one that is not.
    uint2 on = 0xffffffffu;
    if (ring != 0u)
    {
        const uint skip = uint((int)n >> 2) - 3u, middle = uint((int)n >> 1);
        on = 0u;
        [unroll] for (uint k = 0u; k < 4u; k++)
        {
            const uint3 at = uint3(corner_.xy + k, WRAP(corner_.z + k)) - middle;
            const uint lo = (k & 1u) != 0u ? ~0u : 0u, hi = (k & 2u) != 0u ? ~0u : 0u;
            if (skip <= at.x) on |= ~(0xaaaaaaaau ^ lo) & ~(0xff00ff00u ^ hi);
            if (skip <= at.y) on |= ~(0xccccccccu ^ lo) & ~(0xffff0000u ^ hi);
            if (skip <= at.z) on |= uint2(hi == 0u ? ~0u : 0u, hi) & ~(0xf0f0f0f0u ^ lo);
        }
        if ((on.x | on.y) == 0u) return;
    }
    const uint lead = on.x != 0u ? firstbitlow(on.x) : 32u + firstbitlow(on.y);
    #define PLACE(i) uint3(corner_.x + (((i) & 1u) | (((i) >> 2u) & 2u)), corner_.y + ((((i) >> 1u) & 1u) | (((i) >> 3u) & 2u)), WRAP(corner_.z + ((((i) >> 2u) & 1u) | (((i) >> 4u) & 2u))))
    const uint3 at = PLACE(cell), at0 = PLACE(lead);
    #define ALONG(a, m) mad(v2081 * mad(0.5 + (float)(int)(a) == 0.0 ? 0.0 : (0.5 + (float)(int)(a)) * inv, 2.0, -1.0), (float)(int)n, m)
    const float v2096 = ALONG(at.x, frame.x), v2092 = ALONG(at.y, frame.y), v2094 = ALONG(at.z, frame.z);
    const float mx = mad(3.0, v2081, ALONG(at0.x, frame.x)), my = mad(3.0, v2081, ALONG(at0.y, frame.y)), mz = mad(3.0, v2081, ALONG(at0.z, frame.z));

    // every light against the group
    [unroll] for (uint q = 0u; q < (256u + 64u * TEAMS - 1u) / (64u * TEAMS); q++)
    {
        const uint light = thread + q * 64u * TEAMS;
        // As in the title: the place of a cell that is left out tests no light either. (So lights 56 to 63, 120 to 127 ... are
        // missing around the hole of every ring but the first. Kept, for the same picture.)
        const uint seat = light & 63u;
        if (light < min(lights, 256u) && ((seat < 32u ? on.x : on.y) >> (seat & 31u) & 1u) != 0u)
        {
            const float4 ball = t2.Load(light * 2u), cone = t2.Load(light * 2u + 1u);
            const float dy = max(0.0, abs(my - ball.y) - v2081 * 4.0), dx = max(0.0, abs(mx - ball.x) - v2081 * 4.0), dz = max(0.0, abs(mz - ball.z) - v2081 * 4.0), r = abs(ball.w);
            bool touch = mad(dz, dz, mad(dx, dx, dy * dy)) <= r * r;
            if (0.0 > ball.w && touch)
            {
                const float edge = 6.9282 * v2081, ex = mx - ball.x, ey = my - ball.y, ez = mz - ball.z;
                const float along = mad(ez, cone.z, mad(ex, cone.x, ey * cone.y)), away = mad(-along, along, mad(ez, ez, mad(ex, ex, ey * ey)));
                const float side = sqrt(mad(-cone.w, cone.w, 1.0)) * along;
                touch = !((along > r + edge) | (mad(sqrt(away), cone.w, -side) > edge) | (-edge > along));
            }
            if (touch) { uint place; InterlockedAdd(g_count, 1u, place); g_touch[place & 255u] = light; }
        }
    }
    GroupMemoryBarrierWithGroupSync();

    const bool mine = ((cell < 32u ? on.x : on.y) >> (cell & 31u) & 1u) != 0u;
    uint2 flags = 0u;
    const uint touching = min(g_count, 256u);
    if (mine && (team < touching || team == 0u))
    {
        flags = flags_of(b128_d[256], v2071, v2081, v2096, v2092, v2094);
        [loop] for (uint k = team; k < touching; k += TEAMS)
        {
            const uint light = g_touch[k];
            if (reaches(light << 9u, light_shift, v2096, v2092, v2094, v2081, 0.866025 * v2071, flags.y != 0u) == ~0u) InterlockedOr(g_word[cell * 8u + (light >> 5u)], 1u << (light & 31u));
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (team == 0u && mine)
    {
        RWBuffer<float4> Out = ResourceDescriptorHeap[min(slot & 0x0fffffffu, 999999u)];
        const uint base = (((n * ring + at.x) * n + at.y) * n + at.z) << 3u;
        const uint ends = min(min((lights + 31u) >> 5u, 8u) + 1u, 8u);
        uint head = flags.x | (g_word[cell * 8u] << 8u), last = g_word[cell * 8u];
        [loop] for (uint w = 1u; w < ends; w++)
        {
            const uint next = g_word[cell * 8u + w], both = (last >> 24u) | (next << 8u);
            if (both != 0u) { Out[min(base + w, 134217727u)] = asfloat(both); head |= 1u << (w - 1u); }
            last = next;
        }
        Out[min(base, 134217727u)] = asfloat(head);
    }
}
