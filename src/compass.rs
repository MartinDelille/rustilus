//! A ball compass at the bottom of the screen.
//!
//! The ball floats in front of the camera and keeps pointing north. The
//! yellow mark shows the direction in which the camera looks.

use bevy::{
    asset::embedded_asset,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    transform::TransformSystems,
};
use std::f32::consts::FRAC_PI_2;

use crate::{
    camera::{OrbitCamera, follow_boat},
    debug::Switch,
};

const TEXTURE: &str = "embedded://rustilus/textures/compass.png";

const RADIUS: f32 = 0.07;
/// Position in the camera frame. It is close to the camera, so that waves
/// cannot cover the compass.
const POSITION: Vec3 = Vec3::new(0.0, -0.205, -0.5);
/// When the camera looks down more steeply than this, the ball tilts with it,
/// so that the scale stays visible.
const STEEPEST_VIEW: f32 = -0.4;

/// A small lamp shades the ball, also when the sun is behind it. Its short
/// range keeps the light away from the boat and the water.
const LAMP_OFFSET: Vec3 = Vec3::new(-0.2, 0.28, 0.25);
const LAMP_INTENSITY: f32 = 5_500.0;
const LAMP_RANGE: f32 = 1.0;

/// Part of a camera turn that drags the ball along.
const DRAG: f32 = 0.25;
/// Pull toward north, per second squared.
const STIFFNESS: f32 = 14.0;
/// Slows the swing, per second.
const DAMPING: f32 = 2.5;
/// Longest step of the swing, in seconds.
const MAX_STEP: f32 = 1.0 / 60.0;

/// Swing of the ball around north.
#[derive(Component, Debug, Default, Clone, Copy)]
struct Compass {
    /// Angle between the ball and the true north, in radians.
    swing: f32,
    /// Speed of the swing, in radians per second.
    speed: f32,
    /// Yaw of the camera in the last frame, in radians.
    camera_yaw: Option<f32>,
}

impl Compass {
    fn update(&mut self, camera_yaw: f32, dt: f32) {
        let last_yaw = self.camera_yaw.replace(camera_yaw).unwrap_or(camera_yaw);
        self.swing += DRAG * shortest_turn(last_yaw, camera_yaw);

        // Short steps give the same swing at every frame rate.
        let steps = (dt / MAX_STEP).ceil().clamp(1.0, 30.0);
        let step = (dt / steps).min(MAX_STEP);
        for _ in 0..steps as u32 {
            self.speed -= (STIFFNESS * self.swing + DAMPING * self.speed) * step;
            self.swing += self.speed * step;
        }
    }

    /// Rotation of the ball in the world.
    fn rotation(&self) -> Quat {
        // The mesh has its poles on Z, and its texture starts on +X.
        Quat::from_rotation_y(self.swing - FRAC_PI_2) * Quat::from_rotation_x(-FRAC_PI_2)
    }
}

/// Signed angle from one direction to another, from -PI to PI.
fn shortest_turn(from: f32, to: f32) -> f32 {
    let (sin, cos) = (to - from).sin_cos();
    sin.atan2(cos)
}

pub struct CompassPlugin;

impl Plugin for CompassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "textures/compass.png");
        app.add_observer(attach).add_systems(
            PostUpdate,
            turn.after(follow_boat).before(TransformSystems::Propagate),
        );
    }
}

fn attach(
    camera: On<Add<OrbitCamera>>,
    assets: Res<AssetServer>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Compass"),
        Switch::Compass,
        Compass::default(),
        Mesh3d(meshes.add(Sphere::new(RADIUS).mesh().uv(64, 32))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(assets.load(TEXTURE)),
            // A dim highlight, so that the sun cannot hide the numbers.
            base_color: Color::srgb(0.85, 0.85, 0.85),
            perceptual_roughness: 0.4,
            reflectance: 0.2,
            ..default()
        })),
        Transform::from_translation(POSITION),
        (NotShadowCaster, NotShadowReceiver),
        ChildOf(camera.entity),
    ));
    commands.spawn((
        Name::new("Compass mark"),
        Switch::Compass,
        Mesh3d(meshes.add(Cuboid::new(0.0025, 0.022, 0.0025))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.85, 0.1),
            unlit: true,
            ..default()
        })),
        // In front of the ball, just below the scale.
        Transform::from_translation(POSITION + Vec3::new(0.0, -0.014, RADIUS * 1.02)),
        (NotShadowCaster, NotShadowReceiver),
        ChildOf(camera.entity),
    ));
    commands.spawn((
        Name::new("Compass lamp"),
        Switch::Compass,
        PointLight {
            intensity: LAMP_INTENSITY,
            range: LAMP_RANGE,
            ..default()
        },
        Transform::from_translation(POSITION + LAMP_OFFSET),
        ChildOf(camera.entity),
    ));
}

fn turn(
    time: Res<Time>,
    camera: Single<&Transform, With<OrbitCamera>>,
    compass: Single<(&mut Compass, &mut Transform), Without<OrbitCamera>>,
) {
    let (mut compass, mut transform) = compass.into_inner();
    let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
    compass.update(yaw, time.delta_secs());
    let view = Quat::from_euler(EulerRot::YXZ, yaw, pitch.max(STEEPEST_VIEW), 0.0);
    transform.rotation = view.inverse() * compass.rotation();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Direction, in the mesh frame, of a bearing on the texture.
    fn on_texture(bearing: f32) -> Vec3 {
        let angle = (360.0 - bearing).to_radians();
        Vec3::new(angle.cos(), angle.sin(), 0.0)
    }

    #[test]
    fn the_side_near_the_camera_shows_the_view_direction() {
        let views = [
            (0.0, Vec3::NEG_Z),
            (90.0, Vec3::X),
            (180.0, Vec3::Z),
            (270.0, Vec3::NEG_X),
        ];
        for (bearing, view) in views {
            let side = Compass::default().rotation() * on_texture(bearing);
            assert!(side.distance(-view) < 1e-5, "{bearing}: {side}");
        }
    }

    #[test]
    fn the_ball_swings_and_then_settles_on_north() {
        for fps in [20.0, 60.0, 144.0] {
            let mut compass = Compass::default();
            compass.update(3.0, 1.0 / fps);
            assert_eq!(compass.swing, 0.0);
            // This turn goes through the angle where the yaw changes sign.
            compass.update(-3.0, 1.0 / fps);
            assert!(compass.swing.abs() > 0.02 && compass.swing.abs() < 0.1);
            for _ in 0..(8.0 * fps) as u32 {
                compass.update(-3.0, 1.0 / fps);
            }
            assert!(compass.swing.abs() < 1e-3, "{fps}: {}", compass.swing);
        }
    }
}
