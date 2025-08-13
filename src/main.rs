use bevy::prelude::*;
use bevy::audio::AudioSource;
use bevy_rapier2d::prelude::*;

mod physics;
mod simulation;
mod network;
mod events;
mod effects;
mod match_manager;

// --- Constants ---
// Mobile portrait resolution for TikTok Live
const ARENA_WIDTH: f32 = 720.0;
const ARENA_HEIGHT: f32 = 1280.0;
const BLOB_RADIUS: f32 = 25.0;
const SWORD_LENGTH: f32 = 60.0;
const SWORD_WIDTH: f32 = 10.0;

// --- Resources (Global State) ---
#[derive(Resource)]
pub struct MatchIntensity {
    pub multiplier: f32,
    pub meter: f32,
}
impl Default for MatchIntensity {
    fn default() -> Self { MatchIntensity { multiplier: 1.0, meter: 0.0 } }
}
#[derive(Resource, Default)]
pub struct HitStop { pub frames_remaining: u32, }
#[derive(Resource, Default)]
pub struct MatchState { pub living_blobs: u32, pub is_sudden_death: bool, }

#[derive(Resource)]
pub struct ClassSpawnConfig {
    pub standard: u32,
    pub bruiser: u32,
    pub skirmisher: u32,
}
impl Default for ClassSpawnConfig {
    fn default() -> Self { Self { standard: 6, bruiser: 2, skirmisher: 2 } }
}

#[derive(Resource)]
pub struct AutoSpawnConfig {
    pub min_count: u32,
    pub target_count: u32,
    pub interval_seconds: f32,
    pub skirmisher_prob: f32,
    pub bruiser_prob: f32,
}
impl Default for AutoSpawnConfig {
    fn default() -> Self {
        Self { min_count: 5, target_count: 10, interval_seconds: 2.5, skirmisher_prob: 0.2, bruiser_prob: 0.2 }
    }
}

#[derive(Resource, Default)]
pub struct AutoSpawnState { pub accumulator: f32 }

// --- Events ---
#[derive(Event)]
pub struct KnockOutEvent {
    pub victim: Entity,
    pub attacker: Option<Entity>,
}

#[derive(Event)]
pub struct SpawnParticlesEvent {
    pub position: Vec2,
    pub color: Color,
    pub amount: u32,
    pub intensity: f32,
    pub direction: Vec2,
}

#[derive(Event)]
pub struct SpawnBlobRequest {
    pub class: BlobClass,
    pub position: Vec2,
    pub name: Option<String>,
}

// --- Components (Entity Data) ---
#[derive(Component)]
pub struct BlobBody;

#[derive(Component)]
pub struct BlobVisuals;

#[derive(Component)]
pub struct Blob {
    pub id: u32,
    pub weight: f32,
    pub accumulated_damage: f32,
    pub color: Color,
}

#[derive(Component)]
pub struct Score { pub kos: u32, }

// Prevents rapid multi-hits
#[derive(Component)]
pub struct HitCooldown { pub timer: f32 }

// Avoid repeated parry triggers between the same swords
#[derive(Component)]
pub struct ParryCooldown { pub timer: f32 }

#[derive(Component)]
pub struct LastHitBy {
    pub attacker: Entity,
    pub timer: f32,
}

#[derive(Component)]
pub struct SwordSensor;

#[derive(Component)]
pub struct Sword {
    pub base_knockback: f32,
    pub knockback_scaling: f32,
    pub spin_speed: f32,
    pub is_super_charged: bool,
    pub speed_multiplier: f32,
}

