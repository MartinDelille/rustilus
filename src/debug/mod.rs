//! A panel that helps to find what makes the game slow.
//!
//! F3 opens it, or `?debug` at the end of the address on the web. The buttons
//! change the wind and the sea, and switch parts of the game off. The table
//! shows the time that each part of a frame takes.

mod timing;

use std::time::Duration;

use bevy::{
    diagnostic::DiagnosticsStore,
    picking::{events::PointerClick, hover::Hovered},
    prelude::*,
    time::common_conditions::on_real_timer,
    window::PresentMode,
};

use crate::{
    camera::OrbitCamera,
    hud::{KNOTS_PER_METER_PER_SECOND, bearing},
    island::Archipelago,
    quality::GraphicsQuality,
    waves::Sea,
    wind::Wind,
};

const WIND_TURN: f32 = 10.0;
/// In knots. Without any wind, the wind has no direction.
const WIND_SPEEDS: (f32, f32) = (1.0, 40.0);
/// Rare, because a new text also takes time.
const REPORT_INTERVAL: Duration = Duration::from_millis(500);

const MARGIN: f32 = 12.0;
const PANEL_WIDTH: f32 = 360.0;
/// Room for the status text on a large window.
const STATUS_WIDTH: f32 = 380.0;
/// Room for the touch buttons on the right.
const TOUCH_BUTTONS: f32 = 88.0;
/// In a lower window, the table does not fit below the buttons.
const LOW_WINDOW: f32 = 540.0;

const PANEL_COLOR: Color = Color::srgba(0.0, 0.05, 0.1, 0.75);
const ON_COLOR: Color = Color::srgb(0.1, 0.4, 0.55);
const OFF_COLOR: Color = Color::srgb(0.25, 0.25, 0.25);

/// Something that the panel can switch off. On an entity, this component makes
/// the switch show and hide the entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// The boat, the wind on the sail, the waves and the physics engine.
    Simulation,
    Islands,
    Water,
    Sky,
    Shadows,
    Sail,
    Compass,
    /// The text with the state of the boat.
    Status,
    /// The smooth edges (MSAA).
    Smoothing,
    /// Without it, the game does not wait for the screen.
    Vsync,
}

impl Switch {
    const ALL: [Self; 10] = [
        Self::Simulation,
        Self::Islands,
        Self::Water,
        Self::Sky,
        Self::Shadows,
        Self::Sail,
        Self::Compass,
        Self::Status,
        Self::Smoothing,
        Self::Vsync,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Simulation => "Simulation",
            Self::Islands => "Islands",
            Self::Water => "Water",
            Self::Sky => "Sky",
            Self::Shadows => "Shadows",
            Self::Sail => "Sail cloth",
            Self::Compass => "Compass",
            Self::Status => "Status text",
            Self::Smoothing => "Smooth edges",
            Self::Vsync => "VSync",
        }
    }

    /// A browser always waits for the screen.
    fn is_available(self) -> bool {
        self != Self::Vsync || !cfg!(target_arch = "wasm32")
    }
}

/// The switches that are off.
#[derive(Resource, Debug, Default)]
struct SwitchedOff(Vec<Switch>);

impl SwitchedOff {
    fn is_on(&self, switch: Switch) -> bool {
        !self.0.contains(&switch)
    }

    fn toggle(&mut self, switch: Switch) {
        if self.is_on(switch) {
            self.0.push(switch);
        } else {
            self.0.retain(|off| *off != switch);
        }
    }
}

/// What a button of the panel does.
#[derive(Component, Debug, Clone, Copy)]
enum Action {
    Toggle(Switch),
    /// Adds degrees to the direction from which the wind comes.
    TurnWind(f32),
    /// Adds knots.
    ChangeWindSpeed(f32),
    CalmSea,
    RoughenSea,
}

#[derive(Component)]
pub(crate) struct DebugPanel;

#[derive(Component)]
struct WeatherText;

#[derive(Component)]
struct ReportText;

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        let starts_open = is_in_address();
        app.add_plugins(timing::TimingPlugin {
            has_render_passes: starts_open || !cfg!(target_arch = "wasm32"),
        })
        .init_resource::<SwitchedOff>()
        .add_observer(click)
        .add_systems(Startup, read_quality)
        .add_systems(PostStartup, open.run_if(move || starts_open))
        .add_systems(
            Update,
            (
                toggle_panel,
                place_panel,
                apply_switches.run_if(resource_changed::<SwitchedOff>),
                show_switches,
                show_weather,
                show_report.run_if(on_real_timer(REPORT_INTERVAL)),
            )
                .chain(),
        );
    }
}

/// True if the address of the page asks for the panel. A phone has no F3 key.
#[cfg(target_arch = "wasm32")]
pub(crate) fn is_in_address() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| {
            query
                .trim_start_matches('?')
                .split('&')
                .any(|p| p == "debug")
        })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_in_address() -> bool {
    false
}

