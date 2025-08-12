// src/components.rs

use bevy::prelude::*;

// --- Game Constants ---
pub const BLOB_COUNT: usize = 10;
pub const BLOB_SPEED: f32 = 300.0; // Increased further from 250.0
pub const BLOB_MAX_HP: u32 = 15;
pub const ARENA_INITIAL_WIDTH: f32 = 700.0;
pub const ARENA_INITIAL_HEIGHT: f32 = 960.0;
pub const BLOB_SPRITE_SIZE: f32 = 40.0;
pub const SWORD_DAMAGE: u32 = 5;

// --- Rendering Order Constants ---
pub const Z_LEVEL_BLOB: f32 = 1.0;
pub const Z_LEVEL_SWORD: f32 = 1.1;
pub const Z_LEVEL_HP_TEXT: f32 = 4.0;
pub const Z_LEVEL_HAZARD: f32 = 0.5;
pub const Z_LEVEL_EFFECT: f32 = 5.0;

// --- Physics & Feel Constants ---
// Damping (Friction)
pub const LINEAR_DAMPING: f32 = 0.05; // Was 0.1. Even less friction.
pub const BLOB_ANGULAR_DAMPING: f32 = 0.0;
pub const SWORD_ANGULAR_DAMPING: f32 = 0.0;

// Masses
pub const BLOB_MASS: f32 = 10.0;
pub const SWORD_MASS: f32 = 5.0; // Increased from 4.0. Heavier swords = more inertia.

// Forces & Impulses
// EXTREME Torque increases for intense spinning.
pub const SWORD_SPIN_TORQUE: f32 = 50000.0; // Was 10000.0
pub const BLOB_SPIN_TORQUE: f32 = 5000.0;   // Was 800.0

// Knockback and Parry scaling
pub const KNOCKBACK_SCALING_FACTOR: f32 = 1.2; // Increased slightly from 1.1
pub const PARRY_RECOIL_SCALING_FACTOR: f32 = 1.5; // Increased significantly from 0.8 for explosive parries.

// The speed swords are instantly set to upon parrying (Radians/sec)
pub const PARRY_BOOST_SPEED: f32 = 60.0; // Doubled from 30.0. Instant high speed.

// Timing & Speed
pub const DAMAGE_COOLDOWN: f32 = 0.25;
pub const MINIMUM_SPEED: f32 = 150.0; // Was 100.0
pub const MAXIMUM_SPEED: f32 = 3000.0; // Was 2000.0

// Escalation
// Torque added per second to all spinning entities.
pub const SPIN_ESCALATION_RATE: f32 = 2000.0; // Increased 10x from 200.0. Aggressive ramp-up.

// --- Core Components ---
#[derive(Component)]
pub struct Blob {
  pub name: String,
  pub hp: u32,
  pub last_hit: f32,
  pub spin_direction: f32,
}

#[derive(Component)]
pub struct HpText;

#[derive(Component)]
pub struct Sword {
  pub owner: Entity,
  pub spin_direction: f32,
}

#[derive(Component)]
pub struct DynamicTorque {
    pub current_torque: f32,
}

#[derive(Component)]
pub struct Spinner;

#[derive(Component)]
pub struct EffectTimer(pub Timer);

// --- Resources ---
// (Resources and Events remain unchanged)
#[derive(Resource)]
pub struct GameSounds {
  pub blob_thud: Handle<AudioSource>,
  pub sword_clash: Handle<AudioSource>,
  pub sword_slash: Handle<AudioSource>,
}

#[derive(Resource)]
pub struct GameAssets {
  pub font: Handle<Font>,
  pub blob_image: Handle<Image>,
  pub blob_layout: Handle<TextureAtlasLayout>,
  pub sword_image: Handle<Image>,
  pub sword_layout: Handle<TextureAtlasLayout>,
}

// --- Events ---
#[derive(Debug)]
pub enum SoundEffect { Thud, Clash, Slash }

#[derive(Event)]
pub struct PlaySoundEvent(pub SoundEffect);

#[derive(Event)]
pub struct SpawnRequestEvent {
  pub spawn_type: SpawnType,
}

pub enum SpawnType {
  StandardBlob {
    name: Option<String>,
    position: Option<Vec2>,
  },
}