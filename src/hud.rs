//! Text panel with the state of the boat, and arrows for the forces.

use avian3d::prelude::*;
use bevy::{
    color::palettes::css,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
};

use crate::{
    boat::{
        Boat,
        controls::Helm,
        dynamics::{BoatForces, ForceKind},
        tuning::BoatTuning,
    },
    debug::Switch,
    wind::Wind,
};

pub(crate) const KNOTS_PER_METER_PER_SECOND: f32 = 1.944;
/// Length of the force arrows, in meters per newton.
const FORCE_SCALE: f32 = 0.005;
const WIND_SCALE: f32 = 0.5;

const HELP: &str = "\
Left / Right  tiller
Up / Down     sheet
Q / E         turn the wind
Mouse         camera
F             free camera
W A S D       move the free camera
Shift         faster
F1            force arrows
F3            debug panel
R             restart";
/// A web page cannot close itself.
const QUIT_HELP: &str = if cfg!(target_arch = "wasm32") {
    ""
} else {
    "\nEsc           quit"
};

#[derive(Resource, Default)]
struct ShowForces(bool);

/// Arrows that stay visible through the hull and the water.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct ForceArrows;

#[derive(Component)]
pub(crate) struct StatusText;

/// The list of the keys.
#[derive(Component)]
pub(crate) struct HelpPanel;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .init_resource::<ShowForces>()
            .insert_gizmo_config(
                ForceArrows,
                GizmoConfig {
                    depth_bias: -1.0,
                    ..default()
                },
            )
            .add_systems(Startup, spawn)
            .add_systems(Update, (update_status, toggle_forces))
            .add_systems(
                PostUpdate,
                (
                    draw_wind,
                    draw_forces.run_if(|show: Res<ShowForces>| show.0),
                )
                    .after(TransformSystems::Propagate),
            );
    }
}

fn spawn(mut commands: Commands) {
    let panel = |node: Node| {
        (
            node,
            BackgroundColor(Color::srgba(0.0, 0.05, 0.1, 0.55)),
            TextFont::from_font_size(16.0),
        )
    };
    let corner = Node {
        position_type: PositionType::Absolute,
        top: px(12),
        padding: UiRect::all(px(10)),
        ..default()
    };
    commands.spawn((
        StatusText,
        Switch::Status,
        Text::default(),
        panel(Node {
            left: px(12),
            ..corner.clone()
        }),
    ));
    commands.spawn((
        HelpPanel,
        Text::new(format!("{HELP}{QUIT_HELP}")),
        panel(Node {
            right: px(12),
            ..corner
        }),
    ));
}

/// Compass angle of a horizontal direction, in whole degrees from 0 to 359.
/// North is -Z.
pub(crate) fn bearing(direction: Vec3) -> i32 {
    let degrees = direction.x.atan2(-direction.z).to_degrees();
    (degrees.round() as i32).rem_euclid(360)
}

fn update_status(
    diagnostics: Res<DiagnosticsStore>,
    wind: Res<Wind>,
    boat: Single<(&Transform, &LinearVelocity, &Helm, &BoatForces), With<Boat>>,
    status: Single<(&mut Text, &Visibility), With<StatusText>>,
) {
    let (mut text, visibility) = status.into_inner();
    if *visibility == Visibility::Hidden {
        return;
    }
    let (transform, velocity, helm, forces) = *boat;
    let bow = transform.rotation * Vec3::X;
    let speed = velocity.dot(bow) * KNOTS_PER_METER_PER_SECOND;
    let heel = (transform.rotation * Vec3::Z).y.asin().to_degrees().abs();
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|fps| fps.smoothed())
        .unwrap_or_default();
    // Sailors name the wind after the direction it comes from.
    let wind_from = bearing(-wind.velocity());
    let apparent = forces.apparent_wind.with_y(0.0).length() * KNOTS_PER_METER_PER_SECOND;
    let side = match helm.rudder {
        rudder if rudder > 0.01 => "starboard",
        rudder if rudder < -0.01 => "port",
        _ => "center",
    };
    text.0 = format!(
        "Speed          {speed:5.1} kn\n\
         Heading        {:5} deg\n\
         Heel           {heel:5.0} deg\n\
         Wind           {:5.1} kn from {wind_from} deg\n\
         Apparent wind  {apparent:5.1} kn\n\
         Rudder         {:5.0} deg {side}\n\
         Sheet          {:5.0} deg\n\
         FPS            {fps:5.0}",
        bearing(bow),
        wind.speed * KNOTS_PER_METER_PER_SECOND,
        helm.rudder.to_degrees().abs(),
        helm.sheet.to_degrees(),
    );
}

fn toggle_forces(keys: Res<ButtonInput<KeyCode>>, mut show: ResMut<ShowForces>) {
    if keys.just_pressed(KeyCode::F1) {
        show.0 = !show.0;
    }
}

/// An arrow above the mast that shows the true wind.
fn draw_wind(
    mut gizmos: Gizmos,
    wind: Res<Wind>,
    tuning: Res<BoatTuning>,
    boat: Single<&GlobalTransform, With<Boat>>,
) {
    let mast_top = tuning.mast + Vec3::Y * (tuning.sail_height + 1.0);
    let center = boat.transform_point(mast_top);
    let half = wind.velocity() * WIND_SCALE / 2.0;
    gizmos.arrow(center - half, center + half, css::AQUA);
}

fn draw_forces(
    mut gizmos: Gizmos<ForceArrows>,
    boat: Single<(&GlobalTransform, &BoatForces), With<Boat>>,
) {
    let (transform, result) = *boat;
    for force in &result.forces {
        let color = match force.kind {
            ForceKind::Sail => css::BLUE,
            ForceKind::Keel => css::ORANGE,
            ForceKind::Rudder => css::MAGENTA,
            ForceKind::Hull => css::RED,
        };
        let start = transform.transform_point(force.point);
        let end = transform.transform_point(force.point + force.force * FORCE_SCALE);
        gizmos.arrow(start, end, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_follow_the_compass() {
        assert_eq!(bearing(Vec3::NEG_Z), 0);
        assert_eq!(bearing(Vec3::new(-0.001, 0.0, -1.0)), 0);
        assert_eq!(bearing(Vec3::X), 90);
        assert_eq!(bearing(Vec3::Z), 180);
        assert_eq!(bearing(Vec3::NEG_X), 270);
    }
}
