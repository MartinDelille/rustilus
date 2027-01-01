//! Gerstner waves: waves that move the water sideways as well as up and down.
//!
//! The water shader uses the same formula and receives the same constants, so
//! the boat floats on the surface that the player sees.
//!
//! See <https://catlikecoding.com/unity/tutorials/flow/waves/>.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::{island::SEA_BED, physics::SimulationSet};

const GRAVITY: f32 = 9.81;
/// The longest waves are slower than real ones, in meters per second. They look
/// larger, and they do not throw the boat far into the air.
const MAX_SPEED: f32 = 12.0;

/// Size of the waves at the shore, relative to their size in deep water.
const SHORE_WAVES: f32 = 0.3;

/// No trough is deeper than this, so that the sea bed around the islands stays
/// under water.
const DEEPEST_TROUGH: f32 = 7.5;
/// Lowest height of the crests, relative to the depth of the troughs. The formula
/// of [`Profile`] does not work with equal values.
const MIN_CREST_RATIO: f32 = 1.02;

/// How fast the sea becomes rougher or calmer, in sea states per second. A
/// sudden change would throw the boat into the air.
const CHANGE_SPEED: f32 = 0.35;

#[derive(Debug, Clone, Copy)]
pub struct Wave {
    /// Direction of travel, in radians from +X toward +Z.
    pub angle: f32,
    /// 0 is flat, 1 is a wave that is about to break. In [`WAVES`], this is the
    /// value of a moderate sea.
    pub steepness: f32,
    /// Distance between two crests, in meters.
    pub wavelength: f32,
}

/// The waves of the game, from the long swell to the small waves.
///
/// The wavelengths have no simple ratio, so that the sum does not repeat. Waves
/// of similar length make groups of high and low waves.
///
/// The state of the sea changes only the steepness. Another wavelength would
/// move all the crests far from the origin. The first two waves exist only in a
/// rough sea.
pub const WAVES: [Wave; 10] = [
    Wave {
        angle: 2.1,
        steepness: 0.0,
        wavelength: 450.0,
    },
    Wave {
        angle: 1.75,
        steepness: 0.0,
        wavelength: 127.0,
    },
    Wave {
        angle: 2.0,
        steepness: 0.12,
        wavelength: 53.0,
    },
    Wave {
        angle: 2.45,
        steepness: 0.1,
        wavelength: 37.0,
    },
    Wave {
        angle: 1.55,
        steepness: 0.07,
        wavelength: 23.0,
    },
    Wave {
        angle: 2.8,
        steepness: 0.05,
        wavelength: 13.7,
    },
    Wave {
        angle: 1.15,
        steepness: 0.04,
        wavelength: 8.3,
    },
    Wave {
        angle: 2.2,
        steepness: 0.035,
        wavelength: 5.1,
    },
    Wave {
        angle: 0.7,
        steepness: 0.025,
        wavelength: 3.1,
    },
    Wave {
        angle: 3.0,
        steepness: 0.02,
        wavelength: 2.1,
    },
];

/// How rough the sea is, from the calmest to the roughest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SeaState {
    Calm,
    Light,
    #[default]
    Moderate,
    Rough,
    Storm,
    Tempest,
    Hurricane,
    Tsunami,
}

impl SeaState {
    pub const ALL: [Self; 8] = [
        Self::Calm,
        Self::Light,
        Self::Moderate,
        Self::Rough,
        Self::Storm,
        Self::Tempest,
        Self::Hurricane,
        Self::Tsunami,
    ];

    /// Steepness of each wave of [`WAVES`]. A rougher sea has longer waves, not
    /// only steeper ones.
    #[rustfmt::skip]
    fn steepness(self) -> [f32; WAVES.len()] {
        match self {
            Self::Calm => Self::Moderate.steepness().map(|s| 0.1 * s),
            Self::Light => Self::Moderate.steepness().map(|s| 0.5 * s),
            Self::Moderate => WAVES.map(|wave| wave.steepness),
            Self::Rough => [0.0, 0.03, 0.15, 0.11, 0.08, 0.055, 0.045, 0.035, 0.025, 0.02],
            Self::Storm => [0.015, 0.12, 0.17, 0.12, 0.08, 0.06, 0.045, 0.035, 0.025, 0.02],
            Self::Tempest => [0.05, 0.2, 0.17, 0.1, 0.06, 0.05, 0.04, 0.035, 0.025, 0.02],
            Self::Hurricane => [0.105, 0.25, 0.14, 0.09, 0.05, 0.04, 0.035, 0.03, 0.025, 0.02],
            // One huge swell, with a normal sea on its back.
            Self::Tsunami => [0.28, 0.03, 0.06, 0.05, 0.04, 0.035, 0.03, 0.025, 0.02, 0.02],
        }
    }

