//! Safe, Tauri-free core for SeedMap: world generation via cubiomes, tile
//! rendering, structure finding, slime chunks and seed search.

pub mod biomes;
pub mod generator;
pub mod nearby;
pub mod render;
pub mod search;
pub mod seed;
pub mod slime;
pub mod spawn;
pub mod structures;
pub mod terrain;
pub mod tile;
pub mod version;

pub use generator::{with_generator, Dimension, GenKey, Generator};
pub use seed::parse_seed;
pub use structures::StructureKind;
pub use version::McVersion;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unknown Minecraft version: {0}")]
    UnknownVersion(String),
    #[error("biome generation failed (code {0})")]
    GenerationFailed(i32),
    #[error("failed to allocate generator")]
    Alloc,
    #[error("{0} is not available in this version/dimension")]
    Unsupported(String),
    #[error("png encoding failed: {0}")]
    Png(String),
}

pub type Result<T> = std::result::Result<T, Error>;
