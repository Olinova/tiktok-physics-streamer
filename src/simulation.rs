use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use rand::Rng;
use crate::{
    ARENA_WIDTH, ARENA_HEIGHT, BLOB_RADIUS, SWORD_LENGTH, SWORD_WIDTH,
    Blob, BlobBody, Sword, SwordSensor, BlobAI, MatchIntensity, MatchState,
    Score, KillZone, DamageText
};

const BLOB_MOVE_FORCE: f32 = 15000.0;

// Physics Tuning for Impact
const SWORD_BASE_KNOCKBACK: f32 = 600.0; // Increased from 30.0
const SWORD_KNOCKBACK_SCALING: f32 = 15.0; // Increased from 0.5

pub fn spawn_arena(mut commands: Commands) {
    let half_width = ARENA_WIDTH / 2.0;
    let half_height = ARENA_HEIGHT / 2.0;

    // 1. Spawn the floor visual (The stage)
    commands.spawn(SpriteBundle {
        sprite: Sprite {
            color: Color::DARK_GRAY,
            custom_size: Some(Vec2::new(ARENA_WIDTH, ARENA_HEIGHT)),
            ..default()
        },
        transform: Transform::from_xyz(0.0, 0.0, -1.0),
        ..default()
    });

    // 2. Spawn Kill Zones (The Blast Zones)
    // We create large sensor areas surrounding the arena.
    let killzone_size = ARENA_WIDTH.max(ARENA_HEIGHT) * 3.0;
    let killzone_thickness = killzone_size / 2.0;

    let spawn_killzone = |commands: &mut Commands, x: f32, y: f32, width: f32, height: f32| {
        commands.spawn((
            TransformBundle::from_transform(Transform::from_xyz(x, y, 0.0)),
            Collider::cuboid(width / 2.0, height / 2.0),
            Sensor, // Must be a sensor
            ActiveEvents::COLLISION_EVENTS,
            KillZone,
        ));
    };

    // Top, Bottom, Left, Right Kill Zones
    spawn_killzone(&mut commands, 0.0, half_height + killzone_thickness / 2.0, killzone_size, killzone_thickness);
    spawn_killzone(&mut commands, 0.0, -half_height - killzone_thickness / 2.0, killzone_size, killzone_thickness);
    spawn_killzone(&mut commands, -half_width - killzone_thickness / 2.0, 0.0, killzone_thickness, ARENA_HEIGHT);
    spawn_killzone(&mut commands, half_width + killzone_thickness / 2.0, 0.0, killzone_thickness, ARENA_HEIGHT);
}

pub fn spawn_blobs(mut commands: Commands, mut match_state: ResMut<MatchState>) {
    let mut rng = rand::thread_rng();
    let colors = [Color::RED, Color::GREEN, Color::BLUE, Color::YELLOW, Color::PURPLE, Color::CYAN];
    let num_blobs = 6;

    // Initialize Match State
    match_state.living_blobs = num_blobs;

    // Setup font for damage text (using Bevy's default built-in font)
    let text_style = TextStyle {
        font: Handle::default(),
        font_size: 18.0,
        color: Color::WHITE,
    };

    for i in 0..num_blobs {
        // ... (Blob setup logic remains the same) ...
        let x = rng.gen_range(-ARENA_WIDTH / 3.0..ARENA_WIDTH / 3.0);
        let y = rng.gen_range(-ARENA_HEIGHT / 3.0..ARENA_HEIGHT / 3.0);
        let color = colors[i as usize % colors.len()];
        let weight = rng.gen_range(80.0..120.0);
        let mass = weight / 100.0;
        let initial_velocity = Vec2::new(rng.gen_range(-100.0..100.0), rng.gen_range(-100.0..100.0));

        // 1. Spawn the main Blob Entity
        let blob_id = commands.spawn((
            // Physics Components (Using parameters from the prompt)
            RigidBody::Dynamic,
            Collider::ball(BLOB_RADIUS),
            Damping { linear_damping: 1.0, angular_damping: 5.0 },
            Friction::coefficient(0.3),
            Restitution::coefficient(0.7),
            ExternalForce::default(),
            ExternalImpulse::default(),
            Velocity::linear(initial_velocity),
            AdditionalMassProperties::Mass(mass),
            Ccd::enabled(),

            // Visuals
            SpriteBundle {
                sprite: Sprite {
                    color,
                    custom_size: Some(Vec2::new(BLOB_RADIUS * 2.0, BLOB_RADIUS * 2.0)),
                    ..default()
                },
                transform: Transform::from_xyz(x, y, 1.0),
                ..default()
            },

            // Game Logic Components
            Blob { id: i as u32 + 1, weight, accumulated_damage: 0.0, color },
            Score { kos: 0 }, // Initialize Score
            BlobBody,
            BlobAI { aggression: rng.gen_range(0.5..1.0) },
        )).id();

        // 2. Spawn the Sword Rotator
         commands.spawn((
            TransformBundle::from_transform(Transform::from_xyz(0.0, 0.0, 0.1)),
            VisibilityBundle::default(),
            Sword {
                base_knockback: SWORD_BASE_KNOCKBACK,
                knockback_scaling: SWORD_KNOCKBACK_SCALING,
                spin_speed: rng.gen_range(2.5..5.0) * if rng.gen_bool(0.5) { 1.0 } else { -1.0 },
                is_super_charged: false,
            },
        )).with_children(|parent| {
            // 3. Spawn the Sword's Sensor and Visuals
            parent.spawn((
                Collider::cuboid(SWORD_WIDTH / 2.0, SWORD_LENGTH / 2.0),
                Sensor,
                ActiveEvents::COLLISION_EVENTS,
                SpriteBundle {
                    sprite: Sprite {
                        color: Color::WHITE,
                        custom_size: Some(Vec2::new(SWORD_WIDTH, SWORD_LENGTH)),
                        ..default()
                    },
                    transform: Transform::from_xyz(0.0, BLOB_RADIUS + SWORD_LENGTH / 2.0, 0.0),
                    ..default()
                },
                SwordSensor,
            ));
        }).set_parent(blob_id);

        // 4. Spawn Damage Text (Child of the Blob)
        commands.spawn((
            Text2dBundle {
                text: Text::from_section("0%", text_style.clone()),
                // Position the text slightly above the blob
                transform: Transform::from_xyz(0.0, BLOB_RADIUS + 20.0, 0.5),
                ..default()
            },
            DamageText,
        )).set_parent(blob_id);
    }
}

