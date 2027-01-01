//! A camera that orbits the boat, or that the player moves freely.

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    transform::TransformSystems,
};

use crate::{
    boat::Boat,
    debug::is_pointer_on_panel,
    island::{Ground, IslandLoader},
    ocean,
    quality::GraphicsQuality,
    sky::SkyColors,
    waves::Sea,
};

const RADIANS_PER_PIXEL: f32 = std::f32::consts::PI / 900.0;
const ZOOM_PER_LINE: f32 = 0.1;
const PIXELS_PER_LINE: f32 = 40.0;
const DISTANCE_RANGE: (f32, f32) = (8.0, 120.0);
/// Smallest height of the camera above the water and the land, in meters.
const CLEARANCE: f32 = 1.5;
/// The water never hides the boat above this height.
const VISIBLE_HEIGHT: f32 = 2.0;
/// Keeps the camera above the boat and below the vertical.
const PITCH_RANGE: (f32, f32) = (-1.5, -0.08);
/// How fast the camera catches up with the boat, per second.
const FOLLOW_SPEED: f32 = 3.0;

/// Speed of the free camera, in meters per second.
const FLY_SPEED: f32 = 25.0;
/// The Shift key makes the free camera this many times faster.
const FAST_FLY: f32 = 5.0;
/// The free camera can also look up.
const FREE_PITCH_RANGE: (f32, f32) = (-1.5, 1.5);

#[derive(Component, Debug)]
pub struct OrbitCamera {
    /// The point that the camera looks at.
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// Position of the free camera. Without it, the camera orbits the boat.
    pub free: Option<Vec3>,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            focus: Vec3::ZERO,
            yaw: -2.94,
            pitch: -0.3,
            distance: 28.0,
            free: None,
        }
    }
}

impl OrbitCamera {
    /// `angles` holds the yaw and the pitch.
    pub fn new(focus: Vec3, angles: Vec2, distance: f32, free: Option<Vec3>) -> Self {
        let mut camera = Self {
            focus,
            yaw: angles.x,
            pitch: angles.y,
            distance: distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1),
            free,
        };
        camera.turn(0.0, 0.0);
        camera
    }

    pub fn transform(&self) -> Transform {
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0);
        let orbit = self.focus + rotation * Vec3::Z * self.distance;
        Transform {
            translation: self.free.unwrap_or(orbit),
            rotation,
            scale: Vec3::ONE,
        }
    }

    /// The place around which the game shows the water with all its details.
    pub fn detail_center(&self, boat: Vec3) -> Vec3 {
        self.free.unwrap_or(boat)
    }

    /// Distance to the water and the objects that the player looks at.
    pub fn view_distance(&self) -> f32 {
        let height = self.free.map_or(0.0, |position| position.y);
        self.distance.max(height).min(DISTANCE_RANGE.1)
    }

    fn pitch_range(&self) -> (f32, f32) {
        match self.free {
            Some(_) => FREE_PITCH_RANGE,
            None => PITCH_RANGE,
        }
    }

    fn turn(&mut self, yaw: f32, pitch: f32) {
        let (lowest, highest) = self.pitch_range();
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(lowest, highest);
    }

    /// Turns the camera when the pointer moves by `delta`, in logical pixels.
    pub(crate) fn drag(&mut self, delta: Vec2) {
        let turn = delta * RADIANS_PER_PIXEL;
        self.turn(-turn.x, -turn.y);
    }

    /// Multiplies the distance to the boat by `factor`.
    pub(crate) fn zoom(&mut self, factor: f32) {
        if self.free.is_none() {
            self.distance = (self.distance * factor).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
        }
    }

    /// Frees the camera without moving it, or brings it back to the boat.
    fn toggle_free(&mut self, current: &Transform) {
        if self.free.take().is_none() {
            self.free = Some(current.translation);
            (self.yaw, self.pitch, _) = current.rotation.to_euler(EulerRot::YXZ);
        }
        // Each mode has its own limits.
        self.turn(0.0, 0.0);
    }

    /// Moves the free camera to its right (x) and forward (y), in meters.
    fn fly(&mut self, movement: Vec2) {
        let rotation = self.transform().rotation;
        if let Some(position) = &mut self.free {
            *position += rotation * Vec3::new(movement.x, 0.0, -movement.y);
        }
    }
}

pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn)
            .add_systems(
                Update,
                (toggle_free, orbit.run_if(not(is_pointer_on_panel)), fly).chain(),
            )
            .add_systems(PostUpdate, follow_boat.before(TransformSystems::Propagate));
    }
}

