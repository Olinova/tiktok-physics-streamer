use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use rand::Rng;
use crate::{Blob, BlobBody, Sword, SwordSensor, MatchIntensity, HitStop, effects::Screenshake};

// Physics Tuning Parameters
const PARRY_MULTIPLIER: f32 = 2.5;
const CRITICAL_HIT_CHANCE: f32 = 0.05;
const CRITICAL_HIT_MULTIPLIER: f32 = 2.0;
const PARRY_INTENSITY_BOOST: f32 = 20.0;
const HIT_INTENSITY_BOOST: f32 = 5.0;

/// The core knockback calculation function (Corrected interpretation)
fn calculate_knockback(
    attacker_sword: &Sword,
    target_blob: &Blob,
    intensity: &MatchIntensity,
) -> (f32, bool) {
    let b = attacker_sword.base_knockback;
    let i = intensity.multiplier;
    let p = target_blob.accumulated_damage;
    let s = attacker_sword.knockback_scaling;
    let w = target_blob.weight;

    let m_parry = if attacker_sword.is_super_charged { PARRY_MULTIPLIER } else { 1.0 };

    // Calculate the weight resistance factor: (200 / (W + 100))
    let weight_resistance = 200.0 / (w + 100.0);

    let base_force = (b * i) + (p * s);
    let mut knockback = (base_force * weight_resistance) * m_parry;

    let mut is_critical = false;
    // Critical Hit implementation (Variable Ratio Reward)
    if rand::thread_rng().gen::<f32>() < CRITICAL_HIT_CHANCE {
        knockback *= CRITICAL_HIT_MULTIPLIER;
        is_critical = true;
    }

    (knockback, is_critical)
}

/// System to detect collisions between sensors and bodies
pub fn collision_detection_system(
    mut collision_events: EventReader<CollisionEvent>,
    sword_sensor_query: Query<(Entity, &Parent), With<SwordSensor>>,
    blob_body_query: Query<Entity, With<BlobBody>>,
    mut blob_data_query: Query<(&mut Blob, &mut ExternalImpulse, &Transform)>,
    mut sword_data_query: Query<&mut Sword>,
    parent_query: Query<&Parent>,
    mut intensity: ResMut<MatchIntensity>,
    mut hit_stop: ResMut<HitStop>,
    mut screenshake: ResMut<Screenshake>,
) {
    for collision_event in collision_events.read() {
        if let CollisionEvent::Started(entity1, entity2, _flags) = collision_event {

            let interaction = identify_interaction(
                *entity1, *entity2,
                &sword_sensor_query,
                &blob_body_query
            );

            match interaction {
                InteractionType::SwordHitBlob(sword_sensor, blob_body) => {
                    handle_sword_hit(
                        sword_sensor, blob_body,
                        &sword_sensor_query,
                        &mut blob_data_query,
                        &mut sword_data_query,
                        &parent_query,
                        &mut intensity,
                        &mut hit_stop,
                        &mut screenshake,
                    );
                },
                InteractionType::SwordParry(sword1_sensor, sword2_sensor) => {
                     handle_parry(
                        sword1_sensor, sword2_sensor,
                        &sword_sensor_query,
                        &mut sword_data_query,
                        &mut intensity,
                        &mut hit_stop,
                        &mut screenshake,
                    );
                },
                InteractionType::Other => (),
            }
        }
    }
}

// Helper enum and function to categorize the collision
enum InteractionType {
    SwordHitBlob(Entity, Entity),
    SwordParry(Entity, Entity),
    Other,
}

fn identify_interaction(
    e1: Entity, e2: Entity,
    sword_q: &Query<(Entity, &Parent), With<SwordSensor>>,
    blob_q: &Query<Entity, With<BlobBody>>,
) -> InteractionType {
    let e1_is_sword = sword_q.contains(e1);
    let e2_is_sword = sword_q.contains(e2);
    let e1_is_blob = blob_q.contains(e1);
    let e2_is_blob = blob_q.contains(e2);

    if e1_is_sword && e2_is_blob {
        return InteractionType::SwordHitBlob(e1, e2);
    }
    if e2_is_sword && e1_is_blob {
        return InteractionType::SwordHitBlob(e2, e1);
    }
    if e1_is_sword && e2_is_sword {
        return InteractionType::SwordParry(e1, e2);
    }
    InteractionType::Other
}

