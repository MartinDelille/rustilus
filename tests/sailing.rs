//! Runs the whole simulation without a window, one fixed step at a time.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};
use rustilus::{
    SimulationPlugins,
    boat::{Boat, controls::Helm},
    buoy::{Anchor, Buoy},
    physics::STEPS_PER_SECOND,
    wind::Wind,
};

struct Simulation(App);

/// State of the boat at one moment.
struct Snapshot {
    position: Vec3,
    /// Speed toward the bow, in m/s.
    speed: f32,
    /// In degrees.
    heel: f32,
    bow: Vec3,
}

impl Simulation {
    /// Starts with the bow along +X, so a wind angle of 0 comes from the side.
    fn new(wind: Wind) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
        ))
        .add_plugins(SimulationPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / STEPS_PER_SECOND,
        )))
        .insert_resource(wind);
        app.finish();
        app.cleanup();
        app.update();
        Self(app)
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * STEPS_PER_SECOND) as usize {
            self.0.update();
        }
    }

    fn set_helm(&mut self, rudder: f32, sheet_degrees: f32) {
        let world = self.0.world_mut();
        let mut helm = world.query::<&mut Helm>().single_mut(world).unwrap();
        helm.rudder = rudder;
        helm.sheet = sheet_degrees.to_radians();
    }

    fn boat(&mut self) -> Snapshot {
        let world = self.0.world_mut();
        let (position, rotation, velocity) = world
            .query_filtered::<(&Position, &Rotation, &LinearVelocity), With<Boat>>()
            .single(world)
            .unwrap();
        let bow = rotation.0 * Vec3::X;
        Snapshot {
            position: position.0,
            speed: velocity.0.dot(bow),
            heel: (rotation.0 * Vec3::Y).angle_between(Vec3::Y).to_degrees(),
            bow,
        }
    }
}

fn wind(angle_degrees: f32, speed: f32) -> Wind {
    Wind {
        angle: angle_degrees.to_radians(),
        speed,
    }
}

#[test]
fn without_wind_the_boat_floats_upright_near_its_start() {
    let mut simulation = Simulation::new(wind(0.0, 0.0));
    for _ in 0..60 {
        simulation.run(1.0);
        let boat = simulation.boat();
        assert!(boat.heel < 25.0, "heel of {}", boat.heel);
        assert!(boat.position.y.abs() < 3.0, "height of {}", boat.position.y);
    }
    let boat = simulation.boat();
    // The swell moves the sail through still air, which pushes the boat a little.
    assert!(boat.position.xz().length() < 10.0, "at {}", boat.position);
}

#[test]
fn with_wind_from_the_side_the_boat_sails_forward() {
    for angle in [0.0, 180.0] {
        let mut simulation = Simulation::new(wind(angle, 6.0));
        let mut speeds = Vec::new();
        for second in 0..40 {
            simulation.run(1.0);
            let boat = simulation.boat();
            assert!(boat.heel < 30.0, "heel of {}", boat.heel);
            if second >= 10 {
                speeds.push(boat.speed);
            }
        }
        let mean = speeds.iter().sum::<f32>() / speeds.len() as f32;
        assert!((1.0..5.0).contains(&mean), "mean speed of {mean} m/s");
    }
}

#[test]
fn with_the_bow_into_the_wind_the_boat_does_not_advance() {
    // The wind blows toward -X.
    let mut simulation = Simulation::new(wind(-90.0, 6.0));
    simulation.run(10.0);
    let boat = simulation.boat();
    assert!(boat.position.x < 0.5, "at {}", boat.position);
}

#[test]
fn the_rudder_turns_a_moving_boat_only() {
    let mut at_rest = Simulation::new(wind(0.0, 0.0));
    at_rest.set_helm(0.5, 45.0);
    at_rest.run(5.0);
    let bow = at_rest.boat().bow;
    assert!(bow.z.abs() < 0.2, "bow toward {bow}");

    for side in [1.0, -1.0] {
        let mut sailing = Simulation::new(wind(0.0, 6.0));
        sailing.run(10.0);
        let before = sailing.boat().bow;
        sailing.set_helm(0.4 * side, 45.0);
        sailing.run(3.0);
        let after = sailing.boat().bow;
        // Starboard is +Z, so a turn to starboard is negative around +Y.
        let turn = before.cross(after).y;
        assert!(turn * side < -0.15, "turn of {turn} for side {side}");
    }
}

#[test]
fn the_buoy_stays_near_its_anchor() {
    let mut simulation = Simulation::new(wind(0.0, 6.0));
    for _ in 0..60 {
        simulation.run(5.0);
        let world = simulation.0.world_mut();
        let (position, rotation, anchor) = world
            .query_filtered::<(&Position, &Rotation, &Anchor), With<Buoy>>()
            .single(world)
            .unwrap();
        let rope = position.0.distance(anchor.point);
        assert!(rope < anchor.rope_length + 3.0, "rope of {rope} m");
        assert!(position.0.y.abs() < 3.0, "height of {}", position.0.y);
        assert!((rotation.0 * Vec3::Y).y > 0.7, "the buoy fell over");
    }
}
