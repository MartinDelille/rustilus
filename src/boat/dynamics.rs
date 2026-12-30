//! Forces of the wind and the water on the boat.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{controls::Helm, tuning::BoatTuning};
use crate::wind::Wind;

/// The boom swings around the mast like a door.
#[derive(Component, Debug, Clone, Default)]
pub struct Boom {
    /// 0 points at the stern. A positive angle is on the starboard side.
    pub angle: f32,
    /// In radians per second.
    pub speed: f32,
}

impl Boom {
    /// Direction from the mast to the end of the boom, in the boat frame.
    pub fn direction(&self) -> Vec3 {
        swing(self.angle)
    }

    /// Direction in which the boom moves when its angle grows.
    fn tangent(&self) -> Vec3 {
        Vec3::new(self.angle.sin(), 0.0, self.angle.cos())
    }

    fn update(&mut self, torque: f32, limit: f32, tuning: &BoatTuning, seconds: f32) {
        let friction = self.speed * tuning.boom_friction;
        self.speed += (torque - friction) / tuning.boom_inertia * seconds;
        self.angle += self.speed * seconds;
        if self.angle.abs() >= limit {
            // The sheet is tight and stops the boom.
            self.angle = self.angle.clamp(-limit, limit);
            self.speed = 0.0;
        }
    }
}

