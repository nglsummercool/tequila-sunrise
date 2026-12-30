// eab96ed5d1684967, CS_ShadowUnifiedClearRT: Clears the shadow pictures of 16 x 16 pixels a group and, where asked for, notes how far the far picture reaches there.
// The translation's own steps, changed in three places:
//  - a wave takes 8 x 4 pixels, not 16 x 2, so its reads and writes lie together;
//  - what the 256 threads found is put together by one wave operation, one wait and one thread, not by 14 waits between the
//    two halves of waves of 64. The translation's last sum could run before all halves were written (one of its waits is
//    reached only by waves that found something); here it cannot;
//  - the smallest depth the title works out as well is read by nobody and is left out.
// Made by build/run35/small/mk_eab9.py (form t) and mk_accept.py.
cbuffer Ccb0_0 : register(b0, space0) { uint4 cb0_0[2]; };
cbuffer Ccb131_1 : register(b131, space1) { uint4 cb131_1[1]; };
cbuffer Ccb129_1 : register(b129, space1) { uint4 cb129_1[15]; };
cbuffer Ccb128_1 : register(b128, space1) { uint4 cb128_1[29]; };
cbuffer Ccb130_1 : register(b130, space1) { uint4 cb130_1[12]; };
ByteAddressBuffer t252_1 : register(t252, space1);
ByteAddressBuffer t128_1 : register(t128, space1);
ByteAddressBuffer t129_1 : register(t129, space1);
Texture2D<float4> t1_2 : register(t1, space2);
ByteAddressBuffer t0_2 : register(t0, space2);
Texture2D<float4> t3_2 : register(t3, space2);
Texture2D<uint4> t2_2 : register(t2, space2);
RWByteAddressBuffer u2_2 : register(u2, space2);
RWByteAddressBuffer u1_2 : register(u1, space2);
RWByteAddressBuffer u0_2 : register(u0, space2);
RWTexture2D<float4> u7_2 : register(u7, space2);
RWTexture2D<float4> u5_2 : register(u5, space2);
RWTexture2D<float4> u3_2 : register(u3, space2);
RWTexture2D<float4> u6_2 : register(u6, space2);
RWBuffer<float4> u4_2 : register(u4, space2);
uint ubfe(uint n, uint o, uint x) { n &= 31u; o &= 31u; return (x >> o) & ((1u << n) - 1u); }
uint high(uint a, uint b) { return uint((uint64_t(a) * uint64_t(b)) >> 32u); }

// what each wave found: 1 = a bit is set, 2 = something far is taken; how far
groupshared uint2 found[8];

