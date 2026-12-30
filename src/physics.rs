//! Physics engine setup and the order of the simulation steps.

use avian3d::prelude::*;
use bevy::prelude::*;

/// Rate of the simulation, in steps per second.
pub const STEPS_PER_SECOND: f64 = 60.0;

/// Order of the game systems in `FixedUpdate`. The physics engine then moves
/// the bodies in `FixedPostUpdate`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SimulationSet {
    /// Read the player input.
    Controls,
    /// Apply forces to the bodies.
    Forces,
    /// Update what depends on the forces but does not change them.
    Effects,
}

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            PhysicsPlugins::default().set(PhysicsInterpolationPlugin::interpolate_all()),
        )
        .insert_resource(Time::<Fixed>::from_hz(STEPS_PER_SECOND))
        .configure_sets(
            FixedUpdate,
            (
                SimulationSet::Controls,
                SimulationSet::Forces,
                SimulationSet::Effects,
            )
                .chain(),
        );
    }
}
