# Nanite Factory game map

This Bevy 0.20.1 viewer displays the published world and character sheets. Camera and selection controls are local to the viewer.

## Run

In the engine directory run `cargo run` with the default features. In this directory run `cargo run`. The viewer retries while it waits for the engine on `ws://127.0.0.1:8080/v1`. To use another host, pass the address with `cargo run -- ws://host:8080/v1`.

For a standalone example, run `cargo run -- --demo`. This loads the local map and a static sample in `example/farm.json`. The engine supplies the map and all game art in live mode.

## Inspect the world

- Click a sprite to inspect it. Click again to cycle through stacked characters.
- Click a portrait or press Tab to select and follow a character. The roster also includes dead characters.
- Drag a box around a group to inspect its members with Tab. Mint portrait borders mark the group and gold marks the active member. Click a portrait or clear selection to leave the group.
- Hold WASD or drag with the middle mouse button to pan. The camera center can reach the map edge, leaving half the view beyond it. Use the wheel to zoom.
- Panning stops tracking and keeps the character selected. Press F or click Follow to toggle tracking.
- A gold count beside a skill shows how many ticks remain until the next unlocked action is ready.
- Hover over an inventory slot to see its item name and exact count. A blue watering can is full.
- Hover over planted soil to see the crop, growth stage and public or private scope. The selected character determines which player's private plots appear.
- Press Esc, click empty terrain or use the close button to clear selection.

In a fresh embedded engine game, workers 4 and 5 farm while workers 0 and 2 gather stone and wood for the sword. Inspect character 0 for the finished sword and delivered crops.

## Feed

The engine sends binary rkyv `MapEvent` messages with configuration and assets. A bare host and port select `/v1`, where each subsequent text frame is a complete JSON `snapshot::Snapshot`. Missing IDs leave the scene. Empty inventory slots are explicit nulls. The server can skip intermediate snapshots for slow readers.

The engine's root endpoint still serves the binary timeline. Movement-only replays have no character stats. Browser embeds can also use `start_from_configuration` followed by `submit_timeline_frame` for this format. Use `cargo check --no-default-features` to build only the wire types without Bevy.

## Web

Use the wasm-bindgen CLI version matching the lockfile. From this directory run

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --locked --target wasm32-unknown-unknown --lib
wasm-bindgen --target web --out-dir out target/wasm32-unknown-unknown/debug/nanite_factory_game_map.wasm
```

Serve this directory over HTTP and open `test.html` with the engine running. Pass a WebSocket address in the `server` query parameter to override the default. HTTPS pages require a secure WebSocket.

## Tests

`cargo test` covers selection, replay, decoding and map geometry. The offscreen rendering test needs a graphics adapter or software Vulkan and writes a screenshot under `target/`.

```sh
cargo test --lib render_map_and_character_sheet -- --ignored
NANITE_TEST_COMPACT=1 cargo test --lib render_map_and_character_sheet -- --ignored
```

The bundled Noto Sans fonts are distributed under the SIL Open Font License in `fonts/LICENSE.txt`.
