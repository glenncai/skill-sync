use super::agent_commands::{CommandsView, commands_view};
use super::repository::{
    RepositoryLink, ensure_repository_switch_is_safe, inspect_repository_links,
};
use crate::config;
use crate::error::{AppError, CommandError, display_error};
use crate::git::{GitRepository, executable};
use crate::links::{inspect_directory_link, model::LinkState};
use crate::skills::{scan_skills, validate_skill};
use crate::targets::{SkillTarget, command_destinations, skill_targets};
use serde::Serialize;
use std::fs;
use std::path::Path;
use tauri::AppHandle;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitView {
    pub executable: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryView {
    pub path: String,
    pub remote_display: String,
    pub push_destinations: Vec<String>,
    pub branch: Option<String>,
    pub dirty: bool,
    pub changed_file_count: usize,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatusKind {
    NotLinked,
    Linked,
    Broken,
    Conflict,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkStatusView {
    pub target: String,
    pub kind: LinkStatusKind,
    pub destination: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillView {
    pub name: String,
    pub source_path: String,
    pub links: Vec<LinkStatusView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validation_error: Option<CommandError>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub unified: crate::unified::UnifiedView,
    pub git: GitView,
    pub targets: Vec<SkillTarget>,
    pub repository: Option<RepositoryView>,
    pub skills: Vec<SkillView>,
    pub orphan_links: Vec<RepositoryLink>,
    pub command_groups: Vec<CommandsView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration_error: Option<CommandError>,
}

fn get_app_snapshot_blocking(app: AppHandle) -> Result<AppSnapshot, CommandError> {
    build_snapshot(&app).map_err(Into::into)
}

fn reset_app_configuration_blocking(app: AppHandle) -> Result<AppSnapshot, CommandError> {
    match config::load(&app) {
        Ok(stored) => ensure_repository_switch_is_safe(&app, &stored, None)?,
        Err(AppError::ConfigInvalid { .. }) => {} // reset preserves the unreadable JSON first
        Err(error) => return Err(error.into()),
    }
    let backup = config::reset(&app)?;
    let mut snapshot = build_snapshot(&app)?;
    if let Some(backup) = backup {
        snapshot.configuration_error = Some(CommandError {
            code: "config_recovery_backup".into(),
            message: "Settings were reset; the previous configuration was preserved for recovery."
                .into(),
            detail: Some(format!(
                "Backup: {}. Existing links remain in place. Recover the previous repository path or inspect and remove its links manually before configuring another library.",
                backup.display()
            )),
        });
    }
    Ok(snapshot)
}

pub(crate) fn build_snapshot(app: &AppHandle) -> Result<AppSnapshot, AppError> {
    let stored_config = config::load(app)?;
    let all_targets = skill_targets(app, &stored_config)?;
    let command_groups = if let Some(root) = stored_config.repository_path.as_deref() {
        command_destinations(app)?
            .into_iter()
            .map(|(agent, destination)| commands_view(agent, root, &destination))
            .collect()
    } else {
        Vec::new()
    };
    let (all_links, inspection_error) = if let Some(root) = stored_config.repository_path.as_deref()
    {
        inspect_repository_links(root, &all_targets)
    } else {
        (Vec::new(), None)
    };
    let targets = all_targets
        .into_iter()
        .filter(|target| target.can_link || all_links.iter().any(|link| link.target == target.id))
        .collect::<Vec<_>>();
    let mut warning = inspection_error.map(|error| error.command_error());
    let empty_snapshot = |git, configuration_error, command_groups| AppSnapshot {
        unified: crate::unified::view(&stored_config),
        git,
        targets: targets.clone(),
        repository: None,
        skills: Vec::new(),
        orphan_links: all_links.clone(),
        command_groups,
        configuration_error,
    };
    let git = executable::detect(stored_config.git_executable.as_deref());
    let git_view = git_view(git.as_ref());

    let Some(configured_path) = stored_config.repository_path.as_ref() else {
        return Ok(empty_snapshot(git_view, None, command_groups));
    };

    if let Err(error) = repository_path_is_available(configured_path) {
        return Ok(empty_snapshot(
            git_view,
            Some(error.command_error()),
            command_groups,
        ));
    }

    let Some(git) = git else {
        return Ok(empty_snapshot(
            git_view,
            Some(AppError::GitNotFound.command_error()),
            command_groups,
        ));
    };

    let repository = match GitRepository::open(git, configured_path) {
        Ok(repository) => repository,
        Err(error) => {
            return Ok(empty_snapshot(
                git_view,
                Some(error.command_error()),
                command_groups,
            ));
        }
    };

    let status = match repository.status() {
        Ok(status) => status,
        Err(error) => {
            return Ok(empty_snapshot(
                git_view,
                Some(error.command_error()),
                command_groups,
            ));
        }
    };

    let skills = match scan_skills(&repository.root) {
        Ok(skills) => skills,
        Err(error) => {
            warning.get_or_insert_with(|| error.command_error());
            Vec::new()
        }
    };
    let orphan_links = all_links
        .iter()
        .filter(|link| {
            !skills
                .iter()
                .any(|skill| skill.source_path == link.source_path)
        })
        .cloned()
        .collect();

    let mut skill_views = Vec::with_capacity(skills.len());
    for skill in skills {
        let validation_error = validate_skill(&skill)
            .err()
            .map(|error| error.command_error());
        let mut links = Vec::with_capacity(targets.len());
        for target in &targets {
            let destination = target.root.join(&skill.name);
            let state =
                inspect_directory_link(&skill.source_path, &destination).unwrap_or_else(|error| {
                    warning.get_or_insert_with(|| error.command_error());
                    LinkState::Conflict {
                        reason: "The destination could not be inspected safely.".into(),
                    }
                });
            links.push(link_status(&target.id, destination, state));
        }
        skill_views.push(SkillView {
            name: skill.name,
            source_path: display_path(&skill.source_path),
            links,
            validation_error,
        });
    }

    Ok(AppSnapshot {
        unified: crate::unified::view(&stored_config),
        git: git_view,
        targets,
        repository: Some(RepositoryView {
            path: display_path(&repository.root),
            remote_display: status.remote_display,
            push_destinations: status.push_destinations,
            branch: status.branch,
            dirty: status.dirty,
            changed_file_count: status.changed_file_count,
            ahead: status.ahead,
            behind: status.behind,
        }),
        skills: skill_views,
        orphan_links,
        command_groups,
        configuration_error: warning,
    })
}

fn repository_path_is_available(path: &Path) -> Result<(), AppError> {
    let metadata = fs::metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::RepositoryNotFound {
                path: display_path(path),
            }
        } else {
            AppError::RepositoryInvalid {
                detail: display_error(error),
            }
        }
    })?;
    if !metadata.is_dir() {
        return Err(AppError::RepositoryInvalid {
            detail: format!("{} is not a directory", display_path(path)),
        });
    }
    Ok(())
}

fn git_view(git: Option<&executable::GitExecutable>) -> GitView {
    GitView {
        executable: git.map(|git| display_path(&git.path)),
        version: git.map(|git| git.version.clone()),
    }
}

pub(crate) fn link_status(
    target: &str,
    destination: std::path::PathBuf,
    state: LinkState,
) -> LinkStatusView {
    let destination_string = display_path(&destination);
    let (kind, detail) = match state {
        LinkState::NotLinked => (LinkStatusKind::NotLinked, None),
        LinkState::Linked { kind } => (LinkStatusKind::Linked, Some(kind.as_str().to_string())),
        LinkState::Broken { current_target, .. } => (
            LinkStatusKind::Broken,
            current_target.map(|path| format!("Target: {}", display_path(&path))),
        ),
        LinkState::Conflict { reason } => (LinkStatusKind::Conflict, Some(reason)),
    };

    LinkStatusView {
        target: target.into(),
        kind,
        destination: destination_string,
        detail,
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[tauri::command]
pub async fn get_app_snapshot(app: AppHandle) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || get_app_snapshot_blocking(app)).await
}

#[tauri::command]
pub async fn reset_app_configuration(app: AppHandle) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || reset_app_configuration_blocking(app)).await
}
