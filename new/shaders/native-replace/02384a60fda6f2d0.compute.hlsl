// CS_DefragHeap_ComputeRelocations (02384a60fda6f2d0): one group finds free blocks near the bottom of a memory heap and
// used blocks near its top, gives the used ones places in the free ones, and writes the blocks' heads and feet back.
//
// Every block has a word (bit 31 used, bits 24-30 a count of cuts, bits 0-23 its size) at its head and at its foot. The
// title walks the whole heap twice at once, one thread up over the heads for the free blocks, one down over the feet for
// the used ones: each step waits for the read before it, and that wait is 60 to 80 % of the program's time. Here one
// thread walks from both ends until the two meet and notes on each side what the other list wants; the second half of
// each list is then read by all threads at once. Same two lists, in the same order; the rest is the title's.
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };   // ud[1].y: the table
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

static const uint NULL_SLOT = 999999u;
static const uint HEAP_VIEW_SLOT = 606783u;
static const uint MAX_BYTE = 0x7fffffc0u;
static const uint CELLS = 1024u;
static const uint NONE = 0xffffffffu;
static const uint GUARD = 4096u;
static const uint STEPS = 131072u;      // the title's bound, 4,096 times 64 blocks: two blocks a step here

struct View { uint slot; uint shift; };

groupshared uint free_word[CELLS], free_foot[CELLS];    // free blocks, from the bottom up
groupshared uint used_word[CELLS], used_head[CELLS];    // used blocks, from the top down
groupshared uint late_free[CELLS], late_used[CELLS];    // the feet and heads the walk from the other end came by, the last ones
groupshared uint frees, useds, last_free, last_used, moved;

uint entry(uint i) { return table_lists.Load(((ud[1u].y >> 5u) << 2u) + i * 4u); }
View written_view(uint i)
{
    uint h = entry(i);
    View v;
    v.slot = min(h, NULL_SLOT);
    v.shift = (h >> 31u) != 0u ? (h << 4u) : view_shifts.Load(min(h, 0x1fffffu) << 2u);
    return v;
}
uint at(View v, uint b) { return min(b, MAX_BYTE - v.shift) + v.shift; }
uint load(View v, uint b) { RWByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; return r.Load(at(v, b)); }
void store(View v, uint b, uint w) { RWByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; r.Store(at(v, b), w); }
void store2(View v, uint b, uint2 w) { RWByteAddressBuffer r = ResourceDescriptorHeap[v.slot]; r.Store2(at(v, b), w); }
bool is_used(uint w) { return (w >> 31u) != 0u; }
bool is_room(uint w) { return !is_used(w) && (w & 0xfffffeu) > 1u; }

