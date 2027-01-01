//! Floating bodies.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{island::Ground, physics::SimulationSet, waves::Sea};

/// Makes a rigid body float.
///
/// Each probe is a point of the body that the water pushes up in proportion to
/// its depth. Several probes make the body follow the slope of the waves.
#[derive(Component, Debug, Clone)]
pub struct FloatProbes {
    /// Probe positions, relative to the body.
    pub points: Vec<Vec3>,
    /// Upward force of one probe, in newtons per meter of depth.
    pub stiffness: f32,
    /// Resistance of one probe to vertical movement in the water, in newton
    /// seconds per meter.
    pub damping: f32,
    /// Depth at which a probe is fully under water and its force stops growing.
    pub max_depth: f32,
}

impl FloatProbes {
    fn force(&self, depth: f32, rising_speed: f32) -> f32 {
        if depth <= 0.0 {
            return 0.0;
        }
        let push = self.stiffness * depth.min(self.max_depth);
        // Water can push a body up but cannot pull it down.
        (push - self.damping * rising_speed).max(0.0)
    }
}

pub struct BuoyancyPlugin;

impl Plugin for BuoyancyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, float.in_set(SimulationSet::Forces));
    }
}

fn float(
    time: Res<Time>,
    sea: Res<Sea>,
    ground: Ground,
    mut bodies: Query<(&FloatProbes, Forces)>,
) {
    let now = time.elapsed_secs();
    let step = time.delta_secs();
    if step == 0.0 {
        return;
    }
    for (probes, mut forces) in &mut bodies {
        let (position, rotation) = (forces.position(), forces.rotation());
        for point in &probes.points {
            let point = position + rotation * *point;
            let water = |time| sea.height(point.xz(), time, |point| ground.height(point));
            let surface = water(now);
            let surface_speed = (surface - water(now - step)) / step;
            let rising_speed = forces.velocity_at_point(point).y - surface_speed;
            let force = probes.force(surface - point.y, rising_speed);
            forces.apply_force_at_point(Vec3::Y * force, point);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_only_pushes_up_and_only_under_water() {
        let probes = FloatProbes {
            points: vec![],
            stiffness: 100.0,
            damping: 50.0,
            max_depth: 1.0,
        };
        assert_eq!(probes.force(-0.1, 0.0), 0.0);
        assert_eq!(probes.force(0.5, 0.0), 50.0);
        assert_eq!(probes.force(5.0, 0.0), 100.0);
        assert_eq!(probes.force(0.5, 10.0), 0.0);
    }
}
