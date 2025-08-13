// src/network.rs
use bevy::prelude::*;
use tokio::net::TcpListener;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use tokio::runtime::Handle;
use crate::events::AudienceEvent;
use crate::{MatchIntensity, BlobClass, SpawnBlobRequest};
 

#[derive(Resource)]
pub struct AudienceEventReceiver(pub mpsc::Receiver<AudienceEvent>);

// Function to start the async network listener
pub fn start_network_listener(runtime_handle: &Handle, mut commands: Commands) {
    let (tx, rx) = mpsc::channel::<AudienceEvent>(100);
    commands.insert_resource(AudienceEventReceiver(rx));

    // Spawn the TCP listener task onto the provided runtime handle
    runtime_handle.spawn(async move {
        let listener = match TcpListener::bind("127.0.0.1:7878").await {
            Ok(listener) => listener,
            Err(e) => {
                eprintln!("Failed to bind TCP listener: {}. Audience features disabled.", e);
                return;
            }
        };
        println!("📡 Listening for audience events on 127.0.0.1:7878");

        loop {
            if let Ok((socket, addr)) = listener.accept().await {
                println!("New connection from: {}", addr);
                let tx_clone = tx.clone();
                tokio::spawn(async move {
                    let reader = BufReader::new(socket);
                    let mut lines = reader.lines();

                    // Read data line by line (NDJSON)
                    while let Ok(Some(line)) = lines.next_line().await {
                        match serde_json::from_str::<AudienceEvent>(&line) {
                            Ok(event) => {
                                tx_clone.send(event).await.ok();
                            }
                            Err(e) => eprintln!("Error deserializing event: {}", e),
                        }
                    }
                    println!("Connection closed: {}", addr);
                });
            }
        }
    });
}

// A Bevy system to process received events
pub fn process_audience_events(
    mut receiver: ResMut<AudienceEventReceiver>,
    mut intensity: ResMut<MatchIntensity>,
    spawn_events: EventWriter<SpawnBlobRequest>,
) {
    // Non-blocking read from the channel
    while let Ok(event) = receiver.0.try_recv() {
        match event {
            AudienceEvent::BoostIntensity { amount } => {
                intensity.meter += amount;
                println!("📣 Audience: Boosted intensity by {}", amount);
            }
            AudienceEvent::GrantShield { .. } => {
                // Placeholder for future defensive buff
            }
            AudienceEvent::ArenaEvent { .. } => {
                // Placeholder for future arena hazards
            }
            // In the future, map events like follows/gifts into spawns here, e.g.:
            // AudienceEvent::Follow { user } => spawn_events.send(SpawnBlobRequest { class: BlobClass::Standard, position: Vec2::ZERO, name: Some(user) }),
            _ => println!("📣 Received event: {:?}", event),
        }
    }
}

// Public API for spawning a blob of a given class at a position
#[allow(clippy::too_many_arguments)]
pub fn spawn_blob_with_class(mut event_writer: EventWriter<SpawnBlobRequest>, class: BlobClass, position: Vec2, name: Option<String>) {
    event_writer.send(SpawnBlobRequest { class, position, name });
}