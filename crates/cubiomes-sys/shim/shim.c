#include "shim.h"

#include <stdlib.h>
#include <string.h>

#include "generator.h"
#include "finders.h"
#include "util.h"
#include "biomes.h"
#include "terrainnoise.h"
#include "features/end_city.h"
#include "features/fortress.h"
#include "features/stronghold.h"
#include "features/mineshaft.h"

static int to_cb(int sm)
{
    switch (sm) {
    case SM_DESERT_PYRAMID:  return Desert_Pyramid;
    case SM_JUNGLE_TEMPLE:   return Jungle_Temple;
    case SM_SWAMP_HUT:       return Swamp_Hut;
    case SM_IGLOO:           return Igloo;
    case SM_VILLAGE:         return Village;
    case SM_OCEAN_RUIN:      return Ocean_Ruin;
    case SM_SHIPWRECK:       return Shipwreck;
    case SM_MONUMENT:        return Monument;
    case SM_MANSION:         return Mansion;
    case SM_OUTPOST:         return Outpost;
    case SM_RUINED_PORTAL:   return Ruined_Portal;
    case SM_RUINED_PORTAL_N: return Ruined_Portal_N;
    case SM_ANCIENT_CITY:    return Ancient_City;
    case SM_TREASURE:        return Treasure;
    case SM_FORTRESS:        return Fortress;
    case SM_BASTION:         return Bastion;
    case SM_END_CITY:        return End_City;
    case SM_TRAIL_RUINS:     return Trail_Ruins;
    case SM_TRIAL_CHAMBERS:  return Trial_Chambers;
    case SM_ABANDONED_CAMP:  return Abandoned_Camp;
    case SM_END_GATEWAY:     return End_Gateway;
    default:                 return -1;
    }
}

struct SmGen {
    Generator g;
    SurfaceNoise sn;      /* initialised for the applied dim/seed */
    int sn_ready;
};

SmGen *sm_gen_new(int mc, uint32_t flags)
{
    SmGen *s = (SmGen *)calloc(1, sizeof(SmGen));
    if (!s) return NULL;
    setupGenerator(&s->g, mc, flags);
    return s;
}

void sm_gen_free(SmGen *g) { free(g); }

void sm_gen_apply_seed(SmGen *s, int dim, uint64_t seed)
{
    applySeed(&s->g, dim, seed);
    s->sn_ready = 0;
    if (dim == DIM_OVERWORLD || dim == DIM_END) {
        initSurfaceNoise(&s->sn, dim, seed, s->g.mc);
        s->sn_ready = 1;
    }
}

int sm_gen_mc(const SmGen *s) { return s->g.mc; }
int sm_gen_dim(const SmGen *s) { return s->g.dim; }
uint64_t sm_gen_seed(const SmGen *s) { return s->g.seed; }

size_t sm_gen_min_cache_size(const SmGen *s, int scale, int w, int h)
{
    return getMinCacheSize(&s->g, scale, w, 1, h);
}

int sm_gen_biomes(const SmGen *s, int scale, int x, int z, int w, int h, int y, int *out)
{
    Range r;
    memset(&r, 0, sizeof(r));
    r.scale = scale;
    r.x = x; r.z = z;
    r.sx = w; r.sz = h;
    r.y = y; r.sy = 1;
    return genBiomes(&s->g, out, r);
}

int sm_get_biome_at(const SmGen *s, int scale, int x, int y, int z)
{
    return getBiomeAt(&s->g, scale, x, y, z);
}

int sm_gen_heights(const SmGen *s, int x, int z, int w, int h, float *out_y)
{
    if (!s->sn_ready) return 1;
    return mapApproxHeight(out_y, NULL, &s->g, &s->sn, x, z, w, h);
}

int sm_struct_config(int sm, int mc, SmStructConfig *out)
{
    StructureConfig c;
    int stype = to_cb(sm);
    if (stype < 0) return 0;
    if (!getStructureConfig(stype, mc, &c)) return 0;
    out->salt = c.salt;
    out->region_size = c.regionSize;
    out->chunk_range = c.chunkRange;
    out->struct_type = c.structType;
    out->dim = c.dim;
    out->rarity = c.rarity;
    return 1;
}

int sm_struct_pos(int sm, int mc, uint64_t seed, int reg_x, int reg_z, int *out_x, int *out_z)
{
    Pos p;
    int stype = to_cb(sm);
    if (stype < 0) return 0;
    if (!getStructurePos(stype, mc, seed, reg_x, reg_z, &p)) return 0;
    *out_x = p.x;
    *out_z = p.z;
    return 1;
}

int sm_struct_viable(int sm, SmGen *s, int x, int z)
{
    Generator *g = &s->g;
    int stype = to_cb(sm);
    if (stype < 0) return 0;
    if (!isViableStructurePos(stype, g, x, z, 0)) return 0;
    if (g->mc >= MC_1_18 && g->dim == DIM_OVERWORLD) {
        if (!isViableStructureTerrain(stype, g, x, z)) return 0;
    }
    if (stype == End_City && g->dim == DIM_END && s->sn_ready) {
        if (!isViableEndCityTerrain(g, &s->sn, x, z)) return 0;
    }
    return 1;
}

