use std::time::Duration;

use bevy::prelude::*;
use rustilus::{SimulationPlugins, VisualPlugins, save::SavePlugin};

/// After a slow frame, the simulation catches up by at most this time. More
/// steps would make the next frame slow too.
const LONGEST_CATCH_UP: Duration = Duration::from_millis(100);

fn main() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Rustilus".into(),
            resolution: (1600, 800).into(),
            // On the web, the game fills the page.
            fit_canvas_to_parent: true,
            ..default()
        }),
        ..default()
    }))
    .add_plugins((SimulationPlugins, VisualPlugins, SavePlugin))
    .insert_resource(Time::<Virtual>::from_max_delta(LONGEST_CATCH_UP));
    // A web page cannot close itself.
    if !cfg!(target_arch = "wasm32") {
        app.add_systems(Update, quit);
    }
    #[cfg(target_arch = "wasm32")]
    app.add_systems(Update, hide_loading_screen);
    app.run();
}

fn quit(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

/// Removes the loading screen of `index.html` when the game is visible. The
/// first images are slow and incomplete, because the browser compiles the
/// shaders.
#[cfg(target_arch = "wasm32")]
fn hide_loading_screen(mut frames: Local<u32>) {
    const HIDDEN_FRAMES: u32 = 10;

    *frames = frames.saturating_add(1);
    if *frames == HIDDEN_FRAMES
        && let Some(document) = web_sys::window().and_then(|window| window.document())
        && let Some(screen) = document.get_element_by_id("loading")
    {
        screen.remove();
    }
}
