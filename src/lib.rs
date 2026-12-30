//! Rustilus, a small sailing game.
//!
//! The simulation and the visuals are separate plugin groups, so that tests
//! can run the simulation without a window.

pub mod physics;
pub mod waves;

use bevy::{app::PluginGroupBuilder, prelude::*};

/// Everything that decides how the world moves.
pub struct SimulationPlugins;

impl PluginGroup for SimulationPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(physics::PhysicsPlugin)
    }
}

/// Everything that only shows the world.
pub struct VisualPlugins;

impl PluginGroup for VisualPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
    }
}
