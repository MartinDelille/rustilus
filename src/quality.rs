//! Graphics quality: full on a computer, lower on a phone.
//!
//! On a phone, the 3D camera draws into an image that has fewer pixels than the
//! screen. A second camera stretches this image over the screen and draws the
//! interface on top of it, so the text stays sharp. The number of pixels follows
//! the frame rate.

use std::time::Duration;

use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    prelude::*,
    render::render_resource::TextureFormat,
};

use crate::{camera::OrbitCamera, touch::is_touch_device};

/// Pixels of the 3D image per logical pixel of the window, along each side.
const START_SCALE: f32 = 1.25;
const SCALE_RANGE: (f32, f32) = (0.6, 1.5);
/// Each change multiplies or divides the scale by this value.
const STEP: f32 = 0.8;
/// Above the first frame time the game is slow. Below the second one it is fast.
/// In seconds.
const SLOW: f32 = 1.0 / 40.0;
const FAST: f32 = 1.0 / 55.0;
/// A lower scale helps if the frame time falls below this part of its old value.
const HELPS: f32 = 0.9;
/// The browser shows an image only every 1/60 s, so one step can be too small to
/// change the frame time.
const TRIAL_STEPS: u32 = 2;
/// Time over which the game measures the frame time, in seconds.
const MEASURE_TIME: f32 = 2.0;
/// The game must be fast for this many measures before the scale goes up.
const FAST_MEASURES: u32 = 5;
/// Time without measures at the start, while the browser compiles the shaders,
/// and after each change. In seconds.
const START_DELAY: f32 = 5.0;
const CHANGE_DELAY: f32 = 0.5;
/// A longer frame means that the page was hidden, in seconds.
const LONGEST_FRAME: f32 = 1.0;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsQuality {
    High,
    /// For phones.
    Low,
}

/// Chooses how many pixels the 3D image has.
#[derive(Resource, Debug)]
struct Resolution {
    scale: f32,
    highest_scale: f32,
    /// Remaining time without measures.
    delay: f32,
    time: f32,
    frames: u32,
    fast_measures: u32,
    /// True if the last change was an increase that is not confirmed yet.
    has_raised: bool,
    /// Scale and frame time before the last steps down, and the number of steps.
    trial: Option<(f32, f32, u32)>,
    /// True when fewer pixels do not help, because something else is slow.
    is_fixed: bool,
}

impl Default for Resolution {
    fn default() -> Self {
        Self {
            scale: START_SCALE,
            highest_scale: SCALE_RANGE.1,
            delay: START_DELAY,
            time: 0.0,
            frames: 0,
            fast_measures: 0,
            has_raised: false,
            trial: None,
            is_fixed: false,
        }
    }
}

impl Resolution {
    /// `frame` is the time since the last frame, in seconds. `density` is the
    /// number of screen pixels per logical pixel.
    fn update(&mut self, frame: f32, density: f32) {
        self.highest_scale = self.highest_scale.min(density.max(SCALE_RANGE.0));
        self.scale = self.scale.min(self.highest_scale);
        if self.is_fixed {
            return;
        }
        if frame > LONGEST_FRAME {
            self.restart_measure(CHANGE_DELAY);
            return;
        }
        if self.delay > 0.0 {
            self.delay -= frame;
            return;
        }
        self.time += frame;
        self.frames += 1;
        if self.time >= MEASURE_TIME {
            let mean = self.time / self.frames as f32;
            self.restart_measure(0.0);
            self.judge(mean);
        }
    }

    fn restart_measure(&mut self, delay: f32) {
        self.delay = delay;
        self.time = 0.0;
        self.frames = 0;
    }

    fn set_scale(&mut self, scale: f32) {
        self.scale = scale.clamp(SCALE_RANGE.0, self.highest_scale);
        self.fast_measures = 0;
        self.restart_measure(CHANGE_DELAY);
    }

    /// Changes the scale if the mean frame time asks for it.
    fn judge(&mut self, frame: f32) {
        if frame > SLOW {
            self.lower(frame);
            return;
        }
        self.trial = None;
        self.has_raised = false;
        if frame > FAST {
            self.fast_measures = 0;
            return;
        }
        self.fast_measures += 1;
        if self.fast_measures >= FAST_MEASURES && self.scale < self.highest_scale {
            self.set_scale(self.scale / STEP);
            self.has_raised = true;
        }
    }

    fn lower(&mut self, frame: f32) {
        let lowest = SCALE_RANGE.0;
        if self.has_raised {
            // Do not try this scale again.
            self.has_raised = false;
            self.highest_scale = (self.scale * STEP).max(lowest);
            self.set_scale(self.highest_scale);
            return;
        }
        let (scale, slow_frame, steps) = self.trial.unwrap_or((self.scale, frame, 0));
        if steps > 0 && frame < slow_frame * HELPS {
            self.trial = None;
            if self.scale > lowest {
                self.trial = Some((self.scale, frame, 1));
                self.set_scale(self.scale * STEP);
            }
        } else if steps < TRIAL_STEPS && self.scale > lowest {
            self.trial = Some((scale, slow_frame, steps + 1));
            self.set_scale(self.scale * STEP);
        } else if steps > 0 {
            self.set_scale(scale);
            self.is_fixed = true;
        }
    }
}

pub struct QualityPlugin;

