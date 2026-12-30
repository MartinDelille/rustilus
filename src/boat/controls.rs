//! What the player holds: the tiller and the sheet.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Boat, dynamics::Boom};

const MAX_RUDDER: f32 = 45f32.to_radians();
/// In radians per second.
const RUDDER_SPEED: f32 = 0.6;
const SHEET_RANGE: (f32, f32) = (10f32.to_radians(), 80f32.to_radians());
/// In radians per second.
const SHEET_SPEED: f32 = 36f32.to_radians();

#[derive(Component, Debug, Clone)]
pub struct Helm {
    /// Angle of the rudder. A positive angle turns the bow to starboard.
    pub rudder: f32,
    /// Largest angle that the sheet lets the boom swing to each side.
    pub sheet: f32,
}

impl Default for Helm {
    fn default() -> Self {
        Self {
            rudder: 0.0,
            sheet: 45f32.to_radians(),
        }
    }
}

impl Helm {
    /// Moves the rudder and the sheet. Both inputs are between -1 and 1.
    fn adjust(&mut self, rudder: f32, sheet: f32, seconds: f32) {
        self.rudder =
            (self.rudder + rudder * RUDDER_SPEED * seconds).clamp(-MAX_RUDDER, MAX_RUDDER);
        self.sheet =
            (self.sheet + sheet * SHEET_SPEED * seconds).clamp(SHEET_RANGE.0, SHEET_RANGE.1);
    }
}

/// Left and Right move the tiller, so the bow turns to the opposite side.
/// Up eases the sheet and Down pulls it in.
pub fn steer(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut helms: Query<&mut Helm>) {
    let axis = |positive: [KeyCode; 2], negative: [KeyCode; 2]| {
        f32::from(keys.any_pressed(positive) as i8 - keys.any_pressed(negative) as i8)
    };
    let rudder = axis(
        [KeyCode::ArrowLeft, KeyCode::KeyA],
        [KeyCode::ArrowRight, KeyCode::KeyD],
    );
    let sheet = axis(
        [KeyCode::ArrowUp, KeyCode::KeyW],
        [KeyCode::ArrowDown, KeyCode::KeyS],
    );
    for mut helm in &mut helms {
        helm.adjust(rudder, sheet, time.delta_secs());
    }
}

type BoatState = (
    &'static mut Position,
    &'static mut Rotation,
    &'static mut LinearVelocity,
    &'static mut AngularVelocity,
    &'static mut Helm,
    &'static mut Boom,
);

/// R puts the boat back at its start.
pub fn reset(keys: Res<ButtonInput<KeyCode>>, mut boats: Query<BoatState, With<Boat>>) {
    if !keys.just_pressed(KeyCode::KeyR) {
        return;
    }
    for (mut position, mut rotation, mut velocity, mut spin, mut helm, mut boom) in &mut boats {
        position.0 = Vec3::ZERO;
        *rotation = Rotation::default();
        velocity.0 = Vec3::ZERO;
        spin.0 = Vec3::ZERO;
        *helm = Helm::default();
        *boom = Boom::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helm_stays_inside_its_limits() {
        let mut helm = Helm::default();
        helm.adjust(1.0, 1.0, 100.0);
        assert_eq!((helm.rudder, helm.sheet), (MAX_RUDDER, SHEET_RANGE.1));
        helm.adjust(-1.0, -1.0, 100.0);
        assert_eq!((helm.rudder, helm.sheet), (-MAX_RUDDER, SHEET_RANGE.0));
    }
}
