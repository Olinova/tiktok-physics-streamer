use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use bevy::audio::{AudioSourceBundle, PlaybackSettings, Volume};
use rand::Rng;
use crate::{Blob, BlobBody, Sword, SwordSensor, MatchIntensity, HitStop, effects::Screenshake, LastHitBy, SpawnParticlesEvent, HitCooldown, SoundAssets, BlobClass};

// Physics Tuning Parameters
const PARRY_MULTIPLIER: f32 = 2.5;
const CRITICAL_HIT_CHANCE: f32 = 0.05;
const CRITICAL_HIT_MULTIPLIER: f32 = 2.0;
const PARRY_INTENSITY_BOOST: f32 = 20.0;
const HIT_INTENSITY_BOOST: f32 = 5.0;
// Smash-like damage scaling (P term influences knockback)
const DAMAGE_SCALING_FACTOR: f32 = 0.02;

const ATTACKER_RECOIL_FACTOR: f32 = 0.5;
const PARRY_RECOIL_FORCE: f32 = 2200.0;
const HIT_COOLDOWN_DURATION: f32 = 0.12; // 120ms cooldown
const MAX_LAUNCH_IMPULSE: f32 = 2000.0; // Safety clamp for extreme %
const MAX_PARRY_IMPULSE: f32 = 1200.0; // Clamp parry bursts
const MAX_DAMAGE_EFFECT: f32 = 4000.0;   // Damage cap used for knockback calc
const MAX_DAMAGE_DISPLAY: f32 = 9999.0;  // Clamp shown/accumulated damage
const MIN_HIT_IMPULSE: f32 = 80.0;       // Ensure hits always produce visible motion

// No custom WorldQuery; use a direct tuple query for compatibility with Bevy 0.13

// (calculate_knockback remains the same)
fn calculate_knockback(attacker_sword: &Sword, target_blob: &Blob, intensity: &MatchIntensity) -> (f32, bool) {
    let b = attacker_sword.base_knockback;
    let i = intensity.multiplier;
    // More Smash-like: increasing knockback with damage percentage, but cap for stability
    let p = target_blob.accumulated_damage.min(MAX_DAMAGE_EFFECT);
    let s = attacker_sword.knockback_scaling;
    let w = target_blob.weight;
    let m_parry = if attacker_sword.is_super_charged { PARRY_MULTIPLIER } else { 1.0 };
    let weight_resistance = 250.0 / (w + 120.0);
    // Base plus percentage-based scaling, with mild quadratic term for high damage
    let base_force = (b * i) + (p * s) + 0.002 * p * p;
    let mut knockback = (base_force * weight_resistance) * m_parry;
    let mut is_critical = false;
    if rand::thread_rng().gen::<f32>() < CRITICAL_HIT_CHANCE {
        knockback *= CRITICAL_HIT_MULTIPLIER;
        is_critical = true;
    }
    if !knockback.is_finite() { knockback = (b * 10.0).max(1000.0); }
    (knockback, is_critical)
}

/// System to detect collisions
pub fn collision_detection_system(
    mut commands: Commands,
    mut collision_events: EventReader<CollisionEvent>,
    sword_sensor_query: Query<(Entity, &Parent), With<SwordSensor>>,
    blob_body_query: Query<Entity, With<BlobBody>>,
    // Direct tuple query for blob data
    mut blob_data_query: Query<(&mut Blob, &mut ExternalImpulse, &mut Velocity, &Transform, Option<&mut HitCooldown>)>,
    mut sword_data_query: Query<&mut Sword>,
    parent_query: Query<&Parent>,
    class_query: Query<&BlobClass>,
    mut intensity: ResMut<MatchIntensity>,
    mut hit_stop: ResMut<HitStop>,
    mut screenshake: ResMut<Screenshake>,
    mut particle_events: EventWriter<SpawnParticlesEvent>,
    audio_assets: Option<Res<SoundAssets>>,
    mut audio_commands: Commands,
) {
    // Helper to process a pair from the collision stream
    let mut process_pair = |e1: Entity, e2: Entity| {
        let interaction = identify_interaction(e1, e2, &sword_sensor_query, &blob_body_query);
        match interaction {
            InteractionType::SwordHitBlob(sword_sensor, blob_body) => {
                handle_sword_hit(
                    sword_sensor, blob_body,
                    &sword_sensor_query,
                    &mut blob_data_query,
                    &mut sword_data_query,
                    &parent_query,
                    &class_query,
                    &mut intensity,
                    &mut hit_stop,
                    &mut screenshake,
                    &mut commands,
                    &mut particle_events,
                    audio_assets.as_ref(),
                    &mut audio_commands,
                );
            },
            InteractionType::SwordParry(sword1_sensor, sword2_sensor) => {
                handle_parry(
                    sword1_sensor, sword2_sensor,
                    &sword_sensor_query,
                    &mut sword_data_query,
                    &mut blob_data_query,
                    &parent_query,
                    &class_query,
                    &mut intensity,
                    &mut hit_stop,
                    &mut screenshake,
                    &mut particle_events,
                    audio_assets.as_ref(),
                    &mut audio_commands,
                );
            },
            InteractionType::Other => (),
        }
    };

    for ev in collision_events.read() {
        if let CollisionEvent::Started(e1, e2, _f) = ev { process_pair(*e1, *e2); }
    }
}

