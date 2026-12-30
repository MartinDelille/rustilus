//! Lift and drag of a thin plate in a moving fluid.
//!
//! The sail, the keel and the rudder all use this model.

use bevy::math::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct Foil {
    /// Density of the fluid, in kg/m3.
    pub density: f32,
    /// In m2.
    pub area: f32,
    /// Largest lift coefficient, reached at 45 degrees.
    pub lift: f32,
    /// Drag coefficient when the plate is parallel to the flow.
    pub min_drag: f32,
    /// Extra drag coefficient when the plate faces the flow.
    pub max_drag: f32,
}

impl Foil {
    /// Force of the fluid on the foil.
    ///
    /// `flow` is the velocity of the fluid relative to the foil. `chord` and
    /// `span` are the unit vectors along the width and the height of the plate.
    pub fn force(&self, flow: Vec3, chord: Vec3, span: Vec3) -> Vec3 {
        // Flow along the span does not push the plate.
        let flow = flow.reject_from_normalized(span);
        let speed = flow.length();
        if speed < 1e-4 {
            return Vec3::ZERO;
        }
        let flow_direction = flow / speed;
        let normal = chord.cross(span);
        let sin_angle = flow_direction.dot(normal);

        // The size of this vector is `lift * sin(2 * angle)`. It is
        // perpendicular to the flow, on the side that the flow pushes.
        let lift = 2.0 * self.lift * sin_angle * (normal - flow_direction * sin_angle);
        let drag = (self.min_drag + self.max_drag * sin_angle * sin_angle) * flow_direction;
        0.5 * self.density * self.area * speed * speed * (lift + drag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOIL: Foil = Foil {
        density: 1.0,
        area: 2.0,
        lift: 1.2,
        min_drag: 0.05,
        max_drag: 1.3,
    };

    /// Force for a flow along +X and a plate turned by `angle`.
    fn force(angle: f32) -> Vec3 {
        let chord = Vec3::new(angle.cos(), 0.0, angle.sin());
        FOIL.force(Vec3::X * 3.0, chord, Vec3::Y)
    }

    #[test]
    fn a_plate_parallel_to_the_flow_has_no_lift() {
        assert!(force(0.0).z.abs() < 1e-5);
        assert!(force(0.0).x > 0.0);
    }

    #[test]
    fn lift_changes_side_with_the_angle() {
        assert!((force(0.3).z + force(-0.3).z).abs() < 1e-4);
        assert!(force(0.3).z.abs() > 1.0);
    }

    #[test]
    fn the_plate_is_the_same_from_both_ends() {
        let turned = force(0.3 + std::f32::consts::PI);
        assert!(force(0.3).distance(turned) < 1e-4);
    }

    #[test]
    fn the_flow_always_pushes_the_plate_along() {
        for step in 0..64 {
            assert!(force(step as f32 * 0.1).x > 0.0);
        }
    }
}