/// True if the pointer is on the panel, so that it does not turn the camera.
pub(crate) fn is_pointer_on_panel(panels: Query<&Hovered, With<DebugPanel>>) -> bool {
    panels.iter().any(Hovered::get)
}

/// The simple graphics have no smooth edges at the start.
fn read_quality(quality: Res<GraphicsQuality>, mut off: ResMut<SwitchedOff>) {
    if *quality == GraphicsQuality::Low {
        off.toggle(Switch::Smoothing);
    }
}

fn toggle_panel(
    keys: Res<ButtonInput<KeyCode>>,
    panel: Option<Single<Entity, With<DebugPanel>>>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::F3) {
        return;
    }
    match panel {
        Some(panel) => commands.entity(*panel).despawn(),
        None => open(commands),
    }
}

/// Puts the panel where the window has room for it. The size of a web page is
/// not known at the start, and a phone can turn.
fn place_panel(
    window: Single<&Window>,
    panel: Single<&mut Node, With<DebugPanel>>,
    mut report: Single<&mut TextFont, With<ReportText>>,
) {
    let (left, top, width, direction, font_size) = panel_layout(window.size());
    let mut node = panel.into_inner();
    let placed = Node {
        left: px(left),
        top: px(top),
        width: px(width),
        flex_direction: direction,
        ..node.clone()
    };
    node.set_if_neq(placed);
    report.set_if_neq(TextFont::from_font_size(font_size));
}

/// Left, top, width, direction of the content, and font size of the table.
fn panel_layout(window: Vec2) -> (f32, f32, f32, FlexDirection, f32) {
    if window.x > window.y && window.y < LOW_WINDOW {
        // Over the status text, with the table next to the buttons.
        let width = window.x - 2.0 * MARGIN - TOUCH_BUTTONS;
        (MARGIN, MARGIN, width, FlexDirection::Row, 10.0)
    } else if window.x < STATUS_WIDTH + PANEL_WIDTH + TOUCH_BUTTONS {
        // Below the status text and the touch buttons.
        let width = PANEL_WIDTH.min(window.x - 2.0 * MARGIN);
        (MARGIN, 215.0, width, FlexDirection::Column, 10.0)
    } else {
        (
            STATUS_WIDTH,
            MARGIN,
            PANEL_WIDTH,
            FlexDirection::Column,
            12.0,
        )
    }
}

fn open(mut commands: Commands) {
    let row = Node {
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(6),
        row_gap: px(6),
        ..default()
    };
    let text = |text: &str| (Text::new(text), TextFont::from_font_size(12.0));
    commands
        .spawn((
            Name::new("Debug panel"),
            DebugPanel,
            Hovered::default(),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::all(px(10)),
                row_gap: px(8),
                column_gap: px(12),
                ..default()
            },
            BackgroundColor(PANEL_COLOR),
            GlobalZIndex(1),
        ))
        .with_children(|panel| {
            let mut controls = panel.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 1.0,
                row_gap: px(8),
                ..default()
            });
            controls.with_children(|panel| {
                panel.spawn((WeatherText, text("")));
                panel.spawn(row.clone()).with_children(|row| {
                    for (label, action) in [
                        ("Turn -", Action::TurnWind(-WIND_TURN)),
                        ("Turn +", Action::TurnWind(WIND_TURN)),
                        ("Speed -", Action::ChangeWindSpeed(-1.0)),
                        ("Speed +", Action::ChangeWindSpeed(1.0)),
                    ] {
                        row.spawn(button(action, label));
                    }
                });
                panel.spawn(row.clone()).with_children(|row| {
                    for (label, action) in
                        [("Sea -", Action::CalmSea), ("Sea +", Action::RoughenSea)]
                    {
                        row.spawn(button(action, label));
                    }
                });
                panel.spawn(row).with_children(|row| {
                    for switch in Switch::ALL.into_iter().filter(|s| s.is_available()) {
                        row.spawn(button(Action::Toggle(switch), ""));
                    }
                });
            });
            panel.spawn((
                ReportText,
                Node {
                    flex_shrink: 0.0,
                    ..default()
                },
                text("Measuring..."),
            ));
        });
}

