//! The water surface.
//!
//! One grid follows the boat or the free camera. Its cells are small near the
//! center and large near the horizon. The vertex shader moves the grid with the
//! waves.

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::{ShaderRef, load_shader_library},
    transform::TransformSystems,
};
use fastnoise_lite::FastNoiseLite;

use crate::{
    boat::Boat,
    camera::{OrbitCamera, Underwater},
    debug::Switch,
    noise::TileableNoise,
    quality::GraphicsQuality,
    sea_bed::SeaBedMap,
    sky::SkyColors,
    wake::WakeSettings,
    waves::{Sea, WAVES, Wave},
};

const SHADER: &str = "embedded://rustilus/shaders/water.wesl";

/// Distance from the center of the grid to its edge, before scaling.
const HALF_SIZE: f32 = 600.0;
/// Size of the cells at the center, relative to a regular grid.
const CENTER_DENSITY: f32 = 0.15;
/// Distance from the boat at which the waves are flat, before scaling.
const WAVE_DISTANCE: f32 = 150.0;
/// Height of the highest crests when their foam appears, and when it is complete.
const FOAMING_CRESTS: (f32, f32) = (3.0, 12.0);
/// Longer waves are visible farther away, in proportion to their length.
const LONG_WAVE: f32 = 53.0;
/// Camera distance at which the grid has its original size.
const REFERENCE_CAMERA_DISTANCE: f32 = 15.0;

/// Largest distance at which the haze hides everything. The islands do not exist
/// much farther away.
pub const MAX_HAZE_DISTANCE: f32 = 1500.0;
/// Distance at which the haze starts, relative to its end.
const HAZE_START: f32 = 0.2;
/// Color of the water around a camera that is under the surface.
const UNDERWATER_COLOR: Color = Color::srgb(0.05, 0.42, 0.52);
/// Distance at which nothing is visible under water.
const UNDERWATER_VIEW: f32 = 90.0;
/// The same distance for a camera that is far from the boat, relative to the
/// distance of the boat. The boat stays visible, and the edge of the sea bed is hidden.
const UNDERWATER_BOAT_VIEW: f32 = 1.6;

/// The waves for the shaders. The layout matches `WaveSettings` in `waves.wesl`.
#[derive(Resource, Debug, Clone, Copy, ShaderType)]
pub struct WaveSettings {
    /// For each wave: direction x, direction z, steepness, wavelength.
    waves: [Vec4; WAVES.len()],
    /// Center of the waves (x, z), wave distance, time.
    view: Vec4,
    /// See [`SeaBedMap::settings`].
    sea_bed: Vec4,
    /// Scale and rate of the [`Profile`](crate::waves::Profile), height of the
    /// highest crest, distance at which all the waves are flat.
    sea: Vec4,
    /// Ground above this height stays dry, amount of foam on the crests.
    storm: Vec4,
}

impl Default for WaveSettings {
    fn default() -> Self {
        Self {
            waves: WAVES.map(wave_to_vec4),
            // The wave distance cannot be 0.
            view: Vec4::Z,
            sea_bed: Vec4::ONE,
            sea: Vec4::ONE,
            storm: Vec4::ZERO,
        }
    }
}

fn wave_to_vec4(wave: Wave) -> Vec4 {
    let direction = Vec2::from_angle(wave.angle);
    Vec4::new(direction.x, direction.y, wave.steepness, wave.wavelength)
}

