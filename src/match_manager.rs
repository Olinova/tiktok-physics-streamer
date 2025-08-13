// src/match_manager.rs
use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use crate::{
    ARENA_WIDTH, ARENA_HEIGHT,
    BlobBody, Blob, MatchState, MatchIntensity, KnockOutEvent, LastHitBy, Score, KillZone, HitCooldown, ParryCooldown, SpawnParticlesEvent,
};
use crate::effects::Screenshake;

const KO_INTENSITY_BOOST: f32 = 50.0;
const LAST_HIT_EXPIRY: f32 = 5.0;

/// Failsafe Win-Con: KO blobs that go outside the arena bounds (without relying on sensors)
pub fn out_of_bounds_ko_system(
    mut ko_events: EventWriter<KnockOutEvent>,
    blobs: Query<(Entity, Option<&LastHitBy>, &GlobalTransform), With<BlobBody>>,
) {
    // A small margin beyond the visible bounds so we don't KO right on the line
    let margin = 20.0;
    let max_x = ARENA_WIDTH / 2.0 + margin;
    let max_y = ARENA_HEIGHT / 2.0 + margin;

    for (entity, last_hit, gt) in blobs.iter() {
        let pos = gt.translation().truncate();
        if pos.x.abs() > max_x || pos.y.abs() > max_y {
            let attacker = last_hit.map(|lh| lh.attacker);
            ko_events.send(KnockOutEvent { victim: entity, attacker });
        }
    }
}

/// System: Detects when Blobs enter the KillZone and sends a KO event.
pub fn kill_zone_system(
    mut collision_events: EventReader<CollisionEvent>,
    killzone_query: Query<&KillZone>,
    blob_query: Query<Option<&LastHitBy>, With<BlobBody>>,
    mut ko_events: EventWriter<KnockOutEvent>,
    // FIX: We use GlobalTransform for reliable position checking
    blob_gt: Query<&GlobalTransform, With<BlobBody>>,
) {
    for collision_event in collision_events.read() {
        if let CollisionEvent::Started(entity1, entity2, _flags) = collision_event {
            
            let (blob_entity, _) = if killzone_query.contains(*entity1) && blob_query.contains(*entity2) {
                (*entity2, *entity1)
            } else if killzone_query.contains(*entity2) && blob_query.contains(*entity1) {
                (*entity1, *entity2)
            } else {
                continue;
            };

            // Robustness Check: Ensure the blob is actually significantly out of bounds.
            // This prevents the initialization errors seen in the logs.
            if let Ok(blob_global_transform) = blob_gt.get(blob_entity) {
                let pos = blob_global_transform.translation().truncate();
                // Require the blob to be at least 10 pixels past the arena edge
                let out_x = pos.x.abs() > (ARENA_WIDTH / 2.0 + 10.0);
                let out_y = pos.y.abs() > (ARENA_HEIGHT / 2.0 + 10.0);

                if !(out_x || out_y) {
                    // Ignore if still inside bounds (false positive collision)
                    continue;
                }
            }

            // Determine the attacker
            let attacker = if let Ok(Some(last_hit)) = blob_query.get(blob_entity) {
                Some(last_hit.attacker)
            } else {
                None
            };

            // Trigger the KO event.
            ko_events.send(KnockOutEvent {
                victim: blob_entity,
                attacker,
            });
        }
    }
}

/// System to process KnockOutEvents
pub fn handle_ko_events(
    mut commands: Commands,
    mut ko_events: EventReader<KnockOutEvent>,
    mut match_state: ResMut<MatchState>,
    mut intensity: ResMut<MatchIntensity>,
    mut screenshake: ResMut<Screenshake>,
    mut score_query: Query<&mut Score>,
    // Reliable existence check
    existing_blobs: Query<(), With<BlobBody>>,
    // For dopamine particles at KO position
    blob_info: Query<(&Blob, &GlobalTransform), With<BlobBody>>,
    mut particle_events: EventWriter<SpawnParticlesEvent>,
) {
    for event in ko_events.read() {
        // Ensure the entity still exists (crucial when dealing with potential duplicate events)
        if existing_blobs.get(event.victim).is_ok() {
            // Capture position and color BEFORE despawn for particle burst
            let (pos, color, damage) = if let Ok((blob, gt)) = blob_info.get(event.victim) {
                (gt.translation().truncate(), blob.color, blob.accumulated_damage)
            } else {
                (Vec2::ZERO, Color::WHITE, 0.0)
            };

            // KO particle burst (radial)
            let amount = (20.0 + damage * 0.4).clamp(40.0, 200.0) as u32;
            let intensity_value = (300.0 + damage * 5.0).clamp(300.0, 1200.0);
            particle_events.send(SpawnParticlesEvent {
                position: pos,
                color,
                amount,
                intensity: intensity_value,
                direction: Vec2::ZERO,
            });

            commands.entity(event.victim).despawn_recursive();
            
            if match_state.living_blobs > 0 {
                 match_state.living_blobs -= 1;
            }
           
            intensity.meter += KO_INTENSITY_BOOST;
            screenshake.add_trauma(1.0);

            // Update score
            if let Some(attacker) = event.attacker {
                // Ensure the attacker still exists before awarding score
                if existing_blobs.get(attacker).is_ok() {
                     if let Ok(mut score) = score_query.get_mut(attacker) {
                        score.kos += 1;
                        println!("🪓 KO! Scored by {:?}. Total KOs: {}. Remaining: {}", attacker, score.kos, match_state.living_blobs);
                    }
                }
            } else {
                 println!("💥 KO! (Self-destruct). Remaining: {}", match_state.living_blobs);
            }
        }
    }
}

/// Updates the timer for LastHitBy.
pub fn update_last_hit_timer(
    mut commands: Commands,
    mut query: Query<(Entity, &mut LastHitBy)>,
    time: Res<Time>,
) {
    for (entity, mut last_hit) in query.iter_mut() {
        last_hit.timer += time.delta_seconds();
        if last_hit.timer > LAST_HIT_EXPIRY {
            commands.entity(entity).remove::<LastHitBy>();
        }
    }
}

/// Decrease per-blob hit cooldowns
pub fn update_hit_cooldowns(
    mut commands: Commands,
    mut query: Query<(Entity, &mut HitCooldown)>,
    time: Res<Time>,
) {
    for (entity, mut cd) in query.iter_mut() {
        cd.timer -= time.delta_seconds();
        if cd.timer <= 0.0 {
            commands.entity(entity).remove::<HitCooldown>();
        }
    }
}

/// Decrease per-entity parry cooldowns
pub fn update_parry_cooldowns(
    mut commands: Commands,
    mut query: Query<(Entity, &mut ParryCooldown)>,
    time: Res<Time>,
) {
    for (entity, mut cd) in query.iter_mut() {
        cd.timer -= time.delta_seconds();
        if cd.timer <= 0.0 {
            commands.entity(entity).remove::<ParryCooldown>();
        }
    }
}

/// System to manage the overall match flow and escalation
pub fn match_flow_system(
    mut match_state: ResMut<MatchState>,
    mut intensity: ResMut<MatchIntensity>,
) {
    if !match_state.is_sudden_death && match_state.living_blobs <= 2 && match_state.living_blobs > 0 {
        match_state.is_sudden_death = true;
        intensity.meter += 200.0;
        println!("🚨 SUDDEN DEATH!");
    }
}