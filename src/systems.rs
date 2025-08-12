// src/systems.rs

use bevy::prelude::*;
use bevy::app::AppExit;
use bevy_xpbd_2d::prelude::*;
use crate::components::*;
use rand::{thread_rng, Rng};

pub struct GamePlugin;

// (GamePlugin implementation and setup systems remain the same, provided for completeness)
impl Plugin for GamePlugin {
  fn build(&self, app: &mut App) {
    app.add_event::<PlaySoundEvent>()
      .add_event::<SpawnRequestEvent>()
      .add_systems(Startup, (setup_scene, load_assets, setup_initial_spawns).chain())
      .add_systems(Update, (
                escalate_spin_speed,
        apply_torque_to_blobs,
        apply_torque_to_swords,
        manage_blob_speed,
        handle_collisions,
        handle_physical_impacts,
        update_hp_text,
        play_sounds,
        update_effects,
        check_win_condition,
        handle_spawn_requests,
      ));
  }
}

// --- Setup Systems ---

fn setup_scene(mut commands: Commands) {
  commands.spawn(Camera2dBundle::default());
  let wall_restitution = Restitution::new(1.1).with_combine_rule(CoefficientCombine::Max);

  // Arena Walls
  commands.spawn((
    RigidBody::Static,
    Collider::rectangle(10.0, ARENA_INITIAL_HEIGHT),
    Position(Vec2::new(-ARENA_INITIAL_WIDTH / 2.0, 0.0)),
    wall_restitution.clone(),
  ));
  commands.spawn((
    RigidBody::Static,
    Collider::rectangle(10.0, ARENA_INITIAL_HEIGHT),
    Position(Vec2::new(ARENA_INITIAL_WIDTH / 2.0, 0.0)),
    wall_restitution.clone(),
  ));
  commands.spawn((
    RigidBody::Static,
    Collider::rectangle(ARENA_INITIAL_WIDTH, 10.0),
    Position(Vec2::new(0.0, ARENA_INITIAL_HEIGHT / 2.0)),
    wall_restitution.clone(),
  ));
  commands.spawn((
    RigidBody::Static,
    Collider::rectangle(ARENA_INITIAL_WIDTH, 10.0),
    Position(Vec2::new(0.0, -ARENA_INITIAL_HEIGHT / 2.0)),
    wall_restitution,
  ));

  // Environmental Hazard (Spinner)
  commands.spawn((
    SpriteBundle {
      sprite: Sprite {
        color: Color::GRAY,
        custom_size: Some(Vec2::new(150.0, 20.0)),
        ..default()
      },
      transform: Transform::from_xyz(0.0, 0.0, Z_LEVEL_HAZARD),
      ..default()
    },
    RigidBody::Kinematic,
    Collider::rectangle(150.0, 20.0),
    AngularVelocity(10.0), // Increased speed further from 6.0
    Restitution::new(1.5),
    Spinner,
  ));
}

