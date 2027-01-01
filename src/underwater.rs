//! What the player sees through the water: the image waves, the colors turn blue,
//! and the light of the sun falls in rays.
//!
//! The effect is a pass over the finished image, without the interface. The pass
//! exists only while the camera is under the surface.

use bevy::{
    asset::embedded_asset,
    core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
    prelude::*,
    render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType},
    shader::ShaderRef,
};

use crate::{
    camera::{OrbitCamera, Underwater, follow_boat},
    sky::SUN_DIRECTION,
};

/// How much the water bends the light.
const REFRACTION: f32 = 1.33;

/// The layout matches `UnderwaterView` in `underwater.wesl`.
#[derive(Component, ExtractComponent, Debug, Clone, Copy, Default, ShaderType)]
#[extract_app(RenderApp)]
struct UnderwaterView {
    /// Directions from the center of the image to its right edge and its top edge,
    /// for a distance of 1 to the image.
    right: Vec4,
    up: Vec4,
    /// Direction of the view. The last value is the time, in seconds.
    forward: Vec4,
    /// Direction to the sun, as it appears under water. The last value is the
    /// width of the image, relative to its height.
    sun: Vec4,
}

impl FullscreenMaterial for UnderwaterView {
    fn fragment_shader() -> ShaderRef {
        "embedded://rustilus/shaders/underwater.wesl".into()
    }
}

pub struct UnderwaterPlugin;

impl Plugin for UnderwaterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/underwater.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<UnderwaterView>::default())
            .add_systems(PostUpdate, update_view.after(follow_boat));
    }
}

fn update_view(
    mut commands: Commands,
    time: Res<Time>,
    underwater: Res<Underwater>,
    camera: Single<(Entity, &Transform, &Projection, Has<UnderwaterView>), With<OrbitCamera>>,
) {
    let (entity, transform, projection, has_view) = *camera;
    if !underwater.0 {
        if has_view {
            commands.entity(entity).remove::<UnderwaterView>();
        }
        return;
    }
    let Projection::Perspective(lens) = projection else {
        return;
    };
    let height = (lens.fov / 2.0).tan();
    commands.entity(entity).insert(UnderwaterView {
        right: (transform.right() * height * lens.aspect_ratio).extend(0.0),
        up: (transform.up() * height).extend(0.0),
        forward: transform.forward().extend(time.elapsed_secs_wrapped()),
        sun: bend(SUN_DIRECTION).extend(lens.aspect_ratio),
    });
}

/// Direction under water of something that is in the direction `above` in the air.
fn bend(above: Vec3) -> Vec3 {
    let side = above.normalize().with_y(0.0) / REFRACTION;
    side.with_y((1.0 - side.length_squared()).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_low_sun_appears_higher_under_water() {
        let sun = bend(SUN_DIRECTION);
        assert!((sun.length() - 1.0).abs() < 1e-5);
        assert!(sun.y > SUN_DIRECTION.normalize().y + 0.3);
        assert!(bend(Vec3::Y).distance(Vec3::Y) < 1e-5);
    }
}
