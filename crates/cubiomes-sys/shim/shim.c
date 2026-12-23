#include "shim.h"

#include <stdlib.h>
#include <string.h>

#include "generator.h"
#include "finders.h"
#include "util.h"
#include "biomes.h"
#include "features/end_city.h"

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
