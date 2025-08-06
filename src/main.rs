use bevy::app::AppExit;
use bevy::prelude::*;
use rand::{thread_rng, Rng};

// --- Game Constants ---
const BLOB_COUNT: usize = 10;
const BLOB_SPEED: f32 = 150.0;
const BLOB_MAX_HP: u32 = 10;
const POWERUP_SPAWN_SECONDS: f32 = 5.0;
const ARENA_INITIAL_WIDTH: f32 = 900.0;
const ARENA_INITIAL_HEIGHT: f32 = 700.0;
const BLOB_SPRITE_SIZE: f32 = 30.0;
const HEALTH_BAR_WIDTH: f32 = 30.0;
const HEALTH_BAR_HEIGHT: f32 = 5.0;

// --- Physics & Feel Constants ---
const FRICTION: f32 = 0.2;
const MINIMUM_SPEED: f32 = 100.0;
const DAMAGE_COOLDOWN: f32 = 0.5;
const HIT_RECOIL_STRENGTH: f32 = 350.0;

// --- Arena Shrink Constants ---
const ARENA_SHRINK_INTERVAL: f32 = 3.0;
const ARENA_SHRINK_AMOUNT: f32 = 25.0;

// --- Class-Specific Constants ---
const BLADEMASTER_SPEED_BUFF: f32 = 2.0;
const BERSERKER_SIZE_BUFF: f32 = 3.0;
const SWORD_INITIAL_SPEED: f32 = 3.0;
const SWORD_RADIUS: f32 = 35.0;

// --- Components, Resources, & Events ---
#[derive(Component, Clone, Copy, Debug)]
enum BlobClass { Blademaster, Berserker, }
#[derive(Component)]
struct Blob { name: String, hp: u32, last_hit: f32, }
#[derive(Component)]
struct Velocity(Vec2);
#[derive(Component)]
struct HealthBar;
#[derive(Component)]
struct SpeedPowerUp;
#[derive(Resource)]
struct PowerUpSpawnTimer(Timer);
#[derive(Component)]
struct Sword;
#[derive(Component)]
struct Orbital { radius: f32, speed: f32, angle: f32, }
#[derive(Event)]
struct SwordHitEvent { attacker_entity: Entity, attacker_class: BlobClass, }
#[derive(Resource)]
struct GameSounds { blob_thud: Handle<AudioSource>, sword_clash: Handle<AudioSource>, sword_slash: Handle<AudioSource>, }
#[derive(Debug)]
enum SoundEffect { Thud, Clash, Slash, }
#[derive(Event)]
struct PlaySoundEvent(SoundEffect);
struct HitResult { attacker_entity: Entity, target_entity: Entity, sword_pos: Vec2, target_pos: Vec2, }

#[derive(Resource)]
struct Arena { width: f32, height: f32, }
#[derive(Component)]
enum WallLocation { Left, Right, Top, Bottom, }
#[derive(Resource)]
struct ArenaShrinkTimer(Timer);

// --- Main Application ---
fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Blob Arena".into(), resolution: (ARENA_INITIAL_WIDTH, ARENA_INITIAL_HEIGHT).into(), ..default() }), ..default()
        }))
        .init_resource::<PowerUpSpawnTimer>()
        .init_resource::<ArenaShrinkTimer>()
        .add_event::<SwordHitEvent>()
        .add_event::<PlaySoundEvent>()
        .add_systems(Startup, (setup, load_audio))
        .add_systems(
            Update,
            (
                movement,
                manage_blob_speed,
                bounce,
                shrink_arena,
                blob_collision_physics,
                sword_hit_detection,
                sword_parry_physics,
                apply_sword_buffs,
                revolve_swords,
                update_health_bars,
                spawn_powerups,
                powerup_collection,
                play_sounds,
                check_win_condition.after(sword_hit_detection),
            ),
        )
        .run();
}

// --- Systems ---

