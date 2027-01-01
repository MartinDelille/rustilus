//! An endless world of islands.
//!
//! The world is a grid of large cells with one island in each. A seed decides
//! the shape and the position of every island, so an island is always the same
//! when the boat comes back. Only the islands near the boat and the camera exist.

use avian3d::prelude::*;
use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::visibility::VisibilitySystems,
    ecs::system::SystemParam,
    light::NotShadowCaster,
    mesh::PrimitiveTopology,
    pbr::{ExtendedMaterial, MaterialExtension},
    platform::collections::HashSet,
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    transform::TransformSystems,
};
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};

use crate::{
    boat::Boat,
    camera::{OrbitCamera, Underwater, follow_boat},
    ocean::{self, WaveSettings},
    physics::SimulationSet,
    sea_bed::SeaBedMap,
    waves::Sea,
};

/// Distance between the centers of two cells, in meters.
const SPACING: f32 = 400.0;
/// Smallest distance from an island to the edge of its cell, so that a boat can
/// always pass between two islands.
const CHANNEL: f32 = 15.0;
/// Mean distance from the center of an island to its shore. Small islands are
/// more frequent than large ones.
const RADIUS_RANGE: (f32, f32) = (12.0, 140.0);

/// Position (x, z) and radius of the island of the start cell. The first camera
/// view shows it, about half a minute of sailing away.
const FIRST_ISLAND: (Vec2, f32) = (Vec2::new(65.0, 113.0), 45.0);

/// Height of an island, relative to its radius. Without beaches and cliffs, the
/// slope of the shore is twice this value.
const PEAK: f32 = 0.28;
/// How much the noise moves the shore, relative to the radius.
const COAST_NOISE: f32 = 0.2;
/// How much the noise changes the hills, relative to the height of the island.
const HILL_NOISE: f32 = 0.25;
/// Height of the sea bed around the islands. The keel does not reach it, even
/// between two waves.
pub const SEA_BED: f32 = -8.0;
/// The ground below this height is a separate model, because the opaque water
/// hides it in most sea states. The lowest wave trough there is above it.
const HIDDEN_GROUND: f32 = -2.5;
/// Height of the crests from which the troughs can uncover the hidden ground.
const UNCOVERING_CREST: f32 = 4.0;
/// Heights between which the ground becomes a beach or a cliff.
const SHORE: (f32, f32) = (-2.0, 3.0);
/// Slope of the ground there, relative to the slope without them.
const BEACH_SLOPE: f32 = 0.4;
const CLIFF_SLOPE: f32 = 1.8;
/// An island lower than the first height has no beach, because the waves would
/// cover it. An island higher than the second height has full beaches.
const BEACH_PEAKS: (f32, f32) = (5.0, 11.0);
/// Size of the terrain cells, in meters.
const TERRAIN_CELL_SIZE: f32 = 3.5;
/// Distance from the camera to the edge of the flat sea bed. The water hides the
/// edge.
const SEA_BED_HALF_SIZE: f32 = 200.0;
/// The flat sea bed is this far below the terrain of the islands, so that only
/// one of them is visible.
const SEA_BED_GAP: f32 = 0.05;
const SAND_COLOR: Color = Color::srgb(0.85, 0.76, 0.52);
/// Small islands have smaller terrain cells.
const MIN_TERRAIN_CELLS: usize = 24;

/// Low, so that a grounded boat can slide back into the water.
const GROUND_FRICTION: f32 = 0.1;

/// Islands appear at this distance from the boat or the camera. The haze hides them there,
/// see [`MAX_HAZE_DISTANCE`](crate::ocean::MAX_HAZE_DISTANCE).
pub const LOAD_DISTANCE: f32 = 1900.0;
/// Islands disappear at this distance from the boat and the camera.
pub const UNLOAD_DISTANCE: f32 = 2100.0;
/// The boat or the camera moves this far before the game looks for new islands.
const UPDATE_DISTANCE: f32 = 50.0;

/// Decides where the islands are and what they look like.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Archipelago {
    pub seed: u64,
    /// False for an empty sea.
    pub has_islands: bool,
}

impl Default for Archipelago {
    fn default() -> Self {
        Self {
            seed: 1,
            has_islands: true,
        }
    }
}

