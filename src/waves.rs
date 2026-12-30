//! Gerstner waves: waves that move the water sideways as well as up and down.
//!
//! The water shader uses the same formula and receives the same constants, so
//! the boat floats on the surface that the player sees.
//!
//! See <https://catlikecoding.com/unity/tutorials/flow/waves/>.

use std::f32::consts::TAU;

use bevy::math::{Vec2, Vec3, Vec3Swizzles};

use crate::island::SEA_BED;

const GRAVITY: f32 = 9.81;

/// Size of the waves at the shore, relative to their size in deep water.
const SHORE_WAVES: f32 = 0.3;

#[derive(Debug, Clone, Copy)]
pub struct Wave {
    /// Direction of travel, in radians from +X toward +Z.
    pub angle: f32,
    /// 0 is flat, 1 is a wave that is about to break.
    pub steepness: f32,
    /// Distance between two crests, in meters.
    pub wavelength: f32,
}

/// The waves of the game, from the long swell to the small waves.
///
/// The wavelengths have no simple ratio, so that the sum does not repeat. Waves
/// of similar length make groups of high and low waves.
pub const WAVES: [Wave; 8] = [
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

impl Wave {
    fn displacement(&self, point: Vec2, time: f32) -> Vec3 {
        let k = TAU / self.wavelength;
        let speed = (GRAVITY / k).sqrt();
        let direction = Vec2::from_angle(self.angle);
        let (sin, cos) = (k * (direction.dot(point) - speed * time)).sin_cos();
        let amplitude = self.steepness / k;
        Vec3::new(direction.x * cos, sin, direction.y * cos) * amplitude
    }
}

/// Size of the waves above ground at the height `ground`, relative to their size
/// in deep water.
fn wave_size(ground: f32) -> f32 {
    let shallow = (1.0 - ground / SEA_BED).clamp(0.0, 1.0);
    1.0 + (SHORE_WAVES - 1.0) * shallow
}

/// How far the water that rests at `point` (x, z) moves at `time`. The ground
/// below that point is at the height `ground`.
fn displacement(point: Vec2, time: f32, ground: f32) -> Vec3 {
    let waves: Vec3 = WAVES
        .iter()
        .map(|wave| wave.displacement(point, time))
        .sum();
    waves * wave_size(ground)
}

/// Finds the rest position of the water that is now at `point` (x, z).
fn rest_position(point: Vec2, time: f32, ground: impl Fn(Vec2) -> f32) -> Vec2 {
    // In deep water, each step divides the error by more than two, because the
    // sum of the steepness values is below 0.5. Near a shore, the search is
    // slower, because the size of the waves also changes.
    const SEARCH_STEPS: usize = 8;

    let mut rest = point;
    for _ in 0..SEARCH_STEPS {
        rest = point - displacement(rest, time, ground(rest)).xz();
    }
    rest
}

/// Height of the surface above the world position `point` (x, z). `ground` gives
/// the height of the ground at any position.
pub fn height(point: Vec2, time: f32, ground: impl Fn(Vec2) -> f32) -> f32 {
    let rest = rest_position(point, time, &ground);
    displacement(rest, time, ground(rest)).y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deep(_: Vec2) -> f32 {
        SEA_BED
    }

    #[test]
    fn height_matches_the_displaced_surface() {
        // A beach that goes up toward +X, as steep as a cliff.
        let beach = |point: Vec2| point.x.clamp(SEA_BED, 3.0);
        for ground in [&deep as &dyn Fn(Vec2) -> f32, &beach] {
            for i in 0..500 {
                let rest = Vec2::new(i as f32 * 0.08 - 20.0, i as f32 * -0.41 + 60.0);
                let time = i as f32 * 0.17;
                let moved = displacement(rest, time, ground(rest));
                let error = height(rest + moved.xz(), time, ground) - moved.y;
                assert!(error.abs() < 0.05, "error of {error} m at {rest}");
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
    fn height_stays_below_the_sum_of_amplitudes() {
        let limit: f32 = WAVES.iter().map(|w| w.steepness * w.wavelength / TAU).sum();
        for i in 0..500 {
            let h = height(Vec2::new(i as f32, i as f32 * 0.3), i as f32 * 0.1, deep);
            assert!(h.abs() <= limit + 1e-4);
        }
    }

    #[test]
    fn the_search_for_the_rest_position_converges() {
        let steepness: f32 = WAVES.iter().map(|w| w.steepness).sum();
        assert!(steepness < 0.5, "sum of {steepness}");
    }

    #[test]
    fn waves_travel_along_their_direction() {
        let wave = WAVES[0];
        let speed = (GRAVITY * wave.wavelength / TAU).sqrt();
        let step = Vec2::from_angle(wave.angle) * speed;
        let before = wave.displacement(Vec2::ZERO, 0.0);
        let after = wave.displacement(step, 1.0);
        assert!(before.distance(after) < 1e-3);
    }
}
