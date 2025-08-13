// src/effects.rs
use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use rand::Rng;
use crate::{ArenaCamera, BlobBody, BlobVisuals, Particle, SpawnParticlesEvent};

// (Screenshake implementation remains the same)
#[derive(Resource, Default)]
pub struct Screenshake { pub trauma: f32, }
impl Screenshake {
    pub fn add_trauma(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
    }
}
// Softer screen shake
const MAX_SHAKE_OFFSET: f32 = 10.0;
const MAX_SHAKE_ANGLE: f32 = 0.02;
const TRAUMA_DECAY: f32 = 2.5;

pub fn apply_screenshake(
    mut screenshake: ResMut<Screenshake>,
    time: Res<Time>,
    mut camera_query: Query<&mut Transform, With<ArenaCamera>>,
) {
    if screenshake.trauma > 0.0 {
        screenshake.trauma = (screenshake.trauma - TRAUMA_DECAY * time.delta_seconds()).max(0.0);
        let shake = screenshake.trauma * screenshake.trauma;
        if let Ok(mut transform) = camera_query.get_single_mut() {
            let mut rng = rand::thread_rng();
            let offset_x = MAX_SHAKE_OFFSET * shake * rng.gen_range(-1.0..1.0);
            let offset_y = MAX_SHAKE_OFFSET * shake * rng.gen_range(-1.0..1.0);
            let angle = MAX_SHAKE_ANGLE * shake * rng.gen_range(-1.0..1.0);
            transform.translation.x = offset_x;
            transform.translation.y = offset_y;
            transform.rotation = Quat::from_rotation_z(angle);
        }
    } else {
        if let Ok(mut transform) = camera_query.get_single_mut() {
            if transform.translation.x != 0.0 || transform.translation.y != 0.0 || transform.rotation != Quat::IDENTITY {
                transform.translation.x = 0.0;
                transform.translation.y = 0.0;
                transform.rotation = Quat::IDENTITY;
            }
        }
    }
}

// --- Squash and Stretch System ---

/// Modifies the scale and rotation of the BlobVisuals sprite based on velocity.
pub fn apply_squash_and_stretch(
    blob_query: Query<(&Velocity, &Children), With<BlobBody>>,
    mut visuals_query: Query<&mut Transform, With<BlobVisuals>>,
) {
    const MAX_STRETCH: f32 = 1.5;
    const MIN_SQUASH: f32 = 0.7;
    const SPEED_THRESHOLD: f32 = 50.0;

    for (velocity, children) in blob_query.iter() {
        let visual_entity = children.iter().find(|&&child| visuals_query.contains(child));

        if let Some(&visual_entity) = visual_entity {
            if let Ok(mut transform) = visuals_query.get_mut(visual_entity) {
                let speed = velocity.linvel.length();

                if speed < SPEED_THRESHOLD {
                    transform.scale = transform.scale.lerp(Vec3::ONE, 0.1);
                    transform.rotation = transform.rotation.slerp(Quat::IDENTITY, 0.1);
                    continue;
                }

                // Calculate factors
                let stretch_factor = 1.0 + (speed / 1500.0).min(MAX_STRETCH - 1.0);
                let squash_factor = (1.0 / stretch_factor).max(MIN_SQUASH);

                // Determine direction of movement
                let direction = velocity.linvel.normalize_or_zero();

                // Calculate the rotation
                let angle = direction.y.atan2(direction.x) - std::f32::consts::FRAC_PI_2;
                let target_rotation = Quat::from_rotation_z(angle);

                // Apply rotation and scale
                transform.rotation = target_rotation;
                transform.scale = Vec3::new(squash_factor, stretch_factor, 1.0);
            }
        }
    }
}

// --- Particle System ---

/// Spawns particles based on events (e.g., impacts)
pub fn handle_particle_spawns(
    mut commands: Commands,
    mut events: EventReader<SpawnParticlesEvent>,
) {
    let mut rng = rand::thread_rng();
    for event in events.read() {
        for _ in 0..event.amount {
            
            let velocity = if event.direction == Vec2::ZERO {
                // Radial burst (for parries)
                let direction = Vec2::new(rng.gen_range(-1.0..1.0), rng.gen_range(-1.0..1.0)).normalize_or_zero();
                let speed = rng.gen_range(100.0..300.0) + event.intensity * 0.2;
                direction * speed
            } else {
                // Directional spray (for hits)
                let spread_angle = rng.gen_range(-0.5..0.5);
                let particle_direction = Quat::from_rotation_z(spread_angle).mul_vec3(event.direction.extend(0.0)).truncate();
                let speed = rng.gen_range(100.0..300.0) + event.intensity * 0.2;
                particle_direction * speed
            };

            commands.spawn((
                SpriteBundle {
                    sprite: Sprite {
                        color: event.color,
                        custom_size: Some(Vec2::new(5.0, 5.0)),
                        ..default()
                    },
                    // Spawn high up (Z-index 5.0)
                    transform: Transform::from_xyz(event.position.x, event.position.y, 5.0),
                    ..default()
                },
                // Crucial: Particles must have RigidBody to use Velocity/Damping in Rapier
                RigidBody::Dynamic,
                Velocity::linear(velocity),
                Damping { linear_damping: 4.0, angular_damping: 0.0 },
                Collider::ball(2.5),
                // Ensure particles do not interact with the main physics world
                CollisionGroups::new(Group::NONE, Group::NONE),
                Particle {
                    lifetime: rng.gen_range(0.5..1.0),
                },
            ));
        }
    }
}

/// Updates particle lifetime and visuals (fade out)
pub fn update_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut Particle, &mut Transform)>,
) {
    for (entity, mut particle, mut transform) in query.iter_mut() {
        particle.lifetime -= time.delta_seconds();
        if particle.lifetime <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            // Fade out (scale down)
            let scale = (particle.lifetime / 0.5).clamp(0.0, 1.0);
           transform.scale = Vec3::new(scale, scale, 1.0);
        }
    }
}