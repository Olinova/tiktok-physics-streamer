// src/match_manager.rs
use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use crate::{BlobBody, MatchState, MatchIntensity, KnockOutEvent, LastHitBy, Score, KillZone};
use crate::effects::Screenshake;

const KO_INTENSITY_BOOST: f32 = 50.0;
const LAST_HIT_EXPIRY: f32 = 5.0; // 5 seconds to attribute a KO

/// System: Detects when Blobs enter the KillZone and sends a KO event.
pub fn kill_zone_system(
    mut collision_events: EventReader<CollisionEvent>,
    killzone_query: Query<&KillZone>,
    // Query includes Option<&LastHitBy> to determine the attacker
    blob_query: Query<Option<&LastHitBy>, With<BlobBody>>,
    mut ko_events: EventWriter<KnockOutEvent>,
) {
    for collision_event in collision_events.read() {
        // We look for the START of a collision (when the blob first enters the zone)
        if let CollisionEvent::Started(entity1, entity2, _flags) = collision_event {
            
            let (blob_entity, _) = if killzone_query.contains(*entity1) && blob_query.contains(*entity2) {
                (*entity2, *entity1)
            } else if killzone_query.contains(*entity2) && blob_query.contains(*entity1) {
                (*entity1, *entity2)
            } else {
                continue;
            };

            // Determine the attacker if LastHitBy component exists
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
) {
    for event in ko_events.read() {
        // Ensure the entity still exists before trying to despawn
        if commands.get_entity(event.victim).is_some() {
            // Despawn the victim and its children (swords, text) recursively
            commands.entity(event.victim).despawn_recursive();
            
            // Update Match State
            if match_state.living_blobs > 0 {
                 match_state.living_blobs -= 1;
            }
           
            // The Payoff (Blueprint: Major "Intensity" Gain + Visual Flourish)
            intensity.meter += KO_INTENSITY_BOOST;
            screenshake.add_trauma(1.0); // Max screenshake for a KO

            // Update score if there was an attacker and they still exist
            if let Some(attacker) = event.attacker {
                if let Ok(mut score) = score_query.get_mut(attacker) {
                    score.kos += 1;
                    println!("KO! Scored by {:?}. Total KOs: {}. Remaining: {}", attacker, score.kos, match_state.living_blobs);
                }
            } else {
                 println!("KO! (Self-destruct). Remaining: {}", match_state.living_blobs);
            }
        }
    }
}

/// Updates the timer for LastHitBy and removes the component if expired.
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

/// System to manage the overall match flow and escalation
pub fn match_flow_system(
    mut match_state: ResMut<MatchState>,
    mut intensity: ResMut<MatchIntensity>,
) {
    // Check for "Last Blob Standing" Climax
    if !match_state.is_sudden_death && match_state.living_blobs <= 2 && match_state.living_blobs > 0 {
        // Trigger Sudden Death
        match_state.is_sudden_death = true;
        
        // Immediately boost intensity significantly
        intensity.meter += 200.0;

        println!("SUDDEN DEATH!");
    }

    if match_state.living_blobs <= 1 {
        // Match Over (TODO: Implement match reset logic)
    }
}