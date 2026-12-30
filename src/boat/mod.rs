//! The sailing boat.
//!
//! In the boat frame, +X is the bow, +Y is up and +Z is starboard (the right
//! side when you look at the bow).

pub mod controls;
pub mod dynamics;
pub mod foil;
pub mod model;
pub mod sail;
pub mod tuning;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{buoyancy::FloatProbes, island::IslandLoader, physics::SimulationSet};
use controls::Helm;
use dynamics::{BoatForces, Boom};
use tuning::BoatTuning;

#[derive(Component)]
#[require(Helm, Boom, BoatForces, IslandLoader)]
pub struct Boat;

pub struct BoatPlugin;

impl Plugin for BoatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BoatTuning>()
            .add_systems(Startup, spawn)
            .add_systems(
                FixedUpdate,
                (
                    controls::steer
                        .run_if(resource_exists::<ButtonInput<KeyCode>>)
                        .in_set(SimulationSet::Controls),
                    dynamics::sail_boat.in_set(SimulationSet::Forces),
                ),
            )
            .add_systems(
                Update,
                controls::reset.run_if(resource_exists::<ButtonInput<KeyCode>>),
            );
    }
}

fn spawn(mut commands: Commands, tuning: Res<BoatTuning>) {
    let hull = tuning.hull_size;
    let keel = tuning.keel_size;
    let probes = [-0.4, 0.0, 0.4]
        .into_iter()
        .flat_map(|x| [-0.4, 0.0, 0.4].map(|z| hull * Vec3::new(x, -0.5, z)))
        .collect();
    commands.spawn((
        Name::new("Boat"),
        Boat,
        Transform::default(),
        RigidBody::Dynamic,
        // The keel touches the ground before the hull does.
        Collider::compound(vec![
            (
                Vec3::ZERO,
                Quat::IDENTITY,
                Collider::cuboid(hull.x, hull.y, hull.z),
            ),
            (
                tuning.keel_position,
                Quat::IDENTITY,
                Collider::cuboid(keel.x, keel.y, keel.z),
            ),
        ]),
        Mass(tuning.mass),
        CenterOfMass(tuning.center_of_mass),
        AngularInertia::new(tuning.inertia),
        (NoAutoMass, NoAutoCenterOfMass, NoAutoAngularInertia),
        FloatProbes {
            points: probes,
            stiffness: tuning.probe_stiffness,
            damping: tuning.probe_damping,
            max_depth: hull.y,
        },
    ));
}
