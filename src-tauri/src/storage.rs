use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::RwLock;

use crate::config::write_json_atomic;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PersistedState {
    pub version: u32,
    pub updated_at: String,
    pub playlists: Value,
    pub stats: Value,
    pub search_history: Value,
    pub favorites: Value,
    pub offline_meta: Value,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            version: 1,
            updated_at: String::new(),
            playlists: json!([]),
            stats: json!({}),
            search_history: json!([]),
            favorites: json!([]),
            offline_meta: json!({}),
        }
    }
}

pub struct StateStore {
    path: PathBuf,
    state: RwLock<PersistedState>,
}

impl StateStore {
    pub fn open(path: PathBuf) -> Self {
        let initial = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<PersistedState>(&raw) {
                Ok(parsed) => parsed,
                Err(err) => {
                    tracing::warn!(
                        path = %path.display(),
                        error = %err,
                        "Invalid persisted state file; starting fresh"
                    );
                    PersistedState::default()
                }
            },
            Err(_) => PersistedState::default(),
        };

        Self {
            path,
            state: RwLock::new(initial),
        }
    }

    pub async fn get(&self) -> PersistedState {
        self.state.read().await.clone()
    }

    pub async fn replace(&self, mut next: PersistedState) -> Result<PersistedState> {
        if next.version == 0 {
            next.version = 1;
        }
        next.updated_at = Utc::now().to_rfc3339();

        let mut guard = self.state.write().await;
        let path = self.path.clone();
        let to_write = next.clone();
        tokio::task::spawn_blocking(move || write_json_atomic(&path, &to_write))
            .await
            .map_err(|err| anyhow::anyhow!("State persistence task panicked: {err}"))??;

        *guard = next.clone();
        Ok(next)
    }
}