fn spawn(mut commands: Commands, quality: Res<GraphicsQuality>) {
    let orbit = OrbitCamera::default();
    commands.spawn((
        Camera3d::default(),
        match *quality {
            GraphicsQuality::High => Msaa::Sample4,
            GraphicsQuality::Low => Msaa::Off,
        },
        // The sky and water shaders compute the final colors.
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::from(PerspectiveProjection {
            fov: 60f32.to_radians(),
            far: 10_000.0,
            ..default()
        }),
        // The water shader has its own haze with the same color.
        DistanceFog {
            color: SkyColors::default().horizon(),
            ..default()
        },
        orbit.transform(),
        orbit,
        IslandLoader::default(),
    ));
}

/// F switches between the two modes.
fn toggle_free(keys: Res<ButtonInput<KeyCode>>, camera: Single<(&mut OrbitCamera, &Transform)>) {
    if keys.just_pressed(KeyCode::KeyF) {
        let (mut camera, transform) = camera.into_inner();
        camera.toggle_free(transform);
    }
}

/// W, A, S and D move the free camera in the direction of the view.
fn fly(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut camera: Single<&mut OrbitCamera>) {
    let axis =
        |positive, negative| f32::from(keys.pressed(positive) as i8 - keys.pressed(negative) as i8);
    let direction = Vec2::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    );
    if camera.free.is_none() || direction == Vec2::ZERO {
        return;
    }
    let fast = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let speed = if fast {
        FLY_SPEED * FAST_FLY
    } else {
        FLY_SPEED
    };
    camera.fly(direction.normalize() * speed * time.delta_secs());
}

fn orbit(
    mut camera: Single<&mut OrbitCamera>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
) {
    if buttons.pressed(MouseButton::Left) && motion.delta != Vec2::ZERO {
        camera.drag(motion.delta);
    }
    if scroll.delta.y != 0.0 {
        let lines = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
        };
        camera.zoom((-lines * ZOOM_PER_LINE).exp());
    }
}

pub(crate) fn follow_boat(
    time: Res<Time>,
    water_time: Res<Time<Fixed>>,
    camera: Single<(&mut OrbitCamera, &mut Transform, &mut DistanceFog)>,
    boat: Single<&Transform, (With<Boat>, Without<OrbitCamera>)>,
    sea: Res<Sea>,
    ground: Ground,
) {
    let (mut orbit, mut transform, mut fog) = camera.into_inner();
    let (start, end) = ocean::haze_range(&orbit);
    fog.falloff = FogFalloff::Linear { start, end };

    let catch_up = 1.0 - (-FOLLOW_SPEED * time.delta_secs()).exp();
    orbit.focus = orbit.focus.lerp(boat.translation, catch_up);
    *transform = orbit.transform();

    // A wave or a hill can be higher than the camera.
    let point = transform.translation.xz();
    let water_at = |point| {
        sea.height(point, water_time.elapsed_secs(), |point| {
            ground.height(point)
        })
    };
    let water = water_at(point);
    let surface = ground.height(point).max(water);
    transform.translation.y = transform.translation.y.max(surface + CLEARANCE);
    if orbit.free.is_some() {
        orbit.free = Some(transform.translation);
    } else {
        // In high seas, a crest between the camera and the boat would hide the boat.
        let target = orbit.focus + Vec3::Y * VISIBLE_HEIGHT;
        for part in [0.4, 0.7] {
            let water = water_at(target.lerp(transform.translation, part).xz());
            let lowest = target.y + (water - target.y) / part;
            transform.translation.y = transform.translation.y.max(lowest);
        }
        transform.look_at(orbit.focus, Vec3::Y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_camera_starts_from_the_same_view() {
        let mut camera = OrbitCamera::default();
        let before = camera.transform();
        camera.toggle_free(&before);
        let after = camera.transform();
        assert!(before.translation.distance(after.translation) < 1e-3);
        assert!(before.rotation.angle_between(after.rotation) < 1e-3);
    }

    #[test]
    fn the_free_camera_moves_where_it_looks() {
        let mut camera = OrbitCamera::default();
        camera.fly(Vec2::Y);
        assert_eq!(camera.free, None);

        camera.toggle_free(&Transform::default());
        camera.fly(Vec2::new(2.0, 3.0));
        let position = camera.free.unwrap();
        assert!(position.distance(Vec3::new(2.0, 0.0, -3.0)) < 1e-4);
    }

    #[test]
    fn the_camera_does_not_look_up_when_it_comes_back() {
        let mut camera = OrbitCamera::default();
        camera.toggle_free(&Transform::default());
        camera.turn(0.0, 1.0);
        assert_eq!(camera.pitch, 1.0);
        camera.toggle_free(&Transform::default());
        assert_eq!((camera.free, camera.pitch), (None, PITCH_RANGE.1));
    }
}
