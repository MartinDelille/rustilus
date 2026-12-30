//! An endless world of islands.
//!
//! The world is a grid of large cells with one island in each. A seed decides
//! the shape and the position of every island, so an island is always the same
//! when the boat comes back. Only the islands near the boat exist.

use avian3d::prelude::*;
use bevy::{
    asset::RenderAssetUsages, mesh::PrimitiveTopology, platform::collections::HashSet, prelude::*,
};
use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};

use crate::{boat::Boat, physics::SimulationSet};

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

/// Height of an island, relative to its radius. The slope of the shore is
/// twice this value.
const PEAK: f32 = 0.28;
/// How much the noise moves the shore, relative to the radius.
const COAST_NOISE: f32 = 0.2;
/// How much the noise changes the hills, relative to the height of the island.
const HILL_NOISE: f32 = 0.25;
/// Height of the sea bed around the islands. The keel does not reach it, even
/// between two waves.
const SEA_BED: f32 = -8.0;
/// Number of terrain cells along each side of an island.
const TERRAIN_CELLS: usize = 48;

/// Low, so that a grounded boat can slide back into the water.
const GROUND_FRICTION: f32 = 0.1;

/// Islands appear at this distance from the boat. The haze hides them there,
/// see [`MAX_HAZE_DISTANCE`](crate::ocean::MAX_HAZE_DISTANCE).
pub const LOAD_DISTANCE: f32 = 1900.0;
/// Islands disappear at this distance from the boat.
pub const UNLOAD_DISTANCE: f32 = 2100.0;
/// The boat moves this far before the game looks for new islands.
const UPDATE_DISTANCE: f32 = 50.0;

/// Decides where the islands are and what they look like.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Archipelago {
    pub seed: u64,
}

impl Default for Archipelago {
    fn default() -> Self {
        Self { seed: 1 }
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
            (peak * (dome + hills * dome.max(0.0))).max(SEA_BED)
        };

        // The noise cannot push the slope of the island over the edge.
        let sea_bed_distance = (1.0 - SEA_BED / peak).sqrt() / (1.0 - COAST_NOISE);
        let size = 2.0 * site.radius * sea_bed_distance;
        let coordinate = |index: usize| (index as f32 / TERRAIN_CELLS as f32 - 0.5) * size;
        let heights = (0..=TERRAIN_CELLS)
            .map(|i| {
                (0..=TERRAIN_CELLS)
                    .map(|j| height_at(Vec2::new(coordinate(i), coordinate(j))))
                    .collect()
            })
            .collect();
        Self {
            cell,
            size,
            heights,
        }
    }

    /// Height of the ground at `point` (x, z), relative to the center of the
    /// island. There is no ground outside the grid.
    pub fn height(&self, point: Vec2) -> Option<f32> {
        let grid = (point / self.size + 0.5) * TERRAIN_CELLS as f32;
        let limit = TERRAIN_CELLS as f32;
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
        let coordinate = |index: usize| (index as f32 / TERRAIN_CELLS as f32 - 0.5) * self.size;
        Vec3::new(coordinate(i), self.heights[i][j], coordinate(j))
    }

    fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> {
        (0..TERRAIN_CELLS)
            .flat_map(|i| (0..TERRAIN_CELLS).map(move |j| (i, j)))
            .flat_map(|(i, j)| {
                let (along_x, along_z) = (self.point(i + 1, j), self.point(i, j + 1));
                [
                    [self.point(i, j), along_z, along_x],
                    [along_z, self.point(i + 1, j + 1), along_x],
                ]
            })
    }
}

/// Height of the land at `point` (x, z), if there is an island.
pub fn ground_height<'a>(
    islands: impl IntoIterator<Item = (&'a Island, &'a Transform)>,
    point: Vec2,
) -> Option<f32> {
    islands
        .into_iter()
        .filter_map(|(island, transform)| island.height(point - transform.translation.xz()))
        .reduce(f32::max)
}

pub struct IslandPlugin;