fn handle_sword_hit(
    sword_sensor: Entity,
    blob_body: Entity,
    sword_sensor_query: &Query<(Entity, &Parent), With<SwordSensor>>,
    blob_data_query: &mut Query<(&mut Blob, &mut ExternalImpulse, &Transform)>,
    sword_data_query: &mut Query<&mut Sword>,
    parent_query: &Query<&Parent>,
    intensity: &mut ResMut<MatchIntensity>,
    hit_stop: &mut ResMut<HitStop>,
    screenshake: &mut ResMut<Screenshake>,
) {
    // 1. Traverse the hierarchy: Sensor -> Sword Rotator -> Attacker Blob

    // Get the Sword Rotator (Parent of the Sensor)
    let Ok((_, sword_rotator_parent_comp)) = sword_sensor_query.get(sword_sensor) else { return; };
    let sword_rotator_entity = sword_rotator_parent_comp.get();

    // Get the Attacker Blob (Parent of the Sword Rotator)
    let Ok(attacker_blob_parent_comp) = parent_query.get(sword_rotator_entity) else { return; };
    let attacker_blob_entity = attacker_blob_parent_comp.get();

    // 2. Self-Hit Prevention
    if attacker_blob_entity == blob_body {
        return;
    }

    // 3. Retrieve Components
    let Ok(mut attacker_sword) = sword_data_query.get_mut(sword_rotator_entity) else { return; };

    // We use get_many_mut to safely access data from both the target and the attacker simultaneously
    let target_data = blob_data_query.get_many_mut([blob_body, attacker_blob_entity]);
    let Ok([target_data_ok, attacker_data_ok]) = target_data else { return; };

    let (mut target_blob, mut target_impulse, target_transform) = target_data_ok;
    let (_, _, attacker_transform) = attacker_data_ok;

    // 4. Calculate Knockback
    let (knockback_force, is_critical) = calculate_knockback(&attacker_sword, &target_blob, intensity);

    // 5. Determine Direction (Away from the attacker towards the target)
    let direction = (target_transform.translation.truncate() - attacker_transform.translation.truncate()).normalize_or_zero();

    // 6. Apply Impulse (The Payoff)
    target_impulse.impulse = direction * knockback_force;

    // 7. Game State Updates (Escalation)
    target_blob.accumulated_damage += knockback_force * 0.1;
    intensity.meter += HIT_INTENSITY_BOOST;

    // 8. Trigger "Juice" (Kinaesthetics)
    
    // Hit Stop
    let frames = (knockback_force / 30.0).ceil() as u32;
    if frames > hit_stop.frames_remaining {
        hit_stop.frames_remaining = frames.min(12);
    }

    // Screenshake
    let shake_intensity = (knockback_force / 50.0).clamp(0.1, 0.8);
    screenshake.add_trauma(shake_intensity);

    if is_critical {
        println!("CRITICAL HIT! Force: {:.2}", knockback_force);
        screenshake.add_trauma(0.5); // Extra shake for criticals
    }

    // 9. Consume the charge
    if attacker_sword.is_super_charged {
        attacker_sword.is_super_charged = false;
    }
}

// The Perfect Parry Implementation
fn handle_parry(
    sword1_sensor: Entity,
    sword2_sensor: Entity,
    sword_sensor_query: &Query<(Entity, &Parent), With<SwordSensor>>,
    sword_data_query: &mut Query<&mut Sword>,
    intensity: &mut ResMut<MatchIntensity>,
    hit_stop: &mut ResMut<HitStop>,
    screenshake: &mut ResMut<Screenshake>,
) {
    // Get the parent entities (the Sword Rotators)
    let Ok((_, parent1)) = sword_sensor_query.get(sword1_sensor) else { return; };
    let Ok((_, parent2)) = sword_sensor_query.get(sword2_sensor) else { return; };

    if parent1.get() == parent2.get() { return; }

    let sword_entities = [parent1.get(), parent2.get()];

    for &entity in &sword_entities {
        if let Ok(mut sword) = sword_data_query.get_mut(entity) {
            // Kinetic Absorption Parry: Reverse spin and super-charge
            sword.spin_speed *= -1.0;
            sword.is_super_charged = true;
        }
    }

    // Overwhelming Feedback (The Juice)
    hit_stop.frames_remaining = 15; // Fixed, long hit stop
    intensity.meter += PARRY_INTENSITY_BOOST;
    screenshake.add_trauma(0.8); // Massive shake for parries
    // println!("PARRY! Swords reversed and charged!");
}


/// System to manage the simulation pause during Hit Stop
pub fn manage_hit_stop(
    mut hit_stop: ResMut<HitStop>,
    mut rapier_config: ResMut<RapierConfiguration>,
) {
    if hit_stop.frames_remaining > 0 {
        rapier_config.physics_pipeline_active = false;
        hit_stop.frames_remaining -= 1;
    } else if !rapier_config.physics_pipeline_active {
        rapier_config.physics_pipeline_active = true;
    }
}