fn setup(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
    
    commands.insert_resource(Arena {
        width: ARENA_INITIAL_WIDTH,
        height: ARENA_INITIAL_HEIGHT,
    });

    let wall_color = Color::rgba(1.0, 0.0, 0.0, 0.5);
    // Corrected syntax for spawning entities with enum components
    commands.spawn((SpriteBundle { sprite: Sprite { color: wall_color, ..default() }, ..default() }, WallLocation::Left));
    commands.spawn((SpriteBundle { sprite: Sprite { color: wall_color, ..default() }, ..default() }, WallLocation::Right));
    commands.spawn((SpriteBundle { sprite: Sprite { color: wall_color, ..default() }, ..default() }, WallLocation::Top));
    commands.spawn((SpriteBundle { sprite: Sprite { color: wall_color, ..default() }, ..default() }, WallLocation::Bottom));

    let mut rng = thread_rng();
    for i in 0..BLOB_COUNT {
        let name = format!("Blob {}", i + 1);
        let x = rng.gen_range((-ARENA_INITIAL_WIDTH/2.0)+BLOB_SPRITE_SIZE.. (ARENA_INITIAL_WIDTH/2.0)-BLOB_SPRITE_SIZE);
        let y = rng.gen_range((-ARENA_INITIAL_HEIGHT/2.0)+BLOB_SPRITE_SIZE.. (ARENA_INITIAL_HEIGHT/2.0)-BLOB_SPRITE_SIZE);
        let angle = rng.gen_range(0.0..std::f32::consts::TAU);
        let velocity = Vec2::new(angle.cos(), angle.sin()) * BLOB_SPEED;
        let blob_class = if rng.gen_bool(0.5) { BlobClass::Blademaster } else { BlobClass::Berserker };
        let color = match blob_class {
            BlobClass::Blademaster => Color::CYAN,
            BlobClass::Berserker => Color::ORANGE_RED,
        };
        let mut blob_entity = commands.spawn((
            SpriteBundle {
                sprite: Sprite { color, custom_size: Some(Vec2::new(BLOB_SPRITE_SIZE, BLOB_SPRITE_SIZE)), ..default() },
                transform: Transform::from_xyz(x, y, 0.0), ..default()
            },
            Blob { name, hp: BLOB_MAX_HP, last_hit: 0.0 },
            Velocity(velocity), blob_class,
        ));
        blob_entity.with_children(|parent| {
            parent.spawn((
                SpriteBundle {
                    sprite: Sprite { color: Color::SILVER, custom_size: Some(Vec2::new(10., 25.)), ..default() }, ..default()
                },
                Sword, Orbital { radius: SWORD_RADIUS, speed: SWORD_INITIAL_SPEED, angle: rng.gen_range(0.0..std::f32::consts::TAU) },
            ));
        });
        blob_entity.with_children(|parent| {
            parent.spawn(SpriteBundle {
                sprite: Sprite { color: Color::rgb(0.7, 0.2, 0.2), custom_size: Some(Vec2::new(HEALTH_BAR_WIDTH, HEALTH_BAR_HEIGHT)), ..default() },
                transform: Transform::from_xyz(0.0, BLOB_SPRITE_SIZE/2.0+10.0, 0.1), ..default()
            });
            parent.spawn((
                SpriteBundle {
                    sprite: Sprite { color: Color::rgb(0.2, 0.7, 0.2), custom_size: Some(Vec2::new(HEALTH_BAR_WIDTH, HEALTH_BAR_HEIGHT)), ..default() },
                    transform: Transform::from_xyz(0.0, BLOB_SPRITE_SIZE/2.0+10.0, 0.2), ..default()
                }, HealthBar,
            ));
        });
    }
}

// Correctly formatted FromWorld implementations
impl FromWorld for PowerUpSpawnTimer {
    fn from_world(_world: &mut World) -> Self {
        PowerUpSpawnTimer(Timer::from_seconds(POWERUP_SPAWN_SECONDS, TimerMode::Repeating))
    }
}
impl FromWorld for ArenaShrinkTimer {
    fn from_world(_world: &mut World) -> Self {
        ArenaShrinkTimer(Timer::from_seconds(ARENA_SHRINK_INTERVAL, TimerMode::Repeating))
    }
}

fn load_audio(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(GameSounds {
        blob_thud: asset_server.load("sounds/thud.wav"),
        sword_clash: asset_server.load("sounds/clash.ogg"),
        sword_slash: asset_server.load("sounds/slash.wav"),
    });
}

fn play_sounds(mut commands: Commands, mut sound_events: EventReader<PlaySoundEvent>, sounds: Res<GameSounds>) {
    for event in sound_events.read() {
        let sound_to_play = match event.0 {
            SoundEffect::Thud => sounds.blob_thud.clone(),
            SoundEffect::Clash => sounds.sword_clash.clone(),
            SoundEffect::Slash => sounds.sword_slash.clone(),
        };
        commands.spawn(AudioBundle { source: sound_to_play, settings: PlaybackSettings::DESPAWN });
    }
}

