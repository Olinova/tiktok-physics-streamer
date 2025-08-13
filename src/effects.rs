// src/effects.rs
use bevy::prelude::*;
use rand::Rng;
use crate::ArenaCamera;

// Resource to manage screenshake intensity
#[derive(Resource, Default)]
pub struct Screenshake {
    pub trauma: f32, // Accumulated intensity (0.0 to 1.0)
}

impl Screenshake {
    pub fn add_trauma(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
    }
}

const MAX_SHAKE_OFFSET: f32 = 40.0;
const MAX_SHAKE_ANGLE: f32 = 0.1; // Radians
const TRAUMA_DECAY: f32 = 1.5; // Decay per second

/// System: Applies screenshake to the camera based on current trauma.
pub fn apply_screenshake(
    mut screenshake: ResMut<Screenshake>,
    time: Res<Time>,
    mut camera_query: Query<&mut Transform, With<ArenaCamera>>,
) {
    if screenshake.trauma > 0.0 {
        // Decay the trauma over time
        screenshake.trauma = (screenshake.trauma - TRAUMA_DECAY * time.delta_seconds()).max(0.0);

        // Calculate the shake amount. Squaring the trauma emphasizes high-impact hits.
        let shake = screenshake.trauma * screenshake.trauma;

        if let Ok(mut transform) = camera_query.get_single_mut() {
            let mut rng = rand::thread_rng();
            
            // Calculate random offsets and rotation
            let offset_x = MAX_SHAKE_OFFSET * shake * rng.gen_range(-1.0..1.0);
            let offset_y = MAX_SHAKE_OFFSET * shake * rng.gen_range(-1.0..1.0);
            let angle = MAX_SHAKE_ANGLE * shake * rng.gen_range(-1.0..1.0);

            // Apply the offset and rotation
            transform.translation.x = offset_x;
            transform.translation.y = offset_y;
            transform.rotation = Quat::from_rotation_z(angle);
        }
    } else {
        // Ensure the camera resets perfectly when trauma is 0
        if let Ok(mut transform) = camera_query.get_single_mut() {
            if transform.translation.x != 0.0 || transform.translation.y != 0.0 || transform.rotation != Quat::IDENTITY {
                transform.translation.x = 0.0;
                transform.translation.y = 0.0;
                transform.rotation = Quat::IDENTITY;
            }
        }
    }
}