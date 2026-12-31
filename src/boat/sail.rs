//! The sail as a small cloth simulation. It is visual only.
//!
//! The cloth is a triangle of particles in the boat frame. The mast holds one
//! edge and the boom holds another. The wind pushes the rest.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::{
    Boat,
    dynamics::{BoatForces, Boom},
    tuning::BoatTuning,
};
use crate::{debug::Switch, physics::SimulationSet};

/// Number of cells along the mast and along the boom.
const CELLS: usize = 12;
/// The cloth is slightly larger than its frame, so that the wind can fill it.
const SLACK: f32 = 1.03;
/// Push of the wind, in m/s2 per (m/s)2.
const WIND_PUSH: f32 = 0.6;
/// Part of the speed that remains after each step.
const DAMPING: f32 = 0.97;
/// More iterations make the cloth stiffer.
const ITERATIONS: usize = 12;
/// Strength and speed of the small gusts that make a loose sail flutter.
const GUST: f32 = 0.25;
const GUST_SPEED: f32 = 9.0;

/// Two particles that keep the same distance.
struct Link {
    a: usize,
    b: usize,
    length: f32,
}

#[derive(Component)]
struct Cloth {
    positions: Vec<Vec3>,
    /// The speed of a particle is the difference with its previous position.
    previous: Vec<Vec3>,
    links: Vec<Link>,
    triangles: Vec<[usize; 3]>,
}

/// Index of a particle. `row` counts up the mast, `column` counts away from it.
fn index(row: usize, column: usize) -> usize {
    // Rows below this one hold CELLS + 1, CELLS, ... particles.
    row * (2 * CELLS + 3 - row) / 2 + column
}

/// All the particles, as (row, column).
fn particles() -> impl Iterator<Item = (usize, usize)> {
    (0..=CELLS).flat_map(|row| (0..=CELLS - row).map(move |column| (row, column)))
}

impl Cloth {
    fn new(tuning: &BoatTuning, boom_direction: Vec3) -> Self {
        let positions: Vec<Vec3> = particles()
            .map(|(row, column)| frame_position(tuning, boom_direction, row, column))
            .collect();

        let mut pairs = Vec::new();
        let mut triangles = Vec::new();
        for (row, column) in particles().filter(|(row, column)| row + column < CELLS) {
            let here = index(row, column);
            let (right, up) = (index(row, column + 1), index(row + 1, column));
            pairs.extend([(here, right), (here, up), (right, up)]);
            triangles.push([here, right, up]);
            if row + column + 1 < CELLS {
                let diagonal = index(row + 1, column + 1);
                pairs.push((here, diagonal));
                triangles.push([right, diagonal, up]);
            }
        }
        let links = pairs
            .into_iter()
            .map(|(a, b)| Link {
                a,
                b,
                length: positions[a].distance(positions[b]) * SLACK,
            })
            .collect();

        Self {
            previous: positions.clone(),
            positions,
            links,
            triangles,
        }
    }

    fn step(&mut self, tuning: &BoatTuning, boom_direction: Vec3, wind: Vec3, seconds: f32) {
        let mut pushes = vec![Vec3::ZERO; self.positions.len()];
        for triangle in &self.triangles {
            let [a, b, c] = triangle.map(|i| self.positions[i]);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let push = normal * normal.dot(wind) * wind.length() * WIND_PUSH / 3.0;
            for i in triangle {
                pushes[*i] += push;
            }
        }

        for ((position, previous), push) in self
            .positions
            .iter_mut()
            .zip(&mut self.previous)
            .zip(&pushes)
        {
            let movement = (*position - *previous) * DAMPING;
            *previous = *position;
            *position += movement + (*push + Vec3::NEG_Y) * seconds * seconds;
        }

        for _ in 0..ITERATIONS {
            for link in &self.links {
                let gap = self.positions[link.b] - self.positions[link.a];
                let length = gap.length();
                // Cloth can fold, so a link only resists when it is stretched.
                if length > link.length {
                    let correction = gap * (0.5 * (1.0 - link.length / length));
                    self.positions[link.a] += correction;
                    self.positions[link.b] -= correction;
                }
            }
            self.pin(tuning, boom_direction);
        }

        if self.positions.iter().any(|p| !p.is_finite()) {
            *self = Self::new(tuning, boom_direction);
        }
    }

