use bevy::prelude::*;
use rustilus::{SimulationPlugins, VisualPlugins};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Rustilus".into(),
                resolution: (1600, 800).into(),
                // On the web, the game fills the page.
                fit_canvas_to_parent: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins((SimulationPlugins, VisualPlugins))
        .run();
}
