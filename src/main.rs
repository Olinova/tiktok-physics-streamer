use bevy::prelude::*;
use bevy_rapier2d::prelude::*;

mod physics;
mod simulation;
mod network;
mod events;
mod effects;
mod match_manager; // Import the new module

// --- Constants ---
const ARENA_WIDTH: f32 = 800.0;
const ARENA_HEIGHT: f32 = 800.0;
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
    fn default() -> Self {
        MatchIntensity { multiplier: 1.0, meter: 0.0 }
    }
}

#[derive(Resource, Default)]
pub struct HitStop {
    pub frames_remaining: u32,
}

// NEW: Resource to track the state of the match
#[derive(Resource, Default)]
pub struct MatchState {
    pub living_blobs: u32,
    pub is_sudden_death: bool,
}

// --- Events ---

// NEW: Event triggered when a blob is knocked out
#[derive(Event)]
pub struct KnockOutEvent {
    pub victim: Entity,
    pub attacker: Option<Entity>,
}

// --- Components (Entity Data) ---

#[derive(Component)]
pub struct BlobBody;

#[derive(Component)]
pub struct Blob {
    pub id: u32,
    pub weight: f32, // W
    pub accumulated_damage: f32, // P
    pub color: Color,
}

// NEW: Tracks scores
#[derive(Component)]
pub struct Score {
    pub kos: u32,
}

// NEW: Tracks the last entity that dealt damage/knockback
#[derive(Component)]
pub struct LastHitBy {
    pub attacker: Entity,
    pub timer: f32, // Time elapsed since the hit
}

#[derive(Component)]
pub struct SwordSensor;

#[derive(Component)]
pub struct Sword {
    pub base_knockback: f32, // B
    pub knockback_scaling: f32, // S
    pub spin_speed: f32,
    pub is_super_charged: bool,
}

#[derive(Component)]
pub struct BlobAI {
    pub aggression: f32,
}

#[derive(Component)]
pub struct ArenaCamera;

// NEW: Marker for the area outside the arena
#[derive(Component)]
pub struct KillZone;

// NEW: Marker for the UI text showing accumulated damage
#[derive(Component)]
pub struct DamageText;


// --- Application Entry Point ---

fn main() {
    // 1. Initialize Tokio Runtime
    let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
    let runtime_handle = runtime.handle().clone();

    // 2. Initialize Bevy App
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Project Blob Arena".into(),
                // Increased window size to accommodate KOs
                resolution: (ARENA_WIDTH + 200.0, ARENA_HEIGHT + 200.0).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::pixels_per_meter(100.0))
        // Basic physics configuration
        .insert_resource(RapierConfiguration {
            physics_pipeline_active: true,
            gravity: Vec2::ZERO,
            timestep_mode: TimestepMode::Fixed { dt: 1.0 / 60.0, substeps: 1 },
            force_update_from_transform_changes: false,
            query_pipeline_active: true,
            scaled_shape_subdivision: 1,
        })

        // Initialize Resources
        .init_resource::<MatchIntensity>()
        .init_resource::<HitStop>()
        .init_resource::<effects::Screenshake>()
        .init_resource::<MatchState>()

        // Register Events
        .add_event::<KnockOutEvent>()

        // Startup Systems
        .add_systems(Startup, (
            setup_camera,
            simulation::spawn_arena,
            simulation::spawn_blobs,
            move |commands: Commands| {
                network::start_network_listener(&runtime_handle, commands);
            }
        ).chain())

        // Core Update Systems (Run every frame)
        .add_systems(Update, (
            network::process_audience_events,
            simulation::update_intensity_system,
            simulation::update_sword_visuals,
            simulation::update_damage_text, // NEW: Visualize damage
            effects::apply_screenshake,
            match_manager::match_flow_system, // Manage Sudden Death
        ))

        // Physics Systems (FixedUpdate)
        .add_systems(FixedUpdate, (
            physics::manage_hit_stop,
            
            // Systems that run only if the physics pipeline is active
            (
                simulation::rotate_swords,
                simulation::blob_ai_system,
                physics::collision_detection_system,
                match_manager::update_last_hit_timer, // NEW: Manage LastHitBy expiry
            ).chain().run_if(physics_pipeline_active),

            // Elimination systems run after physics, regardless of Hit Stop
            (
                match_manager::kill_zone_system,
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