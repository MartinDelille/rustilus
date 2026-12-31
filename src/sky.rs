//! Sky dome with moving clouds, and the sun.

use bevy::{
    asset::embedded_asset,
    camera::visibility::NoFrustumCulling,
    light::{DirectionalLightShadowMap, NotShadowCaster},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::{ShaderRef, load_shader_library},
};
use fastnoise_lite::FastNoiseLite;

use crate::{debug::Switch, noise::TileableNoise, quality::GraphicsQuality};

const SHADER: &str = "embedded://rustilus/shaders/sky.wesl";

/// Direction from the world to the sun.
const SUN_DIRECTION: Vec3 = Vec3::new(0.0, 0.142, 0.99);

/// Colors of the sky without the clouds. The water also reflects them.
///
/// The layout matches `SkyColors` in `sky_color.wesl`.
#[derive(Debug, Clone, Copy, ShaderType)]
pub struct SkyColors {
    zenith: Vec4,
    horizon: Vec4,
    /// Color of the sun. The last value is the size of the disc.
    sun: Vec4,
    /// Direction to the sun. The last value is the softness of the disc edge.
    sun_direction: Vec4,
}

impl SkyColors {
    /// Color of the sky at the horizon, where far objects disappear.
    pub fn horizon(&self) -> Color {
        LinearRgba::from_vec4(self.horizon).into()
    }
}

impl Default for SkyColors {
    fn default() -> Self {
        let rgb = |r, g, b| Color::srgb(r, g, b).to_linear().to_vec3();
        Self {
            zenith: rgb(0.402, 0.590, 1.0).extend(1.0),
            horizon: rgb(0.784, 0.765, 0.522).extend(1.0),
            sun: rgb(1.0, 1.0, 0.765).extend(0.088),
            sun_direction: SUN_DIRECTION.normalize().extend(0.172),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct SkyMaterial {
    #[uniform(0)]
    colors: SkyColors,
    #[texture(1)]
    #[sampler(2)]
    clouds: Handle<Image>,
}

impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The camera is inside the dome.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/sky_color.wesl");
        embedded_asset!(app, "shaders/sky.wesl");
        app.add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.859, 0.902, 0.710),
                brightness: 900.0,
                ..default()
            })
            .add_systems(Startup, spawn);
    }
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut images: ResMut<Assets<Image>>,
    quality: Res<GraphicsQuality>,
) {
    commands.insert_resource(DirectionalLightShadowMap {
        size: match *quality {
            GraphicsQuality::High => 2048,
            GraphicsQuality::Low => 1024,
        },
    });
    let clouds = TileableNoise::new(&cloud_noise(), 512).to_image();
    commands.spawn((
        Name::new("Sky"),
        Switch::Sky,
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(4).unwrap())),
        MeshMaterial3d(materials.add(SkyMaterial {
            colors: SkyColors::default(),
            clouds: images.add(clouds),
        })),
        NoFrustumCulling,
        NotShadowCaster,
    ));
    commands.spawn((
        Name::new("Sun"),
        DirectionalLight {
            illuminance: 6_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::default().looking_to(-SUN_DIRECTION, Vec3::Y),
    ));
}

fn cloud_noise() -> FastNoiseLite {
    let mut noise = FastNoiseLite::new();
    noise.set_noise_type(Some(fastnoise_lite::NoiseType::OpenSimplex2S));
    noise.set_fractal_type(Some(fastnoise_lite::FractalType::FBm));
    noise.set_fractal_octaves(Some(5));
    noise
}