    /// Height of the crests, relative to a real wave. High seas are exaggerated,
    /// like in a cartoon.
    fn exaggeration(self) -> f32 {
        match self {
            Self::Calm | Self::Light | Self::Moderate => 1.0,
            Self::Rough => 1.1,
            Self::Storm => 1.25,
            Self::Tempest => 1.5,
            Self::Hurricane => 1.7,
            Self::Tsunami => 2.0,
        }
    }

    pub fn rougher(self) -> Self {
        let next = self as usize + 1;
        Self::ALL.get(next).copied().unwrap_or(self)
    }

    pub fn calmer(self) -> Self {
        Self::ALL[(self as usize).saturating_sub(1)]
    }
}

/// Makes the crests high and sharp, and the troughs shallow and flat. A height `y`
/// of the plain waves becomes `scale * (exp(rate * y) - 1)`.
#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub scale: f32,
    pub rate: f32,
}

impl Profile {
    /// Changes the heights from `-amplitude..amplitude` to `-trough..crest`.
    fn new(amplitude: f32, trough: f32, crest: f32) -> Self {
        Self {
            scale: trough / (1.0 - trough / crest),
            rate: (crest / trough).ln() / amplitude,
        }
    }

    fn height(&self, y: f32) -> f32 {
        self.scale * (self.rate * y).exp_m1()
    }
}

/// The waves of this moment. They change slowly until they match `state`.
#[derive(Resource, Debug, Clone)]
pub struct Sea {
    pub state: SeaState,
    /// Position between the sea states: 1.5 is halfway from the second to the third.
    level: f32,
    waves: [Wave; WAVES.len()],
    profile: Profile,
}

impl Default for Sea {
    fn default() -> Self {
        Self::new(SeaState::default())
    }
}

impl Sea {
    /// A sea that already has the waves of `state`.
    pub fn new(state: SeaState) -> Self {
        let level = state as usize as f32;
        let (waves, profile) = waves_at(level);
        Self {
            state,
            level,
            waves,
            profile,
        }
    }

    pub fn waves(&self) -> &[Wave; WAVES.len()] {
        &self.waves
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    /// No crest in deep water is higher than this, in meters.
    pub fn highest_crest(&self) -> f32 {
        self.profile.height(amplitude(&self.waves))
    }

    /// No trough above ground at the height `ground` is deeper than this, except
    /// where the waves bring the water of another place.
    pub fn deepest_trough(&self, ground: f32) -> f32 {
        -self
            .profile
            .height(-amplitude(&self.waves) * wave_size(ground))
    }

    /// Ground above this height stays dry, in meters.
    pub fn flood_height(&self) -> f32 {
        // The waves push water from deeper places onto the shore, where they are
        // larger than at the shore itself.
        self.profile
            .height(2.0 * SHORE_WAVES * amplitude(&self.waves))
            + 1.0
    }

    fn approach_state(&mut self, seconds: f32) {
        let limit = CHANGE_SPEED * seconds;
        self.level += (self.state as usize as f32 - self.level).clamp(-limit, limit);
        (self.waves, self.profile) = waves_at(self.level);
    }
}

/// The waves between two sea states.
fn waves_at(level: f32) -> ([Wave; WAVES.len()], Profile) {
    let before = SeaState::ALL[level as usize];
    let after = before.rougher();
    let (from, to) = (before.steepness(), after.steepness());
    let waves = std::array::from_fn(|i| Wave {
        steepness: from[i].lerp(to[i], level.fract()),
        ..WAVES[i]
    });
    let amplitude = amplitude(&waves);
    let trough = amplitude.min(DEEPEST_TROUGH);
    let exaggeration = before
        .exaggeration()
        .lerp(after.exaggeration(), level.fract());
    let crest = (amplitude * exaggeration).max(trough * MIN_CREST_RATIO);
    (waves, Profile::new(amplitude, trough, crest))
}

/// Largest height of the sum of the waves, before the [`Profile`].
fn amplitude(waves: &[Wave]) -> f32 {
    waves.iter().map(Wave::amplitude).sum()
}

pub struct WavesPlugin;

impl Plugin for WavesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Sea>()
            .add_systems(FixedUpdate, change_sea.in_set(SimulationSet::Controls));
    }
}