    /// Puts the edges back on the mast and on the boom.
    fn pin(&mut self, tuning: &BoatTuning, boom_direction: Vec3) {
        for i in 0..=CELLS {
            self.positions[index(i, 0)] = frame_position(tuning, boom_direction, i, 0);
            self.positions[index(0, i)] = frame_position(tuning, boom_direction, 0, i);
        }
    }
}

/// Position of a particle when the sail is flat.
fn frame_position(tuning: &BoatTuning, boom_direction: Vec3, row: usize, column: usize) -> Vec3 {
    let (up, along) = (row as f32 / CELLS as f32, column as f32 / CELLS as f32);
    tuning.mast
        + Vec3::Y * (0.08 + up * tuning.sail_height)
        + boom_direction * along * tuning.boom_length
}

pub struct SailPlugin;

impl Plugin for SailPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(add_sail)
            .add_systems(FixedUpdate, move_cloth.in_set(SimulationSet::Effects))
            .add_systems(Update, update_mesh);
    }
}

fn add_sail(
    boat: On<Add<Boat>>,
    tuning: Res<BoatTuning>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cloth = Cloth::new(&tuning, Boom::default().direction());
    commands.spawn((
        Name::new("Sail"),
        Switch::Sail,
        Mesh3d(meshes.add(cloth_mesh(&cloth))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.94, 0.9),
            perceptual_roughness: 0.9,
            double_sided: true,
            cull_mode: None,
            ..default()
        })),
        // The cloth moves outside of its first bounding box.
        bevy::camera::visibility::NoFrustumCulling,
        cloth,
        ChildOf(boat.entity),
    ));
}

fn move_cloth(
    time: Res<Time>,
    tuning: Res<BoatTuning>,
    boats: Query<(&Boom, &BoatForces)>,
    mut cloths: Query<(&mut Cloth, &ChildOf, &Visibility)>,
) {
    for (mut cloth, parent, visibility) in &mut cloths {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let Ok((boom, forces)) = boats.get(parent.parent()) else {
            continue;
        };
        let gust = GUST * (time.elapsed_secs() * GUST_SPEED).sin();
        let wind = Quat::from_rotation_y(gust) * forces.apparent_wind;
        cloth.step(&tuning, boom.direction(), wind, time.delta_secs());
    }
}

fn update_mesh(cloths: Query<(&Cloth, &Mesh3d, &Visibility)>, mut meshes: ResMut<Assets<Mesh>>) {
    for (cloth, mesh, visibility) in &cloths {
        if *visibility == Visibility::Hidden {
            continue;
        }
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, cloth.positions.clone());
            mesh.compute_normals();
        }
    }
}

fn cloth_mesh(cloth: &Cloth) -> Mesh {
    let indices = cloth
        .triangles
        .iter()
        .flat_map(|triangle| triangle.map(|i| i as u32))
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, cloth.positions.clone())
    .with_inserted_indices(Indices::U32(indices))
    .with_computed_normals()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_particle_has_its_own_index() {
        let indices: Vec<usize> = particles()
            .map(|(row, column)| index(row, column))
            .collect();
        assert_eq!(indices, (0..indices.len()).collect::<Vec<_>>());
    }

    #[test]
    fn the_wind_fills_the_sail_on_its_side_and_does_not_tear_it() {
        let tuning = BoatTuning::default();
        let direction = Boom::default().direction();
        for side in [1.0, -1.0] {
            let mut cloth = Cloth::new(&tuning, direction);
            for _ in 0..600 {
                cloth.step(&tuning, direction, Vec3::Z * 8.0 * side, 1.0 / 60.0);
            }
            let belly = cloth.positions[index(4, 4)].z * side;
            assert!((0.1..2.0).contains(&belly), "belly of {belly} m");
            for link in &cloth.links {
                let length = cloth.positions[link.a].distance(cloth.positions[link.b]);
                assert!(length < link.length * 1.2);
            }
        }
    }
}