impl Plugin for IslandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Archipelago>()
            .add_systems(FixedUpdate, update_islands.in_set(SimulationSet::Effects));
    }
}

/// Adds the islands that come near the boat and removes those far behind it.
fn update_islands(
    mut commands: Commands,
    archipelago: Res<Archipelago>,
    boat: Single<&Position, With<Boat>>,
    islands: Query<(Entity, &Island, &Transform)>,
    mut last_update: Local<Option<Vec2>>,
) {
    let boat = boat.xz();
    if last_update.is_some_and(|last| last.distance(boat) < UPDATE_DISTANCE) {
        return;
    }
    *last_update = Some(boat);

    let mut loaded = HashSet::new();
    for (entity, island, transform) in &islands {
        if transform.translation.xz().distance(boat) > UNLOAD_DISTANCE {
            commands.entity(entity).despawn();
        } else {
            loaded.insert(island.cell);
        }
    }
    for (cell, site) in archipelago.sites_near(boat, LOAD_DISTANCE) {
        if loaded.contains(&cell) {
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
        app.init_resource::<IslandMaterial>()
            .add_observer(add_model);
    }
}

/// All islands share one material. The colors are in the meshes.
#[derive(Resource)]
struct IslandMaterial(Handle<StandardMaterial>);

impl FromWorld for IslandMaterial {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        Self(materials.add(StandardMaterial {
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        }))
    }
}

fn add_model(
    added: On<Add<Island>>,
    islands: Query<&Island>,
    material: Res<IslandMaterial>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(island) = islands.get(added.entity) else {
        return;
    };
    commands.entity(added.entity).insert((
        Mesh3d(meshes.add(terrain_mesh(island))),
        MeshMaterial3d(material.0.clone()),
    ));
}

fn terrain_mesh(island: &Island) -> Mesh {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    for triangle in island.triangles() {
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
    if height < SAND_HEIGHT {
        Color::srgb(0.85, 0.76, 0.52)
    } else if height > ROCK_HEIGHT || flatness < GRASS_FLATNESS {
        Color::srgb(0.48, 0.45, 0.42)
    } else {
        Color::srgb(0.33, 0.52, 0.22)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Some islands around the start of a world.
    fn islands(seed: u64) -> Vec<(Site, Island)> {
        Archipelago { seed }
            .sites_near(Vec2::ZERO, 700.0)
            .map(|(cell, site)| (site, Island::new(cell, site)))
            .collect()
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
            for (site, island) in islands {
                for step in 0..36 {
                    let direction = Vec2::from_angle(step as f32 * 10f32.to_radians());
                    for distance in [0.0, 20.0, 40.0, 60.0] {
                        let point = direction * distance;
                        let height = island.height(point - site.center);
                        // Deeper than the keel between two waves.
                        assert!(height.is_none_or(|h| h < -4.5), "land at {point}");
                    }
                }
            }
        }
    }

    #[test]
    fn islands_rise_from_the_sea_bed_to_above_the_waves() {
        for (_, island) in (0..20).flat_map(islands) {
            for i in 0..=TERRAIN_CELLS {
                for (x, z) in [(i, 0), (i, TERRAIN_CELLS), (0, i), (TERRAIN_CELLS, i)] {
                    assert_eq!(island.heights[x][z], SEA_BED);
                }
            }
            let peak = island.heights.iter().flatten().copied().fold(0.0, f32::max);
            assert!(peak > 2.1, "peak of {peak} m");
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
    fn the_collider_and_the_model_match_the_heights() {
        for (_, island) in islands(1) {
            let collider = island.collider();
            for i in 0..400 {
                let point = Vec2::new((i as f32 * 0.37).sin(), (i as f32 * 0.73).cos());
                let point = point * island.size * 0.49;
                let height = island.height(point).unwrap();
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
                let height = island.height(center.xz()).unwrap();
                assert!((center.y - height).abs() < 0.01, "at {center}");
                let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]);
                assert!(normal.y > 0.0);
            }
        }
    }
}
