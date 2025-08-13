use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use rand::Rng;
use crate::{ARENA_WIDTH, ARENA_HEIGHT, BLOB_RADIUS, SWORD_LENGTH, SWORD_WIDTH, Blob, BlobBody, Sword, SwordSensor, BlobAI, MatchIntensity};

const WALL_THICKNESS: f32 = 10.0;
const BLOB_MOVE_FORCE: f32 = 5000.0;
// High damping is crucial to prevent the "on ice" feeling
const BLOB_DAMPING: f32 = 5.0;

pub fn spawn_arena(mut commands: Commands) {
    let half_width = ARENA_WIDTH / 2.0;
    let half_height = ARENA_HEIGHT / 2.0;

    let spawn_wall = |commands: &mut Commands, x: f32, y: f32, width: f32, height: f32| {
        commands.spawn((
            SpriteBundle {
                sprite: Sprite {
                    color: Color::DARK_GRAY,
                    custom_size: Some(Vec2::new(width, height)),
                    ..default()
                },
                transform: Transform::from_xyz(x, y, 0.0),
                ..default()
            },
            RigidBody::Fixed,
            Collider::cuboid(width / 2.0, height / 2.0),
        ));
    };

    // Spawn the walls (Top, Bottom, Left, Right)
    spawn_wall(&mut commands, 0.0, half_height + WALL_THICKNESS / 2.0, ARENA_WIDTH + WALL_THICKNESS * 2.0, WALL_THICKNESS);
    spawn_wall(&mut commands, 0.0, -half_height - WALL_THICKNESS / 2.0, ARENA_WIDTH + WALL_THICKNESS * 2.0, WALL_THICKNESS);
    spawn_wall(&mut commands, -half_width - WALL_THICKNESS / 2.0, 0.0, WALL_THICKNESS, ARENA_HEIGHT);
    spawn_wall(&mut commands, half_width + WALL_THICKNESS / 2.0, 0.0, WALL_THICKNESS, ARENA_HEIGHT);
}

pub fn spawn_blobs(mut commands: Commands) {
    let mut rng = rand::thread_rng();
    let colors = [Color::RED, Color::GREEN, Color::BLUE, Color::YELLOW, Color::PURPLE, Color::CYAN];

    for i in 0..6 {
        let x = rng.gen_range(-ARENA_WIDTH / 3.0..ARENA_WIDTH / 3.0);
        let y = rng.gen_range(-ARENA_HEIGHT / 3.0..ARENA_HEIGHT / 3.0);
        let color = colors[i % colors.len()];

        // Randomize weight (80 = light, 120 = heavy)
        let weight = rng.gen_range(80.0..120.0);
        let mass = weight / 100.0;

        // 1. Spawn the main Blob Entity
        let blob_id = commands.spawn((
            // Physics Components
            RigidBody::Dynamic,
            Collider::ball(BLOB_RADIUS),
            Damping { linear_damping: BLOB_DAMPING, angular_damping: 10.0 },
            ExternalForce::default(),
            ExternalImpulse::default(),
            Velocity::default(),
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
            BlobBody,
            BlobAI { aggression: rng.gen_range(0.5..1.0) },
        )).id();

        // 2. Spawn the Sword Rotator (Child of the Blob)
        // This entity rotates independently of the blob's physical rotation.
        commands.spawn((
            TransformBundle::from_transform(Transform::from_xyz(0.0, 0.0, 0.1)),
            VisibilityBundle::default(),
            Sword {
                base_knockback: 30.0,
                knockback_scaling: 0.5,
                spin_speed: rng.gen_range(2.0..4.5) * if rng.gen_bool(0.5) { 1.0 } else { -1.0 },
                is_super_charged: false,
            },
        )).with_children(|parent| {
            // 3. Spawn the Sword's Sensor and Visuals (Child of the Sword Rotator)
            parent.spawn((
                Collider::cuboid(SWORD_WIDTH / 2.0, SWORD_LENGTH / 2.0),
                Sensor, // Crucial: Detects overlap without physical reaction
                ActiveEvents::COLLISION_EVENTS,

                SpriteBundle {
                    sprite: Sprite {
                        color: Color::WHITE,
                        custom_size: Some(Vec2::new(SWORD_WIDTH, SWORD_LENGTH)),
                        ..default()
                    },
                    // Offset so the base of the sword is near the blob's edge
                    transform: Transform::from_xyz(0.0, BLOB_RADIUS + SWORD_LENGTH / 2.0, 0.0),
                    ..default()
                },
                SwordSensor,
            ));
        }).set_parent(blob_id);
    }
}

/// System to rotate the sword entities around their parent blobs
pub fn rotate_swords(
    time: Res<Time>,
    mut query: Query<(&mut Transform, &Sword)>,
) {
    for (mut transform, sword) in query.iter_mut() {
        transform.rotate_z(sword.spin_speed * time.delta_seconds());
    }
}

/// AI System: Move blobs towards the nearest target
pub fn blob_ai_system(
    mut query: Query<(Entity, &Transform, &BlobAI, &mut ExternalForce)>,
    other_blobs: Query<(Entity, &Transform), With<Blob>>,
) {
    let mut targets = Vec::new();
    for (entity, transform) in other_blobs.iter() {
        targets.push((entity, transform.translation.truncate()));
    }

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

// Visual feedback for the "Super-Charged" state
pub fn update_sword_visuals(
    sword_query: Query<(&Sword, &Children)>,
    mut sprite_query: Query<&mut Sprite, With<SwordSensor>>,
) {
    for (sword, children) in sword_query.iter() {
        for &child in children.iter() {
            if let Ok(mut sprite) = sprite_query.get_mut(child) {
                if sword.is_super_charged {
                    // Intense glow effect (Bright Yellow/Orange)
                    sprite.color = Color::rgb(1.0, 0.8, 0.2);
                } else {
                    sprite.color = Color::WHITE;
                }
            }
        }
    }
}

// The "Intensity" Engine: Manages the escalation arc
pub fn update_intensity_system(mut intensity: ResMut<MatchIntensity>, time: Res<Time>) {
    // Passive gain over time
    intensity.meter += time.delta_seconds() * 1.0;

    // Calculate multiplier (e.g., 1.0 up to 2.5x)
    let new_multiplier = 1.0 + (intensity.meter / 500.0).min(1.5);

    if (new_multiplier - intensity.multiplier).abs() > 0.01 {
        intensity.multiplier = new_multiplier;
    }
}