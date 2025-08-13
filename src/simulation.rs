use bevy::prelude::*;
use bevy_rapier2d::prelude::*;
use bevy::sprite::{MaterialMesh2dBundle, Mesh2dHandle, ColorMaterial};
use bevy::math::primitives::Circle;
use rand::Rng;
use crate::{
    ARENA_WIDTH, ARENA_HEIGHT, BLOB_RADIUS, SWORD_LENGTH, SWORD_WIDTH,
    Blob, BlobBody, Sword, SwordSensor, BlobAI, AIState, MatchIntensity, MatchState,
    Score, KillZone, DamageText, BlobVisuals, ArenaWall, BlobClass, ClassSpawnConfig, AutoSpawnConfig, AutoSpawnState
};
use crate::SpawnBlobRequest;
 

// More aggressive AI movement
const BLOB_MOVE_FORCE_CHARGE: f32 = 120000.0;
const BLOB_MOVE_FORCE_STRAFE: f32 = 60000.0;

const SWORD_BASE_KNOCKBACK: f32 = 300.0;
const SWORD_KNOCKBACK_SCALING: f32 = 8.0;
const ELIMINATION_DAMAGE_THRESHOLD: f32 = 200.0;

// Fixed: Uses correct Bevy Bundles for stable initialization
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

    // 1.5 Walls to contain blobs (fixed bodies only, visuals optional)
    let wall_thickness = 20.0;
    let spawn_wall = |commands: &mut Commands, x: f32, y: f32, width: f32, height: f32| {
        commands.spawn((
            TransformBundle::from_transform(Transform::from_xyz(x, y, 0.0)),
            RigidBody::Fixed,
            Collider::cuboid(width / 2.0, height / 2.0),
            // Walls collide only with low-damage blobs (GROUP_2)
            CollisionGroups::new(Group::GROUP_1, Group::GROUP_2),
            ActiveEvents::COLLISION_EVENTS,
            ArenaWall,
        ));
    };

    // Top, Bottom, Left, Right walls
    spawn_wall(&mut commands, 0.0, half_height + wall_thickness / 2.0, ARENA_WIDTH, wall_thickness);
    spawn_wall(&mut commands, 0.0, -half_height - wall_thickness / 2.0, ARENA_WIDTH, wall_thickness);
    spawn_wall(&mut commands, -half_width - wall_thickness / 2.0, 0.0, wall_thickness, ARENA_HEIGHT);
    spawn_wall(&mut commands, half_width + wall_thickness / 2.0, 0.0, wall_thickness, ARENA_HEIGHT);

    // 2. Spawn Kill Zones far outside arena
    let killzone_size = ARENA_WIDTH.max(ARENA_HEIGHT) * 2.0;
    let killzone_thickness = killzone_size / 2.0;
    let killzone_distance = ARENA_WIDTH.max(ARENA_HEIGHT) * 2.0;

    let spawn_killzone = |commands: &mut Commands, x: f32, y: f32, width: f32, height: f32| {
        // Must use TransformBundle (or SpatialBundle) for physics objects.
        commands.spawn((
            TransformBundle::from_transform(Transform::from_xyz(x, y, 0.0)),
            Collider::cuboid(width / 2.0, height / 2.0),
            Sensor,
            ActiveEvents::COLLISION_EVENTS,
            KillZone,
        ));
    };

    // Positioned further away to reduce false-positive collisions
    spawn_killzone(&mut commands, 0.0, half_height + killzone_distance, killzone_size, killzone_thickness);
    spawn_killzone(&mut commands, 0.0, -half_height - killzone_distance, killzone_size, killzone_thickness);
    spawn_killzone(&mut commands, -half_width - killzone_distance, 0.0, killzone_thickness, ARENA_HEIGHT);
    spawn_killzone(&mut commands, half_width + killzone_distance, 0.0, killzone_thickness, ARENA_HEIGHT);
}

