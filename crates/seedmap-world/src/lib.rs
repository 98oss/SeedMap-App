//! Reading Minecraft Java Edition world saves for SeedMap: the seed and
//! version to generate with, where players are, which chunks have been
//! explored, and what the saved terrain looks like from above.

pub mod blocks;
pub mod chunk;
pub mod level;
pub mod region;
pub mod world;

pub use level::{find_local_worlds, DimInfo, LocalWorld, Place, PlayerInfo, WorldInfo};
pub use world::LoadedWorld;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    NotAWorld(String),
    #[error("{0}")]
    Corrupt(String),
}

pub type Result<T> = std::result::Result<T, Error>;