// (rotate_swords, blob_ai_system, update_sword_visuals remain the same as the prompt)
pub fn rotate_swords(time: Res<Time>, mut query: Query<(&mut Transform, &Sword)>) {
    for (mut transform, sword) in query.iter_mut() {
        transform.rotate_z(sword.spin_speed * time.delta_seconds());
    }
}

pub fn blob_ai_system(
    mut query: Query<(Entity, &Transform, &BlobAI, &mut ExternalForce)>,
    other_blobs: Query<(Entity, &Transform), With<Blob>>,
) {
    // ... (Implementation remains the same as provided in the prompt) ...
    let mut targets = Vec::new();
    for (entity, transform) in other_blobs.iter() {
        targets.push((entity, transform.translation.truncate()));
    }

    // Optimization: If only one blob remains, it doesn't need to move.
    if targets.len() <= 1 { return; }

    for (entity, transform, ai, mut force) in query.iter_mut() {
        let current_pos = transform.translation.truncate();

        let nearest_target = targets.iter()
            .filter(|(target_entity, _)| *target_entity != entity)
            .min_by(|(_, pos1), (_, pos2)| {
                current_pos.distance_squared(*pos1).partial_cmp(&current_pos.distance_squared(*pos2)).unwrap()
            });

        if let Some((_, target_pos)) = nearest_target {
            let direction = (*target_pos - current_pos).normalize_or_zero();
            force.force = direction * BLOB_MOVE_FORCE * ai.aggression;
        }
    }
}

pub fn update_sword_visuals(
    sword_query: Query<(&Sword, &Children)>,
    mut sprite_query: Query<&mut Sprite, With<SwordSensor>>,
) {
   // ... (Implementation remains the same as provided in the prompt) ...
   for (sword, children) in sword_query.iter() {
       for &child in children.iter() {
           if let Ok(mut sprite) = sprite_query.get_mut(child) {
               if sword.is_super_charged {
                   sprite.color = Color::rgb(1.0, 0.8, 0.2);
               } else {
                   sprite.color = Color::WHITE;
               }
           }
       }
   }
}

// The "Intensity" Engine: Updated to integrate with MatchState
pub fn update_intensity_system(mut intensity: ResMut<MatchIntensity>, time: Res<Time>, match_state: Res<MatchState>) {
    // Passive gain over time (faster during Sudden Death)
    let time_gain = if match_state.is_sudden_death { 5.0 } else { 1.0 };
  intensity.meter += time.delta_seconds() * time_gain;

  // Calculate multiplier (e.g., 1.0 up to 2.5x)
  let new_multiplier = 1.0 + (intensity.meter / 500.0).min(1.5);

  if (new_multiplier - intensity.multiplier).abs() > 0.01 {
    intensity.multiplier = new_multiplier;
  }
}

/// NEW: System: Updates the DamageText UI to reflect the Blob's accumulated damage.
pub fn update_damage_text(
    blob_query: Query<(&Blob, &Children)>,
    mut text_query: Query<&mut Text, With<DamageText>>,
) {
    for (blob, children) in blob_query.iter() {
        // Find the child entity that has the DamageText component
        let text_entity = children.iter().find(|&&child| text_query.contains(child));

        if let Some(&text_entity) = text_entity {
             if let Ok(mut text) = text_query.get_mut(text_entity) {
                // Update the text section
                text.sections[0].value = format!("{:.0}%", blob.accumulated_damage);

                // Change color based on damage (white to red) - The Dopamine Engine
                let damage_factor = (blob.accumulated_damage / 200.0).clamp(0.0, 1.0);
                text.sections[0].style.color = Color::rgb(1.0, 1.0 - damage_factor, 1.0 - damage_factor);
            }
        }
    }
}