// (load_assets and setup_initial_spawns remain unchanged)
fn load_assets(
  mut commands: Commands,
  asset_server: Res<AssetServer>,
  mut texture_atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
  commands.insert_resource(GameSounds {
    blob_thud: asset_server.load("sounds/thud.wav"),
    sword_clash: asset_server.load("sounds/clash.flac"),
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


fn setup_initial_spawns(mut spawn_events: EventWriter<SpawnRequestEvent>) {
  for _ in 0..BLOB_COUNT {
    spawn_events.send(SpawnRequestEvent {
      spawn_type: SpawnType::StandardBlob {
        position: None,
        name: None,
      },
    });
  }
}

// --- Gameplay Systems ---

// MODIFIED: Adjust sword geometry for more frequent parries.
fn handle_spawn_requests(
  mut commands: Commands,
  assets: Res<GameAssets>,
  mut spawn_events: EventReader<SpawnRequestEvent>,
  blob_query: Query<&Blob>,
) {
  let mut rng = thread_rng();
  let blob_radius = BLOB_SPRITE_SIZE / 2.0;
    // Increased the offset slightly to push the sword further out, increasing the spin radius.
  let sword_hilt_offset_y = -25.0; // Was -20.0
  let current_blob_count = blob_query.iter().count();

  for (i, event) in spawn_events.read().enumerate() {
    match &event.spawn_type {
      SpawnType::StandardBlob { name, position } => {
                // ... (Blob setup remains the same)
        let name = name.clone().unwrap_or_else(|| format!("Blob {}", current_blob_count + i + 1));

        let position = position.unwrap_or_else(|| {
          let x = rng.gen_range((-ARENA_INITIAL_WIDTH/2.0) + 50.0.. (ARENA_INITIAL_WIDTH/2.0) - 50.0);
          let y = rng.gen_range((-ARENA_INITIAL_HEIGHT/2.0) + 50.0.. (ARENA_INITIAL_HEIGHT/2.0) - 50.0);
          Vec2::new(x, y)
        });

        let angle = rng.gen_range(0.0..std::f32::consts::TAU);
        let velocity = Vec2::new(angle.cos(), angle.sin()) * BLOB_SPEED;
        let color = Color::rgb(rng.gen_range(0.4..1.0), rng.gen_range(0.4..1.0), rng.gen_range(0.4..1.0));
        let initial_spin_direction = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };

        let blob_entity = commands.spawn((
          SpriteSheetBundle {
            texture: assets.blob_image.clone(),
            atlas: TextureAtlas { layout: assets.blob_layout.clone(), index: 0 },
            sprite: Sprite { color, ..default() },
            transform: Transform::from_xyz(position.x, position.y, Z_LEVEL_BLOB),
            ..default()
          },
          RigidBody::Dynamic,
          MassPropertiesBundle::new_computed(&Collider::circle(blob_radius), BLOB_MASS),
          Collider::circle(blob_radius),
          LinearVelocity(velocity),
          LinearDamping(LINEAR_DAMPING),
          AngularDamping(BLOB_ANGULAR_DAMPING),
          ExternalTorque::new(0.0),
          Restitution::new(0.9).with_combine_rule(CoefficientCombine::Average),
          ExternalImpulse::new(Vec2::ZERO),
          Blob { name, hp: BLOB_MAX_HP, last_hit: 0.0, spin_direction: initial_spin_direction },
                    DynamicTorque { current_torque: BLOB_SPIN_TORQUE },
        )).id();

        commands.entity(blob_entity).with_children(|parent| {
                    // ... (HP Text setup remains the same)
          parent.spawn((
            Text2dBundle {
              text: Text::from_section(
                BLOB_MAX_HP.to_string(),
                TextStyle {
                  font: assets.font.clone(),
                  font_size: 24.0,
                  color: Color::WHITE,
                },
              ).with_justify(JustifyText::Center),
              transform: Transform::from_xyz(0.0, 0.0, Z_LEVEL_HP_TEXT),
              ..default()
            },
            HpText,
          ));
         
          let sword_local_pos = Vec3::new(0.0, -sword_hilt_offset_y, Z_LEVEL_SWORD - Z_LEVEL_BLOB);
                    
                    // INCREASED SWORD SIZE: Longer and slightly wider for more collisions.
          let sword_collider = Collider::capsule(35.0, 6.0); // Was (28.0, 4.0)

          let sword_entity = parent.spawn((
            SpriteSheetBundle {
              texture: assets.sword_image.clone(),
              atlas: TextureAtlas { layout: assets.sword_layout.clone(), index: 0 },
                            // Scale the sprite to match the new collider size (approximate scaling factor)
                            transform: Transform::from_translation(sword_local_pos).with_scale(Vec3::new(1.3, 1.3, 1.0)),
              ..default()
            },
            Sword { owner: blob_entity, spin_direction: initial_spin_direction },
            RigidBody::Dynamic,
            MassPropertiesBundle::new_computed(&sword_collider, SWORD_MASS),
            sword_collider,
            Restitution::new(1.5).with_combine_rule(CoefficientCombine::Max),
            ExternalTorque::new(0.0),
            ExternalImpulse::new(Vec2::ZERO),
            AngularDamping(SWORD_ANGULAR_DAMPING),
            LinearDamping(0.0),
                        DynamicTorque { current_torque: SWORD_SPIN_TORQUE },
          )).id();

          parent.spawn(
            RevoluteJoint::new(blob_entity, sword_entity)
              .with_local_anchor_1(Vec2::ZERO)
                            // Use the new offset for the joint anchor
              .with_local_anchor_2(Vec2::new(0.0, sword_hilt_offset_y))
              .with_compliance(0.000001)
          );
        });
      }
    }
  }
}

// (escalate_spin_speed, apply_torque_to_blobs, apply_torque_to_swords remain the same conceptually)
fn escalate_spin_speed(time: Res<Time>, mut query: Query<&mut DynamicTorque>) {
    // Uses the new, much higher SPIN_ESCALATION_RATE
    let escalation = SPIN_ESCALATION_RATE * time.delta_seconds();
    for mut dynamic_torque in query.iter_mut() {
        dynamic_torque.current_torque += escalation;
    }
}

fn apply_torque_to_blobs(mut query: Query<(&mut ExternalTorque, &Blob, &DynamicTorque)>) {
  for (mut torque, blob, dynamic_torque) in query.iter_mut() {
    torque.apply_torque(dynamic_torque.current_torque * blob.spin_direction);
  }
}

fn apply_torque_to_swords(mut query: Query<(&mut ExternalTorque, &Sword, &DynamicTorque)>) {
  for (mut torque, sword, dynamic_torque) in query.iter_mut() {
    torque.apply_torque(dynamic_torque.current_torque * sword.spin_direction);
  }
}


// (handle_collisions remains the same, relying on the PARRY_BOOST_SPEED constant change)
fn handle_collisions(
  mut commands: Commands,
  mut collision_start_events: EventReader<CollisionStarted>,
  mut blob_query: Query<(&mut Blob, &GlobalTransform)>,
  mut sword_query: Query<(&mut Sword, &mut AngularVelocity)>,
  mut sound_events: EventWriter<PlaySoundEvent>,
  time: Res<Time>,
) {
  for CollisionStarted(e1, e2) in collision_start_events.read() {
    let (e1_is_sword, e2_is_sword) = (sword_query.contains(*e1), sword_query.contains(*e2));
    let (e1_is_blob, e2_is_blob) = (blob_query.contains(*e1), blob_query.contains(*e2));

        // ... (Damage logic remains the same)
    if (e1_is_sword && e2_is_blob) || (e2_is_sword && e1_is_blob) {
      let (blob_entity, sword_entity) = if e1_is_blob { (*e1, *e2) } else { (*e2, *e1) };

      if let Ok((sword, _)) = sword_query.get(sword_entity) {
        if sword.owner == blob_entity { continue; }

        if let Ok((mut blob, blob_transform)) = blob_query.get_mut(blob_entity) {
          if time.elapsed_seconds() - blob.last_hit > DAMAGE_COOLDOWN {
            blob.last_hit = time.elapsed_seconds();
            sound_events.send(PlaySoundEvent(SoundEffect::Slash));
            blob.hp = blob.hp.saturating_sub(SWORD_DAMAGE);

            commands.spawn((
              SpriteBundle {
                sprite: Sprite {
                  color: Color::rgba(1.0, 0.5, 0.0, 0.7),
                  custom_size: Some(Vec2::splat(BLOB_SPRITE_SIZE * 1.1)),
                  ..default()
                },
                transform: Transform::from_translation(blob_transform.translation().truncate().extend(Z_LEVEL_EFFECT)),
                ..default()
              },
              EffectTimer(Timer::from_seconds(0.1, TimerMode::Once)),
            ));
           
            if blob.hp == 0 {
              println!(" {} has been eliminated!", blob.name);
              commands.entity(blob_entity).despawn_recursive();
            }
          }
        }
      }
    }
    else if e1_is_blob && e2_is_blob {
      // sound_events.send(PlaySoundEvent(SoundEffect::Thud));
    }
    else if e1_is_sword && e2_is_sword {
      sound_events.send(PlaySoundEvent(SoundEffect::Clash));

      if let Ok((mut sword1, mut ang_vel1)) = sword_query.get_mut(*e1) {
        sword1.spin_direction *= -1.0;
                // Apply the new, much higher PARRY_BOOST_SPEED
                ang_vel1.0 = sword1.spin_direction * PARRY_BOOST_SPEED;
      }
      if let Ok((mut sword2, mut ang_vel2)) = sword_query.get_mut(*e2) {
        sword2.spin_direction *= -1.0;
                ang_vel2.0 = sword2.spin_direction * PARRY_BOOST_SPEED;
      }
    }
  }
}

// MODIFIED: Update the sword radius approximation and add visual spark effects.
fn handle_physical_impacts(
    mut commands: Commands, // Added Commands to spawn effects
  mut collisions: EventReader<Collision>,
  mut physics_query: Query<(&mut ExternalImpulse, &LinearVelocity, &AngularVelocity)>,
  blob_query: Query<&Blob>,
  sword_query: Query<&Sword>,
) {
    // Approximation of the sword's effective radius (Hilt offset + half the capsule length)
    // Based on new geometry: 25 (offset) + 35/2 (approx half length) = 42.5
    let sword_radius_approx = 42.5; // Was 25.0

  for Collision(contact) in collisions.read() {
    let e1 = contact.entity1;
    let e2 = contact.entity2;

    let (e1_is_sword, e2_is_sword) = (sword_query.contains(e1), sword_query.contains(e2));
    let (e1_is_blob, e2_is_blob) = (blob_query.contains(e1), blob_query.contains(e2));

    if contact.manifolds.is_empty() || contact.manifolds[0].contacts.is_empty() { continue; }
   
    let contact_normal1 = contact.manifolds[0].normal1;
        // NEW: Get the actual contact point for spawning effects
        let contact_point = contact.manifolds[0].contacts[0].point1;


    if (e1_is_sword && e2_is_blob) || (e2_is_sword && e1_is_blob) {
            // --- Sword hitting Blob Knockback ---

      let (blob_entity, sword_entity, impulse_direction) = if e1_is_blob {
        (e1, e2, -contact_normal1)
      } else {
        (e2, e1, contact_normal1)
      };
     
      if let Ok(sword) = sword_query.get(sword_entity) {
        if sword.owner == blob_entity { continue; }
      }

            // Calculate the impact magnitude based on the sword's velocity
            if let Ok((_, sword_lin_vel, sword_ang_vel)) = physics_query.get(sword_entity) {
                
                // Combine linear velocity and tangential velocity (AngVel * Radius)
                let tangential_velocity = sword_ang_vel.0.abs() * sword_radius_approx;
                let impact_velocity_magnitude = sword_lin_vel.length() + tangential_velocity;
                
                let knockback_impulse = impact_velocity_magnitude * KNOCKBACK_SCALING_FACTOR;

            if let Ok((mut impulse, _, _)) = physics_query.get_mut(blob_entity) {
              impulse.apply_impulse(impulse_direction * knockback_impulse);
            }
            }
    }
    else if e1_is_sword && e2_is_sword {
             // --- Sword Parrying Sword Recoil ---

            if let Ok([(mut impulse1, lin_vel1, ang_vel1), (mut impulse2, lin_vel2, ang_vel2)]) = physics_query.get_many_mut([e1, e2]) {
                
                // Calculate relative linear velocity and angular contributions
                let relative_linear_velocity = (lin_vel1.0 - lin_vel2.0).length();
                let combined_tangential_velocity = (ang_vel1.0.abs() + ang_vel2.0.abs()) * sword_radius_approx;

                let total_impact_velocity = relative_linear_velocity + combined_tangential_velocity;
                // This will now be much higher due to the increased PARRY_RECOIL_SCALING_FACTOR
                let parry_force = total_impact_velocity * PARRY_RECOIL_SCALING_FACTOR;

                // Apply recoil impulses opposing each other along the contact normal
        impulse1.apply_impulse(contact_normal1 * parry_force);
        impulse2.apply_impulse(-contact_normal1 * parry_force);

                // NEW: Spawn Parry Spark Effect
                commands.spawn((
                    SpriteBundle {
                        sprite: Sprite {
                            // Bright yellow/white spark
                            color: Color::rgba(1.0, 1.0, 0.6, 0.9),
                            // Small, sharp size
                            custom_size: Some(Vec2::new(25.0, 25.0)),
                            ..default()
                        },
                        // Spawn exactly at the contact point
                        transform: Transform::from_translation(contact_point.extend(Z_LEVEL_EFFECT)),
                        ..default()
                    },
                    // Despawn quickly
                    EffectTimer(Timer::from_seconds(0.08, TimerMode::Once)),
                ));
      }
    }
  }
}

// (update_effects, play_sounds, manage_blob_speed, update_hp_text, check_win_condition remain unchanged from the previous iteration)
fn update_effects(mut commands: Commands, time: Res<Time>, mut query: Query<(Entity, &mut EffectTimer)>) {
  for (entity, mut timer) in query.iter_mut() {
    timer.0.tick(time.delta());
    if timer.0.finished() {
      commands.entity(entity).despawn();
    }
  }
}

fn play_sounds(
  mut commands: Commands,
  mut sound_events: EventReader<PlaySoundEvent>,
  sounds: Res<GameSounds>,
) {
  for event in sound_events.read() {
    let (sound_to_play, volume) = match event.0 {
      SoundEffect::Thud => (sounds.blob_thud.clone(), 0.5),
      SoundEffect::Clash => (sounds.sword_clash.clone(), 0.8),
      SoundEffect::Slash => (sounds.sword_slash.clone(), 0.9),
    };

    commands.spawn(AudioBundle {
      source: sound_to_play,
      settings: PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::new(volume)),
    });
  }
}

fn manage_blob_speed(mut query: Query<&mut LinearVelocity, With<Blob>>) {
  for mut velocity in query.iter_mut() {
    let speed = velocity.length();
    if speed > 0.0 && speed < MINIMUM_SPEED {
      velocity.0 = velocity.normalize() * MINIMUM_SPEED;
    }

    if speed > MAXIMUM_SPEED {
      velocity.0 = velocity.normalize() * MAXIMUM_SPEED;
    }
  }
}

fn update_hp_text(
  parent_query: Query<(&Blob, &Children)>,
  mut text_query: Query<&mut Text, With<HpText>>,
) {
  for (blob, children) in parent_query.iter() {
    for &child in children.iter() {
      if let Ok(mut text) = text_query.get_mut(child) {
        text.sections[0].value = blob.hp.to_string();

        let hp_percentage = blob.hp as f32 / BLOB_MAX_HP as f32;
        text.sections[0].style.color = if hp_percentage > 0.6 {
          Color::WHITE
        } else if hp_percentage > 0.3 {
          Color::ORANGE
        } else {
          Color::RED
        };
      }
    }
  }
}

fn check_win_condition(query: Query<&Blob>, _exit: EventWriter<AppExit>) {
  let remaining_blobs = query.iter().count();
  if remaining_blobs <= 1 {
    if let Some(winner) = query.iter().next() {
      println!("\n {} wins! \n", winner.name);
    } else if remaining_blobs == 0 {
      println!("\n It's a draw! No blobs remain.\n");
    }
    // _exit.send(AppExit);
  }
}