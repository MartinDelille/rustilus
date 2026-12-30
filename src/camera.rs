//! A camera that orbits the boat.

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    transform::TransformSystems,
};

use crate::{boat::Boat, waves};

const RADIANS_PER_PIXEL: f32 = std::f32::consts::PI / 900.0;
const ZOOM_PER_LINE: f32 = 0.1;
const PIXELS_PER_LINE: f32 = 40.0;
const DISTANCE_RANGE: (f32, f32) = (8.0, 120.0);
/// Smallest height of the camera above the water, in meters.
const CLEARANCE: f32 = 1.5;
/// Keeps the camera above the boat and below the vertical.
const PITCH_RANGE: (f32, f32) = (-1.5, -0.08);
/// How fast the camera catches up with the boat, per second.
const FOLLOW_SPEED: f32 = 3.0;

#[derive(Component, Debug)]
pub struct OrbitCamera {
    /// The point that the camera looks at.
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            yaw: -2.94,
            pitch: -0.3,
            distance: 28.0,
        }
    }
}

impl OrbitCamera {
    fn transform(&self) -> Transform {
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0);
        Transform {
            translation: self.focus + rotation * Vec3::Z * self.distance,
            rotation,
            scale: Vec3::ONE,
        }
    }
}

pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn)
            .add_systems(Update, orbit)
            .add_systems(PostUpdate, follow_boat.before(TransformSystems::Propagate));
    }
}

fn spawn(mut commands: Commands) {
    let orbit = OrbitCamera::default();
    commands.spawn((
        Camera3d::default(),
        // The sky and water shaders compute the final colors.
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::from(PerspectiveProjection {
            fov: 60f32.to_radians(),
            far: 10_000.0,
            ..default()
        }),
        orbit.transform(),
        orbit,
    ));
}

fn orbit(
    mut camera: Single<&mut OrbitCamera>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
) {
    if buttons.pressed(MouseButton::Left) && motion.delta != Vec2::ZERO {
        let turn = motion.delta * RADIANS_PER_PIXEL;
        camera.yaw -= turn.x;
        camera.pitch = (camera.pitch - turn.y).clamp(PITCH_RANGE.0, PITCH_RANGE.1);
    }
    if scroll.delta.y != 0.0 {
        let lines = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
        };
        let zoom = (-lines * ZOOM_PER_LINE).exp();
        camera.distance = (camera.distance * zoom).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
    }
}

pub(crate) fn follow_boat(
    time: Res<Time>,
    water_time: Res<Time<Fixed>>,
    camera: Single<(&mut OrbitCamera, &mut Transform)>,
    boat: Single<&Transform, (With<Boat>, Without<OrbitCamera>)>,
) {
    let (mut orbit, mut transform) = camera.into_inner();
    let catch_up = 1.0 - (-FOLLOW_SPEED * time.delta_secs()).exp();
    orbit.focus = orbit.focus.lerp(boat.translation, catch_up);
    *transform = orbit.transform();

    // A wave can be higher than the camera.
    let surface = waves::height(transform.translation.xz(), water_time.elapsed_secs());
    transform.translation.y = transform.translation.y.max(surface + CLEARANCE);
    transform.look_at(orbit.focus, Vec3::Y);
}
