//! The true wind, which is the same everywhere.

use bevy::prelude::*;

/// How fast the player can turn the wind, in radians per second.
const TURN_SPEED: f32 = 0.6;

#[derive(Resource, Debug, Clone, Copy)]
pub struct Wind {
    /// Rotation around the vertical axis. At 0, the wind blows toward +Z.
    pub angle: f32,
    /// Speed in meters per second.
    pub speed: f32,
}

impl Default for Wind {
    fn default() -> Self {
        Self {
            angle: 0.0,
            speed: 6.0,
        }
    }
}

impl Wind {
    /// Velocity of the air.
    pub fn velocity(&self) -> Vec3 {
        Quat::from_rotation_y(self.angle) * Vec3::Z * self.speed
    }
}

pub struct WindPlugin;

impl Plugin for WindPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wind>().add_systems(
            Update,
            turn_wind.run_if(resource_exists::<ButtonInput<KeyCode>>),
        );
    }
}

/// Q and E turn the wind.
fn turn_wind(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut wind: ResMut<Wind>) {
    let direction = keys.pressed(KeyCode::KeyQ) as i8 - keys.pressed(KeyCode::KeyE) as i8;
    if direction != 0 {
        wind.angle += f32::from(direction) * TURN_SPEED * time.delta_secs();
    }
}
