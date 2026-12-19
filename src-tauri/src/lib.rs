mod commands;
mod tiles;

use commands::AppState;
use tiles::TileService;

pub fn run() {
    let tiles = TileService::new();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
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
            commands::get_spawn,
            commands::export_png,
            commands::start_search,
            commands::cancel_search,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SeedMap");
}