fn change_sea(time: Res<Time>, mut sea: ResMut<Sea>) {
    if sea.level != sea.state as usize as f32 {
        sea.approach_state(time.delta_secs());
    }
}

impl Wave {
    /// Height of a crest, in meters.
    fn amplitude(&self) -> f32 {
        self.steepness * self.wavelength / TAU
    }

    /// Movement of the water that rests at `point`, and the change of the
    /// horizontal movement around this point.
    fn displacement(&self, point: Vec2, time: f32) -> (Vec3, Mat2) {
        let k = TAU / self.wavelength;
        let speed = (GRAVITY / k).sqrt().min(MAX_SPEED);
        let direction = Vec2::from_angle(self.angle);
        let (sin, cos) = (k * (direction.dot(point) - speed * time)).sin_cos();
        let moved = Vec3::new(direction.x * cos, sin, direction.y * cos) * self.amplitude();
        let change = Mat2::from_cols(direction * direction.x, direction * direction.y);
        (moved, change * (-self.steepness * sin))
    }
}

/// Size of the waves above ground at the height `ground`, relative to their size
/// in deep water.
fn wave_size(ground: f32) -> f32 {
    let shallow = (1.0 - ground / SEA_BED).clamp(0.0, 1.0);
    1.0 + (SHORE_WAVES - 1.0) * shallow
}

impl Sea {
    /// How far the water that rests at `point` (x, z) moves at `time`. The ground
    /// below that point is at the height `ground`.
    fn displacement(&self, point: Vec2, time: f32, ground: f32) -> Vec3 {
        self.displacement_and_change(point, time, ground).0
    }

    /// Also returns the change of the horizontal movement around the point, above
    /// flat ground.
    fn displacement_and_change(&self, point: Vec2, time: f32, ground: f32) -> (Vec3, Mat2) {
        let (mut moved, mut change) = (Vec3::ZERO, Mat2::ZERO);
        for wave in self.waves.iter().filter(|wave| wave.steepness > 0.0) {
            let (wave_moved, wave_change) = wave.displacement(point, time);
            moved += wave_moved;
            change += wave_change;
        }
        let size = wave_size(ground);
        moved *= size;
        (moved.with_y(self.profile.height(moved.y)), change * size)
    }

    /// Finds the rest position of the water that is now at `point` (x, z).
    fn rest_position(&self, point: Vec2, time: f32, ground: impl Fn(Vec2) -> f32) -> Vec2 {
        // Newton's method. The sum of the steepness values is below 1, so the
        // matrix always has an inverse. Near a shore, the search is slower,
        // because the size of the waves also changes.
        const MAX_SEARCH_STEPS: usize = 24;
        /// In meters.
        const PRECISION: f32 = 0.002;
        /// A longer step can go past a sharp crest.
        const LONGEST_STEP: f32 = 15.0;

        let mut rest = point;
        for _ in 0..MAX_SEARCH_STEPS {
            let (moved, change) = self.displacement_and_change(rest, time, ground(rest));
            let error = rest + moved.xz() - point;
            let step = (Mat2::IDENTITY + change).inverse() * error;
            rest -= step.clamp_length_max(LONGEST_STEP);
            if error.length_squared() < PRECISION * PRECISION {
                break;
            }
        }
        rest
    }

