# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Rustilus is a small sailing game in Rust with Bevy 0.20 (rendering, ECS) and Avian 0.8 (physics). It runs on the desktop and on the web. `README.md` holds the controls, the file table, and the command that exports the compass texture.

## Commands

```sh
cargo run --release                     # play the game
cargo test                              # unit tests and headless simulation tests
cargo test --lib foil                   # unit tests whose path contains "foil"
cargo test --test sailing the_rudder    # one simulation test
trunk serve --release                   # web build, needs the wasm32-unknown-unknown target
```

CI runs these static checks on each pull request:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
pre-commit run --all-files
```

## Commits

- Commit after each modification, without waiting for the user to ask. Run the static checks first. Push only when the user asks.
- If a change corrects or adjusts a commit that is not on `origin/main` yet, commit it with `git commit --fixup=<commit>`. If the message of that commit is then wrong, write the title `amend! <old title>` instead, then an empty line, then the complete new message. Use a normal commit only for a new subject.
- Before you push to `main`, squash the fixup commits with `GIT_SEQUENCE_EDITOR=true git rebase -i --autosquash origin/main`. A pre-push hook (`.pre-commit-config.yaml`) refuses them on `main`. If the hook is not installed, run `pre-commit install`.
- Put unrelated changes in separate commits, and do not include changes that the user made for another purpose.
- Start the title with an imperative verb and a capital letter, without a prefix such as `feat:` and without a final period. Keep it near 50 characters.
- After an empty line, write one or two short paragraphs, wrapped at 72 characters. Say what changes for the player or the developer, and why. Do not list the files or repeat the diff.
- Use plain English, simple tenses and no bullet lists.
- Do not add a `Co-Authored-By: Claude` line. A commit-msg hook refuses it.
- Do not use the word "wip". If a commit message since `main` contains it, the CI web build fails.

## Architecture

`src/lib.rs` splits the game into two plugin groups. `SimulationPlugins` decides how the world moves. `VisualPlugins` only shows it. `SavePlugin` (`src/save.rs`) is only in `main.rs`, so tests do not read or write the saved state of the user. `tests/sailing.rs` runs `SimulationPlugins` alone with `MinimalPlugins`, so simulation code must work without a window, a renderer, or keyboard input. If the `ButtonInput<KeyCode>` resource does not exist, the systems that read the keyboard do not run.

Simulation plugins spawn bodies without meshes. Visual plugins add the models with observers such as `On<Add<Boat>>`. The sail cloth in `src/boat/sail.rs` is visual only: the force of the sail comes from the `Foil` model, not from the cloth.

### Simulation step

The simulation runs in `FixedUpdate` at 60 steps per second, in the order of `SimulationSet` (`src/physics.rs`): `Controls`, `Forces`, `Effects`. Avian then moves the bodies in `FixedPostUpdate`.

`dynamics::sail_boat` converts the motion to the boat frame. `compute_forces` is a pure function that returns the forces of the sail, keel, rudder and hull. The result stays in the `BoatForces` component, which the sail cloth and the HUD read. The sail, keel and rudder all use `Foil::force`. The boom is not a physics body: `Boom` integrates its own angle, and the sheet limits it.

`BoatTuning` (`src/boat/tuning.rs`) holds the numbers that decide how the boat sails. The visual models also take their dimensions from it.

### Frames and directions

- Boat frame: +X is the bow, +Y is up, +Z is starboard.
- World: north is -Z, east is +X.
- `Wind::angle` 0 blows toward +Z. The angle gives the direction in which the wind blows, not its origin.
- A positive rudder angle turns the bow to starboard. This is a negative rotation around +Y.

### Graphics quality

`src/quality.rs` chooses `GraphicsQuality::Low` when a finger is the main pointer. The water grid, the shadows and the edge smoothing are then simpler. The 3D camera draws into an image instead of the window, and a `Camera2d` shows this image behind the interface. The size of the image follows the frame rate.

### Debug panel

`src/debug/mod.rs` has the panel that F3 opens. To switch a new part of the game off, add a variant to `Switch`. If the part is an entity, put this component on it, and the panel hides it. The systems of the sail cloth and of the status text do no work while their entity is hidden. `src/debug/timing.rs` measures the schedules with a small schedule before and after each one.

### Code that must stay in sync

- `src/waves.rs` and `src/shaders/waves.wesl` contain the same wave formula, so that the boat floats on the visible surface. `ocean.rs` sends the waves of the `Sea` resource to the shaders of the water and the islands. The length of `WAVES` (10) is also written as `WAVE_COUNT` in `waves.wesl`.
- The search in `Sea::rest_position` needs the sum of the wave steepness values to stay below 1 in each `SeaState::steepness`. The sea state changes only the steepness, because another wavelength would move all the crests far from the origin.
- The layouts of `SkyColors`, `WaveSettings`, `WaterSettings` and `WakeSettings` in Rust must match the structs in `sky_color.wesl`, `waves.wesl` and `water.wesl`. `UnderwaterView` must match the struct in `underwater.wesl`. `POINTS` in `wake.rs` has the same value as `WAKE_POINTS` in `water.wesl`.
- `hull_foam` in `water.wesl` uses the same outline as `hull_mesh` in `src/boat/model.rs`.
- `ocean::haze` gives the color and the distances of the haze to the water shader and to the `DistanceFog` of the camera, and its color to the sky under water. The `Underwater` resource (`camera.rs`) selects the haze of the air or of the water. The haze of the air must end before `island::LOAD_DISTANCE`, or islands appear suddenly.
- The waves become smaller in shallow water. `waves.rs` takes the exact ground from `island::Ground`, and the shaders take it from the texture of `sea_bed.rs`. `SEA_BED` has the same value in `island.rs` and `waves.wesl`, and `SHORE_WAVES` and `MAX_SPEED` have the same values in `waves.rs` and `waves.wesl`. `Profile` in `waves.rs` makes the crests of high seas higher, and `waves.wesl` repeats its formula. `LONG_WAVE` has the same value in `ocean.rs` and `waves.wesl`.
- `Island::height`, `Island::triangles` and the Avian heightfield split each terrain cell along the same diagonal. The outer index of `heights` is X.
- `ocean::update_waves` gives the water a time that is one step late, because Avian interpolates the visible bodies between their two last steps.

### Assets

There is no `assets/` directory. `embedded_asset!` stores shaders and textures inside the program, and the code loads them with `embedded://rustilus/...` paths. The shared shader modules `sky_color.wesl` and `waves.wesl` use `load_shader_library!`. Noise textures are generated at startup (`src/noise.rs`).

`Cargo.toml` disables the default features of Bevy and Avian. If a Bevy or Avian API is missing, look at the feature list first.
