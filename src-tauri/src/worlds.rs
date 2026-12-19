//! Saved worlds opened in the app, shared by commands and the tile protocol.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

use seedmap_world::LoadedWorld;

#[derive(Default)]
pub struct Worlds {
    open: RwLock<HashMap<u32, Arc<LoadedWorld>>>,
    next: AtomicU32,
}

impl Worlds {
    /// Open a world and make it the only one loaded (the map shows one at a time).
    pub fn open(&self, path: &Path) -> seedmap_world::Result<(u32, Arc<LoadedWorld>)> {
        let world = Arc::new(LoadedWorld::open(path)?);
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        {
            let mut open = self.open.write().unwrap();
            open.clear();
            open.insert(id, world.clone());
        }
        // Read chunk statuses in the background so the explored layer is quick.
        let w = world.clone();
        std::thread::Builder::new()
            .name("world-warm".into())
            .spawn(move || w.warm_explored())
            .ok();
        Ok((id, world))
    }

    pub fn get(&self, id: u32) -> Option<Arc<LoadedWorld>> {
        self.open.read().unwrap().get(&id).cloned()
    }

    pub fn close(&self, id: u32) {
        self.open.write().unwrap().remove(&id);
    }
}