    /// Height of the surface above the world position `point` (x, z). `ground`
    /// gives the height of the ground at any position.
    pub fn height(&self, point: Vec2, time: f32, ground: impl Fn(Vec2) -> f32) -> f32 {
        let rest = self.rest_position(point, time, &ground);
        self.displacement(rest, time, ground(rest)).y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deep(_: Vec2) -> f32 {
        SEA_BED
    }

    #[test]
    fn height_matches_the_displaced_surface() {
        // A beach that goes up toward +X.
        let beach = |point: Vec2| (0.5 * point.x).clamp(SEA_BED, 3.0);
        for sea in SeaState::ALL.map(Sea::new) {
            for ground in [&deep as &dyn Fn(Vec2) -> f32, &beach] {
                for i in 0..500 {
                    let rest = Vec2::new(i as f32 * 0.08 - 20.0, i as f32 * -0.41 + 60.0);
                    let time = i as f32 * 0.17;
                    let moved = sea.displacement(rest, time, ground(rest));
                    let error = sea.height(rest + moved.xz(), time, ground) - moved.y;
                    let state = sea.state;
                    assert!(error.abs() < 0.05, "{state:?}: {error} m at {rest}");
                }
            }
        }
    }

    #[test]
    fn waves_are_smaller_near_the_shore() {
        assert_eq!(wave_size(SEA_BED), 1.0);
        assert!(wave_size(-4.0) < 0.7);
        assert_eq!(wave_size(0.0), SHORE_WAVES);
        assert_eq!(wave_size(10.0), SHORE_WAVES);
    }

    #[test]
    fn the_troughs_stay_above_the_sea_bed() {
        for sea in SeaState::ALL.map(Sea::new) {
            for i in 0..5000 {
                let y = sea.displacement(Vec2::splat(i as f32), i as f32, SEA_BED).y;
                assert!(y > SEA_BED + 0.4, "{:?}: trough of {y} m", sea.state);
            }
        }
    }

    #[test]
    fn a_normal_sea_is_not_exaggerated() {
        let sea = Sea::default();
        for y in [-2.0, -0.5, 0.0, 1.0, 2.0] {
            assert!((sea.profile.height(y) - y).abs() < 0.05);
        }
    }

    #[test]
    fn each_sea_state_is_rougher_than_the_one_before() {
        let highest = |state| {
            let sea = Sea::new(state);
            (0..2000)
                .map(|i| sea.height(Vec2::new(i as f32, i as f32 * 0.3), i as f32 * 0.1, deep))
                .fold(0.0, f32::max)
        };
        let heights = SeaState::ALL.map(highest);
        assert!(heights.is_sorted_by(|a, b| a < b), "{heights:?}");
        assert!(heights[0] < 0.3, "calm sea of {} m", heights[0]);
        assert!(heights[5] > 9.0, "tempest of {} m", heights[5]);
        assert!(heights[7] > 30.0, "tsunami of {} m", heights[7]);
    }

    #[test]
    fn the_waves_do_not_fold_over_themselves() {
        for sea in SeaState::ALL.map(Sea::new) {
            let steepness: f32 = sea.waves.iter().map(|w| w.steepness).sum();
            assert!(steepness < 0.9, "{:?}: sum of {steepness}", sea.state);
        }
    }

    #[test]
    fn the_sea_changes_slowly_until_it_matches_its_state() {
        let mut sea = Sea::new(SeaState::Calm);
        sea.state = SeaState::Tempest;
        sea.approach_state(1.0);
        assert!(sea.highest_crest() < Sea::new(SeaState::Light).highest_crest());
        sea.approach_state(20.0);
        assert_eq!(
            sea.highest_crest(),
            Sea::new(SeaState::Tempest).highest_crest()
        );
    }

    #[test]
    fn the_sea_states_stop_at_both_ends() {
        assert_eq!(SeaState::Calm.calmer(), SeaState::Calm);
        assert_eq!(SeaState::Calm.rougher(), SeaState::Light);
        assert_eq!(SeaState::Tsunami.rougher(), SeaState::Tsunami);
        assert_eq!(SeaState::Tsunami.calmer(), SeaState::Hurricane);
    }

    #[test]
    fn waves_travel_along_their_direction() {
        let wave = WAVES[2];
        let speed = (GRAVITY * wave.wavelength / TAU).sqrt();
        let step = Vec2::from_angle(wave.angle) * speed;
        let before = wave.displacement(Vec2::ZERO, 0.0);
        let after = wave.displacement(step, 1.0);
        assert!(before.0.distance(after.0) < 1e-3);
    }
}
