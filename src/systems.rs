use bevy::prelude::*;
use bevy::app::AppExit;
use bevy_xpbd_2d::prelude::*;
use crate::components::*;
use rand::{thread_rng, Rng};

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app
            .add_event::<PlaySoundEvent>()
            .add_systems(Startup, (setup_scene, load_assets, spawn_blobs).chain())
            .add_systems(Update, (
                apply_torque_to_swords,
                handle_collisions,
                update_hp_text,
                play_sounds,
                check_win_condition,
            ));
    }
}

fn setup_scene(mut commands: Commands) {
    commands.spawn(Camera2dBundle::default());
    let wall_restitution = Restitution::new(1.0).with_combine_rule(CoefficientCombine::Max);

    commands.spawn((RigidBody::Static, Collider::rectangle(10.0, ARENA_INITIAL_HEIGHT), Position(Vec2::new(-ARENA_INITIAL_WIDTH / 2.0, 0.0)), wall_restitution.clone()));
    commands.spawn((RigidBody::Static, Collider::rectangle(10.0, ARENA_INITIAL_HEIGHT), Position(Vec2::new(ARENA_INITIAL_WIDTH / 2.0, 0.0)), wall_restitution.clone()));
    commands.spawn((RigidBody::Static, Collider::rectangle(ARENA_INITIAL_WIDTH, 10.0), Position(Vec2::new(0.0, ARENA_INITIAL_HEIGHT / 2.0)), wall_restitution.clone()));
    commands.spawn((RigidBody::Static, Collider::rectangle(ARENA_INITIAL_WIDTH, 10.0), Position(Vec2::new(0.0, -ARENA_INITIAL_HEIGHT / 2.0)), wall_restitution));
}

fn load_assets(mut commands: Commands, asset_server: Res<AssetServer>, mut texture_atlas_layouts: ResMut<Assets<TextureAtlasLayout>>) {
    commands.insert_resource(GameSounds {
        blob_thud: asset_server.load("sounds/thud.wav"),
        sword_clash: asset_server.load("sounds/clash.wav"),
        sword_slash: asset_server.load("sounds/slash.wav"),
    });
    let blob_image_handle = asset_server.load("sprites/blob.png");
    let sword_image_handle = asset_server.load("sprites/sword.png");
    let blob_layout = TextureAtlasLayout::from_grid(Vec2::new(32.0, 32.0), 1, 1, None, None);
    let sword_layout = TextureAtlasLayout::from_grid(Vec2::new(16.0, 48.0), 1, 1, None, None);
    let blob_layout_handle = texture_atlas_layouts.add(blob_layout);
    let sword_layout_handle = texture_atlas_layouts.add(sword_layout);
    commands.insert_resource(GameAssets {
        font: asset_server.load("fonts/FiraSans-Bold.ttf"),
        blob_image: blob_image_handle,
        blob_layout: blob_layout_handle,
        sword_image: sword_image_handle,
        sword_layout: sword_layout_handle,
    });
}

fn spawn_blobs(mut commands: Commands, assets: Res<GameAssets>) {
    let mut rng = thread_rng();
    let blob_radius = BLOB_SPRITE_SIZE / 2.0;
    let sword_hilt_offset = -15.0; // The sword's hilt is 15 units down from its center

    for i in 0..BLOB_COUNT {
        let name = format!("Blob {}", i + 1);
        let x = rng.gen_range((-ARENA_INITIAL_WIDTH/2.0)+BLOB_SPRITE_SIZE.. (ARENA_INITIAL_WIDTH/2.0)-BLOB_SPRITE_SIZE);
        let y = rng.gen_range((-ARENA_INITIAL_HEIGHT/2.0)+BLOB_SPRITE_SIZE.. (ARENA_INITIAL_HEIGHT/2.0)-BLOB_SPRITE_SIZE);
        let angle = rng.gen_range(0.0..std::f32::consts::TAU);
        let velocity = Vec2::new(angle.cos(), angle.sin()) * BLOB_SPEED;
        let color = Color::rgb(rng.gen_range(0.4..1.0), rng.gen_range(0.4..1.0), rng.gen_range(0.4..1.0));

        // Spawn Blob
        let blob_entity = commands.spawn((
            SpriteSheetBundle {
                texture: assets.blob_image.clone(),
                atlas: TextureAtlas { layout: assets.blob_layout.clone(), index: 0 },
                sprite: Sprite { color, ..default() },
                transform: Transform::from_xyz(x, y, Z_LEVEL_BLOB),
                ..default()
            },
            RigidBody::Dynamic, Mass(5.0), Collider::circle(blob_radius),
            LinearVelocity(velocity), LinearDamping(FRICTION), Restitution::new(0.9),
            Blob { name, hp: BLOB_MAX_HP, last_hit: 0.0 },
        )).id();
        
        // Spawn Sword
        // The sword's center must be positioned so its hilt is at the blob's center.
        let sword_start_pos = Vec2::new(x, y - sword_hilt_offset);
        let sword_entity = commands.spawn((
            SpriteSheetBundle {
                texture: assets.sword_image.clone(),
                atlas: TextureAtlas { layout: assets.sword_layout.clone(), index: 0 },
                transform: Transform::from_xyz(sword_start_pos.x, sword_start_pos.y, Z_LEVEL_SWORD),
                ..default()
            },
            Sword { owner: blob_entity }, RigidBody::Dynamic, Mass(0.5),
            Collider::capsule(29.0, 4.0), Restitution::new(1.0),
            ExternalTorque::new(0.0),
        )).id();

        // Create the Joint
        commands.spawn(RevoluteJoint::new(blob_entity, sword_entity)
            .with_local_anchor_1(Vec2::ZERO)
            .with_local_anchor_2(Vec2::new(0.0, sword_hilt_offset))
            .with_compliance(0.00001)); // Make it very stiff
        
        // Spawn HP Text as a child of the blob
        commands.entity(blob_entity).with_children(|parent| {
            parent.spawn((
                Text2dBundle {
                    text: Text::from_section(BLOB_MAX_HP.to_string(), TextStyle { font: assets.font.clone(), font_size: 24.0, color: Color::WHITE, },).with_justify(JustifyText::Center),
                    transform: Transform::from_xyz(0.0, 0.0, Z_LEVEL_HP_TEXT),
                    ..default()
                },
                HpText,
            ));
        });
    }
}