// Fixed: Correctly structured entity spawning using Bundles and hierarchy
pub fn spawn_blobs(
    mut commands: Commands,
    mut match_state: ResMut<MatchState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    asset_server: Res<AssetServer>,
    class_config: Res<ClassSpawnConfig>,
) {
    let mut rng = rand::thread_rng();
    let colors = [Color::RED, Color::GREEN, Color::BLUE, Color::YELLOW, Color::PURPLE, Color::CYAN];
    let num_blobs = class_config.standard + class_config.bruiser + class_config.skirmisher;
    match_state.living_blobs = num_blobs;

    let text_style = TextStyle { font: Handle::default(), font_size: 18.0, color: Color::WHITE };

    // Compose the class roster
    let mut class_roster: Vec<BlobClass> = Vec::with_capacity(num_blobs as usize);
    class_roster.extend(std::iter::repeat(BlobClass::Standard).take(class_config.standard as usize));
    class_roster.extend(std::iter::repeat(BlobClass::Bruiser).take(class_config.bruiser as usize));
    class_roster.extend(std::iter::repeat(BlobClass::Skirmisher).take(class_config.skirmisher as usize));

    for i in 0..num_blobs {
        let x = rng.gen_range(-ARENA_WIDTH / 3.0..ARENA_WIDTH / 3.0);
        let y = rng.gen_range(-ARENA_HEIGHT / 3.0..ARENA_HEIGHT / 3.0);
        let color = colors[i as usize % colors.len()];
        let class = class_roster[i as usize];
        let (weight, spin_min, spin_max, tint) = match class {
            BlobClass::Standard => (rng.gen_range(80.0..120.0), 6.0, 9.0, None),
            BlobClass::Bruiser => (rng.gen_range(140.0..180.0), 4.0, 6.0, Some(Color::rgb(0.85, 0.85, 0.95))),
            BlobClass::Skirmisher => (rng.gen_range(60.0..80.0), 9.0, 12.0, Some(Color::rgb(0.95, 0.95, 1.0))),
        };
        // Per-class visuals/physics sizes
        let blob_radius = match class { BlobClass::Bruiser => BLOB_RADIUS * 1.5, _ => BLOB_RADIUS };
        let sword_width = match class { BlobClass::Bruiser => SWORD_WIDTH * 3.0, _ => SWORD_WIDTH };
        let sword_length = match class { BlobClass::Bruiser => SWORD_LENGTH * 1.5, BlobClass::Skirmisher => SWORD_LENGTH * 0.5, _ => SWORD_LENGTH };
        let mass = weight / 100.0;
        // Per-class material properties for stickiness
        let (lin_damp, friction_coeff, restitution_coeff) = match class {
            BlobClass::Skirmisher => (3.0, 0.6, 0.3),
            BlobClass::Bruiser => (1.2, 0.5, 0.4),
            BlobClass::Standard => (1.5, 0.4, 0.6),
        };
        let initial_velocity = Vec2::new(rng.gen_range(-50.0..50.0), rng.gen_range(-50.0..50.0));

        // 1. Spawn the main Blob Entity (The Physics Body)
        // We use TransformBundle and VisibilityBundle for the parent container.
        // Spawn minimum valid bundle, then insert components to avoid Bundle trait errors
        let blob_id = commands.spawn(TransformBundle::from_transform(Transform::from_xyz(x, y, 1.0))).id();
        // Insert in smaller chunks to satisfy Bundle tuple limits
        commands.entity(blob_id).insert((VisibilityBundle::default(), RigidBody::Dynamic));
        commands.entity(blob_id).insert((Collider::ball(blob_radius), Damping { linear_damping: lin_damp, angular_damping: 6.0 }));
        commands.entity(blob_id).insert((Friction::coefficient(friction_coeff), Restitution::coefficient(restitution_coeff)));
        commands.entity(blob_id).insert((ExternalForce::default(), ExternalImpulse::default()));
        commands.entity(blob_id).insert((Velocity::linear(initial_velocity), AdditionalMassProperties::Mass(mass)));
        commands.entity(blob_id).insert((Ccd::enabled(), CollisionGroups::new(Group::GROUP_2, Group::ALL)));
        // Enable collision events so we can play wall/blob impact sounds
        commands.entity(blob_id).insert(ActiveEvents::COLLISION_EVENTS);
        commands.entity(blob_id).insert((Blob { id: i as u32 + 1, weight, accumulated_damage: 0.0, color }, Score { kos: 0 }, BlobBody, class));
        commands.entity(blob_id).insert(BlobAI { aggression: rng.gen_range(1.2..1.6), state: AIState::Charging, timer: rng.gen_range(0.8..1.6) });

        // 1.5 Spawn circular visuals (child) using a 2D mesh circle
        let mesh = meshes.add(Mesh::from(Circle::new(blob_radius)));
        let mat = if let Some(t) = tint { materials.add(ColorMaterial::from(Color::rgba(
            (color.r() * t.r()).clamp(0.0, 1.0),
            (color.g() * t.g()).clamp(0.0, 1.0),
            (color.b() * t.b()).clamp(0.0, 1.0),
            color.a()
        ))) } else { materials.add(ColorMaterial::from(color)) };
        commands.spawn((
            MaterialMesh2dBundle {
                mesh: Mesh2dHandle(mesh),
                material: mat,
                transform: Transform::from_xyz(0.0, 0.0, 0.0),
                ..default()
            },
            BlobVisuals,
        )).set_parent(blob_id);


        // 2. Spawn the Sword Rotator (Child of Blob)
         commands.spawn((
            // ESSENTIAL: Use Bundles for children too
            TransformBundle::from_transform(Transform::from_xyz(0.0, 0.0, 0.1)),
             VisibilityBundle::default(),
             RigidBody::KinematicVelocityBased,
             Sword {
                base_knockback: match class { BlobClass::Bruiser => SWORD_BASE_KNOCKBACK * 1.2, BlobClass::Skirmisher => SWORD_BASE_KNOCKBACK * 0.9, _ => SWORD_BASE_KNOCKBACK },
                knockback_scaling: SWORD_KNOCKBACK_SCALING,
                 spin_speed: rng.gen_range(spin_min..spin_max) * if rng.gen_bool(0.5) { 1.0 } else { -1.0 },
                is_super_charged: false,
                speed_multiplier: 1.0,
            },
        )).with_children(|parent| {
            // 3a. Visible sword blade (texture-based, same size/position)
            parent.spawn(SpriteBundle {
                texture: asset_server.load("sprites/sword.png"),
                sprite: Sprite { custom_size: Some(Vec2::new(sword_width, sword_length)), ..default() },
                transform: Transform::from_xyz(0.0, blob_radius + sword_length / 2.0, 0.0),
                ..default()
            });

            // 3b. Invisible sensor collider (separate entity, no sprite)
             parent.spawn((
                TransformBundle::from_transform(Transform::from_xyz(0.0, blob_radius + sword_length / 2.0, 0.0)),
                Collider::cuboid(sword_width / 2.0, sword_length / 2.0),
                 ActiveCollisionTypes::all(),
                Sensor,
                ActiveEvents::COLLISION_EVENTS,
                SwordSensor,
            ));
        }).set_parent(blob_id);

        // 4. Spawn Damage Text
         commands.spawn((
            Text2dBundle {
                 text: Text::from_section("0%", text_style.clone()),
                transform: Transform::from_xyz(0.0, BLOB_RADIUS + 20.0, 0.5),
                ..default()
            },
            DamageText,
        )).set_parent(blob_id);
    }
}