[numthreads(128, 1, 1)]
void main(uint id : SV_GroupIndex)
{
    uint h = entry(3u);
    uint base = is_used(h) ? (h << 4u) : 0u;
    ByteAddressBuffer constants = ResourceDescriptorHeap[min(is_used(h) ? HEAP_VIEW_SLOT : h, NULL_SLOT)];
    uint unit = constants.Load(base + 12u) & 31u;   // a size counts units of 1 << unit bytes
    uint4 c = constants.Load4(base + 16u);
    uint least = c.x, edge = c.y, start = c.z, end = c.w;
    uint cap = min(constants.Load(base + 32u), CELLS);
    View heap = written_view(0u);

    if (id == 0u)
    {
        moved = 0u;
        uint nf = 0u, nu = 0u, lf = 0u, lu = 0u, a = start, b = end;
        if (a != NONE && b != NONE)
            for (uint i = 0u; i < STEPS && (nf < cap || nu < cap); i++)
            {
                uint w = load(heap, a), v = load(heap, b);
                uint foot = a + edge + ((w & 0xffffffu) << unit), head = b - edge - ((v & 0xffffffu) << unit);
                bool middle = a == head;    // both ends stand at the same block: it is taken once
                if (is_used(w)) { if (!middle) late_used[lu++ & (CELLS - 1u)] = a; }
                else if (is_room(w) && nf < cap) { free_word[nf] = w; free_foot[nf] = foot; nf++; }
                if (is_used(v)) { if (nu < cap) { used_word[nu] = v; used_head[nu] = head; nu++; } }
                else if (is_room(v) && !middle) late_free[lf++ & (CELLS - 1u)] = b;
                a = foot + edge;
                b = head - edge;
                if (middle || a > b) break;     // at one block from byte 0 on, b would go round below zero
            }
        frees = nf; useds = nu; last_free = lf; last_used = lu;
    }
    GroupMemoryBarrierWithGroupSync();

    {
        uint nf = frees, nu = useds, lf = last_free, lu = last_used, k;
        uint mf = min(lf, cap - nf);
        uint mu = min(lu, cap - nu);
        for (k = id; k < max(mf, mu); k += 128u)
        {
            if (k < mf)
            {
                uint foot = late_free[(lf - 1u - k) & (CELLS - 1u)];
                free_word[nf + k] = load(heap, foot - edge - ((load(heap, foot) & 0xffffffu) << unit));     // the word at its head, as the title
                free_foot[nf + k] = foot;
            }
            if (k < mu)
            {
                uint head = late_used[(lu - 1u - k) & (CELLS - 1u)];
                used_word[nu + k] = load(heap, head + edge + ((load(heap, head) & 0xffffffu) << unit));     // the word at its foot, as the title
                used_head[nu + k] = head;
            }
        }
        GroupMemoryBarrierWithGroupSync();
        if (id == 0u) { frees = nf + mf; useds = nu + mu; }
    }
    GroupMemoryBarrierWithGroupSync();

    // From here on as the title does it: every used block tries the free ones below it in order.
    uint F = frees, U = useds, k;
    View moves = written_view(2u);
    for (k = id; k < U; k += 128u)
    {
        uint from = used_head[k] + edge, to = from, size = used_word[k] & 0xffffffu, 
            need = size + least;
        for (uint j = 0u; j < F; j++)
        {
            uint foot = free_foot[j];
            if (foot >= used_head[k]) break;
            uint old = free_word[j], rest = 0u, room = 0u;
            bool whole = false, got = false;
            for (uint tries = 0u; tries < GUARD; tries++)
            {
                room = is_used(old) ? 0u : (old & 0xffffffu);
                if (room < need) break;
                rest = room - need;
                whole = rest < 3u;
                uint cut = (0x1000000u + (old & 0x7f000000u)) & 0x7f000000u;
                uint seen;
                InterlockedCompareExchange(free_word[j], old, (whole ? 0x80000000u : 0u) | cut | ((whole ? room : rest) & 0xffffffu), seen);
                if (seen == old) { got = true; break; }
                old = seen;
            }
            if (!got) continue;
            uint units = whole ? room : size;
            uint new_foot = whole ? foot : foot - (rest << unit) - (edge << 1u);
            uint word = (0x1000000u + (old & 0x7f000000u)) | (units & 0xffffffu) | 0x80000000u;
            to = new_foot - (units << unit);
            store2(heap, new_foot, uint2(word, 0xf0070000u));
            store2(heap, to - edge, uint2(word, 0x010ca7e0u));
            break;
        }
        if (to != from)
        {
            uint m;
            InterlockedAdd(moved, 1u, m);
            store(moves, m << 3u, from);
            store(moves, (m << 3u) + 4u, to);
        }
    }
    AllMemoryBarrierWithGroupSync();
    for (k = id; k < F; k += 128u) store(heap, free_foot[k], free_word[k]);
    for (k = id; k < U; k += 128u) store(heap, used_head[k], used_word[k]);
    AllMemoryBarrierWithGroupSync();
    for (k = id; k < F; k += 128u)
    {
        uint w = load(heap, free_foot[k]);
        store(heap, free_foot[k] - edge - ((w & 0xffffffu) << unit), w);
    }
    if (id == 0u)
    {
        View args = written_view(1u);
        RWByteAddressBuffer r = ResourceDescriptorHeap[args.slot];
        r.Store3(args.shift, uint3(moved, 1u, 1u));
    }
}