/// Position and size of an island, without its terrain.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Site {
    center: Vec2,
    radius: f32,
    noise_seed: i32,
}

impl Archipelago {
    /// The island of a cell.
    fn site(&self, cell: IVec2) -> Site {
        let mut state = scramble(self.seed);
        state = scramble(state ^ u64::from(cell.x as u32));
        state = scramble(state ^ u64::from(cell.y as u32));
        let mut random = || {
            state = scramble(state);
            // The 24 high bits are the ones that fit in an f32.
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        let noise_seed = (random() * 1e6) as i32;
        if cell == IVec2::ZERO {
            let (center, radius) = FIRST_ISLAND;
            return Site {
                center,
                radius,
                noise_seed,
            };
        }
        // Each doubling of the radius has the same probability.
        let (smallest, largest) = RADIUS_RANGE;
        let radius = smallest * (largest / smallest).powf(random());
        // A small island has more room to move in its cell.
        let max_offset = SPACING / 2.0 - CHANNEL - radius / (1.0 - COAST_NOISE);
        let offset = Vec2::new(random(), random()) * 2.0 - 1.0;
        Site {
            center: cell.as_vec2() * SPACING + offset * max_offset,
            radius,
            noise_seed,
        }
    }

    /// Creates the islands closer to `point` (x, z) than `distance`.
    #[cfg(test)]
    pub fn islands_near(&self, point: Vec2, distance: f32) -> Vec<Island> {
        self.sites_near(point, distance)
            .map(|(cell, site)| Island::new(cell, site))
            .collect()
    }

    /// Cells with an island closer to `point` (x, z) than `distance`.
    fn sites_near(&self, point: Vec2, distance: f32) -> impl Iterator<Item = (IVec2, Site)> {
        let reach = Vec2::splat(distance + SPACING / 2.0);
        let first = ((point - reach) / SPACING).round().as_ivec2();
        let last = ((point + reach) / SPACING).round().as_ivec2();
        (first.x..=last.x)
            .flat_map(move |x| (first.y..=last.y).map(move |y| IVec2::new(x, y)))
            .map(|cell| (cell, self.site(cell)))
            .filter(move |(_, site)| site.center.distance(point) < distance)
    }
}

/// Mixes the bits of a number (the SplitMix64 generator).
fn scramble(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The terrain of one island: a square grid of heights around its center.
///
/// The collider and the model both split each cell along the diagonal from
/// (x, z + 1) to (x + 1, z), so the player sees the exact ground.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Island {
    cell: IVec2,
    /// Position of the center (x, z).
    center: Vec2,
    /// Length of the side of the grid, in meters.
    size: f32,
    /// The outer index is along X, the inner index is along Z.
    heights: Vec<Vec<f32>>,
}

impl Island {
    fn new(cell: IVec2, site: Site) -> Self {
        let mut noise = FastNoiseLite::with_seed(site.noise_seed);
        noise.set_noise_type(Some(NoiseType::OpenSimplex2));
        noise.set_fractal_type(Some(FractalType::FBm));
        noise.set_fractal_octaves(Some(4));
        noise.set_frequency(Some(1.0));

        let peak = site.radius * PEAK;
        let height_at = |point: Vec2| {
            let p = point / site.radius;
            let coast = noise.get_noise_2d(p.x, p.y) * COAST_NOISE;
            let distance = p.length() * (1.0 + coast);
            let dome = 1.0 - distance * distance;
            // Far away from the coast noise, so that the two are not alike.
            let hills = noise.get_noise_2d(p.x * 2.0 + 50.0, p.y * 2.0) * HILL_NOISE;
            let height = peak * (dome + hills * dome.max(0.0));

            // Far away from the other noises, for the same reason.
            let beach = noise.get_noise_2d(p.x + 100.0, p.y);
            let beach =
                smoothstep(-0.2, 0.15, beach) * smoothstep(BEACH_PEAKS.0, BEACH_PEAKS.1, peak);
            let slope = CLIFF_SLOPE.lerp(BEACH_SLOPE, beach);
            shape_shore(height, slope).max(SEA_BED)
        };

        // The noise cannot push the slope of the island over the edge.
        // A beach makes the way down longer.
        let lowest = SEA_BED - SHORE.0 + SHORE.0 / BEACH_SLOPE;
        let sea_bed_distance = (1.0 - lowest / peak).sqrt() / (1.0 - COAST_NOISE);
        let size = 2.0 * site.radius * sea_bed_distance;
        let cells = ((size / TERRAIN_CELL_SIZE) as usize).max(MIN_TERRAIN_CELLS);
        let coordinate = |index: usize| (index as f32 / cells as f32 - 0.5) * size;
        let heights = (0..=cells)
            .map(|i| {
                (0..=cells)
                    .map(|j| height_at(Vec2::new(coordinate(i), coordinate(j))))
                    .collect()
            })
            .collect();
        Self {
            cell,
            center: site.center,
            size,
            heights,
        }
    }

