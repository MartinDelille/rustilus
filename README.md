# Rustilus

Rustilus is a small sailing game written in Rust with [Bevy](https://bevyengine.org). It is a new version of Nautilus, a game made with Godot.

## Run the game

Install [Rust](https://rustup.rs). On Linux, also install the [Bevy system dependencies](https://github.com/bevyengine/bevy/blob/main/docs/linux_dependencies.md). Then run:

```sh
cargo run --release
```

## Controls

| Input                      | Action                                                                                        |
| -------------------------- | --------------------------------------------------------------------------------------------- |
| Left / Right               | Move the tiller. The bow turns to the opposite side.                                          |
| Up / Down                  | Ease the sheet, or pull it in                                                                 |
| Q / E                      | Turn the wind                                                                                 |
| Left mouse button and drag | Turn the camera. Drag up to look at the boat from under the water.                            |
| Mouse wheel                | Zoom                                                                                          |
| F                          | Free the camera, or bring it back to the boat                                                 |
| W / A / S / D              | Move the free camera in the direction of the view, also under water. Hold Shift to go faster. |
| F1                         | Show or hide the force arrows                                                                 |
| F3                         | Open or close the debug panel                                                                 |
| R                          | Put the boat back at its start                                                                |
| Escape                     | Quit the game (not on the web)                                                                |

On a touch screen, buttons replace the list of keys. They move the tiller and the sheet, turn the wind, and put the boat back at its start. Drag one finger to turn the camera, and pinch with two fingers to zoom. On a computer with a touch screen, the buttons appear at the first touch.

The sheet is the rope that limits how far the boom swings. Pull it in to sail toward the wind. Ease it to sail with the wind. The blue arrow above the mast shows the wind. The compass at the bottom of the screen shows the direction in which the camera looks.

## Debug panel

The debug panel helps to find what makes the game slow. Press F3 to open it. On the web, you can also add `?debug` to the address, for example on a phone. A Debug button then opens and closes the panel on a touch screen.

The first buttons change the direction and the speed of the wind, and the roughness of the sea. The sea has eight states, from calm to hurricane and tsunami, and the waves need a few seconds to change. High seas are exaggerated, like in a cartoon: the crests of a tsunami are about 45 meters high, and the boat can jump from them. The waves do not change while the simulation is off. The other buttons switch parts of the game off: the simulation, the islands, the water, the sky, the shadows, the sail cloth, the compass, the status text, the smooth edges and VSync. VSync makes the game wait for the screen, so switch it off to see the real frame rate. Browsers do not allow this.

The table shows the mean time of each part of a frame, in milliseconds. On the desktop, the rendering has its own thread, so its time is not part of the main thread. The second table shows each render pass. The time on the graphics card is only available with Vulkan and DirectX 12. On the web, the second table exists only with `?debug`.

## Saved state

The game saves the boat, the wind and the camera every five seconds and when it quits. The next start continues from there. On Linux, the state is in `~/.config/io.github.martindelille.rustilus/state.toml`. To start again from the beginning, delete this file while the game is closed. On the web, the state is in the local storage of the browser.

## Build for the web

Install the WebAssembly target and [trunk](https://trunkrs.dev), which builds the page. Then start a local server:

```sh
rustup target add wasm32-unknown-unknown
trunk serve --release
```

`make web` does the same on port 8021, and also accepts connections from the local network, for example from a phone. `make web-debug` builds faster, but the game is too slow for a phone.

`trunk build --release --public-url ./` writes the files to `dist/`.

## Compass texture

`src/textures/compass.png` comes from `compass.svg`. After you change the SVG file, export it again with [Inkscape](https://inkscape.org):

```sh
inkscape src/textures/compass.svg --export-type=png --export-filename=src/textures/compass.png --export-width=1024 --export-height=1024
```

## Tests

```sh
cargo test
```

`tests/sailing.rs` runs the full simulation without a window.

## Git hooks

One hook formats the Markdown files at each commit. Another hook refuses a commit message that names Claude as a co-author. A third hook refuses to push fixup commits to `main`. To install them, install [pre-commit](https://pre-commit.com), then run this command once:

```sh
pre-commit install
```

## Code layout

The simulation and the visuals are separate plugin groups in `src/lib.rs`.

| Path                          | Content                                                                       |
| ----------------------------- | ----------------------------------------------------------------------------- |
| `src/waves.rs`                | Wave formula, shared with the water shader                                    |
| `src/physics.rs`              | Physics engine setup and order of the simulation steps                        |
| `src/buoyancy.rs`             | Points of a body that the water pushes up                                     |
| `src/boat/`                   | Controls, forces, shapes and sail cloth of the boat                           |
| `src/boat/tuning.rs`          | All the numbers that decide how the boat sails                                |
| `src/buoy.rs`, `src/wind.rs`  | Anchored buoy, wind                                                           |
| `src/island.rs`               | Generated islands: positions, terrain, collider and model                     |
| `src/sea_bed.rs`              | Texture with the height of the ground around the boat, for the water shader   |
| `src/wake.rs`                 | Foam around the hull and behind the boat                                      |
| `src/ocean.rs`, `src/sky.rs`  | Water surface, sky and sun                                                    |
| `src/save.rs`                 | Saves the state of the game and restores it                                   |
| `src/camera.rs`, `src/hud.rs` | Orbit camera and free camera, text panel and force arrows                     |
| `src/quality.rs`              | Simpler graphics for phones, and a 3D resolution that follows the frame rate  |
| `src/debug/`                  | Debug panel: switches for parts of the game, and time of each part of a frame |
| `src/touch.rs`                | Buttons and camera gestures for touch screens                                 |
| `src/underwater.rs`           | The view under water: waving image, blue colors and rays of light             |
| `src/compass.rs`              | Ball compass                                                                  |
| `index.html`, `loading.js`    | Web page and its loading screen                                               |
| `src/shaders/`                | Water, sky and underwater shaders, stored inside the program                  |

## Deployment

The workflow in `.github/workflows/deploy.yml` publishes the `main` branch to GitHub Pages and to itch.io. A tag creates a GitHub release. The repository needs GitHub Pages with the source "GitHub Actions", and a `BUTLER_API_KEY` secret for the itch.io game `martindelille/rustilus`.
