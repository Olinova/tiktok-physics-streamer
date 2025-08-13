// src/events.rs
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(tag = "event_type")]
pub enum AudienceEvent {
    GrantShield {
        target_blob_id: u32,
    },
    ArenaEvent {
        hazard_type: String,
    },
    BoostIntensity {
        amount: f32,
    }
}