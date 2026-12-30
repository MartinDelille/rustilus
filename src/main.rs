use bevy::prelude::*;
use rustilus::{SimulationPlugins, VisualPlugins, save::SavePlugin};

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
    .add_plugins((SimulationPlugins, VisualPlugins, SavePlugin));
    // A web page cannot close itself.
    if !cfg!(target_arch = "wasm32") {
        app.add_systems(Update, quit);
    }
    app.run();
}

fn quit(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}
