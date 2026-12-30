// CS_BatchCullBatchCSMeshlets (4fb416369fc50b6e): one group tests 64 meshlets of a batch and appends those that are seen.
// The title makes 9 dependent reads and up to 4 depth quadrants one after another; here 3 rounds of reads, one depth round, one atomic add a wave.
struct HeapCB { uint4 r[4096]; };
cbuffer Ccb0_0 : register(b0, space0) { uint4 cb0_0[3]; };
cbuffer Ccb128_1 : register(b128, space1) { uint4 cb128_1[26]; };
SamplerState s0_0 : register(s0, space0);
ByteAddressBuffer t255_1 : register(t255, space1);
ByteAddressBuffer t253_1 : register(t253, space1);
ByteAddressBuffer t128_1 : register(t128, space1);
ByteAddressBuffer t0_2 : register(t0, space2);
Buffer<float4> t2_2 : register(t2, space2);
Texture2D<float4> t1_2 : register(t1, space2);
ByteAddressBuffer t252_1 : register(t252, space1);
#define NULL_SLOT 999999u
uint ubfe(uint n, uint o, uint x) { n &= 31u; o &= 31u; return (x >> o) & ((1u << n) - 1u); }
uint ibfe(uint n, uint o, uint x) { n &= 31u; o &= 31u; return n == 0u ? 0u : uint(int(x << (32u - n - o)) >> (32u - n)); }