fn manage_blob_speed(mut query: Query<&mut Velocity, With<Blob>>, time: Res<Time>) {
    for mut velocity in query.iter_mut() {
        velocity.0 *= 1.0 - (FRICTION * time.delta_seconds());
        let speed = velocity.0.length();
        if speed < MINIMUM_SPEED {
            if speed > 0.0 { velocity.0 = velocity.0.normalize() * MINIMUM_SPEED; } 
            else {
                let mut rng = thread_rng();
                let angle = rng.gen_range(0.0..std::f32::consts::TAU);
                velocity.0 = Vec2::new(angle.cos(), angle.sin()) * MINIMUM_SPEED;
            }
        }
    }
}

fn shrink_arena(
    mut arena: ResMut<Arena>,
    mut timer: ResMut<ArenaShrinkTimer>,
    time: Res<Time>,
    mut wall_query: Query<(&mut Transform, &mut Sprite, &WallLocation)>,
) {
    timer.0.tick(time.delta());
    if timer.0.just_finished() {
        arena.width = (arena.width - ARENA_SHRINK_AMOUNT).max(100.0);
        arena.height = (arena.height - ARENA_SHRINK_AMOUNT).max(100.0);
        println!("Arena shrinking! New size: {:.0}x{:.0}", arena.width, arena.height);
        let wall_thickness = 10.0;
        for (mut transform, mut sprite, wall) in wall_query.iter_mut() {
            match wall {
                WallLocation::Left => { transform.translation.x = -arena.width / 2.0; sprite.custom_size = Some(Vec2::new(wall_thickness, arena.height)); }
                WallLocation::Right => { transform.translation.x = arena.width / 2.0; sprite.custom_size = Some(Vec2::new(wall_thickness, arena.height)); }
                WallLocation::Top => { transform.translation.y = arena.height / 2.0; sprite.custom_size = Some(Vec2::new(arena.width + wall_thickness, wall_thickness)); }
                WallLocation::Bottom => { transform.translation.y = -arena.height / 2.0; sprite.custom_size = Some(Vec2::new(arena.width + wall_thickness, wall_thickness)); }
            }
        }
    }
}

fn bounce(mut query: Query<(&mut Transform, &mut Velocity, &Sprite)>, arena: Res<Arena>) {
    for (mut transform, mut velocity, sprite) in query.iter_mut() {
        let blob_size = sprite.custom_size.unwrap_or(Vec2::ZERO).x;
        let half_size = blob_size/2.0;
        let half_width = arena.width/2.0;
        let half_height = arena.height/2.0;
        let pos = &mut transform.translation;
        if (pos.x < -half_width+half_size && velocity.0.x < 0.0) || (pos.x > half_width-half_size && velocity.0.x > 0.0) {
            velocity.0.x *= -1.0;
            pos.x = pos.x.clamp(-half_width + half_size, half_width - half_size);
        }
        if (pos.y < -half_height+half_size && velocity.0.y < 0.0) || (pos.y > half_height-half_size && velocity.0.y > 0.0) {
            velocity.0.y *= -1.0;
            pos.y = pos.y.clamp(-half_height + half_size, half_height - half_size);
        }
    }
}

fn sword_hit_detection(
    mut commands: Commands,
    mut blob_query: Query<(Entity, &mut Blob, &Transform, &mut Velocity, &BlobClass)>,
    sword_query: Query<(&GlobalTransform, &Parent), With<Sword>>,
    time: Res<Time>,
    mut hit_events: EventWriter<SwordHitEvent>,
    mut sound_events: EventWriter<PlaySoundEvent>,
) {
    let mut hits = Vec::new();
    for (sword_global_transform, parent_component) in sword_query.iter() {
        let sword_pos = sword_global_transform.translation().truncate();
        let attacker_entity = parent_component.get();
        for (target_entity, target_blob, target_transform, _, _) in blob_query.iter() {
            if attacker_entity == target_entity { continue; }
            let target_pos = target_transform.translation.truncate();
            let distance = sword_pos.distance(target_pos);
            let now = time.elapsed_seconds();
            if distance < BLOB_SPRITE_SIZE / 2.0 && now - target_blob.last_hit > DAMAGE_COOLDOWN {
                hits.push(HitResult { attacker_entity, target_entity, sword_pos, target_pos });
            }
        }
    }

    for hit in hits {
        sound_events.send(PlaySoundEvent(SoundEffect::Slash));
        if let Ok([
            (_attacker_entity, _attacker_blob, _attacker_transform, mut attacker_velocity, attacker_class),
            (target_entity, mut target_blob, _target_transform, mut target_velocity, _target_class),
        ]) = blob_query.get_many_mut([hit.attacker_entity, hit.target_entity]) {
            let recoil_direction = (hit.sword_pos - hit.target_pos).normalize_or_zero();
            target_velocity.0 += recoil_direction * HIT_RECOIL_STRENGTH;
            let damage = 5;
            target_blob.hp = target_blob.hp.saturating_sub(damage);
            target_blob.last_hit = time.elapsed_seconds();
            println!("{} took {} damage! HP: {}", target_blob.name, damage, target_blob.hp);
            attacker_velocity.0 = recoil_direction * -BLOB_SPEED * 1.5;
            hit_events.send(SwordHitEvent {
                attacker_entity: hit.attacker_entity,
                attacker_class: *attacker_class,
            });
            if target_blob.hp == 0 {
                println!("☠️  {} has been eliminated!", target_blob.name);
                commands.entity(target_entity).despawn_recursive();
            }
        }
    }
}

