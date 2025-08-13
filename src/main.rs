use bevy::prelude::*;
use bevy_rapier2d::prelude::*;

mod physics;
mod simulation;
mod network;
mod events;
mod effects;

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

// --- Components (Entity Data) ---

// Marker for the main physical body of the blob
#[derive(Component)]
pub struct BlobBody;

#[derive(Component)]
pub struct Blob {
    pub id: u32,
    pub weight: f32, // W
    pub accumulated_damage: f32, // P
    pub color: Color,
}

// Marker for the sword sensor
#[derive(Component)]
pub struct SwordSensor;

// The sword rotator component
#[derive(Component)]
pub struct Sword {
    pub base_knockback: f32, // B
    pub knockback_scaling: f32, // S
    pub spin_speed: f32, // Radians per second
    pub is_super_charged: bool,
}

#[derive(Component)]
pub struct BlobAI {
    pub aggression: f32,
}

// Marker for the camera (used for screenshake)
#[derive(Component)]
pub struct ArenaCamera;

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
                resolution: (ARENA_WIDTH + 100.0, ARENA_HEIGHT + 100.0).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::pixels_per_meter(100.0))
        // Optional: Uncomment to see physics colliders
        // .add_plugins(bevy_rapier2d::render::RapierDebugRenderPlugin::default())

        // Initialize Resources
        .init_resource::<MatchIntensity>()
        .init_resource::<HitStop>()
        .init_resource::<effects::Screenshake>()

        // Startup Systems
        .add_systems(Startup, (
            setup_camera,
            simulation::spawn_arena,
            simulation::spawn_blobs,
            move |commands: Commands| {
                network::start_network_listener(&runtime_handle, commands);
            }
        ))

        // Core Update Systems (Run every frame, even during Hit Stop)
        .add_systems(Update, (
            network::process_audience_events,
            simulation::update_intensity_system,
            simulation::update_sword_visuals,
            effects::apply_screenshake,
        ))

        // Physics Systems (FixedUpdate for stable simulation)
        .add_systems(FixedUpdate, (
            physics::manage_hit_stop,
            // These systems only run if the physics pipeline is active
            (
                simulation::rotate_swords,
                simulation::blob_ai_system,
                physics::collision_detection_system,
            ).chain().run_if(physics_pipeline_active)
        ))
        .run();
}

fn setup_camera(mut commands: Commands, mut rapier_config: ResMut<RapierConfiguration>) {
    commands.spawn(Camera2dBundle::default()).insert(ArenaCamera);
    rapier_config.gravity = Vec2::ZERO;
}

// Helper run condition
fn physics_pipeline_active(rapier_config: Res<RapierConfiguration>) -> bool {
    rapier_config.physics_pipeline_active
}