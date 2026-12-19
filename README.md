# SeedMap

A desktop seed map for Minecraft Java Edition, from Beta 1.7 to 26.4. It shows biomes and structures for any seed and can search for seeds that match a set of conditions.

It can also open a saved world or a server's world folder. SeedMap reads its seed and version, shows players, respawn points and last deaths, darkens chunks no one has explored, and draws the saved blocks from above on top of the generated map. Saves are only read, never written.

Rust does all the work: world generation (through [xpple's fork](https://github.com/xpple/cubiomes) of [cubiomes](https://github.com/Cubitect/cubiomes)), tile rendering and multi-threaded seed search. The UI is React running in Tauri 2.

## Layout

| Path | What it is |
| --- | --- |
| `crates/cubiomes-sys` | The cubiomes fork as a git submodule, compiled with `cc`. Also holds a small C shim (`shim/shim.c`) so Rust only handles opaque pointers. The shim maps SeedMap's own stable structure IDs to cubiomes' enum by name. |
| `crates/seedmap-core` | Safe API: generator, biomes, tile rendering, structures, slime chunks, spawn, seed search. Has no Tauri dependency. |
| `crates/seedmap-world` | Reads world saves: `level.dat` in the 26.x, 1.16–1.21 and older layouts, server folders (`server.properties`, Bukkit `world_nether`), region files (zlib, gzip, LZ4, external `.mcc`), chunk palettes from 1.13 on, players, and launcher folders to find local worlds. Builds explored and terrain tiles with per-region mip levels. |
| `crates/seedmap-cli` | `seedmap` binary for rendering PNGs, benchmarking tiles and listing structures. |
| `src-tauri` | Desktop app: `tile://` protocol (newest-first worker queue + LRU cache), commands, search jobs. |
| `src` | React + TypeScript + Tailwind + Leaflet frontend. |

## Requirements

- Rust (stable, MSVC toolchain on Windows) and the Visual Studio C++ build tools
- On Windows, LLVM's `clang-cl` (`winget install LLVM.LLVM`). The fork uses C99 variable-length arrays, which MSVC can't compile. `build.rs` finds clang-cl on `PATH`, in `C:\Program Files\LLVM`, or through `SEEDMAP_CLANG_CL`.
- Node 20+

## Getting started

```sh
git submodule update --init
npm install
npm run tauri dev
```

To build the installers (NSIS and MSI land in `target/release/bundle/`):

```sh
npm run tauri build
```

## Releases and updates

The app checks this repo's latest GitHub release a few seconds after it opens, and from About → Check for updates. When it finds a newer version, it offers to download it, install it and restart. It only installs downloads signed with the project's update key. You can turn off automatic checks in About.

To publish a release:

1. Write what changed in `RELEASE_NOTES.md`. The app shows this text under "What's new".
2. Run `npm run release -- 0.2.0`. This sets the version in `package.json`, `tauri.conf.json` and `Cargo.toml`, then commits and tags `v0.2.0`.
3. Run `git push --follow-tags`. The [release workflow](.github/workflows/release.yml) builds and signs the Windows installers and makes a draft release with `latest.json`.
4. Check the draft on GitHub and publish it. Installed copies only see the update once it's published.

The workflow needs the repository secret `TAURI_SIGNING_PRIVATE_KEY`, set to the private update key. The matching public key is in `tauri.conf.json`. Keep the private key out of the repo and back it up. Without it, you can't ship updates to installed copies; you'd have to change the public key and have everyone reinstall by hand. To sign a local build, set the same variable before `npm run tauri build`.

## Tests and tools

```sh
cargo test -p seedmap-core --release   # upstream reference hashes + fork spot checks for 26.x
cargo test -p seedmap-app

cargo run -p seedmap-cli --release -- render --seed 12345 --mc 1.21 --size 1024 --scale 4 --out map.png
cargo run -p seedmap-cli --release -- structs --seed 12345 --radius 2000
cargo run -p seedmap-cli --release -- bench --seed 12345
cargo run -p seedmap-cli --release -- worlds                       # saves found on this computer
cargo run -p seedmap-cli --release -- world --path "<world folder>"
cargo run -p seedmap-cli --release -- world-render --path "<world folder>" --zoom -1 --x 0 --z 0 --out world.png
```

## How it works

- **Tiles.** Leaflet uses `CRS.Simple`, with one map unit per block. At zoom `z`, a pixel covers `2^-z` blocks. Each tile is generated at the closest cubiomes scale (1, 4, 16, 64 or 256), and 1.18+ tiles are split into parallel row bands. Relief shading comes from a coarse 66×66 height lattice per tile.
- **Structures.** For each region in view, the backend computes the candidate position and then runs the biome viability check. Results are cached per region, so panning back over an area costs nothing. A structure type is hidden with a "Zoom in to show" hint when too many regions are in view.
- **Seed search.** Structure conditions are checked first using only the lower 48 bits of the seed. When that layout passes, random mode tries the 65,536 upper-bit variants with full biome checks, keeping at most 3 matches per layout. Searches run on their own thread pool, so the map stays responsive, and can be stopped at any time.

## Limits

- The newest supported version is whatever the vendored fork supports (currently 26.4). To pick up newer releases, run `git submodule update --remote`, then `cargo test`. Each version entry also covers the patch releases after it.
- Real terrain needs chunks saved in 1.13 or later. Older worlds still show their seed, players and explored area.
- Modded or datapack world generation can't be predicted. SeedMap warns when it finds it (non-vanilla generator settings, worldgen datapacks, modded biomes near spawn), and Real terrain still shows what's saved.
- On a server you don't run, you need the seed (`/seed`) and the world folder; SeedMap can't read a world over the network.
- Some structures can fail on terrain that cubiomes doesn't model, so a few markers may not exist in game. Spawn is an estimate.

## License

MIT. cubiomes is © 2020 Cubitect, and the fork bundles ScriptLine's loot library and cJSON, all under the MIT License.
