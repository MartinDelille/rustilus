//! Gerstner waves: waves that move the water sideways as well as up and down.
//!
//! The water shader uses the same formula and receives the same constants, so
//! the boat floats on the surface that the player sees.
//!
//! See <https://catlikecoding.com/unity/tutorials/flow/waves/>.

use std::f32::consts::TAU;

use bevy::math::{Vec2, Vec3, Vec3Swizzles};

const GRAVITY: f32 = 9.81;

#[derive(Debug, Clone, Copy)]
pub struct Wave {
    /// Direction of travel, in radians from +X toward +Z.
    pub angle: f32,
    /// 0 is flat, 1 is a wave that is about to break.
    pub steepness: f32,
    /// Distance between two crests, in meters.
    pub wavelength: f32,
}

/// The waves of the game: one long swell and two sets of small waves.
pub const WAVES: [Wave; 3] = [
    Wave {
        angle: 2.0,
        steepness: 0.3,
        wavelength: 40.0,
    },
    Wave {
        angle: 0.4,
        steepness: 0.1,
        wavelength: 5.0,
    },
    Wave {
        angle: 0.9,
        steepness: 0.03,
        wavelength: 2.0,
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

/// How far the water that rests at `point` (x, z) moves at `time`.
pub fn displacement(point: Vec2, time: f32) -> Vec3 {
    WAVES
        .iter()
        .map(|wave| wave.displacement(point, time))
        .sum()
}

/// Finds the rest position of the water that is now at `point` (x, z).
fn rest_position(point: Vec2, time: f32) -> Vec2 {
    // Each step divides the error by more than two, because the sum of the
    // steepness values is below 0.5.
    const SEARCH_STEPS: usize = 6;

    let mut rest = point;
    for _ in 0..SEARCH_STEPS {
        rest = point - displacement(rest, time).xz();
    }
    rest
}

/// Height of the surface above the world position `point` (x, z).
pub fn height(point: Vec2, time: f32) -> f32 {
    displacement(rest_position(point, time), time).y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_matches_the_displaced_surface() {
        for i in 0..500 {
            let rest = Vec2::new(i as f32 * 0.73 - 180.0, i as f32 * -0.41 + 60.0);
            let time = i as f32 * 0.17;
            let moved = displacement(rest, time);
            let error = height(rest + Vec2::new(moved.x, moved.z), time) - moved.y;
            assert!(error.abs() < 0.02, "error of {error} m at {rest}");
        }
    }

    #[test]
    fn height_stays_below_the_sum_of_amplitudes() {
        let limit: f32 = WAVES.iter().map(|w| w.steepness * w.wavelength / TAU).sum();
        for i in 0..500 {
            let h = height(Vec2::new(i as f32, i as f32 * 0.3), i as f32 * 0.1);
            assert!(h.abs() <= limit + 1e-4);
        }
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
