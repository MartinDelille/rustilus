//! An anchored buoy with a flag that shows the wind direction.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{buoyancy::FloatProbes, physics::SimulationSet, wind::Wind};

pub const START: Vec3 = Vec3::new(-12.4, 0.0, 9.8);

const RADIUS: f32 = 0.5;
const HEIGHT: f32 = 1.6;
const MASS: f32 = 200.0;

/// Velocity of the water that carries the buoy.
const CURRENT: Vec3 = Vec3::new(0.4, 0.0, 0.4);
/// Resistance of the buoy to movement in the water, in newton seconds per meter.
const WATER_DRAG: f32 = 150.0;
const ANGULAR_DRAG: f32 = 60.0;
/// Torque of the wind on the flag, in newton meters per m/s of wind.
const FLAG_TORQUE: f32 = 4.0;

/// The rope follows the buoy above this height. Otherwise it holds the buoy
/// under the crest of a huge wave.
const HIGHEST_PULL: f32 = 3.0;

/// A rope from the buoy to a fixed point on the sea bed.
#[derive(Component, Debug)]
pub struct Anchor {
    pub point: Vec3,
    pub rope_length: f32,
    /// Pull of the rope, in newtons per meter of stretch.
    pub stiffness: f32,
}

impl Anchor {
    fn pull(&self, position: Vec3) -> Vec3 {
        let rope = self.point - position.with_y(position.y.min(HIGHEST_PULL));
        let stretch = (rope.length() - self.rope_length).max(0.0);
        rope.normalize_or_zero() * stretch * self.stiffness
    }
}

#[derive(Component)]
pub struct Buoy;

pub struct BuoyPlugin;

impl Plugin for BuoyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn)
            .add_systems(FixedUpdate, apply_forces.in_set(SimulationSet::Forces));
    }
}

fn spawn(mut commands: Commands) {
    let ring = 0.4;
    commands.spawn((
        Name::new("Buoy"),
        Buoy,
        Transform::from_translation(START),
        RigidBody::Dynamic,
        Collider::cylinder(RADIUS, HEIGHT),
        // The weight is low in the body, so that the buoy stays upright.
        Mass(MASS),
        CenterOfMass::new(0.0, -0.9, 0.0),
        AngularInertia::new(Vec3::new(80.0, 40.0, 80.0)),
        (NoAutoMass, NoAutoCenterOfMass, NoAutoAngularInertia),
        FloatProbes {
            points: [(ring, 0.0), (-ring, 0.0), (0.0, ring), (0.0, -ring)]
                .map(|(x, z)| Vec3::new(x, -HEIGHT / 2.0, z))
                .to_vec(),
            stiffness: 700.0,
            damping: 120.0,
            max_depth: HEIGHT,
        },
        Anchor {
            point: START.with_y(-31.0),
            rope_length: 38.0,
            stiffness: 400.0,
        },
    ));
}

fn apply_forces(wind: Res<Wind>, mut buoys: Query<(&Anchor, Forces), With<Buoy>>) {
    for (anchor, mut forces) in &mut buoys {
        let (position, rotation) = (forces.position(), forces.rotation());

        let mut relative_flow = CURRENT - forces.linear_velocity();
        relative_flow.y = 0.0;
        forces.apply_force(relative_flow * WATER_DRAG);
        forces.apply_torque(-forces.angular_velocity() * ANGULAR_DRAG);

        let flag = rotation * Vec3::X;
        let turn = flag.cross(wind.velocity()).y;
        forces.apply_torque(Vec3::Y * turn * FLAG_TORQUE);

        let bottom = position + rotation * Vec3::new(0.0, -HEIGHT / 2.0, 0.0);
        forces.apply_force_at_point(anchor.pull(bottom), bottom);
    }
}

/// Shows the buoy as simple shapes.
pub struct BuoyModelPlugin;

impl Plugin for BuoyModelPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(add_model);
    }
}

fn add_model(
    buoy: On<Add<Buoy>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let red = materials.add(Color::srgb(0.8, 0.1, 0.05));
    let white = materials.add(Color::srgb(0.9, 0.9, 0.9));
    let yellow = materials.add(Color::srgb(0.95, 0.75, 0.1));
    commands.entity(buoy.entity).insert((
        Visibility::default(),
        children![
            (
                Mesh3d(meshes.add(Cylinder::new(RADIUS, HEIGHT))),
                MeshMaterial3d(red),
            ),
            (
                Mesh3d(meshes.add(Cylinder::new(RADIUS * 1.02, 0.3))),
                MeshMaterial3d(white.clone()),
                Transform::from_xyz(0.0, 0.4, 0.0),
            ),
            (
                Mesh3d(meshes.add(Cylinder::new(0.04, 2.4))),
                MeshMaterial3d(white),
                Transform::from_xyz(0.0, HEIGHT / 2.0 + 1.2, 0.0),
            ),
            (
                Mesh3d(meshes.add(Cuboid::new(1.0, 0.6, 0.03))),
                MeshMaterial3d(yellow),
                Transform::from_xyz(0.5, HEIGHT / 2.0 + 2.05, 0.0),
            ),
        ],
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loose_rope_does_not_pull() {
        let anchor = Anchor {
            point: Vec3::new(0.0, -30.0, 0.0),
            rope_length: 35.0,
            stiffness: 10.0,
        };
        assert_eq!(anchor.pull(Vec3::ZERO), Vec3::ZERO);
        let pull = anchor.pull(Vec3::new(40.0, 0.0, 0.0));
        assert!((pull.length() - 150.0).abs() < 1e-3);
        assert!(pull.x < 0.0 && pull.y < 0.0);
    }
}