    pub fn center(&self) -> Vec2 {
        self.center
    }

    /// Length of the side of the terrain, in meters.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Number of terrain cells along each side.
    fn cells(&self) -> usize {
        self.heights.len() - 1
    }

    /// Height of the ground at the world position `point` (x, z). There is no
    /// ground outside the grid.
    pub fn height(&self, point: Vec2) -> Option<f32> {
        let point = point - self.center;
        let limit = self.cells() as f32;
        let grid = (point / self.size + 0.5) * limit;
        if !(0.0..=limit).contains(&grid.x) || !(0.0..=limit).contains(&grid.y) {
            return None;
        }
        let corner = grid.floor().min(Vec2::splat(limit - 1.0));
        let (u, v) = (grid - corner).into();
        let (i, j) = (corner.x as usize, corner.y as usize);
        let (along_x, along_z) = (self.heights[i + 1][j], self.heights[i][j + 1]);
        Some(if u + v <= 1.0 {
            let start = self.heights[i][j];
            start + u * (along_x - start) + v * (along_z - start)
        } else {
            let end = self.heights[i + 1][j + 1];
            end + (1.0 - u) * (along_z - end) + (1.0 - v) * (along_x - end)
        })
    }

    fn collider(&self) -> Collider {
        Collider::heightfield(self.heights.clone(), Vec3::new(self.size, 1.0, self.size))
    }

    fn point(&self, i: usize, j: usize) -> Vec3 {
        let coordinate = |index: usize| (index as f32 / self.cells() as f32 - 0.5) * self.size;
        Vec3::new(coordinate(i), self.heights[i][j], coordinate(j))
    }

    fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> {
        let cells = self.cells();
        (0..cells)
            .flat_map(move |i| (0..cells).map(move |j| (i, j)))
            .flat_map(|(i, j)| {
                let (along_x, along_z) = (self.point(i + 1, j), self.point(i, j + 1));
                [
                    [self.point(i, j), along_z, along_x],
                    [along_z, self.point(i + 1, j + 1), along_x],
                ]
            })
    }
}

fn smoothstep(start: f32, end: f32, value: f32) -> f32 {
    let t = ((value - start) / (end - start)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Changes the slope of the ground between the two heights of [`SHORE`]. The
/// coast stays in place, and the ground above and below moves up or down.
fn shape_shore(height: f32, slope: f32) -> f32 {
    let shaped = height * slope;
    let end = if height > 0.0 { SHORE.1 } else { SHORE.0 };
    if shaped.abs() < end.abs() {
        shaped
    } else {
        end + height - end / slope
    }
}

/// The ground of the whole world: the islands and the sea bed between them.
#[derive(SystemParam)]
pub struct Ground<'w, 's> {
    islands: Query<'w, 's, &'static Island>,
}

impl Ground<'_, '_> {
    /// Height of the ground at `point` (x, z).
    pub fn height(&self, point: Vec2) -> f32 {
        self.islands
            .iter()
            .filter_map(|island| island.height(point))
            .fold(SEA_BED, f32::max)
    }
}

pub struct IslandPlugin;

impl Plugin for IslandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Archipelago>()
            .add_systems(FixedUpdate, update_islands.in_set(SimulationSet::Effects))
            // Also while the simulation is paused.
            .add_systems(
                Update,
                update_islands.run_if(resource_changed::<Archipelago>),
            );
    }
}

/// The game keeps the islands around the entities with this component: the boat
/// and the camera.
#[derive(Component, Debug, Default)]
pub struct IslandLoader {
    last_update: Option<Vec2>,
}

impl IslandLoader {
    /// Returns true if `position` is new or far from the last update.
    fn update(&mut self, position: Vec2) -> bool {
        let is_near = |last: Vec2| last.distance(position) < UPDATE_DISTANCE;
        if self.last_update.is_some_and(is_near) {
            return false;
        }
        self.last_update = Some(position);
        true
    }
}

/// Adds the islands that come near a loader and removes those far from all of
/// them.
fn update_islands(
    mut commands: Commands,
    archipelago: Res<Archipelago>,
    mut loaders: Query<(&Transform, &mut IslandLoader)>,
    islands: Query<(Entity, &Island)>,
) {
    let mut has_moved = archipelago.is_changed();
    let mut positions = Vec::new();
    for (transform, mut loader) in &mut loaders {
        let position = transform.translation.xz();
        has_moved |= loader.update(position);
        positions.push(position);
    }
    if !has_moved {
        return;
    }

    if !archipelago.has_islands {
        for (entity, _) in &islands {
            commands.entity(entity).despawn();
        }
        return;
    }

    let mut loaded = HashSet::new();
    for (entity, island) in &islands {
        let is_far = |position: &Vec2| island.center.distance(*position) > UNLOAD_DISTANCE;
        if positions.iter().all(is_far) {
            commands.entity(entity).despawn();
        } else {
            loaded.insert(island.cell);
        }
    }
    let sites = positions
        .iter()
        .flat_map(|position| archipelago.sites_near(*position, LOAD_DISTANCE));
    for (cell, site) in sites {
        if !loaded.insert(cell) {
            continue;
        }
        let island = Island::new(cell, site);
        commands.spawn((
            Name::new("Island"),
            Transform::from_xyz(site.center.x, 0.0, site.center.y),
            RigidBody::Static,
            island.collider(),
            Friction::new(GROUND_FRICTION).with_combine_rule(CoefficientCombine::Min),
            island,
        ));
    }
}

/// Shows the islands with flat triangles and plain colors.
pub struct IslandModelPlugin;

impl Plugin for IslandModelPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/island.wesl");
        app.add_plugins(MaterialPlugin::<IslandMaterial>::default())
            .init_resource::<SharedMaterial>()
            .add_observer(add_model)
            .add_systems(Startup, spawn_sea_bed)
            .add_systems(
                PostUpdate,
                (
                    show_hidden_ground
                        .run_if(resource_changed::<Sea>.or_else(resource_changed::<Underwater>)),
                    move_sea_bed,
                )
                    .after(follow_boat)
                    .before(VisibilitySystems::VisibilityPropagate)
                    .before(TransformSystems::Propagate),
            )
            .add_systems(PostUpdate, update_shores.after(ocean::update_waves));
    }
}

/// The standard material, with wet sand and foam near the water.
type IslandMaterial = ExtendedMaterial<StandardMaterial, ShoreExtension>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct ShoreExtension {
    /// The first 100 bindings are for the standard material.
    #[uniform(100)]
    waves: WaveSettings,
    #[texture(101)]
    #[sampler(102)]
    sea_bed: Handle<Image>,
}