// (InteractionType and identify_interaction adapted for the standard blob_body_query)
enum InteractionType { SwordHitBlob(Entity, Entity), SwordParry(Entity, Entity), Other, }
fn identify_interaction(
    e1: Entity, e2: Entity,
    sword_q: &Query<(Entity, &Parent), With<SwordSensor>>,
    blob_q: &Query<Entity, With<BlobBody>>,
) -> InteractionType {
    let e1_is_sword = sword_q.contains(e1);
    let e2_is_sword = sword_q.contains(e2);
    let e1_is_blob = blob_q.contains(e1);
    let e2_is_blob = blob_q.contains(e2);
    if e1_is_sword && e2_is_blob { return InteractionType::SwordHitBlob(e1, e2); }
    if e2_is_sword && e1_is_blob { return InteractionType::SwordHitBlob(e2, e1); }
    if e1_is_sword && e2_is_sword { return InteractionType::SwordParry(e1, e2); }
    InteractionType::Other
}


fn handle_sword_hit(
    sword_sensor: Entity,
    blob_body: Entity,
    sword_sensor_query: &Query<(Entity, &Parent), With<SwordSensor>>,
    blob_data_query: &mut Query<(&mut Blob, &mut ExternalImpulse, &mut Velocity, &Transform, Option<&mut HitCooldown>)>,
    sword_data_query: &mut Query<&mut Sword>,
    parent_query: &Query<&Parent>,
    class_query: &Query<&BlobClass>,
    intensity: &mut ResMut<MatchIntensity>,
    hit_stop: &mut ResMut<HitStop>,
    screenshake: &mut ResMut<Screenshake>,
    commands: &mut Commands,
    particle_events: &mut EventWriter<SpawnParticlesEvent>,
    audio_assets: Option<&Res<SoundAssets>>,
    audio_cmds: &mut Commands,
) {
    // 1. Traverse the hierarchy & 2. Self-Hit Prevention
    let Ok((_, sword_rotator_parent_comp)) = sword_sensor_query.get(sword_sensor) else { return; };
    let sword_rotator_entity = sword_rotator_parent_comp.get();
    let Ok(attacker_blob_parent_comp) = parent_query.get(sword_rotator_entity) else { return; };
    let attacker_blob_entity = attacker_blob_parent_comp.get();
    if attacker_blob_entity == blob_body { return; }

    // 3. Retrieve Components
    let Ok(mut attacker_sword) = sword_data_query.get_mut(sword_rotator_entity) else { return; };

    let target_data = blob_data_query.get_many_mut([blob_body, attacker_blob_entity]);
    let Ok([target_data_ok, attacker_data_ok]) = target_data else { return; };
    let (mut target_blob, mut target_impulse, mut target_vel, target_transform, target_cd_opt) = target_data_ok;
    let (_, mut attacker_impulse, mut attacker_vel, attacker_transform, _) = attacker_data_ok;
    if let Some(cd) = target_cd_opt.as_ref() { if cd.timer > 0.0 { return; } }

    // 4. Calculate Knockback
    let (mut knockback_force, is_critical) = calculate_knockback(&attacker_sword, &target_blob, intensity);

    // 5. Determine Direction
    let mut direction = (target_transform.translation.truncate() - attacker_transform.translation.truncate()).normalize_or_zero();
    if direction.length_squared() < 1e-6 { direction = Vec2::X; }

    // 6. Apply Impulse (The Payoff) — add slight forward launch to feel like a slice
    // Stronger impulse; ensure a minimum so hits always move targets
    // Reduce knockback delivered by skirmisher attackers to keep them in
    if let Ok(attacker_blob_parent) = parent_query.get(sword_rotator_entity) {
        let attacker_blob_entity = attacker_blob_parent.get();
        if let Ok(class) = class_query.get(attacker_blob_entity) {
            if matches!(class, BlobClass::Skirmisher) { knockback_force *= 0.6; }
        }
    }
    let hit_impulse_mag = ((knockback_force / 5.0).max(MIN_HIT_IMPULSE)).min(MAX_LAUNCH_IMPULSE) * 1.1;
    target_impulse.impulse = direction * hit_impulse_mag;
    // Also set velocity to ensure visible launch
    let launch_speed = (hit_impulse_mag).clamp(150.0, 1500.0);
    target_vel.linvel = direction * launch_speed;

    // 6.5. Apply Recoil
    // Reduce recoil slightly to bias motion on the target
    attacker_impulse.impulse = -direction * (hit_impulse_mag * ATTACKER_RECOIL_FACTOR * 0.6);
    attacker_vel.linvel += -direction * (launch_speed * ATTACKER_RECOIL_FACTOR * 0.3);

    // 7. Game State Updates (Escalation)
    target_blob.accumulated_damage = (target_blob.accumulated_damage + knockback_force * DAMAGE_SCALING_FACTOR)
        .clamp(0.0, MAX_DAMAGE_DISPLAY);
    intensity.meter += HIT_INTENSITY_BOOST;

    // 7.5. Track Attacker and apply Cooldown
    commands.entity(blob_body).insert(LastHitBy {
        attacker: attacker_blob_entity,
        timer: 0.0,
    });
    commands.entity(blob_body).insert(HitCooldown { timer: HIT_COOLDOWN_DURATION });


    // 8. Trigger feedback — enable brief hit stop on CRITICAL hits
    if is_critical {
        let frames = rand::thread_rng().gen_range(2..=4);
        hit_stop.frames_remaining = frames;
    }

    let shake_intensity = (knockback_force / 3000.0).clamp(0.05, 0.35);
    screenshake.add_trauma(shake_intensity);

    // 8.5 Particles (Goop)
    let impact_point = target_transform.translation.truncate();
    let particle_amount = (5.0 + (hit_impulse_mag / 8.0)) as u32;
    let particle_amount = particle_amount.min(80);
    particle_events.send(SpawnParticlesEvent {
        position: impact_point,
        color: target_blob.color,
        amount: particle_amount,
        intensity: hit_impulse_mag,
        direction: direction,
    });

    // 8.6 Play a random slime impact sound
    if let Some(assets) = audio_assets {
        if !assets.slime_impacts.is_empty() {
            let mut rng = rand::thread_rng();
            let idx = rng.gen_range(0..assets.slime_impacts.len());
            let handle = assets.slime_impacts[idx].clone();
            // Spawn an audio entity with default one-shot settings (auto-despawn)
            audio_cmds.spawn((AudioSourceBundle {
                source: handle,
                settings: PlaybackSettings::DESPAWN.with_volume(Volume::new(0.25)),
            },));
        }
    }

    if is_critical { screenshake.add_trauma(0.2); }

    // 9. Consume the charge
    if attacker_sword.is_super_charged {
        attacker_sword.is_super_charged = false;
    }

    // 10. Skirmisher on-hit attack speed stacking
    if let Ok(attacker_blob_parent_comp) = parent_query.get(sword_rotator_entity) {
        let attacker_blob_entity = attacker_blob_parent_comp.get();
        if let Ok(class) = class_query.get(attacker_blob_entity) {
            if matches!(class, BlobClass::Skirmisher) {
                attacker_sword.speed_multiplier = (attacker_sword.speed_multiplier * 1.05).min(5.0);
            }
        }
    }
}

