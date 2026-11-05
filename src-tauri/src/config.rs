//! User settings persisted as JSON in `app_config_dir()/settings.json`.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::timer::DEFAULT_MINUTES;

const FILE_NAME: &str = "settings.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub vault_path: Option<PathBuf>,
    pub last_minutes: u32,
    pub keep_on_top: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            vault_path: None,
            last_minutes: DEFAULT_MINUTES,
            keep_on_top: false,
        }
    }
}

pub type SharedConfig = Mutex<Config>;

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join(FILE_NAME))
}

/// Missing or unreadable settings fall back to defaults.
pub fn load(app: &AppHandle) -> Config {
    path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, config: &Config) -> Result<(), String> {
    let path = path(app).ok_or("no app config dir")?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    // Write then rename so a crash mid-write can't leave a truncated file.
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

fn lock(state: &SharedConfig) -> MutexGuard<'_, Config> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn get(app: &AppHandle) -> Config {
    lock(&app.state::<SharedConfig>()).clone()
}

/// Mutates the managed config and persists it. Save failures are logged, not
/// fatal: the in-memory value still applies for this run.
pub fn update(app: &AppHandle, f: impl FnOnce(&mut Config)) {
    let state = app.state::<SharedConfig>();
    let mut config = lock(&state);
    f(&mut config);
    if let Err(e) = save(app, &config) {
        eprintln!("saving settings failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_fills_defaults() {
        let c: Config = serde_json::from_str(r#"{ "keepOnTop": true }"#).unwrap();
        assert_eq!(
            c,
            Config {
                vault_path: None,
                last_minutes: 25,
                keep_on_top: true
            }
        );
    }

    #[test]
    fn round_trips_camel_case() {
        let c = Config {
            vault_path: Some(PathBuf::from("/v")),
            last_minutes: 50,
            keep_on_top: false,
        };
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "vaultPath": "/v", "lastMinutes": 50, "keepOnTop": false })
        );
        assert_eq!(serde_json::from_value::<Config>(json).unwrap(), c);
    }
}