impl Plugin for QualityPlugin {
    fn build(&self, app: &mut App) {
        if !is_touch_device() {
            app.insert_resource(GraphicsQuality::High);
            return;
        }
        app.insert_resource(GraphicsQuality::Low)
            .init_resource::<Resolution>()
            // The camera appears in `Startup`.
            .add_systems(PostStartup, draw_into_image)
            .add_systems(Update, (update_scale, resize_image).chain());
    }
}

/// The image between the two cameras.
#[derive(Resource)]
struct SceneImage(Handle<Image>);

fn scene_image(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    // The camera fills the image, so it needs no first content.
    image.data = None;
    image.copy_on_resize = false;
    image
}

fn image_size(window: &Window, scale: f32) -> UVec2 {
    (window.size() * scale).round().as_uvec2().max(UVec2::ONE)
}

fn draw_into_image(
    mut commands: Commands,
    camera: Single<Entity, With<OrbitCamera>>,
    window: Single<&Window>,
    resolution: Res<Resolution>,
    mut images: ResMut<Assets<Image>>,
) {
    let image = images.add(scene_image(image_size(&window, resolution.scale)));
    commands
        .entity(*camera)
        .insert(RenderTarget::Image(image.clone().into()));
    commands.spawn((
        Name::new("Screen camera"),
        Camera2d,
        Camera {
            // After the 3D camera.
            order: 1,
            ..default()
        },
        Msaa::Off,
        IsDefaultUiCamera,
        // Without this, the camera also draws the wind arrow.
        RenderLayers::layer(1),
    ));
    commands.spawn((
        Name::new("Scene"),
        ImageNode {
            image_mode: NodeImageMode::Stretch,
            ..ImageNode::new(image.clone())
        },
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        // Behind the text and the buttons.
        GlobalZIndex(-1),
    ));
    commands.insert_resource(SceneImage(image));
}

fn update_scale(
    time: Res<Time<Real>>,
    window: Single<&Window>,
    mut resolution: ResMut<Resolution>,
) {
    let frame: Duration = time.delta();
    resolution.update(frame.as_secs_f32(), window.scale_factor());
}

fn resize_image(
    window: Single<&Window>,
    resolution: Res<Resolution>,
    scene: Res<SceneImage>,
    mut images: ResMut<Assets<Image>>,
) {
    let size = image_size(&window, resolution.scale);
    let is_same = images
        .get(&scene.0)
        .is_some_and(|image| image.size() == size);
    if !is_same && images.insert(&scene.0, scene_image(size)).is_err() {
        warn!("the 3D camera has no image");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs for some time on a phone where `frame_time` gives the frame time at
    /// a scale. Returns the scale after each change.
    fn run(
        resolution: &mut Resolution,
        seconds: f32,
        density: f32,
        frame_time: impl Fn(f32) -> f32,
    ) -> Vec<f32> {
        let mut scales = vec![resolution.scale];
        let mut time = 0.0;
        while time < seconds {
            let frame = frame_time(resolution.scale);
            resolution.update(frame, density);
            time += frame;
            if scales.last() != Some(&resolution.scale) {
                scales.push(resolution.scale);
            }
        }
        scales
    }

    /// The time grows with the number of pixels, in steps of 1/60 s.
    fn slow_graphics(scale: f32) -> f32 {
        (scale * scale * 0.036 * 60.0).ceil() / 60.0
    }

    #[test]
    fn slow_graphics_lower_the_scale_until_the_game_is_smooth() {
        let mut resolution = Resolution::default();
        run(&mut resolution, 60.0, 3.0, slow_graphics);
        assert!(slow_graphics(resolution.scale) <= SLOW);
        assert!(!resolution.is_fixed);
    }

    #[test]
    fn a_fast_phone_gets_more_pixels_within_the_limits() {
        let mut resolution = Resolution::default();
        run(&mut resolution, 60.0, 3.0, |_| 1.0 / 60.0);
        assert_eq!(resolution.scale, SCALE_RANGE.1);

        let mut resolution = Resolution::default();
        run(&mut resolution, 60.0, 1.0, |_| 1.0 / 60.0);
        assert_eq!(resolution.scale, 1.0);
    }

    #[test]
    fn the_scale_does_not_alternate() {
        let mut resolution = Resolution::default();
        run(&mut resolution, 120.0, 3.0, slow_graphics);
        let later = run(&mut resolution, 300.0, 3.0, slow_graphics);
        assert_eq!(later.len(), 1, "{later:?}");
    }

    #[test]
    fn the_scale_comes_back_when_fewer_pixels_do_not_help() {
        for frame in [1.0 / 30.0, 1.0 / 15.0] {
            let mut resolution = Resolution::default();
            let scales = run(&mut resolution, 60.0, 3.0, |_| frame);
            assert!(resolution.is_fixed);
            assert_eq!(resolution.scale, START_SCALE);
            assert_eq!(scales.len(), 2 + TRIAL_STEPS as usize, "{scales:?}");
        }
    }

    #[test]
    fn a_hidden_page_and_the_first_frames_do_not_count() {
        let mut resolution = Resolution::default();
        for _ in 0..10 {
            resolution.update(30.0, 3.0);
        }
        resolution.update(START_DELAY * 0.9, 3.0);
        assert_eq!(resolution.scale, START_SCALE);
    }

    #[test]
    fn the_scale_stays_above_its_lowest_value() {
        let mut resolution = Resolution::default();
        run(&mut resolution, 200.0, 3.0, |scale| 0.05 + scale * 0.3);
        assert!(resolution.scale >= SCALE_RANGE.0);
    }
}