// The Perfect Parry Implementation
fn handle_parry(
    sword1_sensor: Entity,
    sword2_sensor: Entity,
    sword_sensor_query: &Query<(Entity, &Parent), With<SwordSensor>>,
    sword_data_query: &mut Query<&mut Sword>,
    blob_data_query: &mut Query<(&mut Blob, &mut ExternalImpulse, &mut Velocity, &Transform, Option<&mut HitCooldown>)>,
    parent_query: &Query<&Parent>,
    class_query: &Query<&BlobClass>,
    intensity: &mut ResMut<MatchIntensity>,
    hit_stop: &mut ResMut<HitStop>,
    screenshake: &mut ResMut<Screenshake>,
    particle_events: &mut EventWriter<SpawnParticlesEvent>,
    audio_assets: Option<&Res<SoundAssets>>,
    audio_cmds: &mut Commands,
) {
    // ... (Hierarchy traversal remains the same) ...
    let Ok((_, parent1_comp)) = sword_sensor_query.get(sword1_sensor) else { return; };
    let Ok((_, parent2_comp)) = sword_sensor_query.get(sword2_sensor) else { return; };
    let sword_rotator1 = parent1_comp.get();
    let sword_rotator2 = parent2_comp.get();

    if sword_rotator1 == sword_rotator2 { return; }

    // Apply Kinetic Absorption
    let sword_entities = [sword_rotator1, sword_rotator2];
    for &entity in &sword_entities {
        if let Ok(mut sword) = sword_data_query.get_mut(entity) {
            sword.spin_speed *= -1.0;
            sword.is_super_charged = true;
        }
    }

    // Apply Ricochet (stronger separation to make parries repel)
    let Ok(blob1_parent_comp) = parent_query.get(sword_rotator1) else { return; };
    let Ok(blob2_parent_comp) = parent_query.get(sword_rotator2) else { return; };
    let blob1_entity = blob1_parent_comp.get();
    let blob2_entity = blob2_parent_comp.get();

    let blob_data = blob_data_query.get_many_mut([blob1_entity, blob2_entity]);
    if let Ok([blob1_data_ok, blob2_data_ok]) = blob_data {
        let (blob1, mut impulse1, mut vel1, transform1, _) = blob1_data_ok;
        let (blob2, mut impulse2, mut vel2, transform2, _) = blob2_data_ok;
        let pos1 = transform1.translation.truncate();
        let pos2 = transform2.translation.truncate();
        
        let direction = (pos2 - pos1).normalize_or_zero();

        // Apply opposing forces (scaled)
        let mut force = (PARRY_RECOIL_FORCE * 1.4 * intensity.multiplier).min(MAX_PARRY_IMPULSE);
        // Reduce parry knockback for skirmishers to let them "stick"
        let skirmisher_reduction = 0.4; // 60% less knockback when skirmisher is involved
        if let Ok(class1) = class_query.get(blob1_entity) { if matches!(class1, BlobClass::Skirmisher) { force *= skirmisher_reduction; } }
        if let Ok(class2) = class_query.get(blob2_entity) { if matches!(class2, BlobClass::Skirmisher) { force *= skirmisher_reduction; } }
        // Push each blob directly away from the other (world-space)
        impulse1.impulse = -direction * force;
        impulse2.impulse = direction * force;
        vel1.linvel = -direction * force;
        vel2.linvel = direction * force;

        // Particle effect (Sparks)
        let midpoint = (pos1 + pos2) / 2.0;
        particle_events.send(SpawnParticlesEvent {
            position: midpoint,
            color: Color::WHITE,
            amount: 20,
            intensity: force,
            direction: Vec2::ZERO,
        });
    }

    // Overwhelming Feedback — enable brief hit stop on successful parry
    let frames = rand::thread_rng().gen_range(2..=4);
    hit_stop.frames_remaining = frames;
    intensity.meter += PARRY_INTENSITY_BOOST;
    screenshake.add_trauma(0.9);

    // Parry sound with random pitch
    if let Some(assets) = audio_assets {
        let mut rng = rand::thread_rng();
        let pitch = rng.gen_range(0.85..1.25);
        audio_cmds.spawn((AudioSourceBundle {
            source: assets.parry.clone(),
            settings: PlaybackSettings::DESPAWN.with_speed(pitch).with_volume(Volume::new(0.6)),
        },));
    }
}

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