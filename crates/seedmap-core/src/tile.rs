//! Map tile geometry. The frontend uses Leaflet `CRS.Simple` where one map
//! unit is one block; at zoom `z` a screen pixel covers `2^-z` blocks.
//! Tiles are 256×256 px and tile (tx, ty) starts at block
//! (tx·256·bpp, ty·256·bpp), with ty growing southwards (+Z).

pub const TILE_PX: i32 = 256;
/// Lowest zoom we render natively: 256 blocks per pixel (65 536 blocks per tile).
pub const MIN_ZOOM: i32 = -8;
/// Highest native zoom (1 block per pixel); Leaflet upscales beyond this.
pub const MAX_NATIVE_ZOOM: i32 = 0;

const SCALES: [i32; 5] = [1, 4, 16, 64, 256];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePlan {
    /// cubiomes horizontal scale used to generate this tile.
    pub scale: i32,
    /// Blocks per pixel.
    pub bpp: i32,
    /// Screen pixels per generated cell (1 or 2).
    pub px_per_cell: i32,
    /// Number of cells across the tile.
    pub cells: i32,
    /// North-west corner in block coordinates.
    pub block_x: i32,
    pub block_z: i32,
}

impl TilePlan {
    pub fn new(zoom: i32, tx: i32, ty: i32) -> Option<TilePlan> {
        if !(MIN_ZOOM..=MAX_NATIVE_ZOOM).contains(&zoom) {
            return None;
        }
        let bpp = 1i32 << (-zoom);
        // Smallest generation scale that is at least as coarse as a pixel;
        // when it is coarser, each cell is drawn as a 2×2 pixel block.
        let scale = *SCALES.iter().find(|&&s| s >= bpp)?;
        let px_per_cell = scale / bpp;
        let span = TILE_PX as i64 * bpp as i64;
        let bx = tx as i64 * span;
        let bz = ty as i64 * span;
        // Keep within the world border-ish range cubiomes handles safely.
        const LIMIT: i64 = 30_000_000 + 65_536;
        if bx.abs() > LIMIT || bz.abs() > LIMIT {
            return None;
        }
        Some(TilePlan {
            scale,
            bpp,
            px_per_cell,
            cells: TILE_PX / px_per_cell,
            block_x: bx as i32,
            block_z: bz as i32,
        })
    }

    /// Top-left in the generation scale's coordinates.
    pub fn scaled_origin(&self) -> (i32, i32) {
        (self.block_x.div_euclid(self.scale), self.block_z.div_euclid(self.scale))
    }

    pub fn span_blocks(&self) -> i32 {
        TILE_PX * self.bpp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans() {
        let p = TilePlan::new(0, 0, 0).unwrap();
        assert_eq!((p.scale, p.px_per_cell, p.cells), (1, 1, 256));
        let p = TilePlan::new(-1, -1, 2).unwrap();
        assert_eq!((p.scale, p.px_per_cell, p.cells, p.block_x, p.block_z), (4, 2, 128, -512, 1024));
        assert_eq!(p.scaled_origin(), (-128, 256));
        let p = TilePlan::new(-8, 0, 0).unwrap();
        assert_eq!((p.scale, p.px_per_cell, p.cells), (256, 1, 256));
        assert!(TilePlan::new(1, 0, 0).is_none());
        assert!(TilePlan::new(-9, 0, 0).is_none());
    }
}