fn apply_sword_buffs(
    mut events: EventReader<SwordHitEvent>,
    blob_children_query: Query<&Children, With<Blob>>,
    mut sword_component_query: Query<(&mut Orbital, &mut Sprite), With<Sword>>,
) {
    for event in events.read() {
        if let Ok(children) = blob_children_query.get(event.attacker_entity) {
            for &child in children.iter() {
                if let Ok((mut orbital, mut sprite)) = sword_component_query.get_mut(child) {
                    match event.attacker_class {
                        BlobClass::Blademaster => {
                            orbital.speed += BLADEMASTER_SPEED_BUFF * orbital.speed.signum();
                            println!("Blademaster sword got faster: {:.2}", orbital.speed.abs());
                        }
                        BlobClass::Berserker => {
                            if let Some(size) = &mut sprite.custom_size {
                                size.y += BERSERKER_SIZE_BUFF;
                                println!("Berserker sword got bigger: {:.2}", size.y);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn blob_collision_physics(
    mut query: Query<(&mut Transform, &mut Velocity, &Sprite)>,
    mut sound_events: EventWriter<PlaySoundEvent>,
) {
    let mut combinations = query.iter_combinations_mut();
    while let Some(
        [(mut transform_a, mut velocity_a, sprite_a), (mut transform_b, mut velocity_b, _sprite_b)],
    ) = combinations.fetch_next()
    {
        let pos_a = transform_a.translation.truncate();
        let pos_b = transform_b.translation.truncate();
        let distance = pos_a.distance(pos_b);
        let blob_size = sprite_a.custom_size.unwrap_or(Vec2::ZERO).x;
        if distance < blob_size && distance > 0.0 {
            sound_events.send(PlaySoundEvent(SoundEffect::Thud));
            let collision_normal = (pos_b - pos_a) / distance;
            let overlap = blob_size - distance;
            transform_a.translation -= (collision_normal * overlap / 2.0).extend(0.0);
            transform_b.translation += (collision_normal * overlap / 2.0).extend(0.0);
            let relative_velocity = velocity_a.0 - velocity_b.0;
            let dot_product = relative_velocity.dot(collision_normal);
            let impulse = (2.0 * dot_product / 2.0) * collision_normal;
            velocity_a.0 -= impulse;
            velocity_b.0 += impulse;
        }
    }
}

fn sword_parry_physics(
    mut sword_query: Query<(&GlobalTransform, &Parent, &mut Orbital), With<Sword>>,
    mut blob_velocity_query: Query<&mut Velocity, With<Blob>>,
    mut sound_events: EventWriter<PlaySoundEvent>,
) {
    let mut combinations = sword_query.iter_combinations_mut();
    while let Some(
        [(transform_a, parent_a, mut orbital_a), (transform_b, parent_b, mut orbital_b)]
    ) = combinations.fetch_next() {
        let pos_a = transform_a.translation().truncate();
        let pos_b = transform_b.translation().truncate();
        const SWORD_COLLISION_RADIUS: f32 = 7.5; 
        let distance = pos_a.distance(pos_b);
        if distance < SWORD_COLLISION_RADIUS * 2.0 && distance > 0.0 {
            sound_events.send(PlaySoundEvent(SoundEffect::Clash));
            const PARRY_RECOIL_STRENGTH: f32 = 250.0;
            const PARRY_SPEED_BUFF: f32 = 0.5;
            orbital_a.speed *= -1.0;
            orbital_b.speed *= -1.0;
            orbital_a.speed += PARRY_SPEED_BUFF * orbital_a.speed.signum();
            orbital_b.speed += PARRY_SPEED_BUFF * orbital_b.speed.signum();
            let recoil_normal = (pos_b - pos_a).normalize();
            if let Ok([mut velocity_a, mut velocity_b]) =
                blob_velocity_query.get_many_mut([parent_a.get(), parent_b.get()])
            {
                velocity_a.0 -= recoil_normal * PARRY_RECOIL_STRENGTH;
                velocity_b.0 += recoil_normal * PARRY_RECOIL_STRENGTH;
            }
            let overlap = (SWORD_COLLISION_RADIUS * 2.0) - distance;
            let angle_correction = (overlap / orbital_a.radius).atan();
            orbital_a.angle -= angle_correction;
            orbital_b.angle += angle_correction;
        }
    }
}

fn revolve_swords(mut query: Query<(&mut Transform, &mut Orbital)>, time: Res<Time>) {
    for (mut transform, mut orbital) in query.iter_mut() {
        orbital.angle += orbital.speed * time.delta_seconds();
        transform.translation.x = orbital.radius * orbital.angle.cos();
        transform.translation.y = orbital.radius * orbital.angle.sin();
        transform.rotation = Quat::from_rotation_z(orbital.angle - std::f32::consts::FRAC_PI_2);
    }
}

fn movement(mut query: Query<(&mut Transform, &Velocity)>, time: Res<Time>) {
    for (mut transform, velocity) in query.iter_mut() {
        transform.translation += velocity.0.extend(0.0) * time.delta_seconds();
    }
}

fn update_health_bars(
    parent_query: Query<(&Blob, &Children)>, 
    mut health_bar_query: Query<(&mut Transform, &mut Sprite), With<HealthBar>>
) {
    for (blob, children) in parent_query.iter() {
        for &child in children.iter() {
            if let Ok((mut transform, mut sprite)) = health_bar_query.get_mut(child) {
                let health_percentage = blob.hp as f32 / BLOB_MAX_HP as f32;
                sprite.custom_size.as_mut().unwrap().x = HEALTH_BAR_WIDTH * health_percentage;
                transform.translation.x = -HEALTH_BAR_WIDTH/2.0 * (1.0 - health_percentage);
            }
        }
    }
}

fn spawn_powerups(
    mut commands: Commands, 
    mut spawn_timer: ResMut<PowerUpSpawnTimer>, 
    time: Res<Time>
) {
    spawn_timer.0.tick(time.delta());
    if spawn_timer.0.just_finished() {
        let mut rng = thread_rng();
        let x = rng.gen_range((-ARENA_INITIAL_WIDTH/2.0)+20.0.. (ARENA_INITIAL_WIDTH/2.0)-20.0);
        let y = rng.gen_range((-ARENA_INITIAL_HEIGHT/2.0)+20.0.. (ARENA_INITIAL_HEIGHT/2.0)-20.0);
        println!("⚡️ A speed power-up has spawned!");
        commands.spawn((
            SpriteBundle {
                sprite: Sprite { color: Color::YELLOW, custom_size: Some(Vec2::new(15.0, 15.0)), ..default() },
                transform: Transform::from_xyz(x, y, 0.0), ..default()
            },
            SpeedPowerUp,
        ));
    }
}

fn powerup_collection(
    mut commands: Commands,
    mut blob_query: Query<(&Transform, &mut Velocity), With<Blob>>,
    powerup_query: Query<(Entity, &Transform), With<SpeedPowerUp>>
) {
    const SPEED_BUFF_AMOUNT: f32 = 40.0;
    const COLLECTION_RADIUS: f32 = BLOB_SPRITE_SIZE/2.0 + 15.0/2.0;
    for (blob_transform, mut blob_velocity) in blob_query.iter_mut() {
        for (powerup_entity, powerup_transform) in powerup_query.iter() {
            let distance = blob_transform.translation.distance(powerup_transform.translation);
            if distance < COLLECTION_RADIUS {
                println!("Collected speed buff!");
                commands.entity(powerup_entity).despawn();
                let current_speed = blob_velocity.0.length();
                blob_velocity.0 = blob_velocity.0.normalize() * (current_speed + SPEED_BUFF_AMOUNT);
            }
        }
    }
}

fn check_win_condition(
    query: Query<&Blob>, 
    mut exit: EventWriter<AppExit>
) {
    if query.iter().count() <= 1 {
        if let Some(winner) = query.iter().next() {
            println!("\n🏆 {} wins! 🏆\n", winner.name);
        } else {
            println!("\n🤝 It's a draw! No blobs remain.\n");
        }
        exit.send(AppExit);
    }
}