impl MaterialExtension for ShoreExtension {
    fn fragment_shader() -> ShaderRef {
        "embedded://rustilus/shaders/island.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }
}

/// All islands share one material. The colors are in the meshes.
#[derive(Resource)]
struct SharedMaterial(Handle<IslandMaterial>);

impl FromWorld for SharedMaterial {
    fn from_world(world: &mut World) -> Self {
        let sea_bed = world.get_resource_or_init::<SeaBedMap>().image.clone();
        let mut materials = world.resource_mut::<Assets<IslandMaterial>>();
        Self(materials.add(ExtendedMaterial {
            base: StandardMaterial {
                perceptual_roughness: 1.0,
                reflectance: 0.1,
                ..default()
            },
            extension: ShoreExtension {
                waves: WaveSettings::default(),
                sea_bed,
            },
        }))
    }
}

/// The part of the model below [`HIDDEN_GROUND`].
#[derive(Component)]
struct HiddenGround;

/// Gives the islands the same waves as the water.
fn update_shores(
    waves: Res<WaveSettings>,
    shared: Res<SharedMaterial>,
    mut materials: ResMut<Assets<IslandMaterial>>,
) {
    if let Some(mut material) = materials.get_mut(&shared.0) {
        material.extension.waves = *waves;
    }
}

fn add_model(
    added: On<Add<Island>>,
    islands: Query<&Island>,
    material: Res<SharedMaterial>,
    sea: Res<Sea>,
    underwater: Res<Underwater>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(island) = islands.get(added.entity) else {
        return;
    };
    commands.entity(added.entity).insert((
        Mesh3d(meshes.add(terrain_mesh(island, false))),
        MeshMaterial3d(material.0.clone()),
        children![(
            HiddenGround,
            Mesh3d(meshes.add(terrain_mesh(island, true))),
            MeshMaterial3d(material.0.clone()),
            hidden_ground_visibility(&sea, &underwater),
        )],
    ));
}

fn hidden_ground_visibility(sea: &Sea, underwater: &Underwater) -> Visibility {
    if underwater.0 || sea.highest_crest() > UNCOVERING_CREST {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Draws the hidden ground only when the sea can uncover it, or when the camera
/// is under water.
fn show_hidden_ground(
    sea: Res<Sea>,
    underwater: Res<Underwater>,
    mut grounds: Query<&mut Visibility, With<HiddenGround>>,
) {
    for mut visibility in &mut grounds {
        visibility.set_if_neq(hidden_ground_visibility(&sea, &underwater));
    }
}

/// The flat sand between the islands.
#[derive(Component)]
struct SeaBed;

fn spawn_sea_bed(
    mut commands: Commands,
    material: Res<SharedMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let plane = Plane3d::new(Vec3::Y, Vec2::splat(SEA_BED_HALF_SIZE)).mesh();
    let mesh = plane.build();
    let colors = vec![SAND_COLOR.to_linear().to_f32_array(); mesh.count_vertices()];
    commands.spawn((
        Name::new("Sea bed"),
        SeaBed,
        HiddenGround,
        Mesh3d(meshes.add(mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors))),
        MeshMaterial3d(material.0.clone()),
        Visibility::Hidden,
        NotShadowCaster,
    ));
}

/// Keeps the sea bed below the camera.
fn move_sea_bed(
    camera: Single<&OrbitCamera>,
    boat: Single<&Transform, (With<Boat>, Without<SeaBed>)>,
    mut sea_bed: Single<&mut Transform, With<SeaBed>>,
) {
    let center = camera.detail_center(boat.translation);
    sea_bed.translation = center.with_y(SEA_BED - SEA_BED_GAP);
}

/// The ground that the water always hides in a normal sea, or the other ground.
fn terrain_mesh(island: &Island, is_hidden: bool) -> Mesh {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let is_in_mesh =
        |triangle: &[Vec3; 3]| triangle.iter().all(|p| p.y <= HIDDEN_GROUND) == is_hidden;
    for triangle in island.triangles().filter(is_in_mesh) {
        let color = ground_color(triangle).to_linear().to_f32_array();
        positions.extend(triangle);
        colors.extend([color; 3]);
    }
    // Each triangle has its own vertices, so the edges stay sharp.
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; positions.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_computed_flat_normals()
}

fn ground_color([a, b, c]: [Vec3; 3]) -> Color {
    /// Above the highest wave.
    const SAND_HEIGHT: f32 = 2.5;
    const ROCK_HEIGHT: f32 = 20.0;
    /// Vertical part of the normal. Steeper ground is rock.
    const GRASS_FLATNESS: f32 = 0.8;

    let height = (a.y + b.y + c.y) / 3.0;
    let flatness = (b - a).cross(c - a).normalize().y;
    if height > ROCK_HEIGHT || flatness < GRASS_FLATNESS {
        Color::srgb(0.48, 0.45, 0.42)
    } else if height < SAND_HEIGHT {
        SAND_COLOR
    } else {
        Color::srgb(0.33, 0.52, 0.22)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waves::SeaState;

    /// Some islands around the start of a world.
    fn islands(seed: u64) -> Vec<Island> {
        Archipelago { seed, ..default() }.islands_near(Vec2::ZERO, 700.0)
    }

    #[test]
    fn the_seed_decides_the_world() {
        assert_eq!(islands(1), islands(1));
        assert_ne!(islands(1), islands(2));
    }

    #[test]
    fn the_start_is_in_open_water() {
        for seed in 0..20 {
            let islands = islands(seed);
            assert!(!islands.is_empty());
            for island in islands {
                for step in 0..36 {
                    let direction = Vec2::from_angle(step as f32 * 10f32.to_radians());
                    for distance in [0.0, 20.0, 40.0, 60.0] {
                        let point = direction * distance;
                        let height = island.height(point);
                        // Deeper than the keel between two waves.
                        assert!(height.is_none_or(|h| h < -4.5), "land at {point}");
                    }
                }
            }
        }
    }

    #[test]
    fn islands_rise_from_the_sea_bed_to_above_the_waves() {
        for island in (0..20).flat_map(islands) {
            let last = island.cells();
            for i in 0..=last {
                for (x, z) in [(i, 0), (i, last), (0, i), (last, i)] {
                    assert_eq!(island.heights[x][z], SEA_BED);
                }
            }
            let peak = island.heights.iter().flatten().copied().fold(0.0, f32::max);
            assert!(peak > 2.1, "peak of {peak} m");
        }
    }

    #[test]
    fn the_hidden_ground_is_visible_when_the_sea_can_uncover_it() {
        for sea in SeaState::ALL.map(Sea::new) {
            let is_hidden =
                hidden_ground_visibility(&sea, &Underwater(false)) == Visibility::Hidden;
            let trough = sea.deepest_trough(HIDDEN_GROUND);
            assert!(!is_hidden || trough < -HIDDEN_GROUND, "{:?}", sea.state);
        }
        for (state, expected) in [
            (SeaState::Moderate, Visibility::Hidden),
            (SeaState::Tempest, Visibility::Inherited),
        ] {
            assert_eq!(
                hidden_ground_visibility(&Sea::new(state), &Underwater(false)),
                expected
            );
        }

        for island in islands(1) {
            let all = island.triangles().count();
            let [shown, hidden] =
                [false, true].map(|part| terrain_mesh(&island, part).count_vertices() / 3);
            assert!(shown > 0 && hidden > 0);
            assert_eq!(shown + hidden, all);
        }
    }

    #[test]
    fn islands_have_very_different_sizes() {
        let sites: Vec<_> = Archipelago::default()
            .sites_near(Vec2::ZERO, LOAD_DISTANCE)
            .collect();
        let share = |range: std::ops::Range<f32>| {
            let count = sites.iter().filter(|(_, s)| range.contains(&s.radius));
            count.count() as f32 / sites.len() as f32
        };
        assert!(share(0.0..30.0) > 0.2);
        assert!(share(80.0..200.0) > 0.1);
    }

    #[test]
    fn the_shore_has_no_steps() {
        for slope in [BEACH_SLOPE, 1.0, CLIFF_SLOPE] {
            assert_eq!(shape_shore(0.0, slope), 0.0);
            for i in -1000..1000 {
                let height = i as f32 * 0.02;
                let rise = shape_shore(height + 0.02, slope) - shape_shore(height, slope);
                assert!(rise > 0.0 && rise < 0.02 * CLIFF_SLOPE + 1e-4);
            }
        }
    }

    #[test]
    fn the_collider_and_the_model_match_the_heights() {
        for island in islands(1) {
            let collider = island.collider();
            for i in 0..400 {
                let point = Vec2::new((i as f32 * 0.37).sin(), (i as f32 * 0.73).cos());
                let point = point * island.size * 0.49;
                let height = island.height(island.center + point).unwrap();
                let (distance, _) = collider
                    .cast_ray(
                        Vec3::ZERO,
                        Quat::IDENTITY,
                        Vec3::new(point.x, 100.0, point.y),
                        Vec3::NEG_Y,
                        200.0,
                        true,
                    )
                    .unwrap();
                assert!((100.0 - distance - height).abs() < 0.01, "at {point}");
            }
            for triangle in island.triangles() {
                let center = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
                let height = island.height(island.center + center.xz()).unwrap();
                assert!((center.y - height).abs() < 0.01, "at {center}");
                let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]);
                assert!(normal.y > 0.0);
            }
        }
    }
}
