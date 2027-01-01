use crate::error::{AppError, display_error};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

const CONFIG_FILE_NAME: &str = "config.json";

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub repository_path: Option<PathBuf>,
    pub git_executable: Option<PathBuf>,
    #[serde(default)]
    pub custom_skill_targets: Vec<crate::targets::CustomSkillTarget>,
    #[serde(default)]
    pub global_agents: Vec<crate::unified::Agent>,
    #[serde(default)]
    pub projects: Vec<crate::unified::ProjectBinding>,
    #[serde(default)]
    pub managed: Vec<crate::unified::ManagedEntry>,
}

pub fn load(app: &AppHandle) -> Result<AppConfig, AppError> {
    let path = config_path(app)?;
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(AppConfig::default());
        }
        Err(error) => {
            return Err(AppError::ConfigRead {
                detail: display_error(error),
            });
        }
    };

    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Result<AppConfig, AppError> {
    let config: AppConfig =
        serde_json::from_slice(bytes).map_err(|error| AppError::ConfigInvalid {
            detail: display_error(error),
        })?;
    crate::targets::validate_custom_targets(&config.custom_skill_targets)?;
    crate::unified::validate_config(&config)?;
    Ok(config)
}

pub fn save(app: &AppHandle, config: &AppConfig) -> Result<(), AppError> {
    crate::targets::validate_custom_targets(&config.custom_skill_targets)?;
    crate::unified::validate_config(config)?;
    let directory = app
        .path()
        .app_config_dir()
        .map_err(|error| AppError::ConfigDirectory {
            detail: display_error(error),
        })?;

    fs::create_dir_all(&directory).map_err(|error| AppError::ConfigWrite {
        detail: display_error(error),
    })?;

    let bytes = serde_json::to_vec_pretty(config).map_err(|error| AppError::ConfigWrite {
        detail: display_error(error),
    })?;

    save_to(&directory.join(CONFIG_FILE_NAME), &bytes)
}

pub fn reset(app: &AppHandle) -> Result<Option<PathBuf>, AppError> {
    reset_file(&config_path(app)?)
}

fn reset_file(path: &Path) -> Result<Option<PathBuf>, AppError> {
    let failure = |error| AppError::ConfigReset {
        detail: display_error(error),
    };
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failure(error)),
    };
    let backup = if parse(&bytes).is_err() {
        let mut backup = tempfile::Builder::new()
            .prefix("config-recovery-")
            .suffix(".json")
            .tempfile_in(path.parent().unwrap_or_else(|| Path::new(".")))
            .map_err(failure)?;
        backup.write_all(&bytes).map_err(failure)?;
        backup.as_file().sync_all().map_err(failure)?;
        Some(backup.keep().map_err(|error| failure(error.error))?.1)
    } else {
        None
    };
    fs::remove_file(path).map_err(failure)?;
    Ok(backup)
}

fn config_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join(CONFIG_FILE_NAME))
        .map_err(|error| AppError::ConfigDirectory {
            detail: display_error(error),
        })
}

fn save_to(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let write_error = |error| AppError::ConfigWrite {
        detail: display_error(error),
    };
    let mut temporary =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(|| AppError::ConfigWrite {
            detail: "Configuration path has no parent.".into(),
        })?)
        .map_err(write_error)?;
    temporary.write_all(bytes).map_err(write_error)?;
    temporary.as_file().sync_all().map_err(write_error)?;
    temporary
        .persist(path)
        .map_err(|error| write_error(error.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_configuration_loads_without_custom_directories_and_invalid_entries_are_backed_up() {
        let old = parse(br#"{"repositoryPath": "/library", "gitExecutable": null}"#).unwrap();
        assert!(old.custom_skill_targets.is_empty());
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        let invalid =
            br#"{"customSkillTargets":[{"id":"agents","label":"Duplicate","root":"relative"}]}"#;
        assert!(parse(invalid).is_err());
        fs::write(&path, invalid).unwrap();
        assert_eq!(
            fs::read(reset_file(&path).unwrap().unwrap()).unwrap(),
            invalid
        );
    }

    #[test]
    fn reset_backs_up_invalid_configuration_without_losing_recovery_information() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.json");
        let damaged = br#"{"repositoryPath":"/previous/library",BROKEN"#;
        fs::write(&path, damaged).unwrap();
        let backup = reset_file(&path).unwrap().unwrap();
        assert_eq!(fs::read(backup).unwrap(), damaged);
        assert!(!path.exists());
        assert!(reset_file(&path).unwrap().is_none());
    }

    #[test]
    fn atomically_replaces_existing_configuration() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.json");
        save_to(&path, br#"{"repositoryPath":"old"}"#).unwrap();
        save_to(&path, br#"{"repositoryPath":"new"}"#).unwrap();
        let config: AppConfig = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(config.repository_path, Some(PathBuf::from("new")));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
