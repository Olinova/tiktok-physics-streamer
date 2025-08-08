use bevy::prelude::*;

// --- Game Constants ---
pub const BLOB_COUNT: usize = 12;
pub const BLOB_SPEED: f32 = 150.0;
pub const BLOB_MAX_HP: u32 = 20;
pub const ARENA_INITIAL_WIDTH: f32 = 540.0;
pub const ARENA_INITIAL_HEIGHT: f32 = 960.0;
pub const BLOB_SPRITE_SIZE: f32 = 40.0;
pub const SWORD_DAMAGE: u32 = 5;

// --- Rendering Order Constants ---
pub const Z_LEVEL_BLOB: f32 = 1.0;
pub const Z_LEVEL_SWORD: f32 = 1.1;
pub const Z_LEVEL_HP_TEXT: f32 = 4.0;

// --- Physics & Feel Constants ---
pub const FRICTION: f32 = 0.2;
pub const MINIMUM_SPEED: f32 = 100.0;
pub const DAMAGE_COOLDOWN: f32 = 0.5;
pub const SWORD_SPIN_TORQUE: f32 = 40_000.0;

// --- Core Components ---
#[derive(Component)]
pub struct Blob { pub name: String, pub hp: u32, pub last_hit: f32, }
#[derive(Component)]
pub struct HpText;
#[derive(Component)]
pub struct Sword { pub owner: Entity }

// --- Resources ---
#[derive(Resource)]
pub struct GameSounds { pub blob_thud: Handle<AudioSource>, pub sword_clash: Handle<AudioSource>, pub sword_slash: Handle<AudioSource> }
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