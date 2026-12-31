# Rustilus

Rustilus is a small sailing game written in Rust with [Bevy](https://bevyengine.org). It is a new version of Nautilus, a game made with Godot.

## Run the game

Install [Rust](https://rustup.rs). On Linux, also install the [Bevy system dependencies](https://github.com/bevyengine/bevy/blob/main/docs/linux_dependencies.md). Then run:

```sh
cargo run --release
```

## Controls

| Input | Action |
|---|---|
| Left / Right | Move the tiller. The bow turns to the opposite side. |
| Up / Down | Ease the sheet, or pull it in |
| Q / E | Turn the wind |
| Left mouse button and drag | Turn the camera |
| Mouse wheel | Zoom |
| F | Free the camera, or bring it back to the boat |
| W / A / S / D | Move the free camera in the direction of the view. Hold Shift to go faster. |
| F1 | Show or hide the force arrows |
| R | Put the boat back at its start |
| Escape | Quit the game (not on the web) |

On a touch screen, buttons replace the list of keys. They move the tiller and the sheet, turn the wind, and put the boat back at its start. Drag one finger to turn the camera, and pinch with two fingers to zoom. On a computer with a touch screen, the buttons appear at the first touch.

The sheet is the rope that limits how far the boom swings. Pull it in to sail toward the wind. Ease it to sail with the wind. The blue arrow above the mast shows the wind. The compass at the bottom of the screen shows the direction in which the camera looks.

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

## Code layout

The simulation and the visuals are separate plugin groups in `src/lib.rs`.

| Path | Content |
|---|---|
| `src/waves.rs` | Wave formula, shared with the water shader |
| `src/physics.rs` | Physics engine setup and order of the simulation steps |
| `src/buoyancy.rs` | Points of a body that the water pushes up |
| `src/boat/` | Controls, forces, shapes and sail cloth of the boat |
| `src/boat/tuning.rs` | All the numbers that decide how the boat sails |
| `src/buoy.rs`, `src/wind.rs` | Anchored buoy, wind |
| `src/island.rs` | Generated islands: positions, terrain, collider and model |
| `src/sea_bed.rs` | Texture with the height of the ground around the boat, for the water shader |
| `src/wake.rs` | Foam around the hull and behind the boat |
| `src/ocean.rs`, `src/sky.rs` | Water surface, sky and sun |
| `src/save.rs` | Saves the state of the game and restores it |
| `src/camera.rs`, `src/hud.rs` | Orbit camera and free camera, text panel and force arrows |
| `src/quality.rs` | Simpler graphics for phones, and a 3D resolution that follows the frame rate |
| `src/touch.rs` | Buttons and camera gestures for touch screens |
| `src/compass.rs` | Ball compass |
| `index.html`, `loading.js` | Web page and its loading screen |
| `src/shaders/` | Water and sky shaders, stored inside the program |

## Deployment

The workflow in `.github/workflows/deploy.yml` publishes the `main` branch to GitHub Pages and to itch.io. A tag creates a GitHub release. The repository needs GitHub Pages with the source "GitHub Actions", and a `BUTLER_API_KEY` secret for the itch.io game `martindelille/rustilus`.
