use super::app::{AppSnapshot, LinkStatusView, build_snapshot, link_status};
use crate::agent_commands::{AgentCommand, CommandAgent};
use crate::config;
use crate::error::{AppError, CommandError};
use crate::links::model::LinkState;
use crate::links::{create_directory_link, inspect_directory_link, remove_directory_link};
use crate::targets::{command_destinations, validate_link_root};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::AppHandle;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandsView {
    pub agent: CommandAgent,
    pub source_path: String,
    pub link: LinkStatusView,
    pub items: Vec<AgentCommand>,
    pub error: Option<CommandError>,
}

pub(crate) fn commands_view(
    agent: CommandAgent,
    repository: &Path,
    destination: &Path,
) -> CommandsView {
    let source = agent.source_directory(repository);
    let (state, inspection_error) = match inspect_directory_link(&source, destination) {
        Ok(state) => (state, None),
        Err(error) => (
            LinkState::Conflict {
                reason: "The destination could not be inspected safely.".into(),
            },
            Some(error.command_error()),
        ),
    };
    let (items, scan_error) = match agent.scan(repository) {
        Ok(items) => (items, None),
        Err(error) => (Vec::new(), Some(error.command_error())),
    };
    CommandsView {
        agent,
        source_path: source.to_string_lossy().into_owned(),
        link: link_status(agent.id(), destination.to_path_buf(), state),
        items,
        error: inspection_error.or(scan_error),
    }
}

#[derive(Debug, Deserialize)]
pub struct SetCommandsLinkInput {
    pub agent: CommandAgent,
    pub enabled: bool,
}

fn set_link(
    agent: CommandAgent,
    repository: &Path,
    destination: &Path,
    enabled: bool,
) -> Result<(), AppError> {
    let source = agent.source_directory(repository);
    if enabled {
        if agent.scan(repository)?.is_empty() {
            return Err(AppError::InvalidInput {
                detail: format!(
                    "Add command Markdown files under commands/{}/ first.",
                    agent.id()
                ),
            });
        }
        // A parent within the library could create a recursive directory link.
        if let Some(parent) = destination.parent() {
            validate_link_root(repository, parent)?;
        }
        create_directory_link(&source, destination)
    } else {
        // Cleanup must work even if Git, the repository, or a command is unavailable.
        remove_directory_link(&source, destination)
    }
}

#[tauri::command]
pub async fn set_commands_link(
    app: AppHandle,
    input: SetCommandsLinkInput,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let stored = config::load(&app)?;
        let repository = stored
            .repository_path
            .ok_or(AppError::RepositoryNotConfigured)?;
        let (_, destination) = command_destinations(&app)?
            .into_iter()
            .find(|(agent, _)| *agent == input.agent)
            .ok_or_else(|| AppError::InvalidInput {
                detail: "The requested command directory is not supported.".into(),
            })?;
        if stored.managed.iter().any(|entry| {
            entry.destination.starts_with(&destination)
                || destination.starts_with(&entry.destination)
        }) {
            return Err(AppError::InvalidInput {
                detail: "Manage commands in Agent configuration.".into(),
            }
            .into());
        }
        set_link(input.agent, &repository, &destination, input.enabled)?;
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PROMPT: &str = "---\ndescription: Review changes\n---\nReview.";

    #[test]
    fn invalid_commands_cannot_be_enabled_but_can_always_be_unlinked() {
        for agent in CommandAgent::ALL {
            let temporary = tempfile::tempdir().unwrap();
            let repository = temporary.path().join("repo");
            let source = agent.source_directory(&repository);
            let destination = temporary.path().join("config/commands");
            fs::create_dir_all(&source).unwrap();
            fs::write(source.join("review.md"), PROMPT).unwrap();
            set_link(agent, &repository, &destination, true).unwrap();
            fs::write(
                source.join("review.md"),
                "---\ndescription: []\n---\nReview",
            )
            .unwrap();
            assert!(set_link(agent, &repository, &destination, true).is_err());
            assert!(
                commands_view(agent, &repository, &destination)
                    .error
                    .is_some()
            );
            set_link(agent, &repository, &destination, false).unwrap();
            assert!(source.join("review.md").is_file());
            fs::write(source.join("review.md"), PROMPT).unwrap();
            set_link(agent, &repository, &destination, true).unwrap();
            fs::remove_dir_all(&repository).unwrap();
            assert!(matches!(
                inspect_directory_link(&source, &destination).unwrap(),
                LinkState::Broken { .. }
            ));
            set_link(agent, &repository, &destination, false).unwrap();
            assert!(fs::symlink_metadata(destination).is_err());
        }
    }

    #[test]
    fn preserves_existing_commands_directory() {
        for agent in CommandAgent::ALL {
            let temporary = tempfile::tempdir().unwrap();
            let repository = temporary.path().join("repo");
            let source = agent.source_directory(&repository);
            let destination = temporary.path().join("config/commands");
            fs::create_dir_all(&source).unwrap();
            fs::create_dir_all(&destination).unwrap();
            fs::write(source.join("review.md"), PROMPT).unwrap();
            fs::write(destination.join("local.md"), "Keep me").unwrap();
            assert!(matches!(
                set_link(agent, &repository, &destination, true),
                Err(AppError::LinkConflict { .. })
            ));
            assert!(set_link(agent, &repository, &destination, false).is_err());
            assert_eq!(
                fs::read_to_string(destination.join("local.md")).unwrap(),
                "Keep me"
            );
        }
    }

    #[test]
    fn commands_cannot_link_inside_the_library() {
        let temporary = tempfile::tempdir().unwrap();
        let source = CommandAgent::Qoder.source_directory(temporary.path());
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("review.md"), PROMPT).unwrap();
        let destination = temporary.path().join("local/commands");
        assert!(set_link(CommandAgent::Qoder, temporary.path(), &destination, true).is_err());
        assert!(!destination.exists());
    }

    #[cfg(unix)]
    #[test]
    fn destination_inspection_errors_remain_local_to_commands() {
        let temporary = tempfile::tempdir().unwrap();
        let parent = temporary.path().join("not-a-directory");
        fs::write(&parent, "keep").unwrap();
        let view = commands_view(
            CommandAgent::Qoder,
            temporary.path(),
            &parent.join("commands"),
        );
        assert!(view.error.is_some());
        assert!(matches!(
            view.link.kind,
            super::super::app::LinkStatusKind::Conflict
        ));
    }
}