int sm_end_gateways(int mc, uint64_t seed, int *out)
{
    if (mc < MC_1_9) return 0;
    Pos src[20];
    getFixedEndGateways(mc, seed, src);

    EndNoise en;
    SurfaceNoise sn;
    int linked = mc > MC_1_12;
    if (linked) {
        setEndSeed(&en, mc, seed);
        initSurfaceNoise(&sn, DIM_END, seed, mc);
    }
    for (int i = 0; i < 20; i++) {
        int *o = out + i * 6;
        o[0] = src[i].x;
        o[1] = src[i].z;
        o[2] = 0; o[3] = 0; o[4] = -1; o[5] = 0;
        if (!linked) continue;
        Pos dst = getLinkedGatewayPos(&en, &sn, seed, src[i]);
        float y = 0;
        mapEndSurfaceHeight(&y, &en, &sn, dst.x, dst.z, 1, 1, 1, 0);
        mapEndIslandHeight(&y, &en, seed, dst.x, dst.z, 1, 1, 1);
        if (y < 1) {
            /* No land where the search ended: the game builds a small island
             * at the search point, with its top at y 75. */
            getLinkedGatewayChunk(&en, &sn, seed, src[i], &dst);
            y = 75;
            o[5] = 1;
        }
        o[2] = dst.x;
        o[3] = dst.z;
        o[4] = (int) y;
    }
    return 20;
}

int sm_terrain_heights(int mc, uint32_t flags, int dim, uint64_t seed,
                       int x0, int z0, int w, int h, int step, int16_t *out)
{
    if (dim == DIM_NETHER || w <= 0 || h <= 0 || step <= 0) return 1;
    if (dim == DIM_END && mc < MC_1_9) return 1;

    TerrainNoise *tn = calloc(1, sizeof(TerrainNoise));
    if (!tn) return 2;
    setupTerrainNoise(tn, mc, flags);
    initTerrainNoise(tn, seed, dim);

    int modern = mc >= MC_1_18 && dim == DIM_OVERWORLD;
    int cw = dim == DIM_END ? 8 : 4;
    int ch = dim == DIM_END ? 4 : 8;
    int ymax = modern ? 48 : 32;           /* cells: 384/8, 256/8, 128/4 */
    int minY = modern ? -64 : 0;
    int interp = mc >= MC_1_18 ? INTERP_1_18 : INTERP_PRE_1_18;
    int yn = ymax + 1;

    /* Columns on the noise-cell lattice that covers the area, filled lazily. */
    int lx0 = floordiv(x0, cw), lz0 = floordiv(z0, cw);
    int lw = floordiv(x0 + (w - 1) * step, cw) - lx0 + 2;
    int lh = floordiv(z0 + (h - 1) * step, cw) - lz0 + 2;
    int aligned = (x0 % cw == 0) && (z0 % cw == 0) && (step % cw == 0);
    double *cols = NULL;
    uint8_t *done = NULL;
    if (!aligned) {
        cols = malloc(sizeof(double) * (size_t) lw * lh * yn);
        done = calloc((size_t) lw * lh, 1);
        if (!cols || !done) { free(cols); free(done); free(tn); return 2; }
    }
    double *one = malloc(sizeof(double) * yn);

    for (int j = 0; j < h; j++) {
        for (int i = 0; i < w; i++) {
            int bx = x0 + i * step, bz = z0 + j * step;
            int cx = floordiv(bx, cw), cz = floordiv(bz, cw);
            int y;
            if (aligned) {
                /* On a cell corner the interpolation is just this column. */
                sampleNoiseColumn(tn, cx, cz, 0, ymax, one);
                y = generateColumn(NULL, one, one, one, one, 0, ymax, ch, 0, 0, interp, minY, 1);
            } else {
                const double *c[4];
                for (int k = 0; k < 4; k++) {
                    int ix = cx - lx0 + (k >> 1), iz = cz - lz0 + (k & 1);
                    size_t idx = (size_t) ix * lh + iz;
                    if (!done[idx]) {
                        sampleNoiseColumn(tn, cx + (k >> 1), cz + (k & 1), 0, ymax, cols + idx * yn);
                        done[idx] = 1;
                    }
                    c[k] = cols + idx * yn;
                }
                double px = (bx - cx * cw) / (double) cw;
                double pz = (bz - cz * cw) / (double) cw;
                /* c[0]=(0,0) c[1]=(0,1) c[2]=(1,0) c[3]=(1,1) in (x,z) */
                y = generateColumn(NULL, c[0], c[1], c[2], c[3], 0, ymax, ch, px, pz, interp, minY, 1);
            }
            out[j * w + i] = (int16_t) y;
        }
    }
    free(one);
    free(cols);
    free(done);
    free(tn);
    return 0;
}