/// Unit vector that points aft, turned toward starboard by `angle`.
fn swing(angle: f32) -> Vec3 {
    Vec3::new(-angle.cos(), 0.0, angle.sin())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceKind {
    Sail,
    Keel,
    Rudder,
    Hull,
}

/// One force on the boat, in the boat frame.
#[derive(Debug, Clone, Copy)]
pub struct BoatForce {
    pub kind: ForceKind,
    pub point: Vec3,
    pub force: Vec3,
}

/// Result of the last simulation step, for the sail cloth and the display.
#[derive(Component, Debug, Clone, Default)]
pub struct BoatForces {
    pub forces: Vec<BoatForce>,
    /// Wind that the crew feels at the sail, in the boat frame.
    pub apparent_wind: Vec3,
}

/// Movement of the boat and of the air, in the boat frame.
#[derive(Debug, Clone, Copy)]
struct Motion {
    /// Vertical direction of the world.
    up: Vec3,
    velocity: Vec3,
    angular_velocity: Vec3,
    wind: Vec3,
}

impl Motion {
    /// Speed along the water of a point below the boat.
    ///
    /// Only the course and the turn of the boat count. Otherwise the keel
    /// works like the tail of a fish when the waves roll the boat, and the boat
    /// moves without wind.
    fn water_speed_at(&self, point: Vec3, center_of_mass: Vec3) -> Vec3 {
        let turn = self.angular_velocity.project_onto_normalized(self.up);
        self.velocity.reject_from_normalized(self.up) + turn.cross(point - center_of_mass)
    }

    fn velocity_at(&self, point: Vec3, center_of_mass: Vec3) -> Vec3 {
        self.velocity + self.angular_velocity.cross(point - center_of_mass)
    }
}

fn compute_forces(tuning: &BoatTuning, motion: &Motion, helm: &Helm, boom: &Boom) -> BoatForces {
    let velocity_at = |point| motion.velocity_at(point, tuning.center_of_mass);

    let water_speed_at = |point| motion.water_speed_at(point, tuning.center_of_mass);

    let sail_center = tuning.sail_center(boom.direction());
    let swing_velocity = boom.tangent() * boom.speed * tuning.sail_arm();
    let apparent_wind = motion.wind - velocity_at(sail_center);
    let sail = tuning
        .sail
        .force(apparent_wind - swing_velocity, boom.direction(), Vec3::Y);

    let keel = tuning
        .keel
        .force(-water_speed_at(tuning.keel_position), Vec3::NEG_X, Vec3::Y);
    let rudder = tuning.rudder.force(
        -water_speed_at(tuning.rudder_position),
        swing(helm.rudder),
        Vec3::Y,
    );

    let velocity = water_speed_at(tuning.center_of_mass);
    let hull = -velocity * (tuning.linear_drag + tuning.quadratic_drag * velocity.abs());

    BoatForces {
        forces: vec![
            BoatForce {
                kind: ForceKind::Sail,
                point: sail_center,
                force: sail,
            },
            BoatForce {
                kind: ForceKind::Keel,
                point: tuning.keel_position,
                force: keel,
            },
            BoatForce {
                kind: ForceKind::Rudder,
                point: tuning.rudder_position,
                force: rudder,
            },
            BoatForce {
                kind: ForceKind::Hull,
                point: tuning.center_of_mass,
                force: hull,
            },
        ],
        apparent_wind,
    }
}

pub fn sail_boat(
    time: Res<Time>,
    wind: Res<Wind>,
    tuning: Res<BoatTuning>,
    mut boats: Query<(&Helm, &mut Boom, &mut BoatForces, Forces)>,
) {
    for (helm, mut boom, mut result, mut body) in &mut boats {
        let (position, rotation) = (body.position(), body.rotation());
        let to_boat = rotation.inverse();
        let motion = Motion {
            up: to_boat * Vec3::Y,
            velocity: to_boat * body.linear_velocity(),
            angular_velocity: to_boat * body.angular_velocity(),
            wind: to_boat * wind.velocity(),
        };

        *result = compute_forces(&tuning, &motion, helm, &boom);
        let mut boom_torque = 0.0;
        for BoatForce { kind, point, force } in &result.forces {
            body.apply_force_at_point(rotation * *force, position + rotation * *point);
            if *kind == ForceKind::Sail {
                boom_torque = force.dot(boom.tangent()) * tuning.sail_arm();
            }
        }
        body.apply_torque(rotation * (-motion.angular_velocity * tuning.angular_drag));

        boom.update(boom_torque, helm.sheet, &tuning, time.delta_secs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT_REST: Motion = Motion {
        up: Vec3::Y,
        velocity: Vec3::ZERO,
        angular_velocity: Vec3::ZERO,
        wind: Vec3::ZERO,
    };

    fn force_of(result: &BoatForces, kind: ForceKind) -> Vec3 {
        result.forces.iter().find(|f| f.kind == kind).unwrap().force
    }

    #[test]
    fn the_wind_swings_the_boom_to_leeward_until_the_sheet_stops_it() {
        let tuning = BoatTuning::default();
        let helm = Helm::default();
        for side in [1.0, -1.0] {
            let motion = Motion {
                wind: Vec3::Z * 6.0 * side,
                ..AT_REST
            };
            let mut boom = Boom::default();
            for _ in 0..600 {
                let result = compute_forces(&tuning, &motion, &helm, &boom);
                let torque = force_of(&result, ForceKind::Sail).dot(boom.tangent());
                boom.update(torque * tuning.sail_arm(), helm.sheet, &tuning, 1.0 / 60.0);
                assert!(boom.angle.abs() <= helm.sheet);
            }
            assert!((boom.angle - side * helm.sheet).abs() < 1e-4);
            let result = compute_forces(&tuning, &motion, &helm, &boom);
            assert!(force_of(&result, ForceKind::Sail).x > 100.0);
        }
    }

    #[test]
    fn the_rudder_needs_speed() {
        let tuning = BoatTuning::default();
        let helm = Helm {
            rudder: 0.5,
            ..default()
        };
        let at_rest = compute_forces(&tuning, &AT_REST, &helm, &Boom::default());
        assert_eq!(force_of(&at_rest, ForceKind::Rudder), Vec3::ZERO);

        let moving = Motion {
            velocity: Vec3::X * 2.0,
            ..AT_REST
        };
        let moving = compute_forces(&tuning, &moving, &helm, &Boom::default());
        // The stern goes to port, so the bow goes to starboard.
        assert!(force_of(&moving, ForceKind::Rudder).z < -100.0);
    }

    #[test]
    fn water_never_adds_energy() {
        let tuning = BoatTuning::default();
        for step in 0..100 {
            let angle = step as f32;
            let motion = Motion {
                velocity: Vec3::new(angle.cos(), 0.0, angle.sin()) * 3.0,
                ..AT_REST
            };
            let result = compute_forces(&tuning, &motion, &Helm::default(), &Boom::default());
            let power: f32 = [ForceKind::Keel, ForceKind::Rudder, ForceKind::Hull]
                .map(|kind| force_of(&result, kind).dot(motion.velocity))
                .iter()
                .sum();
            assert!(power < 0.0);
        }
    }
}
