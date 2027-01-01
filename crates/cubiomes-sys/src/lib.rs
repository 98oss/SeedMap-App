//! Raw FFI declarations for the SeedMap C shim over cubiomes.
//! See `shim/shim.h` for documentation. Use `seedmap-core` for a safe API.
#![allow(non_camel_case_types)]

use std::os::raw::{c_char, c_float, c_int, c_uchar};

#[repr(C)]
pub struct SmGen {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct SmStructConfig {
    pub salt: i32,
    pub region_size: i32,
    pub chunk_range: i32,
    pub struct_type: i32,
    pub dim: i32,
    pub rarity: f32,
}

pub const DIM_NETHER: c_int = -1;
pub const DIM_OVERWORLD: c_int = 0;
pub const DIM_END: c_int = 1;
pub const LARGE_BIOMES: u32 = 0x1;

extern "C" {
    pub fn sm_gen_new(mc: c_int, flags: u32) -> *mut SmGen;
    pub fn sm_gen_free(g: *mut SmGen);
    pub fn sm_gen_apply_seed(g: *mut SmGen, dim: c_int, seed: u64);
    pub fn sm_gen_mc(g: *const SmGen) -> c_int;
    pub fn sm_gen_dim(g: *const SmGen) -> c_int;
    pub fn sm_gen_seed(g: *const SmGen) -> u64;

    pub fn sm_gen_min_cache_size(g: *const SmGen, scale: c_int, w: c_int, h: c_int) -> usize;
    pub fn sm_gen_biomes(
        g: *const SmGen,
        scale: c_int,
        x: c_int,
        z: c_int,
        w: c_int,
        h: c_int,
        y: c_int,
        out: *mut c_int,
    ) -> c_int;
    pub fn sm_get_biome_at(g: *const SmGen, scale: c_int, x: c_int, y: c_int, z: c_int) -> c_int;
    pub fn sm_gen_heights(
        g: *const SmGen,
        x: c_int,
        z: c_int,
        w: c_int,
        h: c_int,
        out_y: *mut c_float,
    ) -> c_int;

    pub fn sm_struct_config(stype: c_int, mc: c_int, out: *mut SmStructConfig) -> c_int;
    pub fn sm_struct_pos(
        stype: c_int,
        mc: c_int,
        seed: u64,
        reg_x: c_int,
        reg_z: c_int,
        out_x: *mut c_int,
        out_z: *mut c_int,
    ) -> c_int;
    pub fn sm_struct_viable(stype: c_int, g: *mut SmGen, block_x: c_int, block_z: c_int) -> c_int;

    pub fn sm_end_city_ship(seed: u64, block_x: c_int, block_z: c_int, ship_x: *mut c_int, ship_z: *mut c_int) -> c_int;
    /// 20 gateways × [inner x, inner z, outer x, outer z, outer ground y, built island].
    pub fn sm_terrain_heights(
        mc: c_int, flags: u32, dim: c_int, seed: u64, x0: c_int, z0: c_int, w: c_int, h: c_int, step: c_int, out: *mut i16,
    ) -> c_int;
    pub fn sm_fortress_spawners(mc: c_int, seed: u64, block_x: c_int, block_z: c_int, out: *mut c_int, max: c_int) -> c_int;
    pub fn sm_mineshafts(mc: c_int, seed: u64, cx0: c_int, cz0: c_int, cx1: c_int, cz1: c_int, out: *mut c_int, max: c_int) -> c_int;
    pub fn sm_mineshaft_spiders(mc: c_int, seed: u64, block_x: c_int, block_z: c_int, out: *mut c_int, max: c_int) -> c_int;
    pub fn sm_stronghold_portal(mc: c_int, seed: u64, block_x: c_int, block_z: c_int, x: *mut c_int, z: *mut c_int) -> c_int;
    pub fn sm_end_gateways(mc: c_int, seed: u64, out: *mut c_int) -> c_int;

    pub fn sm_strongholds(g: *mut SmGen, max: c_int, out_x: *mut c_int, out_z: *mut c_int) -> c_int;
    pub fn sm_spawn(g: *const SmGen, exact: c_int, out_x: *mut c_int, out_z: *mut c_int);
    pub fn sm_is_slime_chunk(seed: u64, chunk_x: c_int, chunk_z: c_int) -> c_int;

    pub fn sm_biome_colors(out: *mut c_uchar);
    pub fn sm_biome_name(mc: c_int, id: c_int) -> *const c_char;
    pub fn sm_struct_name(stype: c_int) -> *const c_char;
    pub fn sm_mc_name(mc: c_int) -> *const c_char;
    pub fn sm_str_to_mc(s: *const c_char) -> c_int;
    pub fn sm_biome_exists(mc: c_int, id: c_int) -> c_int;
    pub fn sm_biome_dimension(id: c_int) -> c_int;
    pub fn sm_mc_newest() -> c_int;
}
