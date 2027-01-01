use super::app::{AppSnapshot, build_snapshot};
use crate::agent_commands::CommandAgent;
use crate::config::{self, AppConfig};
use crate::error::{AppError, CommandError};
use crate::git::{GitExecutable, GitRepository, executable};
use crate::links::{inspect_directory_link, model::LinkState};
use crate::skills::validate_skill_name;
use crate::targets::{SkillTarget, command_destinations, skill_targets};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, ipc::Channel};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathInput {
    pub path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneRepositoryInput {
    pub remote: String,
    pub destination: String,
}

fn detected_git(app: &AppHandle) -> Result<GitExecutable, AppError> {
    let stored_config = config::load(app)?;
    executable::detect(stored_config.git_executable.as_deref()).ok_or(AppError::GitNotFound)
}

fn configured_repository(app: &AppHandle) -> Result<GitRepository, AppError> {
    let stored_config = config::load(app)?;
    let repository_path = stored_config
        .repository_path
        .ok_or(AppError::RepositoryNotConfigured)?;
    let git =
        executable::detect(stored_config.git_executable.as_deref()).ok_or(AppError::GitNotFound)?;
    GitRepository::open(git, &repository_path)
}

pub(super) fn ensure_repository_switch_is_safe(
    app: &AppHandle,
    stored_config: &AppConfig,
    candidate_root: Option<&Path>,
) -> Result<(), AppError> {
    ensure_repository_change_is_safe(
        stored_config,
        candidate_root,
        &skill_targets(app, stored_config)?,
        &command_destinations(app)?,
    )
}

fn ensure_repository_change_is_safe(
    stored_config: &AppConfig,
    candidate_root: Option<&Path>,
    targets: &[SkillTarget],
    commands_destinations: &[(CommandAgent, PathBuf)],
) -> Result<(), AppError> {
    let Some(previous_root) = stored_config.repository_path.as_deref() else {
        return Ok(());
    };
    if candidate_root.is_some_and(|candidate| candidate == previous_root) {
        return Ok(());
    }
    if !stored_config.managed.is_empty()
        || !stored_config.projects.is_empty()
        || !stored_config.global_agents.is_empty()
    {
        return Err(AppError::RepositorySwitchBlocked { detail: "Disable unified synchronization and remove project bindings before changing the library.".into() });
    }
    let mut active_links = repository_links(previous_root, targets)?
        .into_iter()
        .map(|link| format!("{} ({})", link.name, link.target))
        .collect::<Vec<_>>();
    for (agent, destination) in commands_destinations {
        if commands_link_is_active(*agent, previous_root, destination)? {
            active_links.push(format!("{} commands", agent.label()));
        }
    }
    if active_links.is_empty() {
        Ok(())
    } else {
        Err(AppError::RepositorySwitchBlocked {
            detail: format!(
                "Unlink these skills or commands before switching or resetting the repository: {}.",
                active_links.join(", ")
            ),
        })
    }
}

fn commands_link_is_active(
    agent: CommandAgent,
    repository: &Path,
    destination: &Path,
) -> Result<bool, AppError> {
    Ok(matches!(
        inspect_directory_link(&agent.source_directory(repository), destination)?,
        LinkState::Linked { .. } | LinkState::Broken { .. }
    ))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryLink {
    pub name: String,
    pub target: String,
    pub source_path: PathBuf,
    pub destination: PathBuf,
}

pub(crate) fn repository_links(
    repository_root: &Path,
    targets: &[SkillTarget],
) -> Result<Vec<RepositoryLink>, AppError> {
    let (links, error) = inspect_repository_links(repository_root, targets);
    match error {
        Some(error) => Err(error),
        None => Ok(links),
    }
}

// Snapshot inspection is best-effort across targets; switching/resetting use the
// strict wrapper above so an unreadable target cannot bypass the safety guard.
pub(crate) fn inspect_repository_links(
    repository_root: &Path,
    targets: &[SkillTarget],
) -> (Vec<RepositoryLink>, Option<AppError>) {
    let mut links = Vec::new();
    let mut first_error = None;
    for target in targets {
        let result = (|| {
            let root = &target.root;
            let entries = match fs::read_dir(root) {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(error)
                    if target.custom
                        && (error.kind() == std::io::ErrorKind::NotADirectory
                            || fs::metadata(root).is_ok_and(|metadata| metadata.is_file())) =>
                {
                    return Ok(());
                }
                Err(error) => {
                    return Err(AppError::LinkInspectionFailed {
                        detail: format!(
                            "{}: {}",
                            root.display(),
                            crate::error::display_error(error)
                        ),
                    });
                }
            };
            for entry in entries {
                let entry = entry.map_err(|error| AppError::LinkInspectionFailed {
                    detail: crate::error::display_error(error),
                })?;
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if validate_skill_name(&name).is_err() {
                    continue;
                }
                let source = repository_root.join("skills").join(&name);
                if matches!(
                    inspect_directory_link(&source, &entry.path())?,
                    LinkState::Linked { .. } | LinkState::Broken { .. }
                ) {
                    links.push(RepositoryLink {
                        name,
                        target: target.id.clone(),
                        source_path: source,
                        destination: entry.path(),
                    });
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            first_error.get_or_insert(error);
        }
    }
    links.sort_by(|a, b| a.name.cmp(&b.name));
    (links, first_error)
}

fn set_existing_repository_blocking(
    app: AppHandle,
    input: PathInput,
) -> Result<AppSnapshot, CommandError> {
    let path = PathBuf::from(input.path);
    let git = detected_git(&app).map_err(CommandError::from)?;
    let repository = GitRepository::validate(git, &path).map_err(CommandError::from)?;

    let mut stored_config = config::load(&app).map_err(CommandError::from)?;
    ensure_repository_switch_is_safe(&app, &stored_config, Some(&repository.root))
        .map_err(CommandError::from)?;
    stored_config.repository_path = Some(repository.root);
    config::save(&app, &stored_config).map_err(CommandError::from)?;
    build_snapshot(&app).map_err(Into::into)
}

fn clone_repository_blocking(
    app: AppHandle,
    input: CloneRepositoryInput,
) -> Result<AppSnapshot, CommandError> {
    let remote = input.remote.trim().to_string();
    let destination = PathBuf::from(input.destination);
    let git = detected_git(&app).map_err(CommandError::from)?;
    let mut stored_config = config::load(&app).map_err(CommandError::from)?;
    ensure_repository_switch_is_safe(&app, &stored_config, None).map_err(CommandError::from)?;
    let repository = crate::git::clone(git, &remote, &destination).map_err(CommandError::from)?;

    stored_config.repository_path = Some(repository.root);
    config::save(&app, &stored_config).map_err(CommandError::from)?;
    build_snapshot(&app).map_err(Into::into)
}

fn set_git_executable_blocking(
    app: AppHandle,
    input: PathInput,
) -> Result<AppSnapshot, CommandError> {
    let path = PathBuf::from(input.path);
    executable::validate(&path).map_err(CommandError::from)?;

    let mut stored_config: AppConfig = config::load(&app).map_err(CommandError::from)?;
    stored_config.git_executable = Some(path);
    config::save(&app, &stored_config).map_err(CommandError::from)?;
    build_snapshot(&app).map_err(Into::into)
}

fn git_pull_blocking(app: AppHandle) -> Result<AppSnapshot, CommandError> {
    let repository = configured_repository(&app).map_err(CommandError::from)?;
    repository.pull().map_err(CommandError::from)?;
    crate::unified::reconcile(&app)?;
    build_snapshot(&app).map_err(Into::into)
}

fn git_push_blocking(
    app: AppHandle,
    destinations: Vec<String>,
) -> Result<AppSnapshot, CommandError> {
    let repository = configured_repository(&app).map_err(CommandError::from)?;
    repository.push(&destinations).map_err(CommandError::from)?;
    build_snapshot(&app).map_err(Into::into)
}

#[tauri::command]
pub async fn set_existing_repository(
    app: AppHandle,
    input: PathInput,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || set_existing_repository_blocking(app, input)).await
}

#[tauri::command]
pub async fn clone_repository(
    app: AppHandle,
    input: CloneRepositoryInput,
    progress: Channel<Option<u32>>,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run_with_progress(Some(progress), move || {
        clone_repository_blocking(app, input)
    })
    .await
}

#[tauri::command]
pub async fn set_git_executable(
    app: AppHandle,
    input: PathInput,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || set_git_executable_blocking(app, input)).await
}

#[tauri::command]
pub async fn git_pull(
    app: AppHandle,
    progress: Channel<Option<u32>>,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run_with_progress(Some(progress), move || git_pull_blocking(app)).await
}

#[tauri::command]
pub async fn git_push(
    app: AppHandle,
    destinations: Vec<String>,
    progress: Channel<Option<u32>>,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run_with_progress(Some(progress), move || {
        git_push_blocking(app, destinations)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{create_directory_link, remove_directory_link};

    fn targets(base: &Path) -> Vec<SkillTarget> {
        ["agents", "claude_code", "opencode", "custom-1"]
            .into_iter()
            .map(|id| SkillTarget {
                id: id.into(),
                label: id.into(),
                root: base.join(id),
                hint: String::new(),
                custom: id == "custom-1",
                can_link: true,
            })
            .collect()
    }

    #[test]
    fn resetting_and_switching_are_blocked_by_canonical_broken_command_links() {
        for agent in CommandAgent::ALL {
            let temp = tempfile::tempdir().unwrap();
            let repository = temp.path().join("library");
            fs::create_dir_all(agent.source_directory(&repository)).unwrap();
            let repository = fs::canonicalize(repository).unwrap();
            let source = agent.source_directory(&repository);
            let destination = temp.path().join("config/commands");
            let destinations = [(agent, destination.clone())];
            create_directory_link(&source, &destination).unwrap();
            let stored = AppConfig {
                repository_path: Some(repository.clone()),
                ..AppConfig::default()
            };
            let targets = targets(&temp.path().join("unused"));
            assert!(matches!(
                ensure_repository_change_is_safe(&stored, None, &targets, &destinations),
                Err(AppError::RepositorySwitchBlocked { .. })
            ));
            fs::remove_dir_all(&repository).unwrap();
            assert!(matches!(
                ensure_repository_change_is_safe(
                    &stored,
                    Some(&temp.path().join("other")),
                    &targets,
                    &destinations
                ),
                Err(AppError::RepositorySwitchBlocked { .. })
            ));
            remove_directory_link(&source, &destination).unwrap();
            ensure_repository_change_is_safe(&stored, None, &targets, &destinations).unwrap();
        }
    }

    #[test]
    fn one_unreadable_target_does_not_hide_other_targets_cleanup_links() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("repo/skills/demo");
        fs::create_dir_all(&source).unwrap();
        create_directory_link(&source, &temp.path().join("agents/demo")).unwrap();
        fs::write(temp.path().join("claude_code"), "not a directory").unwrap();
        let targets = targets(temp.path());
        let (links, error) = inspect_repository_links(&temp.path().join("repo"), &targets);
        assert_eq!(links.len(), 1);
        assert!(error.is_some());
        assert!(repository_links(&temp.path().join("repo"), &targets).is_err());
    }

    #[test]
    fn custom_target_links_block_switching_and_remain_removable_after_source_disappears() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("repository");
        let source = repository.join("skills/demo");
        let targets = targets(&temp.path().join("targets"));
        let destination = targets[3].root.join("demo");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("SKILL.md"), "# Demo").unwrap();
        create_directory_link(&source, &destination).unwrap();
        let stored = AppConfig {
            repository_path: Some(repository.clone()),
            ..AppConfig::default()
        };
        assert!(matches!(
            ensure_repository_change_is_safe(&stored, None, &targets, &[]),
            Err(AppError::RepositorySwitchBlocked { .. })
        ));
        fs::rename(&source, source.with_file_name("renamed")).unwrap();
        let links = repository_links(&repository, &targets).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "custom-1");
        remove_directory_link(&source, &destination).unwrap();
        assert!(source.with_file_name("renamed").join("SKILL.md").exists());
        create_directory_link(
            &source.with_file_name("renamed"),
            &targets[0].root.join("renamed"),
        )
        .unwrap();
        fs::remove_dir_all(&repository).unwrap();
        assert_eq!(repository_links(&repository, &targets).unwrap().len(), 1);
        remove_directory_link(
            &source.with_file_name("renamed"),
            &targets[0].root.join("renamed"),
        )
        .unwrap();
        ensure_repository_change_is_safe(&stored, None, &targets, &[]).unwrap();
    }

    #[test]
    fn command_links_remain_removable_when_the_source_is_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("repo");
        let source = CommandAgent::Qoder.source_directory(&repository);
        let destination = temp.path().join("config/commands");
        fs::create_dir_all(&source).unwrap();
        assert!(!commands_link_is_active(CommandAgent::Qoder, &repository, &destination).unwrap());
        create_directory_link(&source, &destination).unwrap();
        fs::remove_dir_all(&repository).unwrap();
        assert!(commands_link_is_active(CommandAgent::Qoder, &repository, &destination).unwrap());
        remove_directory_link(&source, &destination).unwrap();
        assert!(!commands_link_is_active(CommandAgent::Qoder, &repository, &destination).unwrap());
    }
}
