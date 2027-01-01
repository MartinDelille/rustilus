//! Runs the whole simulation without a window, one fixed step at a time.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};
use rustilus::{
    SimulationPlugins,
    boat::{Boat, controls::Helm},
    buoy::{Anchor, Buoy},
    island::{self, Island},
    physics::STEPS_PER_SECOND,
    waves::{Sea, SeaState},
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

/// One test per state, so that they run at the same time.
fn sail_through(state: SeaState, highest_wave: f32) {
    let mut simulation = Simulation::new(wind(0.0, 12.0));
    simulation.0.world_mut().resource_mut::<Sea>().state = state;
    for _ in 0..80 {
        simulation.run(1.0);
        let boat = simulation.boat();
        let height = boat.position.y;
        assert!(boat.position.is_finite());
        // The boat can jump from a crest.
        assert!(height > -12.0, "height of {height}");
        assert!(height < highest_wave + 25.0, "height of {height}");
        assert!(boat.heel < 90.0, "heel of {}", boat.heel);
        let world = simulation.0.world_mut();
        let (position, anchor) = world
            .query_filtered::<(&Position, &Anchor), With<Buoy>>()
            .single(world)
            .unwrap();
        let rope = position.0.xz().distance(anchor.point.xz());
        assert!(rope < anchor.rope_length, "rope of {rope} m");
    }
}

#[test]
fn the_boat_and_the_buoy_survive_a_tempest() {
    sail_through(SeaState::Tempest, 16.0);
}

#[test]
fn the_boat_and_the_buoy_survive_a_hurricane() {
    sail_through(SeaState::Hurricane, 25.0);
}

#[test]
fn the_boat_and_the_buoy_survive_a_tsunami() {
    sail_through(SeaState::Tsunami, 46.0);
}

fn island_positions(simulation: &mut Simulation) -> Vec<Vec2> {
    let world = simulation.0.world_mut();
    let mut islands = world.query_filtered::<&Transform, With<Island>>();
    islands.iter(world).map(|t| t.translation.xz()).collect()
}

fn move_boat(simulation: &mut Simulation, point: Vec2) {
    let world = simulation.0.world_mut();
    let mut boats = world.query_filtered::<&mut Position, With<Boat>>();
    boats.single_mut(world).unwrap().0 = Vec3::new(point.x, 0.0, point.y);
}

/// Height of the land below the boat.
fn ground_below(simulation: &mut Simulation) -> f32 {
    let point = simulation.boat().position.xz();
    let world = simulation.0.world_mut();
    let mut islands = world.query::<&Island>();
    let heights = islands.iter(world).filter_map(|i| i.height(point));
    heights.fold(island::SEA_BED, f32::max)
}

#[test]
fn islands_exist_only_around_the_boat() {
    let mut simulation = Simulation::new(wind(0.0, 0.0));
    simulation.run(0.1);
    let first = island_positions(&mut simulation);
    assert!((40..90).contains(&first.len()), "{} islands", first.len());

    let far = Vec2::new(5000.0, 0.0);
    move_boat(&mut simulation, far);
    simulation.run(0.1);
    let second = island_positions(&mut simulation);
    assert!(second.len() >= 40);
    for island in &second {
        assert!(!first.contains(island));
        assert!(island.distance(far) < island::UNLOAD_DISTANCE);
    }

    // The same islands come back.
    move_boat(&mut simulation, Vec2::ZERO);
    simulation.run(0.1);
    let mut third = island_positions(&mut simulation);
    let mut first = first;
    for islands in [&mut first, &mut third] {
        islands.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    assert_eq!(first, third);
}

#[test]
fn a_shore_stops_the_boat_until_the_wind_turns() {
    // The wind blows toward +Z, from the side of the boat.
    let mut simulation = Simulation::new(wind(0.0, 6.0));
    simulation.run(0.1);
    let island = island_positions(&mut simulation)
        .into_iter()
        .min_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap();

    // Start in deep water with the bow (+X) toward the island.
    let mut start = island;
    move_boat(&mut simulation, start);
    while ground_below(&mut simulation) > -6.0 {
        start.x -= 1.0;
        move_boat(&mut simulation, start);
    }

    let world = simulation.0.world_mut();
    let boat = world
        .query_filtered::<Entity, With<Boat>>()
        .single(world)
        .unwrap();
    world.entity_mut(boat).insert(CollidingEntities::default());

    let mut touches = 0;
    for _ in 0..600 {
        simulation.run(0.1);
        let boat = simulation.boat();
        let ground = ground_below(&mut simulation);
        let world = simulation.0.world_mut();
        let contacts = world.query::<&CollidingEntities>().single(world).unwrap();
        touches += i32::from(!contacts.is_empty());
        assert!(boat.position.y > ground - 0.5, "the boat is in the ground");
        assert!(ground < 2.5, "the boat climbed to {ground} m");
        assert!(boat.position.is_finite());
    }
    assert!(touches > 0, "the boat did not reach the shore");

    let grounded = simulation.boat().position.xz().distance(island);
    // Blow from the island toward the boat.
    let away = simulation.boat().position.xz() - island;
    *simulation.0.world_mut().resource_mut::<Wind>() = Wind {
        angle: away.x.atan2(away.y),
        speed: 6.0,
    };
    simulation.run(60.0);
    let distance = simulation.boat().position.xz().distance(island);
    assert!(
        distance > grounded + 10.0,
        "{grounded} m, then {distance} m"
    );
}
