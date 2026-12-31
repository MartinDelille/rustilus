//! Touch controls for phones and tablets.
//!
//! Each button holds down a key of the keyboard, so the rest of the game does
//! not need to know about touch. A finger outside of the buttons turns the
//! camera, and two fingers zoom.

use bevy::{
    input::{InputSystems, touch::Touch},
    prelude::*,
    ui::UiGlobalTransform,
};

use crate::{
    camera::OrbitCamera,
    debug::{DebugPanel, is_in_address},
    hud::{HelpPanel, StatusText},
};

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const COLOR: Color = Color::srgba(0.0, 0.05, 0.1, 0.55);
const HELD_COLOR: Color = Color::srgba(0.2, 0.5, 0.7, 0.75);

/// Exists when the player uses a touch screen.
#[derive(Resource)]
struct TouchScreen;

#[derive(Component)]
struct TouchButton {
    key: KeyCode,
    is_held: bool,
}

/// The tiller or the sheet buttons, at the bottom of the screen.
#[derive(Component)]
struct HelmButtons;

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        let is_active = resource_exists::<TouchScreen>;
        app.add_systems(PostStartup, show_controls.run_if(is_touch_device))
            .add_systems(
                PreUpdate,
                (
                    // Some computers also have a touch screen.
                    show_controls.run_if(
                        not(is_active).and_then(|touches: Res<Touches>| touches.any_just_pressed()),
                    ),
                    (hold_keys, move_camera, place_helm_buttons).run_if(is_active),
                )
                    .chain()
                    .after(InputSystems),
            );
    }
}

/// True if a finger is the main way to point at the screen.
#[cfg(target_arch = "wasm32")]
pub(crate) fn is_touch_device() -> bool {
    web_sys::window()
        .and_then(|window| window.match_media("(pointer: coarse)").ok().flatten())
        .is_some_and(|query| query.matches())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_touch_device() -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
}

/// Replaces the keyboard help with buttons.
fn show_controls(
    mut commands: Commands,
    help: Query<Entity, With<HelpPanel>>,
    mut status: Query<&mut TextFont, With<StatusText>>,
) {
    commands.insert_resource(TouchScreen);
    for panel in &help {
        commands.entity(panel).despawn();
    }
    // A phone is narrow, and the small buttons are next to the panel.
    for mut font in &mut status {
        *font = TextFont::from_font_size(11.0);
    }

    let group = Node {
        position_type: PositionType::Absolute,
        column_gap: px(GAP),
        row_gap: px(GAP),
        ..default()
    };
    let large = Vec2::new(72.0, 72.0);
    let small = Vec2::new(76.0, 40.0);
    commands.spawn((
        HelmButtons,
        Node {
            left: px(MARGIN),
            ..group.clone()
        },
        children![
            button("Tiller\n<", KeyCode::ArrowLeft, large),
            button("Tiller\n>", KeyCode::ArrowRight, large),
        ],
    ));
    commands.spawn((
        HelmButtons,
        Node {
            right: px(MARGIN),
            ..group.clone()
        },
        children![
            button("Sheet\npull", KeyCode::ArrowDown, large),
            button("Sheet\nease", KeyCode::ArrowUp, large),
        ],
    ));
    let mut small_buttons = commands.spawn((
        Node {
            right: px(MARGIN),
            top: px(MARGIN),
            flex_direction: FlexDirection::Column,
            ..group
        },
        children![
            button("Wind <", KeyCode::KeyQ, small),
            button("Wind >", KeyCode::KeyE, small),
            button("Restart", KeyCode::KeyR, small),
        ],
    ));
    if is_in_address() {
        small_buttons.with_child(button("Debug", KeyCode::F3, small));
    }
}

fn button(label: &str, key: KeyCode, size: Vec2) -> impl Bundle {
    (
        TouchButton {
            key,
            is_held: false,
        },
        Node {
            width: px(size.x),
            height: px(size.y),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(10)),
            ..default()
        },
        BackgroundColor(COLOR),
        children![(
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextLayout::justify(Justify::Center),
        )],
    )
}

type ButtonArea = (&'static ComputedNode, &'static UiGlobalTransform);

/// True if the finger went down on this button. It can then slide away without
/// releasing the button. Touches use logical pixels, and nodes use physical ones.
fn started_on(
    touch: &Touch,
    scale: f32,
    (node, transform): (&ComputedNode, &UiGlobalTransform),
) -> bool {
    node.contains_point(*transform, touch.start_position() * scale)
}