fn button(action: Action, label: &str) -> impl Bundle {
    (
        action,
        Node {
            padding: UiRect::axes(px(8), px(5)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(ON_COLOR),
        // The clicks go through the text to the button.
        children![(
            Text::new(label),
            TextFont::from_font_size(12.0),
            Pickable::IGNORE
        )],
    )
}

fn click(
    click: On<PointerClick>,
    actions: Query<&Action>,
    mut off: ResMut<SwitchedOff>,
    mut wind: ResMut<Wind>,
    mut sea: ResMut<Sea>,
) {
    match actions.get(click.entity) {
        Ok(Action::Toggle(switch)) => off.toggle(*switch),
        // Bearings and angles turn in opposite directions.
        Ok(Action::TurnWind(degrees)) => wind.angle -= degrees.to_radians(),
        Ok(Action::ChangeWindSpeed(knots)) => {
            let speed = wind.speed * KNOTS_PER_METER_PER_SECOND + knots;
            wind.speed = speed.clamp(WIND_SPEEDS.0, WIND_SPEEDS.1) / KNOTS_PER_METER_PER_SECOND;
        }
        Ok(Action::CalmSea) => sea.state = sea.state.calmer(),
        Ok(Action::RoughenSea) => sea.state = sea.state.rougher(),
        Err(_) => {}
    }
}

fn apply_switches(
    off: Res<SwitchedOff>,
    mut time: ResMut<Time<Virtual>>,
    mut archipelago: ResMut<Archipelago>,
    mut parts: Query<(&Switch, &mut Visibility)>,
    mut lights: Query<&mut DirectionalLight>,
    mut smoothing: Query<&mut Msaa, With<OrbitCamera>>,
    mut windows: Query<&mut Window>,
) {
    if off.is_on(Switch::Simulation) {
        time.unpause();
    } else {
        time.pause();
    }
    // The change of this resource makes the game look for islands again.
    let has_islands = off.is_on(Switch::Islands);
    if archipelago.has_islands != has_islands {
        archipelago.has_islands = has_islands;
    }
    for (switch, mut visibility) in &mut parts {
        visibility.set_if_neq(if off.is_on(*switch) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for mut light in &mut lights {
        light.shadow_maps_enabled = off.is_on(Switch::Shadows);
    }
    for mut msaa in &mut smoothing {
        msaa.set_if_neq(if off.is_on(Switch::Smoothing) {
            Msaa::Sample4
        } else {
            Msaa::Off
        });
    }
    let present_mode = if off.is_on(Switch::Vsync) {
        PresentMode::Fifo
    } else {
        PresentMode::AutoNoVsync
    };
    for mut window in &mut windows {
        if window.present_mode != present_mode {
            window.present_mode = present_mode;
        }
    }
}

fn show_switches(
    off: Res<SwitchedOff>,
    new_buttons: Query<(), Added<Action>>,
    mut buttons: Query<(&Action, &mut BackgroundColor, &Children)>,
    mut texts: Query<&mut Text>,
) {
    if !off.is_changed() && new_buttons.is_empty() {
        return;
    }
    for (action, mut color, children) in &mut buttons {
        let Action::Toggle(switch) = action else {
            continue;
        };
        let (mark, new_color) = if off.is_on(*switch) {
            ("on", ON_COLOR)
        } else {
            ("off", OFF_COLOR)
        };
        color.0 = new_color;
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.0 = format!("{}: {mark}", switch.label());
            }
        }
    }
}

fn show_weather(wind: Res<Wind>, sea: Res<Sea>, mut texts: Query<&mut Text, With<WeatherText>>) {
    for mut text in &mut texts {
        let from = bearing(-wind.velocity());
        let speed = wind.speed * KNOTS_PER_METER_PER_SECOND;
        text.set_if_neq(Text(format!(
            "Wind {speed:.0} kn from {from} deg, sea: {:?}",
            sea.state
        )));
    }
}

fn show_report(store: Res<DiagnosticsStore>, mut texts: Query<&mut Text, With<ReportText>>) {
    for mut text in &mut texts {
        text.0 = timing::report(&store);
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn the_panel_stays_inside_the_window() {
        for size in [(1600, 800), (800, 800), (390, 660), (780, 330), (320, 560)] {
            let window = Vec2::new(size.0 as f32, size.1 as f32);
            let (left, _, width, ..) = panel_layout(window);
            assert!(width > 200.0 && left + width <= window.x, "{size:?}");
        }
    }

    #[test]
    fn a_switch_hides_its_entity_and_shows_it_again() {
        let mut world = World::new();
        world.init_resource::<SwitchedOff>();
        world.init_resource::<Time<Virtual>>();
        world.init_resource::<Archipelago>();
        let water = world.spawn((Switch::Water, Visibility::default())).id();
        for expected in [Visibility::Hidden, Visibility::Inherited] {
            let mut off = world.resource_mut::<SwitchedOff>();
            off.toggle(Switch::Water);
            off.toggle(Switch::Islands);
            off.toggle(Switch::Simulation);
            world.run_system_once(apply_switches).unwrap();

            let is_on = expected == Visibility::Inherited;
            assert_eq!(world.get::<Visibility>(water), Some(&expected));
            assert_eq!(world.resource::<Archipelago>().has_islands, is_on);
            assert_eq!(world.resource::<Time<Virtual>>().is_paused(), !is_on);
        }
    }
}
