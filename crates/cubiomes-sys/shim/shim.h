/* Thin, layout-stable C API over cubiomes for Rust FFI.
 * Rust only sees opaque pointers and plain scalar types. */
#ifndef SEEDMAP_SHIM_H
#define SEEDMAP_SHIM_H

#include <stdint.h>
#include <stddef.h>

typedef struct SmGen SmGen;

/* SeedMap's own, stable structure ids. The shim translates them to cubiomes'
 * enum by name, so upstream renumbering can never silently break markers. */
enum SmStruct {
    SM_DESERT_PYRAMID = 1, SM_JUNGLE_TEMPLE = 2, SM_SWAMP_HUT = 3, SM_IGLOO = 4,
    SM_VILLAGE = 5, SM_OCEAN_RUIN = 6, SM_SHIPWRECK = 7, SM_MONUMENT = 8,
    SM_MANSION = 9, SM_OUTPOST = 10, SM_RUINED_PORTAL = 11, SM_RUINED_PORTAL_N = 12,
    SM_ANCIENT_CITY = 13, SM_TREASURE = 14, SM_FORTRESS = 18, SM_BASTION = 19,
    SM_END_CITY = 20, SM_TRAIL_RUINS = 23, SM_TRIAL_CHAMBERS = 24, SM_ABANDONED_CAMP = 25, SM_END_GATEWAY = 26,
};

typedef struct SmStructConfig {
    int32_t salt;
    int32_t region_size;
    int32_t chunk_range;
    int32_t struct_type;
    int32_t dim;
    float rarity;
} SmStructConfig;

SmGen *sm_gen_new(int mc, uint32_t flags);
void sm_gen_free(SmGen *g);
void sm_gen_apply_seed(SmGen *g, int dim, uint64_t seed);
int sm_gen_mc(const SmGen *g);
int sm_gen_dim(const SmGen *g);
uint64_t sm_gen_seed(const SmGen *g);

/* Buffer length (ints) that genBiomes needs for a 2D area at the given scale. */
size_t sm_gen_min_cache_size(const SmGen *g, int scale, int w, int h);
/* Writes w*h biome ids (row-major, z rows) into the first w*h entries of out.
 * out must hold at least sm_gen_min_cache_size(...) ints. Returns 0 on success. */
int sm_gen_biomes(const SmGen *g, int scale, int x, int z, int w, int h, int y, int *out);
int sm_get_biome_at(const SmGen *g, int scale, int x, int y, int z);
/* Approximate surface height at 1:4 scale (overworld 1.18+, End). Returns 0 on success. */
int sm_gen_heights(const SmGen *g, int x, int z, int w, int h, float *out_y);

int sm_struct_config(int stype, int mc, SmStructConfig *out);
int sm_struct_pos(int stype, int mc, uint64_t seed, int reg_x, int reg_z, int *out_x, int *out_z);
/* Full viability check (biome + terrain heuristics). g must have the right dim/seed applied. */
int sm_struct_viable(int stype, SmGen *g, int block_x, int block_z);

/* Whether the End City at block (x, z), as given by sm_struct_pos, has an End Ship.
 * On 1 writes the ship's centre (where the elytra hangs). The layout depends only
 * on the seed and chunk, not the version. */
int sm_end_city_ship(uint64_t seed, int block_x, int block_z, int *ship_x, int *ship_z);

/* The 20 gateways around the End's main island, in the order they open (one
 * per dragon kill), each with the outer gateway it leads to. out holds 20 * 6
 * ints, six per gateway: inner x, inner z, outer x, outer z, ground y under
 * the outer gateway, and 1 if the game has to build an island there because
 * no land was found. The outer values are 0, 0, -1, 0 before 1.13, where
 * cubiomes can't place them. Returns 20, or 0 before 1.9 (no gateways). */
int sm_end_gateways(int mc, uint64_t seed, int *out);

/* Ground height (Y of the first air block above the ground, water not
 * modelled) at blocks (x0 + i*step, z0 + j*step) for i < w, j < h, into
 * out[j*w + i]. Overworld (all noise versions) and End; the Nether has a
 * roof, so it returns 1. Returns 0 on success. Fast when x0, z0 and step are
 * multiples of the noise cell (4 blocks, 8 in the End). */
int sm_terrain_heights(int mc, uint32_t flags, int dim, uint64_t seed,
                       int x0, int z0, int w, int h, int step, int16_t *out);

/* Spawner searches. Each writes up to `max` (x, z) block pairs into out and
 * returns how many. Positions are piece centres, within a few blocks of the
 * spawner; Y isn't given because cubiomes skips the game's height shift.
 *   fortress: blaze spawners of the fortress starting at block (x, z)
 *   mineshafts: mineshaft starts in a chunk rectangle (inclusive)
 *   mineshaft_spiders: cave spider corridors of the mineshaft at block (x, z) */
int sm_fortress_spawners(int mc, uint64_t seed, int block_x, int block_z, int *out, int max);
int sm_mineshafts(int mc, uint64_t seed, int cx0, int cz0, int cx1, int cz1, int *out, int max);
int sm_mineshaft_spiders(int mc, uint64_t seed, int block_x, int block_z, int *out, int max);
/* The portal room (silverfish spawner) of the stronghold at block (x, z). */
int sm_stronghold_portal(int mc, uint64_t seed, int block_x, int block_z, int *x, int *z);

/* Overworld generator required. Writes up to max positions; returns count written. */
int sm_strongholds(SmGen *g, int max, int *out_x, int *out_z);
/* Overworld generator required. exact=1 uses the slow accurate search. */
void sm_spawn(const SmGen *g, int exact, int *out_x, int *out_z);
int sm_is_slime_chunk(uint64_t seed, int chunk_x, int chunk_z);

void sm_biome_colors(unsigned char out[768]);
const char *sm_biome_name(int mc, int id);
const char *sm_struct_name(int stype);
const char *sm_mc_name(int mc);
int sm_str_to_mc(const char *s);
int sm_biome_exists(int mc, int id);
int sm_biome_dimension(int id);
int sm_mc_newest(void);
/* All structure functions take SmStruct ids. */

#endif