/* Centres of the structure pieces of one type, for the spawner searches. */
#define SM_PIECES_MAX 1024

static int piece_centres(const Piece *p, int n, int type, int need_spider, int *out, int max)
{
    int k = 0;
    for (int i = 0; i < n && k < max; i++) {
        if (p[i].type != type) continue;
        if (need_spider && !((p[i].additionalData >> 1) & 1)) continue;
        out[2*k]   = (p[i].bb0.x + p[i].bb1.x) / 2;
        out[2*k+1] = (p[i].bb0.z + p[i].bb1.z) / 2;
        k++;
    }
    return k;
}

int sm_fortress_spawners(int mc, uint64_t seed, int block_x, int block_z, int *out, int max)
{
    Piece *p = malloc(sizeof(Piece) * SM_PIECES_MAX);
    if (!p) return 0;
    int n = getFortressPieces(p, SM_PIECES_MAX, mc, seed, block_x >> 4, block_z >> 4);
    int k = piece_centres(p, n, BRIDGE_SPAWNER, 0, out, max);
    free(p);
    return k;
}

int sm_stronghold_portal(int mc, uint64_t seed, int block_x, int block_z, int *x, int *z)
{
    Piece *p = malloc(sizeof(Piece) * SM_PIECES_MAX);
    if (!p) return 0;
    int n = getStrongholdPieces(p, SM_PIECES_MAX, mc, seed, block_x >> 4, block_z >> 4);
    int out[2];
    int k = piece_centres(p, n, SH_PORTAL_ROOM, 0, out, 1);
    free(p);
    if (k) { *x = out[0]; *z = out[1]; }
    return k;
}

int sm_mineshafts(int mc, uint64_t seed, int cx0, int cz0, int cx1, int cz1, int *out, int max)
{
    Pos *pos = malloc(sizeof(Pos) * (max > 0 ? max : 1));
    if (!pos) return 0;
    int n = getMineshafts(mc, seed, cx0, cz0, cx1, cz1, pos, max);
    if (n > max) n = max;
    for (int i = 0; i < n; i++) { out[2*i] = pos[i].x; out[2*i+1] = pos[i].z; }
    free(pos);
    return n;
}

int sm_mineshaft_spiders(int mc, uint64_t seed, int block_x, int block_z, int *out, int max)
{
    Piece *p = malloc(sizeof(Piece) * SM_PIECES_MAX);
    if (!p) return 0;
    int n = getMineshaftPieces(p, SM_PIECES_MAX, mc, seed, block_x >> 4, block_z >> 4);
    int k = piece_centres(p, n, MS_CORRIDOR, 1, out, max);
    free(p);
    return k;
}

int sm_end_city_ship(uint64_t seed, int block_x, int block_z, int *ship_x, int *ship_z)
{
    Piece *pieces = malloc(sizeof(Piece) * END_CITY_PIECES_MAX);
    if (!pieces) return 0;
    int n = getEndCityPieces(pieces, seed, block_x >> 4, block_z >> 4);
    int found = 0;
    for (int i = 0; i < n; i++) {
        if (pieces[i].type != END_SHIP) continue;
        *ship_x = (pieces[i].bb0.x + pieces[i].bb1.x) / 2;
        *ship_z = (pieces[i].bb0.z + pieces[i].bb1.z) / 2;
        found = 1;
        break;
    }
    free(pieces);
    return found;
}

int sm_strongholds(SmGen *s, int max, int *out_x, int *out_z)
{
    StrongholdIter sh;
    int n = 0;
    initFirstStronghold(&sh, s->g.mc, s->g.seed);
    while (n < max) {
        int more = nextStronghold(&sh, &s->g);
        out_x[n] = sh.pos.x;
        out_z[n] = sh.pos.z;
        n++;
        if (more <= 0) break;
    }
    return n;
}

void sm_spawn(const SmGen *s, int exact, int *out_x, int *out_z)
{
    Pos p = exact ? getSpawn(&s->g) : estimateSpawn(&s->g, NULL);
    *out_x = p.x;
    *out_z = p.z;
}

int sm_is_slime_chunk(uint64_t seed, int cx, int cz) { return isSlimeChunk(seed, cx, cz); }

void sm_biome_colors(unsigned char out[768])
{
    unsigned char c[256][3];
    initBiomeColors(c);
    memcpy(out, c, sizeof(c));
}

const char *sm_biome_name(int mc, int id) { return biome2str(mc, id); }
const char *sm_struct_name(int sm) { int t = to_cb(sm); return t < 0 ? NULL : struct2str(t); }
const char *sm_mc_name(int mc) { return mc2str(mc); }
int sm_str_to_mc(const char *s) { return str2mc(s); }
int sm_biome_exists(int mc, int id) { return biomeExists(mc, id); }
int sm_biome_dimension(int id) { return getDimension(id); }
int sm_mc_newest(void) { return MC_NEWEST; }
