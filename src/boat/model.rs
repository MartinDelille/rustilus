//! Shows the boat as simple shapes.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::{Boat, controls::Helm, dynamics::Boom, tuning::BoatTuning};

#[derive(Component)]
struct BoomModel;

#[derive(Component)]
struct RudderModel;

pub struct BoatModelPlugin;

impl Plugin for BoatModelPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(add_model)
            .add_systems(Update, (turn_boom, turn_rudder));
    }
}

fn add_model(
    boat: On<Add<Boat>>,
    tuning: Res<BoatTuning>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let hull = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.16, 0.1),
        perceptual_roughness: 0.4,
        ..default()
    });
    let deck = materials.add(Color::srgb(0.72, 0.52, 0.32));
    let cabin = materials.add(Color::srgb(0.92, 0.92, 0.88));
    let dark = materials.add(Color::srgb(0.08, 0.08, 0.1));

    let size = tuning.hull_size;
    let deck_height = size.y / 2.0;
    let mast_top = tuning.mast.y + tuning.sail_height + 0.2;
    let mast_length = mast_top - deck_height;
    let boom_length = tuning.boom_length;
    let along_x = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);

    let parts = [
        (hull.clone(), hull_mesh(size), Transform::default()),
        (
            deck,
            // A thin copy of the hull outline.
            hull_mesh(Vec3::new(size.x * 0.96, 0.08, size.z * 0.9)),
            Transform::from_xyz(0.0, deck_height, 0.0),
        ),
        (
            cabin,
            Cuboid::new(1.8, 0.4, 1.2).into(),
            Transform::from_xyz(0.3, deck_height + 0.2, 0.0),
        ),
        (
            dark.clone(),
            Cylinder::new(0.07, mast_length).into(),
            Transform::from_xyz(tuning.mast.x, deck_height + mast_length / 2.0, 0.0),
        ),
        (
            dark.clone(),
            Cuboid::from_size(tuning.keel_size).into(),
            Transform::from_translation(tuning.keel_position),
        ),
    ];
    for (material, mesh, transform) in parts {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            transform,
            ChildOf(boat.entity),
        ));
    }

    commands.spawn((
        BoomModel,
        Transform::from_translation(tuning.mast),
        Visibility::default(),
        ChildOf(boat.entity),
        children![(
            Mesh3d(meshes.add(Cylinder::new(0.06, boom_length))),
            MeshMaterial3d(dark),
            Transform::from_xyz(-boom_length / 2.0, 0.0, 0.0).with_rotation(along_x),
        )],
    ));
    commands.spawn((
        RudderModel,
        Transform::from_translation(tuning.rudder_position.with_y(0.0)),
        Visibility::default(),
        ChildOf(boat.entity),
        children![
            (
                // The blade, behind the axis and under water.
                Mesh3d(meshes.add(Cuboid::new(0.45, 1.3, 0.06))),
                MeshMaterial3d(hull),
                Transform::from_xyz(-0.4, -0.45, 0.0),
            ),
            (
                // The tiller, in front of the axis and above the deck.
                Mesh3d(meshes.add(Cuboid::new(1.3, 0.06, 0.06))),
                MeshMaterial3d(materials.add(Color::srgb(0.45, 0.28, 0.14))),
                Transform::from_xyz(0.45, deck_height + 0.2, 0.0),
            ),
        ],
    ));
    commands.entity(boat.entity).insert(Visibility::default());
}

fn turn_boom(boom: Single<&Boom>, mut model: Single<&mut Transform, With<BoomModel>>) {
    model.rotation = Quat::from_rotation_y(boom.angle);
}

fn turn_rudder(helm: Single<&Helm>, mut model: Single<&mut Transform, With<RudderModel>>) {
    model.rotation = Quat::from_rotation_y(helm.rudder);
}

/// A closed hull with a pointed bow, a flat stern and a narrow bottom.
fn hull_mesh(size: Vec3) -> Mesh {
    const SECTIONS: usize = 16;
    let half = size / 2.0;
    // Half width of the deck, from the stern (0) to the bow (1).
    let half_width = |t: f32| half.z * (1.0 - t.powf(3.0)) * (0.75 + 0.5 * t).min(1.0);

    // Four corners for each section: deck port, deck starboard, bottom
    // starboard, bottom port.
    let sections: Vec<[Vec3; 4]> = (0..=SECTIONS)
        .map(|i| {
            let t = i as f32 / SECTIONS as f32;
            let x = size.x * (t - 0.5);
            let width = half_width(t);
            let bottom_x = x - 0.12 * size.x * t * (size.y / 1.0).min(1.0);
            [
                Vec3::new(x, half.y, -width),
                Vec3::new(x, half.y, width),
                Vec3::new(bottom_x, -half.y, width * 0.55),
                Vec3::new(bottom_x, -half.y, -width * 0.55),
            ]
        })
        .collect();

    let mut quads: Vec<[Vec3; 4]> = Vec::new();
    for pair in sections.windows(2) {
        let (aft, fore) = (pair[0], pair[1]);
        for side in 0..4 {
            let next = (side + 1) % 4;
            quads.push([aft[side], aft[next], fore[next], fore[side]]);
        }
    }
    let stern = sections[0];
    quads.push([stern[3], stern[2], stern[1], stern[0]]);

    let positions: Vec<Vec3> = quads.into_iter().flatten().collect();
    let indices = (0..positions.len() as u32 / 4)
        .flat_map(|quad| [0, 1, 2, 0, 2, 3].map(|corner| quad * 4 + corner))
        .collect();
    // Each quad has its own vertices, so the edges stay sharp.
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; positions.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
    .with_computed_normals()
}