[numthreads(64, 1, 1)]
void main(uint3 gid : SV_GroupID, uint3 tid : SV_GroupThreadID)
{
    uint v230 = 0, v231 = 0, v342 = 0;
    uint v419 = 0, v423 = 0, v427 = 0, v431 = 0, v584 = 0, v594 = 0, v595 = 0, v599 = 0, v600 = 0, v604 = 0, v605 = 0, v609 = 0;
    uint v610 = 0, v915 = 0, v916 = 0, v919 = 0, v920 = 0, v936 = 0, v937 = 0, v940 = 0, v941 = 0;
    uint v291 = 0, v586 = 0, v944 = 0, v945 = 0, v947 = 0, v948 = 0;
    bool v391 = false, v402 = false, v959 = false, v963 = false;
    bool v404 = false;
    precise float v234 = 0, v283 = 0, v295 = 0, v297 = 0, v299 = 0, v305 = 0, v307 = 0, v310 = 0, v319 = 0, v321 = 0, v324 = 0;
    precise float v449 = 0, v450 = 0, v452 = 0, v453 = 0, v455 = 0, v456 = 0, v458 = 0, v459 = 0, v503 = 0, v532 = 0, v534 = 0, v536 = 0;
    precise float v538 = 0, v645 = 0, v651 = 0, v659 = 0, v666 = 0, v677 = 0, v685 = 0, v702 = 0, v709 = 0, v726 = 0, v870 = 0, v877 = 0;
    precise float v892 = 0, v893 = 0, v894 = 0, v895 = 0, v902 = 0, v904 = 0, v906 = 0, v927 = 0, v967 = 0, v970 = 0;
    float v237 = 0, v244 = 0, v247 = 0, v248 = 0, v249 = 0, v284 = 0, v285 = 0, v286 = 0, v351 = 0, v354 = 0, v355 = 0, v356 = 0;
    float v377 = 0, v378 = 0, v379 = 0, v485 = 0, v490 = 0, v500 = 0, v613 = 0, v614 = 0, v615 = 0, v616 = 0, v617 = 0, v618 = 0;
    float v288 = 0, v289 = 0, v290 = 0;
    float v292 = 0, v946 = 0, v949 = 0;
    // round 1: the batch record (both reads side by side)
    uint v6 = gid.x + cb0_0[2u].y, v7 = tid.x, v11 = (cb0_0[1u].y + v6) << 4u, v12 = cb0_0[1u].z, v16 = cb0_0[2u].z, v18 = (v16 >> 28u) & 12u;
    uint2 lo = t0_2.Load2(min(v11 | 4u, 0x7fffffc0u - v18) + v18);
    uint4 hi = t0_2.Load4(min(v11 + v18, 0x7fffffc0u));
    uint v24 = lo.x, v26 = lo.y, v30 = ((v26 >> 24u) << 10u) | (v24 >> 22u), v57 = hi.x, v60 = hi.w;
    uint v74 = min(v24 & 0x1fffffu, 606782u), v174 = min(v57 & 0x1fffffu, 606782u);
    // round 2: what hangs on the record only; the two outputs are taken from the view list (table at user dword 4, entries 5 and 4)
    uint list = (cb0_0[1u].x >> 5u) << 2u, h0 = min(t252_1.Load(list + 20u) & 0xfffffffu, NULL_SLOT), h1 = min(t252_1.Load(list + 16u) & 0xfffffffu, NULL_SLOT);
    uint addU = t253_1.Load(h0 << 2u) & 12u;
    uint v36 = WaveReadLaneFirst(asuint(t2_2[v30].x));
    uint kindM = t255_1.Load(v74 << 2u) & 0x3fffffffu, addM = t253_1.Load(v74 << 2u), kindC = t255_1.Load(v174 << 2u) & 0x3fffffffu, addC = t253_1.Load(v174 << 2u);
    float2 scr = asfloat(t128_1.Load2(68u + ((v16 & 3u) << 2u)));
    uint argAt = min(v30 * (v12 & 0x3ffffffu), 0x7fffffc0u - addU) + addU;
    RWByteAddressBuffer u0_2 = ResourceDescriptorHeap[h0]; RWBuffer<float4> u1_2 = ResourceDescriptorHeap[h1];
    [branch] if (v36 == 0xffffffffu) { uint z; u0_2.InterlockedAdd(argAt, 1u, z); return; }
    uint v62 = v26 & 0xffffffu; bool wide = (v24 & 0x200000u) != 0u;
    uint v72 = wide ? v62 << 6u : v62 << 4u, v73 = wide ? v72 | 32u : v72 + 32u;
    uint v198 = (v60 & 0xffffu) + v7, v172 = v57 >> 21u, v209 = v12 >> 23u;
    // round 3: the three rows, the count and this thread's meshlet together
    uint4 m0, m1, m2; uint count = 0u, v220 = 0u, v222 = 0u, v228 = 0u;
    uint limC = 0x7fffffc0u - addC, at1 = min((v198 << 4u) + 20u, limC) + addC, at2 = min((v198 << 4u) + 12u, limC) + addC;
    [branch] if (kindM != 0u && kindC != 0u)
    {
        ByteAddressBuffer M = ResourceDescriptorHeap[v74], K = ResourceDescriptorHeap[v174];
        m0 = M.Load4(v72 + addM); m1 = M.Load4(v72 + 16u + addM); m2 = M.Load4(v73 + addM);
        count = K.Load(addC); uint2 e = K.Load2(at1); v220 = e.x; v222 = e.y; v228 = K.Load(at2);
    }
    else
    {
        [branch] if (kindM != 0u) { ByteAddressBuffer M = ResourceDescriptorHeap[v74]; m0 = M.Load4(v72 + addM); m1 = M.Load4(v72 + 16u + addM); m2 = M.Load4(v73 + addM); }
        else { ConstantBuffer<HeapCB> M = ResourceDescriptorHeap[v74]; m0 = M.r[min(v72 >> 4u, 4095u)]; m1 = M.r[min((v72 + 16u) >> 4u, 4095u)]; m2 = M.r[min(v73 >> 4u, 4095u)]; }
        [branch] if (kindC != 0u) { ByteAddressBuffer K = ResourceDescriptorHeap[v174]; count = K.Load(addC); }
        else { ConstantBuffer<HeapCB> K = ResourceDescriptorHeap[v174]; count = K.r[0].x; }
        [branch] if ((count & 0x1ffffu) > v198) { ByteAddressBuffer K = ResourceDescriptorHeap[v174]; uint2 e = K.Load2(at1); v220 = e.x; v222 = e.y; v228 = K.Load(at2); }
    }
    bool keep = (count & 0x1ffffu) > v198;
    [branch] if (keep && ((v57 >> 21u) & 7u) != 0u)
    {
    uint v132 = m0.x, v133 = m0.y, v134 = m0.z, v135 = m0.w, v136 = m1.x, v137 = m1.y, v138 = m1.z, v139 = m1.w, v166 = m2.x, v167 = m2.y, v168 = m2.z, v169 = m2.w;
    precise float v207 = asfloat(v139); precise float v211 = trunc(asfloat(0x3d000000u) * v207);
                uint4 v229 = cb128_1[13u];
                v230 = v229.x;
                v231 = v229.y;
                uint v232 = v229.z;
                uint v233 = v229.w;
                v234 = asfloat(v135);
                float v235 = (asfloat(0x3d000000u) * v234);
                precise float v236 = trunc(v235);
                v237 = (32.0f * v236);
                uint v238 = ibfe(16u, 0u, v233);
                uint v239 = ibfe(16u, 16u, v233);
                precise float v240 = float(int(v238));
                precise float v241 = float(int(v239));
                float v242 = (v236 - v240);
                float v243 = (v211 - v241);
                v244 = (32.0f * v211);
                precise float v245 = asfloat(v169);
                precise float v246 = asfloat(v232);
                v247 = (v245 - v246);
                v248 = (32.0f * v242);
                v249 = (32.0f * v243);
                uint v250 = (v222 >> 14u);
                bool v251 = (0u != v250);
                [branch] if (v251)
                {
                    uint v254 = ubfe(6u, 14u, v222);
                    uint v255 = ubfe(6u, 20u, v222);
                    precise float v256 = float(v254);
                    precise float v257 = float(v255);
                    precise float v258 = mad(asfloat(0x3d020821u), v256, -1.0f);
                    precise float v259 = mad(asfloat(0x3d020821u), v257, -1.0f);
                    precise float v260 = abs(v258);
                    float v261 = (1.0f - v260);
                    bool v262 = (0.0f <= v259);
                    precise float v263 = abs(v259);
                    float v264 = (v261 - v263);
                    precise float v265 = (-v264);
                    precise float v266 = saturate(v265);
                    uint v267 = asuint(v266);
                    uint v268 = (v267 ^ 0x80000000u);
                    uint v269 = select(v262, v268, v267);
                    bool v270 = (0.0f <= v258);
                    precise float v271 = asfloat(v269);
                    float v272 = (v271 + v259);
                    uint v273 = select(v270, v268, v267);
                    uint v274 = (v222 >> 26u);
                    precise float v275 = asfloat(v273);
                    float v276 = (v275 + v258);
                    float v277 = (v272 * v272);
                    precise float v278 = mad(v276, v276, v277);
                    precise float v279 = mad(v264, v264, v278);
                    precise float v280 = max(v279, asfloat(0x00800000u));
                    precise float v281 = rsqrt(v280);
                    precise float v282 = float(v274);
                    v283 = mad(asfloat(0x3d020821u), v282, -1.0f);
                    v284 = (v276 * v281);
                    v285 = (v281 * v264);
                    v286 = (v272 * v281);
                    v288 = v283;
                    v289 = v285;
                    v290 = v286;
                    v291 = 1u;
                    v292 = v284;
                }
                else
                {
                    v288 = 0.0f;
                    v289 = 0.0f;
                    v290 = 0.0f;
                    v291 = 0u;
                    v292 = 0.0f;
                }
                uint v293 = (v220 >> 28u);
                uint v294 = (4095u & v220);
                v295 = asfloat(v166);
                float v296 = (v295 * v295);
                v297 = asfloat(v136);
                float v298 = (v297 * v297);
                v299 = asfloat(v132);
                float v300 = (v299 * v299);
                uint v301 = (7u + v293);
                precise float v302 = asfloat(v230);
                float v303 = (v234 - v302);
                uint v304 = ubfe(12u, 12u, v220);
                v305 = asfloat(v167);
                precise float v306 = mad(v305, v305, v296);
                v307 = asfloat(v137);
                precise float v308 = mad(v307, v307, v298);
                uint v309 = (1u << v301);
                v310 = asfloat(v133);
                precise float v311 = mad(v310, v310, v300);
                precise float v312 = float(v294);
                float v313 = (v303 - v237);
                uint v314 = (4095u & v222);
                precise float v315 = float(v309);
                precise float v316 = asfloat(v231);
                float v317 = (v207 - v316);
                precise float v318 = float(v304);
                v319 = asfloat(v168);
                precise float v320 = mad(v319, v319, v306);
                v321 = asfloat(v138);
                precise float v322 = mad(v321, v321, v308);
                float v323 = (asfloat(0x3a000801u) * v315);
                v324 = asfloat(v134);
                precise float v325 = mad(v324, v324, v311);
                float v326 = (v317 - v244);
                precise float v327 = sqrt(v320);
                precise float v328 = float(v314);
                precise float v329 = (-v315);
                precise float v330 = mad(v323, v312, v329);
                precise float v331 = mad(v323, v318, v329);
                float v332 = (v313 + v248);
                precise float v333 = sqrt(v322);
                precise float v334 = mad(v323, v328, v329);
                float v335 = (v310 * v330);
                float v336 = (v326 + v249);
                uint v337 = ubfe(1u, 21u, v57);
                precise float v338 = sqrt(v325);
                float v339 = (v299 * v330);
                float v340 = (v324 * v330);
                precise float v341 = mad(v307, v331, v335);
                v342 = (v172 | v209);
                bool v343 = (v337 == 0u);
                precise float v344 = mad(v297, v331, v339);
                precise float v345 = mad(v321, v331, v340);
                precise float v346 = mad(v305, v334, v341);
                precise float v347 = max(v338, v333);
                precise float v348 = max(v347, v327);
                precise float v349 = mad(v295, v334, v344);
                precise float v350 = mad(v319, v334, v345);
                v351 = (v336 + v346);
                uint v352 = (v228 >> 16u);
                precise float v353 = f16tof32(v352);
                v354 = (v348 * v353);
                v355 = (v332 + v349);
                v356 = (v350 + v247);
    [branch] if ((v57 & 0x200000u) != 0u && v291 != 0u)
    {
                        float v361 = (v310 * v292);
                        float v362 = (v299 * v292);
                        float v363 = (v324 * v292);
                        uint v364 = (v342 & 8u);
                        precise float v365 = mad(v307, v290, v361);
                        precise float v366 = mad(v297, v290, v362);
                        precise float v367 = mad(v321, v290, v363);
                        bool v368 = (v364 == 0u);
                        precise float v369 = mad(v305, v289, v365);
                        precise float v370 = mad(v295, v289, v366);
                        precise float v371 = mad(v319, v289, v367);
                        float v372 = (v369 * v369);
                        precise float v373 = mad(v370, v370, v372);
                        precise float v374 = mad(v371, v371, v373);
                        precise float v375 = max(v374, asfloat(0x00800000u));
                        precise float v376 = rsqrt(v375);
                        v377 = (v376 * v370);
                        v378 = (v376 * v369);
                        v379 = (v376 * v371);
                        [branch] if (v368)
                        {
                            float v393 = (v355 * v355);
                            float v394 = (v351 * v378);
                            precise float v395 = mad(v351, v351, v393);
                            precise float v396 = mad(v355, v377, v394);
                            precise float v397 = mad(v356, v356, v395);
                            precise float v398 = mad(v356, v379, v396);
                            precise float v399 = sqrt(v397);
                            precise float v400 = (-v399);
                            precise float v401 = mad(v288, v400, v354);
                            v402 = (v398 < v401);
                            v404 = v402;
                        }
                        else
                        {
                            uint4 v381 = cb128_1[10u];
                            uint v382 = v381.x;
                            uint v383 = v381.y;
                            uint v384 = v381.z;
                            precise float v385 = asfloat(v383);
                            float v386 = (v385 * v378);
                            precise float v387 = asfloat(v382);
                            precise float v388 = mad(v387, v377, v386);
                            precise float v389 = asfloat(v384);
                            precise float v390 = mad(v389, v379, v388);
                            v391 = (v390 > v288);
                            v404 = v391;
                        }
    keep = v404;
    }
    [branch] if (keep && (v172 & 2u) != 0u)
    {
                            bool v414 = (0.0f < v354);
                            [branch] if (v414)
                            {
                                uint4 v417 = cb128_1[4u];
                                uint v418 = v417.x;
                                v419 = v417.y;
                                uint v420 = v417.w;
                                uint4 v421 = cb128_1[5u];
                                uint v422 = v421.x;
                                v423 = v421.y;
                                uint v424 = v421.w;
                                uint4 v425 = cb128_1[6u];
                                uint v426 = v425.x;
                                v427 = v425.y;
                                uint v428 = v425.w;
                                uint4 v429 = cb128_1[7u];
                                uint v430 = v429.x;
                                v431 = v429.y;
                                uint v432 = v429.w;
                                uint4 v433 = cb128_1[0u];
                                uint v434 = v433.x;
                                uint v435 = v433.y;
                                uint v436 = v433.z;
                                uint4 v437 = cb128_1[1u];
                                uint v438 = v437.x;
                                uint v439 = v437.y;
                                uint v440 = v437.z;
                                uint4 v441 = cb128_1[2u];
                                uint v442 = v441.x;
                                uint v443 = v441.y;
                                uint v444 = v441.z;
                                uint4 v445 = cb128_1[3u];
                                uint v446 = v445.x;
                                uint v447 = v445.y;
                                uint v448 = v445.z;
                                v449 = asfloat(v424);
                                v450 = asfloat(v422);
                                float v451 = (v449 + v450);
                                v452 = asfloat(v420);
                                v453 = asfloat(v418);
                                float v454 = (v452 + v453);
                                v455 = asfloat(v432);
                                v456 = asfloat(v430);
                                float v457 = (v455 + v456);
                                v458 = asfloat(v428);
                                v459 = asfloat(v426);
                                float v460 = (v458 + v459);
                                precise float v461 = asfloat(v435);
                                float v462 = (v461 * v355);
                                float v463 = (v451 * v451);
                                precise float v464 = asfloat(v434);
                                float v465 = (v464 * v355);
                                precise float v466 = asfloat(v436);
                                float v467 = (v466 * v355);
                                precise float v468 = asfloat(v439);
                                precise float v469 = mad(v468, v351, v462);
                                precise float v470 = mad(v454, v454, v463);
                                precise float v471 = asfloat(v438);
                                precise float v472 = mad(v471, v351, v465);
                                precise float v473 = asfloat(v440);
                                precise float v474 = mad(v473, v351, v467);
                                precise float v475 = asfloat(v443);
                                precise float v476 = mad(v475, v356, v469);
                                precise float v477 = mad(v457, v457, v470);
                                precise float v478 = asfloat(v442);
                                precise float v479 = mad(v478, v356, v472);
                                precise float v480 = asfloat(v444);
                                precise float v481 = mad(v480, v356, v474);
                                precise float v482 = mad(v460, v460, v477);
                                precise float v483 = rsqrt(v482);
                                precise float v484 = asfloat(v447);
                                v485 = (v484 + v476);
                                precise float v486 = (v483 * v451);
                                bool v487 = (v451 == 0.0f);
                                precise float v488 = select(v487, 0.0f, v486);
                                precise float v489 = asfloat(v446);
                                v490 = (v489 + v479);
                                precise float v491 = (v483 * v454);
                                bool v492 = (v454 == 0.0f);
                                precise float v493 = select(v492, 0.0f, v491);
                                precise float v494 = (v483 * v460);
                                bool v495 = (v460 == 0.0f);
                                precise float v496 = select(v495, 0.0f, v494);
                                float v497 = (v485 * v488);
                                precise float v498 = mad(v490, v493, v497);
                                precise float v499 = asfloat(v448);
                                v500 = (v499 + v481);
                                precise float v501 = mad(v483, v457, v498);
                                precise float v502 = mad(v500, v496, v501);
                                v503 = (-v354);
                                bool v504 = (v502 >= v503);
                                [branch] if (v504)
                                {
                                    float v507 = (v449 - v450);
                                    float v508 = (v452 - v453);
                                    float v509 = (v455 - v456);
                                    float v510 = (v458 - v459);
                                    float v511 = (v507 * v507);
                                    precise float v512 = mad(v508, v508, v511);
                                    precise float v513 = mad(v509, v509, v512);
                                    precise float v514 = mad(v510, v510, v513);
                                    precise float v515 = rsqrt(v514);
                                    precise float v516 = (v515 * v507);
                                    bool v517 = (v507 == 0.0f);
                                    precise float v518 = select(v517, 0.0f, v516);
                                    precise float v519 = (v515 * v508);
                                    bool v520 = (v508 == 0.0f);
                                    precise float v521 = select(v520, 0.0f, v519);
                                    precise float v522 = (v515 * v510);
                                    bool v523 = (v510 == 0.0f);
                                    precise float v524 = select(v523, 0.0f, v522);
                                    float v525 = (v485 * v518);
                                    precise float v526 = mad(v490, v521, v525);
                                    precise float v527 = mad(v515, v509, v526);
                                    precise float v528 = mad(v500, v524, v527);
                                    bool v529 = (v503 <= v528);
                                    [branch] if (v529)
                                    {
                                        v532 = asfloat(v423);
                                        float v533 = (v449 - v532);
                                        v534 = asfloat(v419);
                                        float v535 = (v452 - v534);
                                        v536 = asfloat(v431);
                                        float v537 = (v455 - v536);
                                        v538 = asfloat(v427);
                                        float v539 = (v458 - v538);
                                        float v540 = (v533 * v533);
                                        precise float v541 = mad(v535, v535, v540);
                                        precise float v542 = mad(v537, v537, v541);
                                        precise float v543 = mad(v539, v539, v542);
                                        precise float v544 = rsqrt(v543);
                                        precise float v545 = (v544 * v533);
                                        bool v546 = (v533 == 0.0f);
                                        precise float v547 = select(v546, 0.0f, v545);
                                        precise float v548 = (v544 * v535);
                                        bool v549 = (v535 == 0.0f);
                                        precise float v550 = select(v549, 0.0f, v548);
                                        precise float v551 = (v544 * v539);
                                        bool v552 = (v539 == 0.0f);
                                        precise float v553 = select(v552, 0.0f, v551);
                                        float v554 = (v485 * v547);
                                        precise float v555 = mad(v490, v550, v554);
                                        precise float v556 = mad(v544, v537, v555);
                                        precise float v557 = mad(v500, v553, v556);
                                        bool v558 = (v503 <= v557);
                                        [branch] if (v558)
                                        {
                                            float v561 = (v449 + v532);
                                            float v562 = (v452 + v534);
                                            float v563 = (v455 + v536);
                                            float v564 = (v458 + v538);
                                            float v565 = (v561 * v561);
                                            precise float v566 = mad(v562, v562, v565);
                                            precise float v567 = mad(v563, v563, v566);
                                            precise float v568 = mad(v564, v564, v567);
                                            precise float v569 = rsqrt(v568);
                                            precise float v570 = (v569 * v561);
                                            bool v571 = (v561 == 0.0f);
                                            precise float v572 = select(v571, 0.0f, v570);
                                            precise float v573 = (v569 * v562);
                                            bool v574 = (v562 == 0.0f);
                                            precise float v575 = select(v574, 0.0f, v573);
                                            float v576 = (v485 * v572);
                                            precise float v577 = mad(v490, v575, v576);
                                            precise float v578 = (v569 * v564);
                                            bool v579 = (v564 == 0.0f);
                                            precise float v580 = select(v579, 0.0f, v578);
                                            precise float v581 = mad(v569, v563, v577);
                                            precise float v582 = mad(v500, v580, v581);
                                            bool v583 = (v503 <= v582);
                                            v584 = select(v583, 0xffffffffu, 0u);
                                            v586 = v584;
                                        }
                                        else
                                        {
                                            v586 = 0u;
                                        }
                                    }
                                    else
                                    {
                                        v586 = 0u;
                                    }
                                }
                                else
                                {
                                    v586 = 0u;
                                }
                            }
                            else
                            {
                                v586 = 0u;
                            }
    keep = v586 == 0xffffffffu;
    }
    [branch] if (keep && (v172 & 4u) != 0u)
    {
                                    uint4 v593 = cb128_1[22u];
                                    v594 = v593.x;
                                    v595 = v593.y;
                                    uint v596 = v593.z;
                                    uint v597 = v593.w;
                                    uint4 v598 = cb128_1[23u];
                                    v599 = v598.x;
                                    v600 = v598.y;
                                    uint v601 = v598.z;
                                    uint v602 = v598.w;
                                    uint4 v603 = cb128_1[24u];
                                    v604 = v603.x;
                                    v605 = v603.y;
                                    uint v606 = v603.z;
                                    uint v607 = v603.w;
                                    uint4 v608 = cb128_1[25u];
                                    v609 = v608.x;
                                    v610 = v608.y;
                                    uint v611 = v608.z;
                                    uint v612 = v608.w;
                                    v613 = (v354 + v355);
                                    v614 = (v351 - v354);
                                    v615 = (v355 - v354);
                                    v616 = (v354 + v356);
                                    v617 = (v354 + v351);
                                    v618 = (v356 - v354);
                                    precise float v619 = asfloat(v597);
                                    float v620 = (v619 * v613);
                                    float v621 = (v619 * v615);
                                    precise float v622 = asfloat(v596);
                                    float v623 = (v622 * v613);
                                    float v624 = (v622 * v615);
                                    precise float v625 = asfloat(v602);
                                    precise float v626 = mad(v625, v614, v620);
                                    precise float v627 = mad(v625, v617, v620);
                                    precise float v628 = mad(v625, v614, v621);
                                    precise float v629 = asfloat(v601);
                                    precise float v630 = mad(v629, v614, v623);
                                    precise float v631 = mad(v629, v617, v623);
                                    precise float v632 = asfloat(v607);
                                    precise float v633 = mad(v632, v618, v626);
                                    precise float v634 = mad(v632, v618, v627);
                                    precise float v635 = mad(v632, v618, v628);
                                    precise float v636 = asfloat(v606);
                                    precise float v637 = mad(v636, v618, v630);
                                    precise float v638 = mad(v625, v617, v621);
                                    precise float v639 = asfloat(v612);
                                    float v640 = (v639 + v633);
                                    float v641 = (v639 + v634);
                                    precise float v642 = mad(v636, v618, v631);
                                    precise float v643 = mad(v629, v614, v624);
                                    precise float v644 = mad(v632, v618, v638);
                                    v645 = (1.0f / v640);
                                    precise float v646 = asfloat(v611);
                                    float v647 = (v646 + v637);
                                    float v648 = (v639 + v635);
                                    precise float v649 = mad(v636, v618, v643);
                                    precise float v650 = mad(v629, v617, v624);
                                    v651 = (1.0f / v641);
                                    float v652 = (v646 + v642);
                                    float v653 = (v639 + v644);
                                    bool v654 = (v647 <= v640);
                                    precise float v655 = mad(v636, v618, v650);
                                    precise float v656 = (v647 * v645);
                                    bool v657 = (v647 == 0.0f);
                                    precise float v658 = select(v657, 0.0f, v656);
                                    v659 = (1.0f / v648);
                                    precise float v660 = mad(v632, v616, v628);
                                    float v661 = (v646 + v649);
                                    bool v662 = (v652 <= v641);
                                    precise float v663 = (v652 * v651);
                                    bool v664 = (v652 == 0.0f);
                                    precise float v665 = select(v664, 0.0f, v663);
                                    v666 = (1.0f / v653);
                                    precise float v667 = mad(v632, v616, v626);
                                    float v668 = (v646 + v655);
                                    float v669 = (v639 + v660);
                                    bool v670 = (v661 <= v648);
                                    precise float v671 = (v661 * v659);
                                    bool v672 = (v661 == 0.0f);
                                    precise float v673 = select(v672, 0.0f, v671);
                                    precise float v674 = mad(v636, v616, v643);
                                    precise float v675 = mad(v632, v616, v638);
                                    float v676 = (v639 + v667);
                                    v677 = (1.0f / v669);
                                    precise float v678 = (v668 * v666);
                                    bool v679 = (v668 == 0.0f);
                                    precise float v680 = select(v679, 0.0f, v678);
                                    bool v681 = (v668 <= v653);
                                    precise float v682 = mad(v636, v616, v630);
                                    precise float v683 = mad(v632, v616, v627);
                                    float v684 = (v646 + v674);
                                    v685 = (1.0f / v676);
                                    precise float v686 = select(v670, v673, 1.0f);
                                    precise float v687 = select(v654, v658, 1.0f);
                                    precise float v688 = max(v686, -1.0f);
                                    precise float v689 = max(v688, v687);
                                    float v690 = (v639 + v675);
                                    precise float v691 = mad(v636, v616, v650);
                                    float v692 = (v646 + v682);
                                    precise float v693 = (v684 * v677);
                                    bool v694 = (v684 == 0.0f);
                                    precise float v695 = select(v694, 0.0f, v693);
                                    bool v696 = (v684 <= v669);
                                    precise float v697 = select(v681, v680, 1.0f);
                                    precise float v698 = select(v662, v665, 1.0f);
                                    precise float v699 = max(v689, v697);
                                    precise float v700 = max(v699, v698);
                                    float v701 = (v639 + v683);
                                    v702 = (1.0f / v690);
                                    precise float v703 = mad(v636, v616, v631);
                                    float v704 = (v646 + v691);
                                    precise float v705 = (v692 * v685);
                                    bool v706 = (v692 == 0.0f);
                                    precise float v707 = select(v706, 0.0f, v705);
                                    bool v708 = (v692 <= v676);
                                    v709 = (1.0f / v701);
                                    float v710 = (v646 + v703);
                                    precise float v711 = (v704 * v702);
                                    bool v712 = (v704 == 0.0f);
                                    precise float v713 = select(v712, 0.0f, v711);
                                    bool v714 = (v704 <= v690);
                                    precise float v715 = select(v696, v695, 1.0f);
                                    precise float v716 = select(v708, v707, 1.0f);
                                    precise float v717 = max(v700, v715);
                                    precise float v718 = max(v717, v716);
                                    precise float v719 = (v710 * v709);
                                    bool v720 = (v710 == 0.0f);
                                    precise float v721 = select(v720, 0.0f, v719);
                                    bool v722 = (v710 <= v701);
                                    precise float v723 = select(v714, v713, 1.0f);
                                    precise float v724 = select(v722, v721, 1.0f);
                                    precise float v725 = max(v718, v723);
                                    v726 = max(v725, v724);
                                    bool v727 = (1.0f > v726);
    [branch] if (v727)
    {
                                        precise float v730 = asfloat(v594);
                                        float v731 = (v730 * v615);
                                        precise float v732 = asfloat(v595);
                                        float v733 = (v732 * v615);
                                        float v734 = (v730 * v613);
                                        float v735 = (v732 * v613);
                                        precise float v736 = asfloat(v599);
                                        precise float v737 = mad(v736, v614, v731);
                                        precise float v738 = asfloat(v600);
                                        precise float v739 = mad(v738, v614, v733);
                                        precise float v740 = mad(v736, v614, v734);
                                        precise float v741 = mad(v738, v614, v735);
                                        precise float v742 = asfloat(v604);
                                        precise float v743 = mad(v742, v618, v737);
                                        precise float v744 = mad(v736, v617, v734);
                                        precise float v745 = asfloat(v605);
                                        precise float v746 = mad(v745, v618, v739);
                                        precise float v747 = mad(v742, v618, v740);
                                        precise float v748 = mad(v745, v618, v741);
                                        precise float v749 = asfloat(v609);
                                        float v750 = (v749 + v743);
                                        precise float v751 = asfloat(v610);
                                        float v752 = (v751 + v746);
                                        precise float v753 = mad(v736, v617, v731);
                                        precise float v754 = mad(v738, v617, v733);
                                        precise float v755 = mad(v738, v617, v735);
                                        float v756 = (v749 + v747);
                                        precise float v757 = (v750 * v659);
                                        bool v758 = (v750 == 0.0f);
                                        precise float v759 = select(v758, 0.0f, v757);
                                        precise float v760 = (v752 * v659);
                                        bool v761 = (v752 == 0.0f);
                                        precise float v762 = select(v761, 0.0f, v760);
                                        precise float v763 = mad(v742, v618, v753);
                                        precise float v764 = mad(v745, v618, v754);
                                        precise float v765 = mad(v742, v618, v744);
                                        precise float v766 = mad(v745, v618, v755);
                                        float v767 = (v751 + v748);
                                        uint v768 = (v16 & 3u);
                                        uint v769 = (v768 << 2u);
                                        uint v770 = (68u + v769);
                                        precise float4 v771 = float4(scr, 0, 0);
                                        precise float v772 = v771.x;
                                        precise float v773 = v771.y;
                                        float v774 = (v749 + v763);
                                        float v775 = (v751 + v764);
                                        precise float v776 = mad(v745, v616, v741);
                                        float v777 = (v751 + v766);
                                        precise float v778 = (v756 * v645);
                                        bool v779 = (v756 == 0.0f);
                                        precise float v780 = select(v779, 0.0f, v778);
                                        precise float v781 = (v767 * v645);
                                        bool v782 = (v767 == 0.0f);
                                        precise float v783 = select(v782, 0.0f, v781);
                                        float v784 = (v749 + v765);
                                        precise float v785 = mad(v742, v616, v737);
                                        precise float v786 = mad(v745, v616, v739);
                                        precise float v787 = mad(v742, v616, v740);
                                        precise float v788 = (v774 * v666);
                                        bool v789 = (v774 == 0.0f);
                                        precise float v790 = select(v789, 0.0f, v788);
                                        precise float v791 = (v775 * v666);
                                        bool v792 = (v775 == 0.0f);
                                        precise float v793 = select(v792, 0.0f, v791);
                                        float v794 = (v751 + v776);
                                        precise float v795 = (v784 * v651);
                                        bool v796 = (v784 == 0.0f);
                                        precise float v797 = select(v796, 0.0f, v795);
                                        precise float v798 = (v777 * v651);
                                        bool v799 = (v777 == 0.0f);
                                        precise float v800 = select(v799, 0.0f, v798);
                                        float v801 = (v749 + v785);
                                        float v802 = (v751 + v786);
                                        float v803 = (v749 + v787);
                                        precise float v804 = mad(v742, v616, v753);
                                        precise float v805 = mad(v745, v616, v754);
                                        precise float v806 = (v801 * v677);
                                        bool v807 = (v801 == 0.0f);
                                        precise float v808 = select(v807, 0.0f, v806);
                                        precise float v809 = (v802 * v677);
                                        bool v810 = (v802 == 0.0f);
                                        precise float v811 = select(v810, 0.0f, v809);
                                        precise float v812 = (v803 * v685);
                                        bool v813 = (v803 == 0.0f);
                                        precise float v814 = select(v813, 0.0f, v812);
                                        float v815 = (v751 + v805);
                                        precise float v816 = (v794 * v685);
                                        bool v817 = (v794 == 0.0f);
                                        precise float v818 = select(v817, 0.0f, v816);
                                        float v819 = (v749 + v804);
                                        precise float v820 = max(v762, -1.0f);
                                        precise float v821 = max(v820, v783);
                                        precise float v822 = mad(v742, v616, v744);
                                        precise float v823 = mad(v745, v616, v755);
                                        precise float v824 = (v815 * v702);
                                        bool v825 = (v815 == 0.0f);
                                        precise float v826 = select(v825, 0.0f, v824);
                                        precise float v827 = (v819 * v702);
                                        bool v828 = (v819 == 0.0f);
                                        precise float v829 = select(v828, 0.0f, v827);
                                        precise float v830 = max(v821, v793);
                                        precise float v831 = max(v830, v800);
                                        float v832 = (v772 * asfloat(0x3f000000u));
                                        float v833 = (v749 + v822);
                                        float v834 = (v773 * asfloat(0x3f000000u));
                                        float v835 = (v751 + v823);
                                        precise float v836 = min(v759, 1.0f);
                                        precise float v837 = min(v836, v780);
                                        precise float v838 = max(v759, -1.0f);
                                        precise float v839 = max(v838, v780);
                                        precise float v840 = min(v762, 1.0f);
                                        precise float v841 = min(v840, v783);
                                        precise float v842 = log2(v834);
                                        precise float v843 = max(v831, v811);
                                        precise float v844 = max(v843, v818);
                                        precise float v845 = min(v837, v790);
                                        precise float v846 = min(v845, v797);
                                        precise float v847 = log2(v832);
                                        precise float v848 = (v835 * v709);
                                        bool v849 = (v835 == 0.0f);
                                        precise float v850 = select(v849, 0.0f, v848);
                                        precise float v851 = (v833 * v709);
                                        bool v852 = (v833 == 0.0f);
                                        precise float v853 = select(v852, 0.0f, v851);
                                        precise float v854 = max(v839, v790);
                                        precise float v855 = max(v854, v797);
                                        precise float v856 = min(v841, v793);
                                        precise float v857 = min(v856, v800);
                                        precise float v858 = min(v846, v808);
                                        precise float v859 = min(v858, v814);
                                        precise float v860 = floor(v842);
                                        precise float v861 = max(v844, v826);
                                        precise float v862 = max(v861, v850);
                                        precise float v863 = max(v855, v808);
                                        precise float v864 = max(v863, v814);
                                        precise float v865 = min(v857, v811);
                                        precise float v866 = min(v865, v818);
                                        precise float v867 = floor(v847);
                                        precise float v868 = min(v859, v829);
                                        precise float v869 = min(v868, v853);
                                        v870 = exp2(v860);
                                        precise float v871 = max(v864, v829);
                                        precise float v872 = max(v871, v853);
                                        precise float v873 = min(v866, v826);
                                        precise float v874 = min(v873, v850);
                                        precise float v875 = mad(v862, asfloat(0xbf000000u), asfloat(0x3f000000u));
                                        precise float v876 = mad(v869, asfloat(0x3f000000u), asfloat(0x3f000000u));
                                        v877 = exp2(v867);
                                        precise float v878 = mad(v872, asfloat(0x3f000000u), asfloat(0x3f000000u));
                                        precise float v879 = mad(v874, asfloat(0xbf000000u), asfloat(0x3f000000u));
                                        precise float v880 = (v870 * v875);
                                        bool v881 = (v875 == 0.0f);
                                        precise float v882 = select(v881, 0.0f, v880);
                                        precise float v883 = (v870 * v879);
                                        bool v884 = (v879 == 0.0f);
                                        precise float v885 = select(v884, 0.0f, v883);
                                        precise float v886 = (v877 * v876);
                                        bool v887 = (v876 == 0.0f);
                                        precise float v888 = select(v887, 0.0f, v886);
                                        precise float v889 = (v877 * v878);
                                        bool v890 = (v878 == 0.0f);
                                        precise float v891 = select(v890, 0.0f, v889);
                                        v892 = floor(v882);
                                        v893 = ceil(v885);
                                        v894 = floor(v888);
                                        v895 = ceil(v891);
                                        float v896 = (v893 - v892);
                                        float v897 = (v895 - v894);
                                        precise float v898 = max(v897, v896);
                                        precise float v899 = log2(v898);
                                        precise float v900 = ceil(v899);
                                        float v901 = (-1.0f + v900);
                                        v902 = max(0.0f, v901);
                                        float v903 = (-1.0f + v902);
                                        v904 = max(0.0f, v903);
                                        precise float v905 = (-v904);
                                        v906 = exp2(v905);
                                        precise float v907 = (v906 * v894);
                                        precise float v908 = (v906 * v892);
                                        precise float v909 = (v906 * v895);
                                        precise float v910 = (v906 * v893);
                                        precise float v911 = floor(v907);
                                        precise float v912 = floor(v908);
                                        precise float v913 = ceil(v909);
                                        precise float v914 = ceil(v910);
                                        v915 = uint(int(v911));
                                        v916 = uint(int(v912));
                                        uint v917 = uint(int(v913));
                                        uint v918 = uint(int(v914));
                                        v919 = (v917 - v915);
                                        v920 = (v918 - v916);
                                        bool v921 = (int(4u) < int(v919));
                                        bool v922 = (int(4u) < int(v920));
                                        bool v923 = or(v922, v921);
                                        bool v924 = !v923;
                                        [branch] if (v924)
                                        {
                                            v944 = v919;
                                            v945 = v920;
                                            v946 = v906;
                                            v947 = v915;
                                            v948 = v916;
                                            v949 = v904;
                                        }
                                        else
                                        {
                                            precise float v926 = (-v902);
                                            v927 = exp2(v926);
                                            precise float v928 = (v927 * v894);
                                            precise float v929 = (v927 * v892);
                                            precise float v930 = (v927 * v895);
                                            precise float v931 = (v927 * v893);
                                            precise float v932 = floor(v928);
                                            precise float v933 = floor(v929);
                                            precise float v934 = ceil(v930);
                                            precise float v935 = ceil(v931);
                                            v936 = uint(int(v932));
                                            v937 = uint(int(v933));
                                            uint v938 = uint(int(v934));
                                            uint v939 = uint(int(v935));
                                            v940 = (v938 - v936);
                                            v941 = (v939 - v937);
                                            v944 = v940;
                                            v945 = v941;
                                            v946 = v927;
                                            v947 = v936;
                                            v948 = v937;
                                            v949 = v902;
                                        }
                                        precise float v950 = (v946 * v877);
                                        bool v951 = (v946 == 0.0f);
                                        precise float v952 = select(v951, 0.0f, v950);
                                        precise float v953 = (v946 * v870);
                                        precise float v954 = select(v951, 0.0f, v953);
                                        precise float v955 = float(int(v947));
                                        precise float v956 = float(int(v948));
                                        precise float v957 = floor(v952);
                                        precise float v958 = floor(v954);
                                        v959 = (int(0u) < int(v944));
                                        float v960 = (asfloat(0x3f000000u) + v955);
                                        float v961 = (asfloat(0x3f000000u) + v956);
                                        precise float v962 = (1.0f / v957);
                                        v963 = (int(0u) < int(v945));
                                        precise float v964 = (1.0f / v958);
                                        precise float v965 = (v960 * v962);
                                        bool v966 = (v960 == 0.0f);
                                        v967 = select(v966, 0.0f, v965);
                                        precise float v968 = (v961 * v964);
                                        bool v969 = (v961 == 0.0f);
                                        v970 = select(v969, 0.0f, v968);
                                        bool v971 = and(v963, v959);
    uint w = v944, h = v945; [branch] if (int(w) > 0 && int(h) > 0)
    {
        uint mip = uint(round(max(v949, 0.0f))); uint2 d; uint lv; t1_2.GetDimensions(mip, d.x, d.y, lv);
        precise float2 D = float2(d), last = D - 1.0f; precise float2 p = floor(mad(float2(v967, v970), D, -0.5f)); precise float2 q = p + 2.0f;
        int2 c0 = int2(min(max(p, 0.0f), last)), c1 = int2(min(max(p + 1.0f, 0.0f), last)), c2 = int2(min(max(q, 0.0f), last)), c3 = int2(min(max(q + 1.0f, 0.0f), last));
        int4 X = int4(c0.x, c1.x, c2.x, c3.x), Y = int4(c0.y, c1.y, c2.y, c3.y);
        bool4 ux = int(w).xxxx > int4(0, 1, 2, 3), uy = int(h).xxxx > int4(0, 1, 2, 3);
        float least = 1.0f;
        float4 a0, a1, a2, a3;
        a0.x = t1_2.Load(int3(X.x, Y.x, mip)).x;
        a0.y = t1_2.Load(int3(X.y, Y.x, mip)).x;
        a0.z = t1_2.Load(int3(X.z, Y.x, mip)).x;
        a0.w = t1_2.Load(int3(X.w, Y.x, mip)).x;
        a1.x = t1_2.Load(int3(X.x, Y.y, mip)).x;
        a1.y = t1_2.Load(int3(X.y, Y.y, mip)).x;
        a1.z = t1_2.Load(int3(X.z, Y.y, mip)).x;
        a1.w = t1_2.Load(int3(X.w, Y.y, mip)).x;
        a2.x = t1_2.Load(int3(X.x, Y.z, mip)).x;
        a2.y = t1_2.Load(int3(X.y, Y.z, mip)).x;
        a2.z = t1_2.Load(int3(X.z, Y.z, mip)).x;
        a2.w = t1_2.Load(int3(X.w, Y.z, mip)).x;
        a3.x = t1_2.Load(int3(X.x, Y.w, mip)).x;
        a3.y = t1_2.Load(int3(X.y, Y.w, mip)).x;
        a3.z = t1_2.Load(int3(X.z, Y.w, mip)).x;
        a3.w = t1_2.Load(int3(X.w, Y.w, mip)).x;
        { float4 s = select(and(ux, uy.x), a0, 1.0f); least = min(least, min(min(s.x, s.y), min(s.z, s.w))); }
        { float4 s = select(and(ux, uy.y), a1, 1.0f); least = min(least, min(min(s.x, s.y), min(s.z, s.w))); }
        { float4 s = select(and(ux, uy.z), a2, 1.0f); least = min(least, min(min(s.x, s.y), min(s.z, s.w))); }
        { float4 s = select(and(ux, uy.w), a3, 1.0f); least = min(least, min(min(s.x, s.y), min(s.z, s.w))); }
        keep = v726 >= least;
    }
    else keep = v726 >= 1.0f;
    }
    }
    }
    // one add a wave: the threads that keep a meshlet take places one behind the other
    uint n = WaveActiveCountBits(keep);
    [branch] if (n != 0u)
    {
        uint at = 0u, k = WavePrefixCountBits(keep);
        [branch] if (WaveIsFirstLane()) u0_2.InterlockedAdd(argAt, n, at);
        at = WaveReadLaneFirst(at) + k; float x = asfloat((v60 & 0xffff0000u) | v198);
        [branch] if (keep) u1_2[min(((v36 << 4u) & 0x7fff0u) + at, 0x7ffffffu)] = float4(x, x, x, x);
    }
}
