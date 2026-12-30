//! All the numbers that decide how the boat sails.

use bevy::prelude::*;

use super::foil::Foil;

#[derive(Resource, Debug, Clone)]
pub struct BoatTuning {
    /// Length, height and width of the hull, in meters.
    pub hull_size: Vec3,
    /// In kilograms, ballast included.
    pub mass: f32,
    /// The ballast puts it below the deck, which brings the boat upright.
    pub center_of_mass: Vec3,
    /// Resistance to roll, yaw and pitch acceleration, in kg m2.
    pub inertia: Vec3,
    /// See [`FloatProbes`](crate::buoyancy::FloatProbes).
    pub probe_stiffness: f32,
    pub probe_damping: f32,

    /// Foot of the mast on the boom axis.
    pub mast: Vec3,
    pub boom_length: f32,
    /// Height of the sail above the boom.
    pub sail_height: f32,
    pub sail: Foil,
    /// Resistance of the boom and sail to swing acceleration, in kg m2.
    pub boom_inertia: f32,
    /// Friction of the boom, in newton meter seconds per radian.
    pub boom_friction: f32,

    pub keel: Foil,
    pub keel_position: Vec3,
    /// Length, height and width of the keel, in meters.
    pub keel_size: Vec3,
    pub rudder: Foil,
    pub rudder_position: Vec3,

    /// Water resistance of the hull along each axis, per m/s.
    pub linear_drag: Vec3,
    /// Water resistance of the hull along each axis, per (m/s)2.
    pub quadratic_drag: Vec3,
    /// Water resistance to roll, yaw and pitch, per rad/s.
    pub angular_drag: Vec3,
}

impl Default for BoatTuning {
    fn default() -> Self {
        Self {
            hull_size: Vec3::new(7.0, 1.0, 2.4),
            mass: 1000.0,
            center_of_mass: Vec3::new(0.0, -0.7, 0.0),
            inertia: Vec3::new(2500.0, 5000.0, 5000.0),
            probe_stiffness: 2700.0,
            probe_damping: 500.0,

            mast: Vec3::new(1.2, 2.2, 0.0),
            boom_length: 4.6,
            sail_height: 5.2,
            sail: Foil {
                density: 1.225,
                area: 20.0,
                lift: 1.2,
                min_drag: 0.06,
                max_drag: 1.3,
            },
            boom_inertia: 120.0,
            boom_friction: 60.0,

            keel: Foil {
                density: 1025.0,
                area: 1.2,
                lift: 2.0,
                min_drag: 0.01,
                max_drag: 1.5,
            },
            keel_position: Vec3::new(-0.3, -1.1, 0.0),
            keel_size: Vec3::new(1.2, 1.4, 0.12),
            rudder: Foil {
                density: 1025.0,
                area: 0.2,
                lift: 1.5,
                min_drag: 0.01,
                max_drag: 1.2,
            },
            rudder_position: Vec3::new(-3.3, -0.7, 0.0),

            linear_drag: Vec3::new(40.0, 0.0, 200.0),
            quadratic_drag: Vec3::new(35.0, 0.0, 300.0),
            angular_drag: Vec3::new(3000.0, 4000.0, 4000.0),
        }
    }
}

impl BoatTuning {
    /// The point of the boom axis where the wind pushes: one third of the boom
    /// behind the mast and one third of the sail above the boom.
    pub fn sail_center(&self, boom_direction: Vec3) -> Vec3 {
        self.mast + boom_direction * self.sail_arm() + Vec3::Y * self.sail_height / 3.0
    }

    /// Distance between the mast and the point where the wind pushes.
    pub fn sail_arm(&self) -> f32 {
        self.boom_length / 3.0
    }
}
