//! Rustilus, a small sailing game.
//!
//! The simulation and the visuals are separate plugin groups, so that tests
//! can run the simulation without a window.

pub mod boat;
pub mod buoy;
pub mod buoyancy;
pub mod camera;
pub mod compass;
pub mod debug;
pub mod hud;
pub mod island;
pub mod noise;
pub mod ocean;
pub mod physics;
pub mod quality;
pub mod save;
pub mod sea_bed;
pub mod sky;
pub mod touch;
pub mod underwater;
pub mod wake;
pub mod waves;
pub mod wind;

use bevy::{app::PluginGroupBuilder, prelude::*};

/// Everything that decides how the world moves.
pub struct SimulationPlugins;

impl PluginGroup for SimulationPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(physics::PhysicsPlugin)
            .add(wind::WindPlugin)
            .add(waves::WavesPlugin)
            .add(buoyancy::BuoyancyPlugin)
            .add(buoy::BuoyPlugin)
            .add(island::IslandPlugin)
            .add(boat::BoatPlugin)
    }
}

/// Everything that only shows the world.
pub struct VisualPlugins;

impl PluginGroup for VisualPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            // The other plugins need to know the quality.
            .add(quality::QualityPlugin)
            .add(sky::SkyPlugin)
            .add(sea_bed::SeaBedPlugin)
            .add(wake::WakePlugin)
            .add(ocean::OceanPlugin)
            .add(camera::OrbitCameraPlugin)
            .add(underwater::UnderwaterPlugin)
            .add(compass::CompassPlugin)
            .add(buoy::BuoyModelPlugin)
            .add(island::IslandModelPlugin)
            .add(boat::model::BoatModelPlugin)
            .add(boat::sail::SailPlugin)
            .add(hud::HudPlugin)
            .add(touch::TouchPlugin)
            .add(debug::DebugPlugin)
    }
}