// Restored AI State Machine
#[derive(Component)]
pub struct BlobAI {
    pub aggression: f32,
    pub state: AIState,
    pub timer: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AIState {
    Charging,
    Strafing,
}

#[derive(Component)]
pub struct ArenaCamera;
#[derive(Component)]
pub struct KillZone;
#[derive(Component)]
pub struct ArenaWall;
#[derive(Component)]
pub struct DamageText;

#[derive(Component)]
pub struct Particle {
    pub lifetime: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub enum BlobClass {
    Standard,
    Bruiser,
    Skirmisher,
}

// --- Audio Assets ---
#[derive(Resource)]
pub struct SoundAssets {
    pub slime_impacts: Vec<Handle<AudioSource>>, // slimeimpact1-12.wav
    pub parry: Handle<AudioSource>,              // parry.wav
}

fn load_sound_assets(mut commands: Commands, asset_server: Res<AssetServer>) {
    let mut slime_impacts = Vec::new();
    for i in 1..=9 {
        let path = format!("sounds/impact/slimeimpact{}.wav", i);
        slime_impacts.push(asset_server.load(path));
    }
    let parry = asset_server.load("sounds/impact/parry.wav");
    commands.insert_resource(SoundAssets { slime_impacts, parry });
}


// --- Application Entry Point ---

fn main() {
    // 1. Initialize Tokio Runtime
    let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
    let runtime_handle = runtime.handle().clone();

    // 2. Initialize Bevy App
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Project Blob Arena - High Octane Chaos".into(),
                resolution: (ARENA_WIDTH, ARENA_HEIGHT).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::pixels_per_meter(100.0))
        // Ensure Rapier respects Transform changes (for spinning swords, etc.)
        .insert_resource(RapierConfiguration {
            gravity: Vec2::ZERO,
            physics_pipeline_active: true,
            query_pipeline_active: true,
            timestep_mode: TimestepMode::Fixed { dt: 1.0 / 60.0, substeps: 1 },
            force_update_from_transform_changes: true,
            scaled_shape_subdivision: 1,
        })

        // Initialize Resources & Events
        .init_resource::<MatchIntensity>()
        .init_resource::<HitStop>()
        .init_resource::<effects::Screenshake>()
        .init_resource::<MatchState>()
        .init_resource::<ClassSpawnConfig>()
        .init_resource::<AutoSpawnConfig>()
        .init_resource::<AutoSpawnState>()
        .add_event::<KnockOutEvent>()
        .add_event::<SpawnParticlesEvent>()
        .add_event::<SpawnBlobRequest>()

        // Startup Systems
        .add_systems(Startup, (
            load_sound_assets,
            setup_camera,
            simulation::spawn_arena,
            simulation::spawn_blobs,
            move |commands: Commands| {
                network::start_network_listener(&runtime_handle, commands);
            }
        ).chain())

        // Core Update Systems
        .add_systems(Update, (
            network::process_audience_events,
            simulation::update_intensity_system,
            simulation::update_sword_visuals,
            simulation::update_damage_text,
            simulation::handle_spawn_requests,
            simulation::auto_spawn_system,
            effects::apply_screenshake,
            effects::apply_squash_and_stretch,
            effects::handle_particle_spawns,
            effects::update_particles,
            match_manager::match_flow_system,
        ))

        // Physics Systems (FixedUpdate)
        .add_systems(FixedUpdate, (
            physics::manage_hit_stop,
            
            (
                simulation::conduct_sword_spins,
                simulation::rotate_swords,
                simulation::blob_ai_state_machine,
                simulation::blob_ai_movement,
                simulation::update_blob_collision_groups,
                physics::collision_detection_system,
                match_manager::update_last_hit_timer,
                match_manager::update_hit_cooldowns,
                match_manager::update_parry_cooldowns,
            ).run_if(physics_pipeline_active),

            (
                match_manager::kill_zone_system,
                match_manager::out_of_bounds_ko_system,
                match_manager::handle_ko_events,
            ).chain()
        ).chain())
        .run();
}

fn setup_camera(mut commands: Commands, mut rapier_config: ResMut<RapierConfiguration>) {
    commands.spawn(Camera2dBundle::default()).insert(ArenaCamera);
    rapier_config.gravity = Vec2::ZERO;
}

fn physics_pipeline_active(rapier_config: Res<RapierConfiguration>) -> bool {
    rapier_config.physics_pipeline_active
}