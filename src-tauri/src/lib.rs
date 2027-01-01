mod commands;
mod tiles;
mod worlds;

use std::sync::Arc;

use commands::AppState;
use tiles::TileService;
use worlds::Worlds;

pub fn run() {
    let worlds = Arc::new(Worlds::default());
    let tiles = TileService::new(worlds.clone());
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new(worlds))
        .register_asynchronous_uri_scheme_protocol("tile", move |_ctx, request, responder| {
            tiles.handle(request, responder);
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_versions,
            commands::get_biomes,
            commands::get_structure_types,
            commands::parse_seed_text,
            commands::random_seed,
            commands::biome_at,
            commands::get_structures,
            commands::get_strongholds,
            commands::get_end_gateways,
            commands::find_nearby,
            commands::terrain_3d,
            commands::cancel_nearby,
            commands::get_spawn,
            commands::export_png,
            commands::start_search,
            commands::cancel_search,
            commands::find_local_worlds,
            commands::open_world,
            commands::close_world,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SeedMap");
}
