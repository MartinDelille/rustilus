//! Saves the state of the game, and restores it at the next start.
//!
//! On the desktop, the state is a small text file in the configuration folder of
//! the user. On the web, it is in the local storage of the browser.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{
    prelude::*,
    settings::{
        ReflectSettingsGroup, SaveSettings, SaveSettingsSync, SettingsGroup, SettingsPlugin,
    },
    time::common_conditions::on_real_timer,
};

use crate::{
    boat::{Boat, controls::Helm, dynamics::Boom},
    camera::OrbitCamera,
    wind::Wind,
};

const APP_NAME: &str = "io.github.martindelille.rustilus";
/// Time between two saves. The game also saves when it quits, but a browser
/// can close the page without a warning.
const SAVE_INTERVAL: Duration = Duration::from_secs(5);

/// What the game remembers. The simulation starts again from a calm boat, so the
/// height, the heel and the waves are not here.
#[derive(Resource, SettingsGroup, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(file = "state", group = "state")]
struct SavedState {
    /// False when there is nothing to restore.
    is_saved: bool,
    /// Position of the boat (x, z).
    boat: Vec2,
    /// Rotation of the boat around the vertical axis, in radians.
    heading: f32,
    /// Horizontal velocity of the boat (x, z), in meters per second.
    velocity: Vec2,
    rudder: f32,
    sheet: f32,
    boom: f32,
    wind_angle: f32,
    camera_yaw: f32,
    camera_pitch: f32,
    camera_distance: f32,
    is_camera_free: bool,
    /// Position of the free camera.
    camera_position: Vec3,
}

impl SavedState {
    /// A person can edit the file, and an invalid number breaks the simulation.
    fn is_valid(&self) -> bool {
        let numbers = [
            self.heading,
            self.rudder,
            self.sheet,
            self.boom,
            self.wind_angle,
            self.camera_yaw,
            self.camera_pitch,
            self.camera_distance,
        ];
        self.is_saved
            && numbers.iter().all(|number| number.is_finite())
            && self.boat.is_finite()
            && self.velocity.is_finite()
            && self.camera_position.is_finite()
    }
}

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        // The settings plugin loads the file immediately, so it must already
        // know the type.
        app.register_type::<SavedState>()
            .add_plugins(SettingsPlugin::new(APP_NAME))
            .init_resource::<SavedState>()
            // The boat and the camera appear in `Startup`.
            .add_systems(PostStartup, restore)
            .add_systems(
                Last,
                (
                    (remember, save)
                        .chain()
                        .run_if(on_real_timer(SAVE_INTERVAL)),
                    (remember, save_now).chain().run_if(on_message::<AppExit>),
                )
                    .chain(),
            );
    }
}

fn save(mut commands: Commands) {
    commands.queue(SaveSettings::IfChanged);
}

fn save_now(mut commands: Commands) {
    commands.queue(SaveSettingsSync::IfChanged);
}

fn remember(
    boat: Single<(&Position, &Rotation, &LinearVelocity, &Helm, &Boom), With<Boat>>,
    camera: Single<&OrbitCamera>,
    wind: Res<Wind>,
    mut state: ResMut<SavedState>,
) {
    let (position, rotation, velocity, helm, boom) = *boat;
    let bow = rotation.0 * Vec3::X;
    state.set_if_neq(SavedState {
        is_saved: true,
        boat: position.xz(),
        heading: (-bow.z).atan2(bow.x),
        velocity: velocity.xz(),
        rudder: helm.rudder,
        sheet: helm.sheet,
        boom: boom.angle,
        wind_angle: wind.angle,
        camera_yaw: camera.yaw,
        camera_pitch: camera.pitch,
        camera_distance: camera.distance,
        is_camera_free: camera.free.is_some(),
        camera_position: camera.free.unwrap_or_default(),
    });
}

type BoatState = (
    &'static mut Transform,
    &'static mut Position,
    &'static mut Rotation,
    &'static mut LinearVelocity,
    &'static mut Helm,
    &'static mut Boom,
);

fn restore(
    state: Res<SavedState>,
    boat: Single<BoatState, With<Boat>>,
    camera: Single<(&mut OrbitCamera, &mut Transform), Without<Boat>>,
    mut wind: ResMut<Wind>,
) {
    if !state.is_valid() {
        return;
    }
    let (mut transform, mut position, mut rotation, mut velocity, mut helm, mut boom) =
        boat.into_inner();
    transform.translation = Vec3::new(state.boat.x, 0.0, state.boat.y);
    transform.rotation = Quat::from_rotation_y(state.heading);
    position.0 = transform.translation;
    rotation.0 = transform.rotation;
    velocity.0 = Vec3::new(state.velocity.x, 0.0, state.velocity.y);
    *helm = Helm::new(state.rudder, state.sheet);
    boom.angle = state.boom.clamp(-helm.sheet, helm.sheet);
    wind.angle = state.wind_angle;

    let (mut camera, mut camera_transform) = camera.into_inner();
    *camera = OrbitCamera::new(
        transform.translation,
        Vec2::new(state.camera_yaw, state.camera_pitch),
        state.camera_distance,
        state.is_camera_free.then_some(state.camera_position),
    );
    *camera_transform = camera.transform();
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    fn world(state: SavedState) -> World {
        let mut world = World::new();
        world.insert_resource(state);
        world.init_resource::<Wind>();
        world.spawn((
            Boat,
            Transform::default(),
            Position::default(),
            Rotation::default(),
            LinearVelocity::default(),
        ));
        world.spawn((OrbitCamera::default(), Transform::default()));
        world
    }

    fn example() -> SavedState {
        SavedState {
            is_saved: true,
            boat: Vec2::new(120.0, -45.0),
            heading: 2.0,
            velocity: Vec2::new(-1.0, 0.5),
            rudder: 0.2,
            sheet: 0.6,
            boom: -0.5,
            wind_angle: 1.5,
            camera_yaw: 0.7,
            camera_pitch: 0.4,
            camera_distance: 50.0,
            is_camera_free: true,
            camera_position: Vec3::new(100.0, 20.0, -30.0),
        }
    }

    #[test]
    fn a_restored_game_has_the_same_state() {
        let mut world = world(example());
        world.run_system_once(restore).unwrap();
        world.insert_resource(SavedState::default());
        world.run_system_once(remember).unwrap();

        let mut state = world.resource::<SavedState>().clone();
        assert!((state.heading - example().heading).abs() < 1e-4);
        state.heading = example().heading;
        assert_eq!(state, example());
    }

    #[test]
    fn an_invalid_state_changes_nothing() {
        let broken = SavedState {
            heading: f32::NAN,
            ..example()
        };
        for state in [SavedState::default(), broken] {
            let mut world = world(state);
            world.run_system_once(restore).unwrap();
            let mut boats = world.query_filtered::<&Position, With<Boat>>();
            assert_eq!(boats.single(&world).unwrap().0, Vec3::ZERO);
        }
    }
}