// Restored AI State Machine
pub fn blob_ai_state_machine(
    mut query: Query<&mut BlobAI>,
    time: Res<Time>,
) {
    let mut rng = rand::thread_rng();

    for mut ai in query.iter_mut() {
        ai.timer -= time.delta_seconds();

        if ai.timer <= 0.0 {
            match ai.state {
                AIState::Charging => {
                    ai.state = AIState::Strafing;
                    ai.timer = rng.gen_range(0.2..0.5);
                },
                AIState::Strafing => {
                    ai.state = AIState::Charging;
                    ai.timer = rng.gen_range(1.5..3.0) * (1.0 / ai.aggression);
                }
            }
        }
    }
}

// Restored AI Movement System
pub fn blob_ai_movement(
    mut query: Query<(Entity, &Transform, &BlobAI, &mut ExternalForce, &mut ExternalImpulse)>,
    other_blobs: Query<(Entity, &Transform), With<Blob>>,
) {
    let mut targets = Vec::new();
    for (entity, transform) in other_blobs.iter() {
        targets.push((entity, transform.translation.truncate()));
    }

    if targets.len() <= 1 { return; }

    for (entity, transform, ai, mut force, mut impulse) in query.iter_mut() {
        let current_pos = transform.translation.truncate();

        let nearest_target = targets.iter()
            .filter(|(target_entity, _)| *target_entity != entity)
            .min_by(|(_, pos1), (_, pos2)| {
                current_pos.distance_squared(*pos1).partial_cmp(&current_pos.distance_squared(*pos2)).unwrap()
            });

        if let Some((_, target_pos)) = nearest_target {
            let to_target = *target_pos - current_pos;
            let distance = to_target.length();
            let dir_to_target = to_target.normalize_or_zero();

            // Separation kick if too close to prevent stalemates
            let min_separation = BLOB_RADIUS * 2.0;
            if distance < min_separation {
                let away = (-to_target).normalize_or_zero();
                impulse.impulse += away * 200.0; // stronger nudge apart
            }

            match ai.state {
                AIState::Charging => {
                    // Strong forward pull; add slight pre-emptive impulse to close gaps faster
                    force.force = dir_to_target * BLOB_MOVE_FORCE_CHARGE * ai.aggression;
                    impulse.impulse += dir_to_target * 80.0;
                },
                AIState::Strafing => {
                    // Orbit with stronger forward bias so they keep engaging
                    let strafe = dir_to_target.perp();
                    let blended = (dir_to_target * 0.85 + strafe * 0.9).normalize_or_zero();
                    force.force = blended * BLOB_MOVE_FORCE_STRAFE * ai.aggression;
                },
            }
        }
    }
}

