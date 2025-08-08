use bevy::prelude::*;
use bevy_xpbd_2d::prelude::*;

mod components;
mod systems;

use components::{ARENA_INITIAL_HEIGHT, ARENA_INITIAL_WIDTH};
use systems::GamePlugin;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Blob Arena".into(),
                resolution: (ARENA_INITIAL_WIDTH, ARENA_INITIAL_HEIGHT).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(PhysicsPlugins::default())
        .add_plugins(GamePlugin)
        .run();
}