// Applies a constant rotational force to all swords
fn apply_torque_to_swords(mut query: Query<&mut ExternalTorque, With<Sword>>) {
    for mut torque in query.iter_mut() {
        torque.apply_torque(SWORD_SPIN_TORQUE);
    }
}

// Reads physics events and applies gameplay effects
fn handle_collisions(
    mut commands: Commands,
    mut collision_start_events: EventReader<CollisionStarted>,
    mut blob_query: Query<&mut Blob>,
    sword_query: Query<&Sword>,
    mut sound_events: EventWriter<PlaySoundEvent>,
    time: Res<Time>,
) {
    for CollisionStarted(e1, e2) in collision_start_events.read() {
        let is_e1_sword = sword_query.get(*e1).is_ok();
        let is_e2_sword = sword_query.get(*e2).is_ok();
        let is_e1_blob = blob_query.get(*e1).is_ok();
        let is_e2_blob = blob_query.get(*e2).is_ok();

        if (is_e1_sword && is_e2_blob) || (is_e2_sword && is_e1_blob) {
            let (blob_entity, sword_entity) = if is_e1_blob { (*e1, *e2) } else { (*e2, *e1) };
            
            if let Ok(mut blob) = blob_query.get_mut(blob_entity) {
                if let Ok(sword) = sword_query.get(sword_entity) {
                    // Prevent swords from damaging their own owners
                    if sword.owner == blob_entity { continue; }
                }

                if time.elapsed_seconds() - blob.last_hit > DAMAGE_COOLDOWN {
                    blob.last_hit = time.elapsed_seconds();
                    sound_events.send(PlaySoundEvent(SoundEffect::Slash));
                    blob.hp = blob.hp.saturating_sub(SWORD_DAMAGE);
                    println!("{} took {} damage! HP: {}", blob.name, SWORD_DAMAGE, blob.hp);
                    if blob.hp == 0 {
                        println!("☠️  {} has been eliminated!", blob.name);
                        commands.entity(blob_entity).despawn_recursive();
                    }
                }
            }
        } else if is_e1_blob && is_e2_blob {
            sound_events.send(PlaySoundEvent(SoundEffect::Thud));
        } else if is_e1_sword && is_e2_sword {
            sound_events.send(PlaySoundEvent(SoundEffect::Clash));
        }
    }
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

fn manage_blob_speed(mut query: Query<&mut LinearVelocity, With<Blob>>) {
    for mut velocity in query.iter_mut() {
        if velocity.length() < MINIMUM_SPEED {
            velocity.0 = velocity.normalize_or_zero() * MINIMUM_SPEED;
        }
    }
}

fn update_hp_text(parent_query: Query<(&Blob, &Children)>, mut text_query: Query<&mut Text, With<HpText>>) {
    for (blob, children) in parent_query.iter() {
        for &child in children.iter() {
            if let Ok(mut text) = text_query.get_mut(child) {
                text.sections[0].value = blob.hp.to_string();
            }
        }
    }
}

fn check_win_condition(query: Query<&Blob>, mut exit: EventWriter<AppExit>) {
    if query.iter().count() <= 1 {
        if let Some(winner) = query.iter().next() {
            println!("\n🏆 {} wins! 🏆\n", winner.name);
        } else {
            println!("\n🤝 It's a draw! No blobs remain.\n");
        }
        exit.send(AppExit);
    }
}