fn hold_keys(
    touches: Res<Touches>,
    window: Single<&Window>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut buttons: Query<(&mut TouchButton, &mut BackgroundColor, ButtonArea)>,
    panels: Query<ButtonArea, With<DebugPanel>>,
) {
    let scale = window.scale_factor();
    // The debug panel can cover some buttons.
    let is_on_panel = |touch: &Touch| panels.iter().any(|area| started_on(touch, scale, area));
    for (mut button, mut color, area) in &mut buttons {
        let is_held = touches
            .iter()
            .any(|touch| started_on(touch, scale, area) && !is_on_panel(touch));
        if is_held == button.is_held {
            continue;
        }
        button.is_held = is_held;
        if is_held {
            keys.press(button.key);
            color.0 = HELD_COLOR;
        } else {
            keys.release(button.key);
            color.0 = COLOR;
        }
    }
}

fn move_camera(
    touches: Res<Touches>,
    window: Single<&Window>,
    buttons: Query<ButtonArea, Or<(With<TouchButton>, With<DebugPanel>)>>,
    mut camera: Single<&mut OrbitCamera>,
) {
    let scale = window.scale_factor();
    let fingers: Vec<&Touch> = touches
        .iter()
        .filter(|touch| !buttons.iter().any(|area| started_on(touch, scale, area)))
        .collect();
    match fingers[..] {
        [finger] if finger.delta() != Vec2::ZERO => camera.drag(finger.delta()),
        [first, second] => {
            let before = first
                .previous_position()
                .distance(second.previous_position());
            let after = first.position().distance(second.position());
            if before != after && before > 1.0 && after > 1.0 {
                camera.zoom(before / after);
            }
        }
        _ => {}
    }
}

/// On a high and narrow screen, the buttons go above the compass.
fn place_helm_buttons(window: Single<&Window>, mut groups: Query<&mut Node, With<HelmButtons>>) {
    let bottom = if window.width() < window.height() {
        percent(29)
    } else {
        px(MARGIN)
    };
    for mut node in &mut groups {
        if node.bottom != bottom {
            node.bottom = bottom;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        ecs::system::RunSystemOnce,
        input::touch::{TouchInput, TouchPhase, touch_screen_input_system},
        math::Affine2,
    };

    use super::*;

    fn touch(world: &mut World, id: u64, phase: TouchPhase, position: Vec2) {
        world.write_message(TouchInput {
            phase,
            position,
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
        world.run_system_once(touch_screen_input_system).unwrap();
        world.resource_mut::<Messages<TouchInput>>().clear();
        world.run_system_once(hold_keys).unwrap();
        world.run_system_once(move_camera).unwrap();
    }

    /// One button for the Left key, between (0, 0) and (100, 100).
    fn world() -> World {
        let mut world = World::new();
        world.init_resource::<Touches>();
        world.init_resource::<Messages<TouchInput>>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.spawn(Window::default());
        world.spawn(OrbitCamera::default());
        world.spawn((
            TouchButton {
                key: KeyCode::ArrowLeft,
                is_held: false,
            },
            BackgroundColor(COLOR),
            ComputedNode {
                size: Vec2::splat(100.0),
                ..default()
            },
            UiGlobalTransform::from(Affine2::from_translation(Vec2::splat(50.0))),
        ));
        world
    }

    fn camera(world: &mut World) -> (f32, f32) {
        let mut cameras = world.query::<&OrbitCamera>();
        let camera = cameras.single(world).unwrap();
        (camera.yaw, camera.distance)
    }

    #[test]
    fn a_button_holds_its_key_and_does_not_turn_the_camera() {
        let mut world = world();
        let before = camera(&mut world);
        let is_pressed = |world: &World| {
            world
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::ArrowLeft)
        };

        touch(&mut world, 1, TouchPhase::Started, Vec2::splat(50.0));
        assert!(is_pressed(&world));
        touch(&mut world, 1, TouchPhase::Moved, Vec2::splat(300.0));
        assert!(is_pressed(&world));
        touch(&mut world, 1, TouchPhase::Ended, Vec2::splat(300.0));
        assert!(!is_pressed(&world));
        assert_eq!(camera(&mut world), before);
    }

    #[test]
    fn one_finger_turns_the_camera_and_two_fingers_zoom() {
        let mut world = world();
        let (yaw, distance) = camera(&mut world);
        touch(&mut world, 1, TouchPhase::Started, Vec2::new(300.0, 300.0));
        touch(&mut world, 1, TouchPhase::Moved, Vec2::new(350.0, 300.0));
        let turned = camera(&mut world);
        assert!(turned.0 < yaw);
        assert_eq!(turned.1, distance);

        touch(&mut world, 2, TouchPhase::Started, Vec2::new(450.0, 300.0));
        touch(&mut world, 2, TouchPhase::Moved, Vec2::new(550.0, 300.0));
        let zoomed = camera(&mut world);
        assert_eq!(zoomed.0, turned.0);
        assert!((zoomed.1 - distance / 2.0).abs() < 1e-3);
    }
}