/// The layout matches `WaterSettings` in `water.wesl`.
#[derive(Debug, Clone, Copy, ShaderType)]
struct WaterSettings {
    deep_color: Vec4,
    shallow_color: Vec4,
    /// Color of the water above the sand near the shore.
    lagoon_color: Vec4,
    /// Color of the sand under the water.
    sand_color: Vec4,
    /// Distances from the camera at which the haze starts and ends.
    haze: Vec4,
    haze_color: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct WaterMaterial {
    #[uniform(0)]
    settings: WaterSettings,
    #[uniform(1)]
    sky: SkyColors,
    #[texture(2)]
    #[sampler(3)]
    ripples: Handle<Image>,
    #[uniform(4)]
    waves: WaveSettings,
    #[texture(5)]
    #[sampler(6)]
    sea_bed: Handle<Image>,
    #[uniform(7)]
    wake: WakeSettings,
}

impl Material for WaterMaterial {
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
        // The free camera can look at the surface from below.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Ocean;

pub struct OceanPlugin;

impl Plugin for OceanPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/waves.wesl");
        embedded_asset!(app, "shaders/water.wesl");
        app.add_plugins(MaterialPlugin::<WaterMaterial>::default())
            .init_resource::<WaveSettings>()
            .add_systems(Startup, spawn)
            .add_systems(
                PostUpdate,
                (update_waves, follow_boat)
                    .chain()
                    .before(TransformSystems::Propagate),
            );
    }
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
    mut images: ResMut<Assets<Image>>,
    sea_bed: Res<SeaBedMap>,
    quality: Res<GraphicsQuality>,
) {
    let half_cells = match *quality {
        GraphicsQuality::High => 200,
        GraphicsQuality::Low => 100,
    };
    let ripples = TileableNoise::new(&ripple_noise(), 256).to_normal_map(12.0);
    commands.spawn((
        Name::new("Ocean"),
        Switch::Water,
        Ocean,
        Mesh3d(meshes.add(ocean_grid(half_cells))),
        MeshMaterial3d(materials.add(WaterMaterial {
            settings: WaterSettings {
                deep_color: Color::srgb(0.03, 0.30, 0.42).to_linear().to_vec4(),
                shallow_color: Color::srgb(0.0, 0.553, 0.651).to_linear().to_vec4(),
                lagoon_color: Color::srgb(0.18, 0.78, 0.74).to_linear().to_vec4(),
                sand_color: Color::srgb(0.72, 0.70, 0.52).to_linear().to_vec4(),
                haze: Vec4::ZERO,
                haze_color: Vec4::ZERO,
            },
            sky: SkyColors::default(),
            ripples: images.add(ripples),
            waves: WaveSettings::default(),
            sea_bed: sea_bed.image.clone(),
            wake: WakeSettings::default(),
        })),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// Size of the water grid, relative to its original size.
fn grid_scale(camera: &OrbitCamera) -> f32 {
    (camera.view_distance() / REFERENCE_CAMERA_DISTANCE).max(1.0)
}

/// What hides the far objects: the haze of the air, or the water around the camera.
#[derive(Debug, Clone, Copy)]
pub struct Haze {
    pub color: Color,
    /// Distances from the camera at which the haze starts and ends.
    pub start: f32,
    pub end: f32,
}

/// The water, the islands and the sky use the same haze. It ends before the edge
/// of the grid.
pub fn haze(camera: &OrbitCamera, underwater: &Underwater) -> Haze {
    if underwater.0 {
        let to_boat = camera.free.map_or(camera.distance, |_| 0.0);
        return Haze {
            color: UNDERWATER_COLOR,
            start: 0.0,
            end: UNDERWATER_VIEW.max(UNDERWATER_BOAT_VIEW * to_boat),
        };
    }
    let end = (HALF_SIZE * grid_scale(camera)).min(MAX_HAZE_DISTANCE);
    Haze {
        color: SkyColors::default().horizon(),
        start: end * HAZE_START,
        end,
    }
}

/// Prepares the waves of this frame for the shaders.
pub(crate) fn update_waves(
    time: Res<Time<Fixed>>,
    camera: Single<&OrbitCamera>,
    boat: Single<&Transform, With<Boat>>,
    sea: Res<Sea>,
    sea_bed: Res<SeaBedMap>,
    mut waves: ResMut<WaveSettings>,
) {
    // The physics engine shows bodies between their two last steps, so the water
    // must use the same delay.
    let time = time.elapsed_secs() - time.timestep().as_secs_f32() + time.overstep().as_secs_f32();
    let center = camera.detail_center(boat.translation);
    waves.waves = sea.waves().map(wave_to_vec4);
    let distance = WAVE_DISTANCE * grid_scale(&camera);
    waves.view = Vec4::new(center.x, center.z, distance, time);
    let longest = sea
        .waves()
        .iter()
        .filter(|wave| wave.steepness > 0.0)
        .map(|wave| wave.wavelength)
        .fold(LONG_WAVE, f32::max);
    let (profile, crest) = (sea.profile(), sea.highest_crest());
    let reach = distance * longest / LONG_WAVE;
    waves.sea = Vec4::new(profile.scale, profile.rate, crest, reach);
    let foam = FOAMING_CRESTS.0.max(crest).min(FOAMING_CRESTS.1) - FOAMING_CRESTS.0;
    let foam = foam / (FOAMING_CRESTS.1 - FOAMING_CRESTS.0);
    waves.storm = Vec4::new(sea.flood_height(), foam, 0.0, 0.0);
    waves.sea_bed = sea_bed.settings();
}

/// Moves the grid under the boat, or under the free camera, and grows it when the camera is far away.
fn follow_boat(
    camera: Single<&OrbitCamera>,
    boat: Single<&Transform, With<Boat>>,
    ocean: Single<(&mut Transform, &MeshMaterial3d<WaterMaterial>), (With<Ocean>, Without<Boat>)>,
    waves: Res<WaveSettings>,
    wake: Res<WakeSettings>,
    underwater: Res<Underwater>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    let (mut transform, material) = ocean.into_inner();
    let scale = grid_scale(&camera);
    transform.translation = camera.detail_center(boat.translation).with_y(0.0);
    transform.scale = Vec3::new(scale, 1.0, scale);

    if let Some(mut material) = materials.get_mut(&material.0) {
        let haze = haze(&camera, &underwater);
        material.settings.haze = Vec4::new(haze.start, haze.end, 0.0, 0.0);
        material.settings.haze_color = haze.color.to_linear().to_vec4();
        material.waves = *waves;
        material.wake = *wake;
    }
}

/// `half_cells` is the number of cells from the center of the grid to its edge.
fn ocean_grid(half_cells: i32) -> Mesh {
    let coordinate = |index: i32| {
        let u = index as f32 / half_cells as f32;
        HALF_SIZE * u * (CENTER_DENSITY + (1.0 - CENTER_DENSITY) * u.powi(4))
    };
    let side = (2 * half_cells + 1) as u32;
    let positions: Vec<[f32; 3]> = (-half_cells..=half_cells)
        .flat_map(|row| {
            (-half_cells..=half_cells).map(move |column| [coordinate(column), 0.0, coordinate(row)])
        })
        .collect();
    let indices = (0..side - 1)
        .flat_map(|row| (0..side - 1).map(move |column| row * side + column))
        .flat_map(|corner| {
            [
                corner,
                corner + side,
                corner + 1,
                corner + 1,
                corner + side,
                corner + side + 1,
            ]
        })
        .collect();

    // The shader stores the rest position of the water in the UV channel.
    let uvs = vec![[0.0f32; 2]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0f32, 1.0, 0.0]; positions.len()],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

fn ripple_noise() -> FastNoiseLite {
    let mut noise = FastNoiseLite::new();
    noise.set_noise_type(Some(fastnoise_lite::NoiseType::Perlin));
    noise.set_fractal_type(Some(fastnoise_lite::FractalType::Ridged));
    noise.set_fractal_octaves(Some(5));
    noise
}