[WaveSize(32)]
[numthreads(256, 1, 1)]
void main(uint3 gid : SV_GroupID, uint index : SV_GroupIndex)
{
    uint v1 = 0, v2 = 0, v14 = 0, v18 = 0, v20 = 0, v22 = 0, v28 = 0, v29 = 0, v32 = 0, v34 = 0;
    uint v177 = 0, v191 = 0, v220 = 0, v309 = 0, v319 = 0, v321 = 0, v322 = 0, v323 = 0;
    uint v325 = 0, v326 = 0, v327 = 0, v329 = 0, v330 = 0, v331 = 0, v335 = 0, v337 = 0, v338 = 0, v339 = 0, v341 = 0, v342 = 0;
    uint v343 = 0, v345 = 0, v346 = 0, v347 = 0, v532 = 0;
    uint v223 = 0, v536 = 0;
    precise float v189 = 0, v231 = 0, v368 = 0, v370 = 0, v372 = 0, v382 = 0, v393 = 0, v405 = 0, v416 = 0, v427 = 0, v438 = 0, v449 = 0;
    precise float v460 = 0, v474 = 0, v530 = 0;
    bool v227 = false, v352 = false, v379 = false;
    float v396 = 0, v418 = 0, v440 = 0, v462 = 0, v476 = 0, v535 = 0;
    v1 = gid[0u]; v2 = gid[1u];
    const uint wave = WaveReadLaneFirst(index) >> 5u;
    const uint v13 = (wave << 5u) | WaveGetLaneIndex();
    const uint v11 = (v13 & 7u) | ((v13 >> 2u) & 8u);      // a wave is 8 x 4 pixels
    v14 = ((v13 >> 3u) & 3u) | ((v13 >> 4u) & 12u);
    uint4 v17 = cb0_0[1u];
    v18 = v17.y;
    uint v19 = (v2 << 4u);
    v20 = (v19 + v14);
    uint v21 = (v1 << 4u);
    v22 = (v21 + v11);
    uint4 v27 = cb131_1[0u];
    v28 = v27.y;
    v29 = v27.z;
    uint v30 = (v20 * v29);
    uint v31 = (v30 << 4u);
    v32 = (v31 + v22);
    bool v33 = (25u > v32);
    v34 = v17.z;
    [branch] if (v33)
    {
        uint v77 = (v32 << 5u);
        uint v78 = (v34 >> 22u);
        uint v79 = (v78 & 12u);
        uint v80 = (v77 + v79);
        uint v81 = min(v80, 0x7fffffc0u);
        u2_2.Store3(v81, uint3(0u, 1u, 1u));
        uint v82 = (v32 << 3u);
        uint v83 = (v34 >> 24u);
        uint v84 = (v83 & 12u);
        uint v85 = (0x7fffffc0u - v84);
        uint v86 = min(v82, v85);
        uint v87 = (v86 + v84);
        u1_2.Store(v87, 0u);
        uint v88 = (v82 + 4u);
        uint v89 = min(v88, v85);
        uint v90 = (v89 + v84);
        u1_2.Store(v90, 0u);
    }
    uint v92 = (v28 + 1023u);
    uint v93 = (v92 >> 10u);
    bool v94 = (v93 > v32);
    [branch] if (v94)
    {
        uint v97 = (v32 * 100u);
        uint v98 = (v34 >> 26u);
        uint v99 = (v98 & 12u);
        uint v100 = (0x7fffffc0u - v99);
        uint v101 = min(v97, v100);
        uint v102 = (v101 + v99);
        u0_2.Store(v102, 0u);
        uint v103 = (v97 + 4u);
        uint v104 = min(v103, v100);
        uint v105 = (v104 + v99);
        u0_2.Store(v105, 0u);
        uint v106 = (v97 + 8u);
        uint v107 = min(v106, v100);
        uint v108 = (v107 + v99);
        u0_2.Store(v108, 0u);
        uint v109 = (v97 + 12u);
        uint v110 = min(v109, v100);
        uint v111 = (v110 + v99);
        u0_2.Store(v111, 0u);
        uint v112 = (v97 + 16u);
        uint v113 = min(v112, v100);
        uint v114 = (v113 + v99);
        u0_2.Store(v114, 0u);
        uint v115 = (v97 + 20u);
        uint v116 = min(v115, v100);
        uint v117 = (v116 + v99);
        u0_2.Store(v117, 0u);
        uint v118 = (v97 + 24u);
        uint v119 = min(v118, v100);
        uint v120 = (v119 + v99);
        u0_2.Store(v120, 0u);
        uint v121 = (v97 + 28u);
        uint v122 = min(v121, v100);
        uint v123 = (v122 + v99);
        u0_2.Store(v123, 0u);
        uint v124 = (v97 + 32u);
        uint v125 = min(v124, v100);
        uint v126 = (v125 + v99);
        u0_2.Store(v126, 0u);
        uint v127 = (v97 + 36u);
        uint v128 = min(v127, v100);
        uint v129 = (v128 + v99);
        u0_2.Store(v129, 0u);
        uint v130 = (v97 + 40u);
        uint v131 = min(v130, v100);
        uint v132 = (v131 + v99);
        u0_2.Store(v132, 0u);
        uint v133 = (v97 + 44u);
        uint v134 = min(v133, v100);
        uint v135 = (v134 + v99);
        u0_2.Store(v135, 0u);
        uint v136 = (v97 + 48u);
        uint v137 = min(v136, v100);
        uint v138 = (v137 + v99);
        u0_2.Store(v138, 0u);
        uint v139 = (v97 + 52u);
        uint v140 = min(v139, v100);
        uint v141 = (v140 + v99);
        u0_2.Store(v141, 0u);
        uint v142 = (v97 + 56u);
        uint v143 = min(v142, v100);
        uint v144 = (v143 + v99);
        u0_2.Store(v144, 0u);
        uint v145 = (v97 + 60u);
        uint v146 = min(v145, v100);
        uint v147 = (v146 + v99);
        u0_2.Store(v147, 0u);
        uint v148 = (v97 + 64u);
        uint v149 = min(v148, v100);
        uint v150 = (v149 + v99);
        u0_2.Store(v150, 0u);
        uint v151 = (v97 + 68u);
        uint v152 = min(v151, v100);
        uint v153 = (v152 + v99);
        u0_2.Store(v153, 0u);
        uint v154 = (v97 + 72u);
        uint v155 = min(v154, v100);
        uint v156 = (v155 + v99);
        u0_2.Store(v156, 0u);
        uint v157 = (v97 + 76u);
        uint v158 = min(v157, v100);
        uint v159 = (v158 + v99);
        u0_2.Store(v159, 0u);
        uint v160 = (v97 + 80u);
        uint v161 = min(v160, v100);
        uint v162 = (v161 + v99);
        u0_2.Store(v162, 0u);
        uint v163 = (v97 + 84u);
        uint v164 = min(v163, v100);
        uint v165 = (v164 + v99);
        u0_2.Store(v165, 0u);
        uint v166 = (v97 + 88u);
        uint v167 = min(v166, v100);
        uint v168 = (v167 + v99);
        u0_2.Store(v168, 0u);
        uint v169 = (v97 + 92u);
        uint v170 = min(v169, v100);
        uint v171 = (v170 + v99);
        u0_2.Store(v171, 0u);
        uint v172 = (v97 + 96u);
        uint v173 = min(v172, v100);
        uint v174 = (v173 + v99);
        u0_2.Store(v174, 0u);
    }
    u7_2[uint2(v22, v20)] = float4(0.0f, 0.0f, 0.0f, 0.0f);
    u5_2[uint2(v22, v20)] = float4(0.0f, 0.0f, 0.0f, 0.0f);
    uint v176 = (v18 >> 5u);
    v177 = (v176 << 2u);
    uint v178 = (v177 + 24u);
    uint4 v179 = uint4(t252_1.Load(v178), 0, 0, 0);
    uint v180 = v179.x;
    uint v181 = (v180 & 0xfffffffu);
    uint v182 = min(v181, 0xf423fu);
    RWTexture2D<float4> r184 = ResourceDescriptorHeap[v182];
    r184[uint2(v22, v20)] = float4(0.0f, 0.0f, 0.0f, 0.0f);
    precise float4 v185 = u3_2[uint2(v22, v20)];
    precise float v186 = v185.x;
    precise float4 v187 = t1_2.Load(int3(v22, v20, 0u));
    uint v188 = asuint(v186);
    v189 = v187.x;
    uint v190 = (v34 & 3u);
    v191 = (v190 << 2u);
    uint v192 = (1324u + v191);
    precise float4 v193 = float4(asfloat(t128_1.Load(v192)), 0, 0, 0);
    precise float v194 = v193.x;
    uint v195 = asuint(v194);
    bool v196 = (v195 == 0x3f800000u);
    uint v197 = (64u | v188);
    precise float v199 = asfloat(v197);
    u3_2[uint2(v22, v20)] = float4(v199, v199, v199, v199);
    u6_2[uint2(v22, v20)] = float4(0.0f, 0.0f, 0.0f, 0.0f);
    [branch] if (v196)
    {
        v223 = 0u;
    }
    else
    {
        uint v201 = (v34 & 12u);
        uint v202 = (68u + v201);
        precise float4 v203 = float4(asfloat(t129_1.Load(v202)), 0, 0, 0);
        precise float v204 = v203.x;
        uint v205 = uint(v204);
        uint v206 = (v205 * v20);
        uint v207 = (v206 + v22);
        uint v208 = (v207 >> 5u);
        uint v209 = (v207 & 31u);
        uint v210 = (1u << v209);
        uint v211 = (v208 << 2u);
        uint v212 = (v34 >> 28u);
        uint v213 = (v212 & 12u);
        uint v214 = (v211 + v213);
        precise float4 v215 = float4(asfloat(t0_2.Load(v214)), 0, 0, 0);
        precise float v216 = v215.x;
        uint v217 = asuint(v216);
        uint v218 = (v210 & v217);
        bool v219 = (0u != v218);
        v220 = select(v219, 0xffffffffu, 0u);
        v223 = v220;
    }
    uint4 v224 = cb129_1[14u];
    uint v225 = v224.y;
    uint v226 = (v225 & 1u);
    v227 = (v226 == 1u);
    bool v228 = (v226 == 0u);
    [branch] if (v228)
    {
        v535 = v189;
        v536 = 0u;
    }
    else
    {
        precise float4 v230 = t3_2.Load(int3(v22, v20, 0u));
        v231 = v230.x;
        bool v232 = (0.0f != v231);
        bool v233 = (v231 > v189);
        bool v234 = and(v233, v232);
        bool v235 = !v234;
        [branch] if (v235)
        {
            v535 = v189;
            v536 = 0u;
        }
        else
        {
            uint v237 = (900u + v191);
            precise float4 v238 = float4(asfloat(t128_1.Load2(v237)), 0, 0);
            precise float v239 = v238.x;
            uint v240 = asuint(v239);
            precise float v241 = v238.y;
            uint v242 = asuint(v241);
            uint v243 = (v20 >> 4u);
            uint v244 = (v240 + 0xffffffffu);
            uint v245 = (v242 + 0xffffffffu);
            uint v246 = min(v244, v22);
            uint v247 = min(v245, v243);
            uint4 v248 = t2_2.Load(int3(v246, v247, 0u));
            uint v249 = v248.x;
            uint v250 = (1u << v14);
            uint v251 = (v249 & v250);
            bool v252 = (0u == v251);
            [branch] if (v252)
            {
                uint v255 = (v34 & 12u);
                uint v256 = (8u + v255);
                precise float4 v257 = asfloat(t129_1.Load4(v256));
                precise float v258 = v257.x;
                precise float v259 = v257.y;
                precise float v260 = v257.z;
                precise float v261 = v257.w;
                uint v262 = (24u + v255);
                precise float4 v263 = asfloat(t129_1.Load4(v262));
                precise float v264 = v263.x;
                precise float v265 = v263.y;
                precise float v266 = v263.z;
                precise float v267 = v263.w;
                uint v268 = (40u + v255);
                precise float4 v269 = float4(asfloat(t129_1.Load3(v268)), 0);
                precise float v270 = v269.x;
                precise float v271 = v269.y;
                precise float v272 = v269.z;
                uint v273 = (76u + v255);
                precise float4 v274 = float4(asfloat(t129_1.Load2(v273)), 0, 0);
                precise float v275 = v274.x;
                precise float v276 = v274.y;
                precise float v277 = float(v20);
                precise float v278 = float(v22);
                float v279 = (v278 * 2.0f);
                float v280 = (v259 + 1.0f);
                uint4 v281 = cb128_1[0u];
                uint v282 = v281.x;
                uint v283 = v281.y;
                uint v284 = v281.z;
                uint4 v285 = cb128_1[1u];
                uint v286 = v285.x;
                uint v287 = v285.y;
                uint v288 = v285.z;
                uint4 v289 = cb130_1[11u];
                uint v290 = v289.x;
                uint v291 = v289.y;
                uint v292 = v289.z;
                uint4 v293 = cb128_1[2u];
                uint v294 = v293.x;
                uint v295 = v293.y;
                uint v296 = v293.z;
                precise float v297 = mad(v277, -2.0f, asfloat(0x80000000u));
                precise float v298 = mad(v297, v276, 1.0f);
                float v299 = (v280 - v231);
                precise float v300 = mad(v279, v275, -1.0f);
                uint4 v301 = cb128_1[28u];
                uint v302 = v301.y;
                precise float v303 = mad(v261, v298, v264);
                precise float v304 = (1.0f / v299);
                precise float v305 = mad(v266, v298, v267);
                precise float v306 = mad(v298, v271, v272);
                uint4 v307 = cb128_1[8u];
                uint v308 = v307.z;
                v309 = v307.w;
                precise float v310 = mad(v260, v300, v303);
                precise float v311 = mad(v265, v300, v305);
                precise float v312 = mad(v270, v300, v306);
                precise float v313 = (v258 * v304);
                bool v314 = (v258 == 0.0f);
                precise float v315 = select(v314, 0.0f, v313);
                uint4 v316 = cb128_1[13u];
                uint v317 = v316.x;
                uint v318 = v316.y;
                v319 = v316.z;
                uint4 v320 = cb128_1[14u];
                v321 = v320.x;
                v322 = v320.y;
                v323 = v320.z;
                uint4 v324 = cb128_1[15u];
                v325 = v324.x;
                v326 = v324.y;
                v327 = v324.z;
                uint4 v328 = cb128_1[16u];
                v329 = v328.x;
                v330 = v328.y;
                v331 = v328.z;
                uint4 v332 = cb128_1[9u];
                uint v333 = v332.x;
                uint v334 = v332.y;
                v335 = v332.z;
                uint4 v336 = cb128_1[10u];
                v337 = v336.x;
                v338 = v336.y;
                v339 = v336.z;
                uint4 v340 = cb128_1[11u];
                v341 = v340.x;
                v342 = v340.y;
                v343 = v340.z;
                uint4 v344 = cb128_1[12u];
                v345 = v344.x;
                v346 = v344.y;
                v347 = v344.z;
                precise float v348 = asfloat(v290);
                precise float v349 = mad(v315, v310, v348);
                precise float v350 = asfloat(v291);
                precise float v351 = mad(v315, v311, v350);
                v352 = (v302 != 0u);
                precise float v353 = asfloat(v292);
                precise float v354 = mad(v315, v312, v353);
                precise float v355 = asfloat(v282);
                float v356 = (v355 * v349);
                precise float v357 = asfloat(v283);
                float v358 = (v357 * v349);
                precise float v359 = asfloat(v284);
                float v360 = (v359 * v349);
                precise float v361 = asfloat(v286);
                precise float v362 = mad(v361, v351, v356);
                precise float v363 = asfloat(v287);
                precise float v364 = mad(v363, v351, v358);
                precise float v365 = asfloat(v288);
                precise float v366 = mad(v365, v351, v360);
                precise float v367 = asfloat(v294);
                v368 = mad(v367, v354, v362);
                precise float v369 = asfloat(v295);
                v370 = mad(v369, v354, v364);
                precise float v371 = asfloat(v296);
                v372 = mad(v371, v354, v366);
                precise float v373 = asfloat(v333);
                precise float v374 = asfloat(v317);
                precise float v375 = mad(v373, v368, v374);
                precise float v376 = asfloat(v334);
                precise float v377 = asfloat(v318);
                precise float v378 = mad(v376, v370, v377);
                v379 = (v308 != 0u);
                precise float v380 = abs(v375);
                precise float v381 = abs(v378);
                v382 = max(v380, v381);
                bool v383 = (v302 == 0u);
                [branch] if (v383)
                {
                    v396 = v382;
                }
                else
                {
                    precise float v385 = asfloat(v319);
                    float v386 = (v385 + asfloat(0xbf000000u));
                    precise float v387 = asfloat(v335);
                    precise float v388 = mad(v387, v372, v386);
                    precise float v389 = abs(v388);
                    float v390 = (asfloat(0xbecccccdu) + v389);
                    precise float v391 = max(0.0f, v390);
                    float v392 = (asfloat(0x40a00001u) * v391);
                    v393 = max(v392, v382);
                    v396 = v393;
                }
                precise float v397 = asfloat(v337);
                precise float v398 = asfloat(v321);
                precise float v399 = mad(v397, v368, v398);
                precise float v400 = asfloat(v338);
                precise float v401 = asfloat(v322);
                precise float v402 = mad(v400, v370, v401);
                precise float v403 = abs(v399);
                precise float v404 = abs(v402);
                v405 = max(v403, v404);
                [branch] if (v352)
                {
                    precise float v408 = asfloat(v323);
                    float v409 = (v408 + asfloat(0xbf000000u));
                    precise float v410 = asfloat(v339);
                    precise float v411 = mad(v410, v372, v409);
                    precise float v412 = abs(v411);
                    float v413 = (asfloat(0xbecccccdu) + v412);
                    precise float v414 = max(0.0f, v413);
                    float v415 = (asfloat(0x40a00001u) * v414);
                    v416 = max(v415, v405);
                    v418 = v416;
                }
                else
                {
                    v418 = v405;
                }
                precise float v419 = asfloat(v341);
                precise float v420 = asfloat(v325);
                precise float v421 = mad(v419, v368, v420);
                precise float v422 = asfloat(v342);
                precise float v423 = asfloat(v326);
                precise float v424 = mad(v422, v370, v423);
                precise float v425 = abs(v421);
                precise float v426 = abs(v424);
                v427 = max(v425, v426);
                [branch] if (v352)
                {
                    precise float v430 = asfloat(v327);
                    float v431 = (v430 + asfloat(0xbf000000u));
                    precise float v432 = asfloat(v343);
                    precise float v433 = mad(v432, v372, v431);
                    precise float v434 = abs(v433);
                    float v435 = (asfloat(0xbecccccdu) + v434);
                    precise float v436 = max(0.0f, v435);
                    float v437 = (asfloat(0x40a00001u) * v436);
                    v438 = max(v437, v427);
                    v440 = v438;
                }
                else
                {
                    v440 = v427;
                }
                precise float v441 = asfloat(v345);
                precise float v442 = asfloat(v329);
                precise float v443 = mad(v441, v368, v442);
                precise float v444 = asfloat(v346);
                precise float v445 = asfloat(v330);
                precise float v446 = mad(v444, v370, v445);
                precise float v447 = abs(v443);
                precise float v448 = abs(v446);
                v449 = max(v447, v448);
                [branch] if (v352)
                {
                    precise float v452 = asfloat(v331);
                    float v453 = (v452 + asfloat(0xbf000000u));
                    precise float v454 = asfloat(v347);
                    precise float v455 = mad(v454, v372, v453);
                    precise float v456 = abs(v455);
                    float v457 = (asfloat(0xbecccccdu) + v456);
                    precise float v458 = max(0.0f, v457);
                    float v459 = (asfloat(0x40a00001u) * v458);
                    v460 = max(v459, v449);
                    v462 = v460;
                }
                else
                {
                    v462 = v449;
                }
                [branch] if (v379)
                {
                    precise float v465 = min(v396, v418);
                    precise float v466 = min(v465, v440);
                    precise float v467 = asfloat(v309);
                    uint v468 = uint(int(v467));
                    precise float v469 = min(1.0f, v466);
                    precise float v470 = min(v469, v462);
                    bool v471 = (v468 == 3u);
                    precise float v472 = select(v471, v469, v470);
                    precise float v473 = mad(v472, asfloat(0x41855556u), -6.0f);
                    v474 = saturate(v473);
                    v476 = v474;
                }
                else
                {
                    v476 = 1.0f;
                }
                uint v477 = (1532u + v191);
                precise float4 v478 = float4(asfloat(t128_1.Load2(v477)), 0, 0);
                precise float v479 = v478.x;
                uint v480 = asuint(v479);
                precise float v481 = v478.y;
                uint v482 = asuint(v481);
                uint v483 = (v480 + v22);
                uint v484 = (v482 + v20);
                uint v485 = (1520u + v191);
                precise float4 v486 = float4(asfloat(t128_1.Load(v485)), 0, 0, 0);
                precise float v487 = v486.x;
                uint v488 = asuint(v487);
                precise float v489 = float(v483);
                precise float v490 = float(v484);
                float v491 = (asfloat(0x3eaaaaabu) * v489);
                float v492 = (asfloat(0x3eaaaaabu) * v490);
                precise float v493 = frac(v491);
                bool v494 = (v493 >= 1.0f);
                precise float v495 = select(v494, asfloat(0x3f7fffffu), v493);
                uint v496 = asuint(v495);
                precise float v497 = (-v491);
                bool v498 = (v491 >= v497);
                uint v499 = (v496 ^ 0x80000000u);
                uint v500 = select(v498, v496, v499);
                precise float v501 = frac(v492);
                bool v502 = (v501 >= 1.0f);
                precise float v503 = select(v502, asfloat(0x3f7fffffu), v501);
                uint v504 = asuint(v503);
                precise float v505 = (-v492);
                bool v506 = (v492 >= v505);
                precise float v507 = asfloat(v500);
                float v508 = (3.0f * v507);
                uint v509 = (v504 ^ 0x80000000u);
                uint v510 = select(v506, v504, v509);
                precise float v511 = asfloat(v510);
                precise float v512 = mad(9.0f, v511, v508);
                uint v513 = uint(int(v512));
                uint v514 = (v488 + v513);
                uint v515 = high(0x38e38e39u, v514);
                uint v516 = v515;
                uint v517 = (v516 >> 1u);
                uint v518 = (v517 << 3u);
                uint v519 = (v518 + v517);
                uint v520 = (v514 - v519);
                bool v521 = (0u != v520);
                uint v522 = (v520 << 2u);
                uint v523 = (v522 + 28u);
                uint v524 = (28u & v523);
                uint v525 = ubfe(4u, v524, 0x18476352u);
                precise float v526 = float(v525);
                float v527 = (asfloat(0x3dcccccdu) * v526);
                precise float v528 = select(v521, v527, asfloat(0x3f666666u));
                bool v529 = (v476 < v528);
                v530 = select(v529, v189, v231);
                bool v531 = (v476 >= v528);
                v532 = select(v531, 0xffffffffu, 0u);
                v535 = v530;
                v536 = v532;
            }
            else
            {
                v535 = v189;
                v536 = 0u;
            }
        }
    }
    uint bits = WaveActiveAnyTrue(v223 != 0u) ? 1u : 0u; float far = 0.0f;
    [branch] if (v227)
    {
        bits |= WaveActiveAnyTrue(v536 != 0u) ? 2u : 0u;
        far = WaveActiveMax(v536 != 0u ? max(v231, 0.0f) : 0.0f);
    }
    [branch] if (WaveIsFirstLane()) found[wave] = uint2(bits, asuint(far));
    uint v706 = (v177 + 28u);
    uint4 v707 = uint4(t252_1.Load(v706), 0, 0, 0);
    uint v708 = v707.x;
    uint v709 = (v708 & 0xfffffffu);
    uint v710 = min(v709, 0xf423fu);
    RWTexture2D<float4> r712 = ResourceDescriptorHeap[v710];
    r712[uint2(v22, v20)] = float4(v535, v535, v535, v535);
    GroupMemoryBarrierWithGroupSync();
    [branch] if (v13 == 0u)
    {
        uint all_bits = 0u; float farthest = 0.0f;
        [unroll] for (uint w = 0u; w < 8u; w++) { all_bits |= found[w].x; farthest = max(farthest, asfloat(found[w].y)); }
        const float word = asfloat((uint(ceil(65535.0f * farthest)) & 65535u) | (all_bits << 16u));
        u4_2[min(v29 * v2 + v1 + (v28 << 1u), 0x7ffffffu)] = word.xxxx;
    }
}
