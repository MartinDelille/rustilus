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
/// Smallest height of the camera above the ground, in meters. The camera that
/// orbits the boat also stays this far from the surface of the water.
const CLEARANCE: f32 = 1.5;
/// The water never hides the boat above this height.
const VISIBLE_HEIGHT: f32 = 2.0;
/// Keeps the camera away from the vertical. With a positive pitch, the camera is
/// under water and looks up at the boat.
const PITCH_RANGE: (f32, f32) = (-1.5, 1.4);
/// Between this pitch and its opposite, the camera passes through the surface.
const SURFACE_PITCH: f32 = 0.08;
/// The camera jumps over the last part of the way to the surface, in meters. There,
/// the surface would cut the image in two.
const SURFACE_GAP: f32 = 0.3;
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
    fn toggle_free(&mut self, current: &Transform, underwater: &Underwater) {
        if self.free.take().is_none() {
            self.free = Some(current.translation);
            (self.yaw, self.pitch, _) = current.rotation.to_euler(EulerRot::YXZ);
        } else if !underwater.0 {
            // A camera that looks at the sky must not dive when it comes back.
            self.pitch = self.pitch.min(-SURFACE_PITCH);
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

/// True while the camera is below the surface of the water.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct Underwater(pub bool);

pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Underwater>()
            .add_systems(Startup, spawn)
            .add_systems(
                Update,
                (toggle_free, orbit.run_if(not(is_pointer_on_panel)), fly).chain(),
            )
            .add_systems(
                PostUpdate,
                follow_boat
                    .before(ocean::update_waves)
                    .before(TransformSystems::Propagate),
            );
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
fn toggle_free(
    keys: Res<ButtonInput<KeyCode>>,
    underwater: Res<Underwater>,
    camera: Single<(&mut OrbitCamera, &Transform)>,
) {
    if keys.just_pressed(KeyCode::KeyF) {
        let (mut camera, transform) = camera.into_inner();
        camera.toggle_free(transform, &underwater);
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

/// Moves `camera` toward `focus` until the ground is not between them. When the
/// player tilts the camera farther, it then slides under the boat.
fn stop_at_ground(focus: Vec3, camera: Vec3, ground: &Ground) -> Vec3 {
    const STEPS: usize = 64;

    let clearance = |point: Vec3| point.y - ground.height(point.xz()) - CLEARANCE;
    let (mut last, mut last_clearance) = (focus, clearance(focus));
    for step in 1..=STEPS {
        let point = focus.lerp(camera, step as f32 / STEPS as f32);
        let clearance = clearance(point);
        if clearance < 0.0 {
            let part = last_clearance.max(0.0) / (last_clearance.max(0.0) - clearance);
            return last.lerp(point, part);
        }
        (last, last_clearance) = (point, clearance);
    }
    camera
}

pub(crate) fn follow_boat(
    time: Res<Time>,
    water_time: Res<Time<Fixed>>,
    camera: Single<(&mut OrbitCamera, &mut Transform, &mut DistanceFog)>,
    boat: Single<&Transform, (With<Boat>, Without<OrbitCamera>)>,
    sea: Res<Sea>,
    ground: Ground,
    mut underwater: ResMut<Underwater>,
) {
    let (mut orbit, mut transform, mut fog) = camera.into_inner();
    let catch_up = 1.0 - (-FOLLOW_SPEED * time.delta_secs()).exp();
    orbit.focus = orbit.focus.lerp(boat.translation, catch_up);
    *transform = orbit.transform();

    let water_at = |point| {
        sea.height(point, water_time.elapsed_secs(), |point| {
            ground.height(point)
        })
    };
    if orbit.free.is_some() {
        let lowest = ground.height(transform.translation.xz()) + CLEARANCE;
        transform.translation.y = transform.translation.y.max(lowest);
        orbit.free = Some(transform.translation);
    } else {
        let is_diving = orbit.pitch > 0.0;
        if is_diving {
            transform.translation = stop_at_ground(orbit.focus, transform.translation, &ground);
        }
        let point = transform.translation.xz();
        let water = water_at(point);
        let lowest = ground.height(point) + CLEARANCE;
        let mut height = transform.translation.y;
        if is_diving {
            height = height.min(water - CLEARANCE);
        } else {
            height = height.max(water + CLEARANCE);
            // In high seas, a crest between the camera and the boat would hide the boat.
            let target = orbit.focus + Vec3::Y * VISIBLE_HEIGHT;
            for part in [0.4, 0.7] {
                let water = water_at(target.lerp(transform.translation, part).xz());
                height = height.max(target.y + (water - target.y) / part);
            }
        }
        // Near the horizontal, the camera comes smoothly to the surface.
        let part = (orbit.pitch.abs() / SURFACE_PITCH).min(1.0);
        let nearest = water + if is_diving { -SURFACE_GAP } else { SURFACE_GAP };
        transform.translation.y = nearest.lerp(height, part).max(lowest);
        transform.look_at(orbit.focus, Vec3::Y);
    }

    let water = water_at(transform.translation.xz());
    underwater.set_if_neq(Underwater(transform.translation.y < water));
    let haze = ocean::haze(&orbit, &underwater);
    fog.color = haze.color;
    fog.falloff = FogFalloff::Linear {
        start: haze.start,
        end: haze.end,
    };
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::island::SEA_BED;

    /// Lets the camera follow a boat in open water. Returns the height of the
    /// camera, and true if it is under the water.
    fn follow(camera: OrbitCamera) -> (f32, bool) {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<Time<Fixed>>();
        world.init_resource::<Sea>();
        world.init_resource::<Underwater>();
        world.spawn((Boat, Transform::default()));
        let camera = world
            .spawn((camera, Transform::default(), DistanceFog::default()))
            .id();
        world.run_system_once(follow_boat).unwrap();
        let height = world.get::<Transform>(camera).unwrap().translation.y;
        (height, world.resource::<Underwater>().0)
    }

    #[test]
    fn the_free_camera_goes_under_the_water() {
        let dive = |depth: f32| {
            follow(OrbitCamera {
                free: Some(Vec3::new(10.0, -depth, 10.0)),
                ..default()
            })
        };
        assert_eq!(dive(-10.0), (10.0, false));
        assert_eq!(dive(5.0), (-5.0, true));
        // The sea bed stops it.
        assert_eq!(dive(50.0), (SEA_BED + CLEARANCE, true));
    }

    #[test]
    fn the_camera_that_orbits_the_boat_dives_when_it_tilts() {
        let tilt = |pitch| follow(OrbitCamera { pitch, ..default() });
        let lowest = SEA_BED + CLEARANCE;
        for step in 1..=14 {
            let pitch = step as f32 * 0.1;
            let (height, is_underwater) = tilt(pitch);
            assert!(is_underwater, "above the water with a pitch of {pitch}");
            assert!(height > lowest - 0.01, "{height} m is in the ground");
            assert!(!tilt(-pitch).1, "under the water with a pitch of -{pitch}");
        }
        // Only a small jump at the surface.
        let (above, below) = (tilt(-0.001).0, tilt(0.001).0);
        assert!(
            (above - below).abs() < 2.0 * SURFACE_GAP + 0.1,
            "from {above} m to {below} m"
        );
    }

    #[test]
    fn the_free_camera_starts_from_the_same_view() {
        let mut camera = OrbitCamera::default();
        let before = camera.transform();
        camera.toggle_free(&before, &Underwater(false));
        let after = camera.transform();
        assert!(before.translation.distance(after.translation) < 1e-3);
        assert!(before.rotation.angle_between(after.rotation) < 1e-3);
    }

    #[test]
    fn the_free_camera_moves_where_it_looks() {
        let mut camera = OrbitCamera::default();
        camera.fly(Vec2::Y);
        assert_eq!(camera.free, None);

        camera.toggle_free(&Transform::default(), &Underwater(false));
        camera.fly(Vec2::new(2.0, 3.0));
        let position = camera.free.unwrap();
        assert!(position.distance(Vec3::new(2.0, 0.0, -3.0)) < 1e-4);
    }

    #[test]
    fn the_camera_dives_when_it_comes_back_only_from_under_water() {
        for (is_underwater, pitch) in [(false, -SURFACE_PITCH), (true, 1.0)] {
            let mut camera = OrbitCamera::default();
            camera.toggle_free(&Transform::default(), &Underwater(false));
            camera.turn(0.0, 1.0);
            assert_eq!(camera.pitch, 1.0);
            camera.toggle_free(&Transform::default(), &Underwater(is_underwater));
            assert_eq!((camera.free, camera.pitch), (None, pitch));
        }
    }
}
