//! The foam around the hull and behind the boat.
//!
//! The game remembers where the stern was. The water shader draws foam along
//! this trail, and around the hull.

use std::collections::VecDeque;

use avian3d::prelude::LinearVelocity;
use bevy::{prelude::*, render::render_resource::ShaderType};

use crate::{
    boat::{Boat, tuning::BoatTuning},
    ocean,
};

/// Number of trail points in the shader. The first one is the stern.
const POINTS: usize = 32;
/// Distance between two points of the trail, in meters.
const SPACING: f32 = 1.25;
const LENGTH: f32 = (POINTS - 1) as f32 * SPACING;
/// The foam disappears after this time, in seconds.
const LIFETIME: f32 = 14.0;
/// Below the first speed the boat leaves no foam. Above the second speed the
/// foam does not grow. In m/s.
const SPEEDS: (f32, f32) = (0.4, 3.0);
/// How fast each side of the trail spreads, in m/s.
const SPREAD: f32 = 0.12;
/// A longer move is a restart, not sailing.
const MAX_MOVE: f32 = 5.0;
/// The foam around the hull stays inside this distance from the hull.
const HULL_MARGIN: f32 = 3.0;

/// The layout matches `WakeSettings` in `water.wesl`.
#[derive(Resource, Debug, Clone, Copy, Default, ShaderType)]
pub struct WakeSettings {
    /// For each point, from the stern to the oldest: x, z, half width, foam.
    points: [Vec4; POINTS],
    /// Center of the hull at the water (x, z), direction of the bow (x, z).
    boat: Vec4,
    /// Half length and half width of the hull at the water, foam at the hull.
    hull: Vec4,
    /// Lowest (x, z) and highest (x, z) position of the foam.
    bounds: Vec4,
}

#[derive(Debug, Clone, Copy)]
struct TrailPoint {
    position: Vec2,
    time: f32,
    /// From 0 to 1.
    foam: f32,
}

/// Where the stern was, from the newest point to the oldest.
#[derive(Debug, Default)]
struct Trail(VecDeque<TrailPoint>);

impl Trail {
    fn follow(&mut self, stern: TrailPoint) {
        let distance = self
            .0
            .front()
            .map(|last| last.position.distance(stern.position));
        if distance.is_some_and(|distance| distance > MAX_MOVE) {
            self.0.clear();
        }
        if distance.is_none_or(|distance| distance >= SPACING) {
            self.0.push_front(stern);
            self.0.truncate(POINTS - 1);
        }
    }

    /// The points for the shader, which start at the stern.
    fn points(&self, stern: TrailPoint, half_width: f32) -> [Vec4; POINTS] {
        let mut previous = stern.position;
        let mut distance = 0.0;
        let mut points = [stern.position.extend(half_width).extend(0.0); POINTS];
        let mut last = points[0];
        let mut trail = std::iter::once(&stern).chain(&self.0);
        for point in &mut points {
            // The unused points repeat the last one, without foam.
            *point = last.with_w(0.0);
            if let Some(TrailPoint {
                position,
                time,
                foam,
            }) = trail.next()
            {
                distance += position.distance(previous);
                previous = *position;
                let age = stern.time - time;
                // The foam also fades with the distance, so that the oldest
                // point disappears without a jump.
                let fade = (1.0 - age / LIFETIME).max(0.0) * (1.0 - distance / LENGTH).max(0.0);
                *point = position
                    .extend(half_width + SPREAD * age)
                    .extend(foam * fade);
                last = *point;
            }
        }
        points
    }
}

pub struct WakePlugin;

impl Plugin for WakePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WakeSettings>()
            .add_systems(PostUpdate, update_wake.before(ocean::update_waves));
    }
}

fn update_wake(
    time: Res<Time>,
    tuning: Res<BoatTuning>,
    boat: Single<(&Transform, &LinearVelocity), With<Boat>>,
    mut trail: Local<Trail>,
    mut wake: ResMut<WakeSettings>,
) {
    let (transform, velocity) = *boat;
    let bow = (transform.rotation * Vec3::X).xz().normalize_or(Vec2::X);
    let (first, full) = SPEEDS;
    let foam = ((velocity.xz().dot(bow) - first) / (full - first)).clamp(0.0, 1.0);

    // The hull is a little shorter and narrower at the water than at the deck,
    // because the bow leans forward. See `hull_mesh`.
    let size = tuning.hull_size;
    let half_length = 0.47 * size.x;
    let half_width = 0.39 * size.z;
    let center = transform.translation.xz() - bow * 0.03 * size.x;

    let stern = TrailPoint {
        position: center - bow * half_length,
        time: time.elapsed_secs(),
        foam,
    };
    trail.follow(stern);
    let points = trail.points(stern, 0.7 * half_width);

    let reach = Vec2::splat(half_length + HULL_MARGIN);
    let (mut low, mut high) = (center - reach, center + reach);
    for point in points.iter().filter(|point| point.w > 0.0) {
        low = low.min(point.xy() - point.z);
        high = high.max(point.xy() + point.z);
    }
    *wake = WakeSettings {
        points,
        boat: center.extend(bow.x).extend(bow.y),
        hull: Vec4::new(half_length, half_width, foam, 0.0),
        bounds: low.extend(high.x).extend(high.y),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves along +X at 2 m/s, with 60 steps per second.
    fn sail(seconds: f32) -> (Trail, TrailPoint) {
        let mut trail = Trail::default();
        let at = |time: f32| TrailPoint {
            position: Vec2::X * 2.0 * time,
            time,
            foam: 1.0,
        };
        for step in 0..(seconds * 60.0) as usize {
            trail.follow(at(step as f32 / 60.0));
        }
        (trail, at(seconds))
    }

    #[test]
    fn the_foam_fades_and_spreads_behind_the_boat() {
        for seconds in [5.0, 60.0] {
            let (trail, stern) = sail(seconds);
            let points = trail.points(stern, 1.0);
            assert_eq!(points[0], stern.position.extend(1.0).extend(1.0));
            for pair in points.windows(2) {
                assert!(pair[1].x <= pair[0].x);
                assert!(pair[1].z >= pair[0].z);
                assert!(pair[1].w <= pair[0].w);
            }
        }
        // After a long time, the end of the trail has no foam left.
        let (trail, stern) = sail(60.0);
        assert!(trail.points(stern, 1.0)[POINTS - 1].w < 0.05);
    }

    #[test]
    fn a_restart_leaves_no_trail_across_the_sea() {
        let (mut trail, _) = sail(20.0);
        let start = TrailPoint {
            position: Vec2::new(-100.0, 50.0),
            time: 20.0,
            foam: 0.0,
        };
        trail.follow(start);
        for point in trail.points(start, 1.0) {
            assert_eq!(point.xy(), start.position);
        }
    }
}