// (The following systems remain the same, logs from user input removed)
pub fn rotate_swords(time: Res<Time>, mut query: Query<(&mut Transform, &Sword)>) {
    for (mut transform, sword) in query.iter_mut() {
        transform.rotate_z(sword.spin_speed * sword.speed_multiplier * time.delta_seconds());
    }
}

pub fn update_sword_visuals(
    sword_query: Query<(&Sword, &Children)>,
    mut sprite_query: Query<&mut Sprite, With<SwordSensor>>,
) {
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

pub fn update_intensity_system(mut intensity: ResMut<MatchIntensity>, time: Res<Time>, match_state: Res<MatchState>) {
    let time_gain = if match_state.is_sudden_death { 5.0 } else { 1.0 };
    intensity.meter += time.delta_seconds() * time_gain;
    let new_multiplier = 1.0 + (intensity.meter / 500.0).min(1.5);
    // Reduced logging frequency (0.05 threshold)
    if (new_multiplier - intensity.multiplier).abs() > 0.05 {
        intensity.multiplier = new_multiplier;
        println!("🔥 Intensity: {:.1} ({:.2}x)", intensity.meter, intensity.multiplier);
    }
}

// Periodically auto-spawn blobs to keep population near a target
pub fn auto_spawn_system(
    time: Res<Time>,
    config: Res<AutoSpawnConfig>,
    mut state: ResMut<AutoSpawnState>,
    mut spawn_events: EventWriter<SpawnBlobRequest>,
    blobs: Query<(), With<BlobBody>>,
) {
    state.accumulator += time.delta_seconds();
    if state.accumulator < config.interval_seconds { return; }
    state.accumulator = 0.0;

    let current = blobs.iter().count() as u32;
    if current >= config.target_count { return; }

    // Spawn up to (target - current), but at least enough to reach min_count
    let mut needed = config.target_count.saturating_sub(current);
    if current < config.min_count { needed = (config.min_count - current).max(needed); }
    needed = needed.min(3); // throttle bursts

    let mut rng = rand::thread_rng();
    for _ in 0..needed {
        let roll: f32 = rng.gen();
        let class = if roll < config.skirmisher_prob {
            BlobClass::Skirmisher
        } else if roll < config.skirmisher_prob + config.bruiser_prob {
            BlobClass::Bruiser
        } else {
            BlobClass::Standard
        };
        let x = rng.gen_range(-ARENA_WIDTH / 3.0..ARENA_WIDTH / 3.0);
        let y = rng.gen_range(-ARENA_HEIGHT / 3.0..ARENA_HEIGHT / 3.0);
        spawn_events.send(SpawnBlobRequest { class, position: Vec2::new(x, y), name: None });
    }
}

pub fn update_damage_text(
    blob_query: Query<(&Blob, &Children)>,
    mut text_query: Query<&mut Text, With<DamageText>>,
) {
    for (blob, children) in blob_query.iter() {
        let text_entity = children.iter().find(|&&child| text_query.contains(child));
        if let Some(&text_entity) = text_entity {
             if let Ok(mut text) = text_query.get_mut(text_entity) {
                text.sections[0].value = format!("{:.0}%", blob.accumulated_damage);
                let damage_factor = (blob.accumulated_damage / 200.0).clamp(0.0, 1.0);
                text.sections[0].style.color = Color::rgb(1.0, 1.0 - damage_factor, 1.0 - damage_factor);
            }
        }
    }
}
// Handle single-blob spawn requests (from network/events)
pub fn handle_spawn_requests(
    mut commands: Commands,
    mut events: EventReader<SpawnBlobRequest>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    asset_server: Res<AssetServer>,
    mut match_state: ResMut<MatchState>,
) {
    for ev in events.read() {
        // Reuse spawn logic with basic defaults
        let class = ev.class;
        let position = ev.position;
        let name = ev.name.clone();

        // Visual color by class
        let base_color = match class {
            BlobClass::Standard => Color::GREEN,
            BlobClass::Bruiser => Color::ORANGE_RED,
            BlobClass::Skirmisher => Color::CYAN,
        };
        let (weight, spin_min, spin_max) = match class {
            BlobClass::Standard => (100.0, 6.0, 9.0),
            BlobClass::Bruiser => (160.0, 4.0, 6.0),
            BlobClass::Skirmisher => (70.0, 9.0, 12.0),
        };
        let mass = weight / 100.0;

        let blob_id = commands.spawn(TransformBundle::from_transform(Transform::from_xyz(position.x, position.y, 1.0))).id();
        commands.entity(blob_id).insert((VisibilityBundle::default(), RigidBody::Dynamic));
        let blob_radius = match class { BlobClass::Bruiser => BLOB_RADIUS * 1.5, _ => BLOB_RADIUS };
        let sword_width = match class { BlobClass::Bruiser => SWORD_WIDTH * 3.0, _ => SWORD_WIDTH };
        let sword_length = match class { BlobClass::Bruiser => SWORD_LENGTH * 1.5, BlobClass::Skirmisher => SWORD_LENGTH * 0.5, _ => SWORD_LENGTH };
        commands.entity(blob_id).insert((Collider::ball(blob_radius), Damping { linear_damping: 1.5, angular_damping: 6.0 }));
        commands.entity(blob_id).insert((Friction::coefficient(0.4), Restitution::coefficient(0.6)));
        commands.entity(blob_id).insert((ExternalForce::default(), ExternalImpulse::default()));
        commands.entity(blob_id).insert((Velocity::linear(Vec2::ZERO), AdditionalMassProperties::Mass(mass)));
        commands.entity(blob_id).insert((Ccd::enabled(), CollisionGroups::new(Group::GROUP_2, Group::ALL), ActiveEvents::COLLISION_EVENTS));
        commands.entity(blob_id).insert((Blob { id: 0, weight, accumulated_damage: 0.0, color: base_color }, Score { kos: 0 }, BlobBody, class));
        commands.entity(blob_id).insert(BlobAI { aggression: 1.4, state: AIState::Charging, timer: 1.0 });

        let mesh = meshes.add(Mesh::from(Circle::new(blob_radius)));
        let mat = materials.add(ColorMaterial::from(base_color));
        commands.spawn((
            MaterialMesh2dBundle { mesh: Mesh2dHandle(mesh), material: mat, transform: Transform::from_xyz(0.0, 0.0, 0.0), ..default() },
            BlobVisuals,
        )).set_parent(blob_id);

        commands.spawn((
            TransformBundle::from_transform(Transform::from_xyz(0.0, 0.0, 0.1)),
            VisibilityBundle::default(),
            RigidBody::KinematicVelocityBased,
            Sword {
                base_knockback: match class { BlobClass::Bruiser => SWORD_BASE_KNOCKBACK * 1.2, BlobClass::Skirmisher => SWORD_BASE_KNOCKBACK * 0.9, _ => SWORD_BASE_KNOCKBACK },
                knockback_scaling: SWORD_KNOCKBACK_SCALING,
                spin_speed: ((spin_min + spin_max) * 0.5) * if rand::random::<bool>() { 1.0 } else { -1.0 },
                is_super_charged: false,
                speed_multiplier: 1.0,
            },
        )).with_children(|parent| {
            parent.spawn(SpriteBundle {
                texture: asset_server.load("sprites/sword.png"),
                sprite: Sprite { custom_size: Some(Vec2::new(sword_width, sword_length)), ..default() },
                transform: Transform::from_xyz(0.0, blob_radius + sword_length / 2.0, 0.0),
                ..default()
            });
            parent.spawn((
                TransformBundle::from_transform(Transform::from_xyz(0.0, blob_radius + sword_length / 2.0, 0.0)),
                Collider::cuboid(sword_width / 2.0, sword_length / 2.0),
                ActiveCollisionTypes::all(),
                Sensor,
                ActiveEvents::COLLISION_EVENTS,
                SwordSensor,
            ));
        }).set_parent(blob_id);

        // Optional: name tag
        if let Some(name) = name.clone() {
            commands.spawn((
                Text2dBundle { text: Text::from_section(name, TextStyle { font: Handle::default(), font_size: 16.0, color: Color::WHITE }), transform: Transform::from_xyz(0.0, BLOB_RADIUS + 34.0, 0.6), ..default() },
                DamageText,
            )).set_parent(blob_id);
        }

        match_state.living_blobs += 1;
    }
}

// Subtly modulate sword spin speeds to encourage parries and clean hits
pub fn conduct_sword_spins(
    mut param_set: bevy::ecs::system::ParamSet<(
        Query<(Entity, &Sword, &GlobalTransform, &Parent)>,
        Query<&mut Sword>,
    )>,
    blob_tf_q: Query<&GlobalTransform, With<BlobBody>>,
) {
    // Collect snapshot of sword rotators
    struct RotInfo { entity: Entity, blob: Entity, pos: Vec2, tip: Vec2, dir: Vec2, speed: f32 }
    let mut infos: Vec<RotInfo> = Vec::new();
    let _reach = BLOB_RADIUS + SWORD_LENGTH * 0.5; // approximate midpoint reach
    let rot_q_read = param_set.p0();
    for (entity, sword, gtf, parent) in rot_q_read.iter() {
        if let Ok(blob_gt) = blob_tf_q.get(parent.get()) {
            let rot_pos = gtf.translation().truncate();
            // Tip is local offset along +Y transformed to world
            let tip_world = gtf.transform_point(Vec3::new(0.0, BLOB_RADIUS + SWORD_LENGTH * 0.5, 0.0)).truncate();
            let dir = (tip_world - rot_pos).normalize_or_zero();
            infos.push(RotInfo { entity, blob: parent.get(), pos: blob_gt.translation().truncate(), tip: tip_world, dir, speed: sword.spin_speed });
        }
    }

    if infos.len() < 2 { return; }

    // Desired adjustments per rotator
    use std::collections::HashMap;
    let mut desired: HashMap<Entity, f32> = HashMap::new();

    // Parameters
    let parry_dist = (SWORD_WIDTH * 1.5).max(15.0);
    let engage_dist = BLOB_RADIUS * 2.0 + SWORD_LENGTH * 0.8; // close enough to hit
    let max_speed = 12.0;
    let min_speed = 3.0;
    let blend = 0.12; // smoothing factor for subtlety

    for i in 0..infos.len() {
        for j in (i + 1)..infos.len() {
            let a = &infos[i];
            let b = &infos[j];
            if a.blob == b.blob { continue; }

            let blobs_dist = a.pos.distance(b.pos);
            let tips_dist = a.tip.distance(b.tip);
            let dir_dot = a.dir.dot(b.dir);

            // Encourage parry when swords are close and opposed
            if tips_dist < parry_dist && dir_dot < -0.5 && blobs_dist < engage_dist {
                let target_mag = 9.0;
                let da = a.speed.signum().max(0.0) * target_mag + a.speed.min(0.0) * -target_mag; // keep sign, set magnitude
                let db = b.speed.signum().max(0.0) * target_mag + b.speed.min(0.0) * -target_mag;
                desired.entry(a.entity).and_modify(|s| *s = *s * (1.0 - blend) + da * blend).or_insert(a.speed * (1.0 - blend) + da * blend);
                desired.entry(b.entity).and_modify(|s| *s = *s * (1.0 - blend) + db * blend).or_insert(b.speed * (1.0 - blend) + db * blend);
                continue;
            }

            // Encourage clean hit timing for A onto B
            if blobs_dist < engage_dist {
                let to_b = (b.pos - a.pos).normalize_or_zero();
                let align = a.dir.dot(to_b); // 1 means pointing at target
                if align > 0.6 {
                    let boost = (align - 0.6) * 6.0; // up to +2.4
                    let target = (a.speed.signum() * (a.speed.abs() + boost)).clamp(-max_speed, max_speed);
                    desired.entry(a.entity).and_modify(|s| *s = *s * (1.0 - blend) + target * blend).or_insert(a.speed * (1.0 - blend) + target * blend);
                } else if align < -0.2 {
                    // Slow slightly when pointing away
                    let damp = (-(align + 0.2)).min(0.8) * 0.5; // up to -0.4
                    let target = (a.speed.signum() * (a.speed.abs() - damp)).clamp(-max_speed, max_speed);
                    desired.entry(a.entity).and_modify(|s| *s = *s * (1.0 - blend) + target * blend).or_insert(a.speed * (1.0 - blend) + target * blend);
                }

                // Mirror effect for B onto A
                let to_a = (a.pos - b.pos).normalize_or_zero();
                let align_b = b.dir.dot(to_a);
                if align_b > 0.6 {
                    let boost = (align_b - 0.6) * 6.0;
                    let target = (b.speed.signum() * (b.speed.abs() + boost)).clamp(-max_speed, max_speed);
                    desired.entry(b.entity).and_modify(|s| *s = *s * (1.0 - blend) + target * blend).or_insert(b.speed * (1.0 - blend) + target * blend);
                } else if align_b < -0.2 {
                    let damp = (-(align_b + 0.2)).min(0.8) * 0.5;
                    let target = (b.speed.signum() * (b.speed.abs() - damp)).clamp(-max_speed, max_speed);
                    desired.entry(b.entity).and_modify(|s| *s = *s * (1.0 - blend) + target * blend).or_insert(b.speed * (1.0 - blend) + target * blend);
                }
            }
        }
    }

    // Apply
    let mut rot_q_write = param_set.p1();
    for (entity, target_speed) in desired.into_iter() {
        if let Ok(mut sword) = rot_q_write.get_mut(entity) {
            let clamped = target_speed.clamp(-max_speed, max_speed);
            let min_applied = if clamped.abs() < min_speed { min_speed * clamped.signum().max(0.0).min(1.0) } else { clamped };
            // Avoid zeroing out; keep prior sign if min applied would be zero
            sword.spin_speed = if min_applied.abs() < min_speed && clamped != 0.0 {
                min_speed * clamped.signum()
            } else {
                clamped
            };
        }
    }
}

// Blobs above threshold stop colliding with arena walls so they can be eliminated
pub fn update_blob_collision_groups(
    mut query: Query<(&Blob, &mut CollisionGroups)>,
) {
    for (blob, mut groups) in query.iter_mut() {
        if blob.accumulated_damage >= ELIMINATION_DAMAGE_THRESHOLD {
            // High-damage: do not collide with walls (only with other blobs/swords)
            // Put into GROUP_1 which walls don't filter in their filters
            let desired = CollisionGroups::new(Group::GROUP_1, Group::ALL);
            if *groups != desired { *groups = desired; }
        } else {
            // Low-damage: collide with walls
            let desired = CollisionGroups::new(Group::GROUP_2, Group::ALL);
            if *groups != desired { *groups = desired; }
        }
    }
}