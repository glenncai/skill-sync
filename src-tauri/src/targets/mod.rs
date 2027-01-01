pub mod model;

use crate::agent_commands::CommandAgent;
use crate::config::AppConfig;
use crate::error::{AppError, display_error};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, Manager};

pub use model::{CustomSkillTarget, SkillTarget};

pub fn skill_targets(app: &AppHandle, config: &AppConfig) -> Result<Vec<SkillTarget>, AppError> {
    let home = app
        .path()
        .home_dir()
        .map_err(|error| AppError::HomeDirectoryUnavailable {
            detail: display_error(error),
        })?;
    Ok(with_custom_targets(
        builtin_targets(
            &home,
            env_path("CODEX_HOME"),
            env_path("CLAUDE_CONFIG_DIR"),
            env_path("XDG_CONFIG_HOME"),
        ),
        &config.custom_skill_targets,
    ))
}

fn with_custom_targets(
    mut targets: Vec<SkillTarget>,
    custom_targets: &[CustomSkillTarget],
) -> Vec<SkillTarget> {
    for custom in custom_targets {
        // An earlier version may already have the same directory in custom settings.
        // Preserve that entry and its ID until the user removes it.
        targets.retain(|target| {
            target.custom || !target.can_link || !same_directory(&target.root, &custom.root)
        });
        targets.push(SkillTarget {
            id: custom.id.clone(),
            label: custom.label.clone(),
            root: custom.root.clone(),
            hint: "Use the skill directory documented by your agent.".into(),
            custom: true,
            can_link: true,
        });
    }
    targets
}

fn same_directory(first: &Path, second: &Path) -> bool {
    first == second
        || resolved_path(first)
            .ok()
            .zip(resolved_path(second).ok())
            .is_some_and(|(first, second)| first == second)
}

fn builtin_targets(
    home: &Path,
    codex: Option<PathBuf>,
    claude: Option<PathBuf>,
    xdg: Option<PathBuf>,
) -> Vec<SkillTarget> {
    let definitions = [
        (
            "agents",
            "Shared agents",
            home.join(".agents/skills"),
            "Codex, Copilot CLI, OpenCode, and other agents that discover this shared directory.",
            true,
        ),
        (
            "claude_code",
            "Claude Code",
            claude
                .unwrap_or_else(|| home.join(".claude"))
                .join("skills"),
            "Other compatible agents, including OpenCode, may also discover this directory.",
            true,
        ),
        (
            "opencode",
            "OpenCode",
            xdg.unwrap_or_else(|| home.join(".config"))
                .join("opencode/skills"),
            "OpenCode's own skill directory; shared and Claude directories can also be discovered.",
            true,
        ),
        (
            "copilot",
            "GitHub Copilot",
            home.join(".copilot/skills"),
            "Personal skills for VS Code Copilot and other compatible Copilot clients.",
            true,
        ),
        (
            "qoder",
            "Qoder",
            home.join(".qoder/skills"),
            "Qoder IDE and Qoder CLI user skills.",
            true,
        ),
        (
            "codex",
            "Codex (legacy)",
            codex.unwrap_or_else(|| home.join(".codex")).join("skills"),
            "Remove old links here, then use Shared agents for current Codex installations.",
            false,
        ),
    ];
    definitions
        .into_iter()
        .map(|(id, label, root, hint, can_link)| SkillTarget {
            id: id.into(),
            label: label.into(),
            root,
            hint: hint.into(),
            custom: false,
            can_link,
        })
        .collect()
}

pub fn find_target<'a>(targets: &'a [SkillTarget], id: &str) -> Result<&'a SkillTarget, AppError> {
    targets
        .iter()
        .find(|target| target.id == id)
        .ok_or_else(|| AppError::InvalidInput {
            detail: "The requested skill directory is not configured. Refresh and try again."
                .into(),
        })
}

pub fn command_destinations(app: &AppHandle) -> Result<Vec<(CommandAgent, PathBuf)>, AppError> {
    let home = app
        .path()
        .home_dir()
        .map_err(|error| AppError::HomeDirectoryUnavailable {
            detail: display_error(error),
        })?;
    let xdg = env_path("XDG_CONFIG_HOME");
    Ok(CommandAgent::ALL
        .into_iter()
        .map(|agent| (agent, agent.destination(&home, xdg.as_deref())))
        .collect())
}

pub fn validate_custom_targets(targets: &[CustomSkillTarget]) -> Result<(), AppError> {
    let mut ids = std::collections::HashSet::new();
    let mut roots = std::collections::HashSet::new();
    for target in targets {
        if !target.id.strip_prefix("custom-").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        }) || !ids.insert(&target.id)
            || target.label.trim().is_empty()
            || target.label.chars().count() > 48
            || !target.root.is_absolute()
            || target
                .root
                .components()
                .any(|part| matches!(part, Component::ParentDir))
            || !roots.insert(&target.root)
        {
            return Err(AppError::ConfigInvalid { detail: "Custom skill directories need unique custom-N IDs, labels of 1–48 characters, and distinct absolute paths without '..'.".into() });
        }
    }
    Ok(())
}

// Resolve existing ancestors too, so a missing directory beneath a symlink cannot
// bypass the repository-containment and duplicate-directory checks.
pub(crate) fn resolved_path(path: &Path) -> Result<PathBuf, AppError> {
    let mut ancestor = path;
    let mut suffix = Vec::new();
    loop {
        match fs::canonicalize(ancestor) {
            Ok(mut resolved) => {
                for component in suffix.iter().rev() {
                    resolved.push(component);
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let name = ancestor.file_name().ok_or_else(|| AppError::InvalidInput {
                    detail: "The skill directory has no resolvable parent.".into(),
                })?;
                suffix.push(name.to_os_string());
                ancestor = ancestor.parent().ok_or_else(|| AppError::InvalidInput {
                    detail: "The skill directory must be absolute.".into(),
                })?;
            }
            Err(error) => {
                return Err(AppError::InvalidInput {
                    detail: display_error(error),
                });
            }
        }
    }
}

pub fn validate_link_root(repository: &Path, target: &Path) -> Result<(), AppError> {
    if resolved_path(target)?.starts_with(resolved_path(repository)?) {
        return Err(AppError::InvalidInput {
            detail:
                "Choose a skill directory outside the library repository to avoid recursive links."
                    .into(),
        });
    }
    Ok(())
}

pub fn add_custom_target(
    config: &mut AppConfig,
    targets: &[SkillTarget],
    label: &str,
    root: PathBuf,
) -> Result<(), AppError> {
    if !root.is_absolute()
        || root
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(AppError::InvalidInput {
            detail: "Choose an absolute skill directory without '..'.".into(),
        });
    }
    let root = resolved_path(&root)?;
    match fs::metadata(&root) {
        Ok(metadata) if !metadata.is_dir() => {
            return Err(AppError::InvalidInput {
                detail: "The skill directory must not be a file.".into(),
            });
        }
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(AppError::InvalidInput {
                detail: display_error(error),
            });
        }
        _ => {}
    }

    for existing in targets {
        if resolved_path(&existing.root)? == root {
            return Err(AppError::InvalidInput {
                detail: "This skill directory is already listed.".into(),
            });
        }
    }
    if let Some(repository) = &config.repository_path {
        validate_link_root(repository, &root)?;
    }
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 48 {
        return Err(AppError::InvalidInput {
            detail: "Use a directory label of 1–48 characters.".into(),
        });
    }
    let mut number = 1_u64;
    while config
        .custom_skill_targets
        .iter()
        .any(|target| target.id == format!("custom-{number}"))
    {
        number += 1;
    }
    config.custom_skill_targets.push(CustomSkillTarget {
        id: format!("custom-{number}"),
        label: label.into(),
        root,
    });
    Ok(())
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_current_shared_and_tool_specific_directories_without_conflating_codex_home() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let targets = builtin_targets(
            home,
            Some(home.join("codex-override")),
            Some(home.join("claude-override")),
            Some(home.join("xdg")),
        );
        assert_eq!(
            find_target(&targets, "agents").unwrap().root,
            home.join(".agents/skills")
        );
        assert_eq!(
            find_target(&targets, "copilot").unwrap().root,
            home.join(".copilot/skills")
        );
        assert_eq!(
            find_target(&targets, "claude_code").unwrap().root,
            home.join("claude-override/skills")
        );
        assert_eq!(
            find_target(&targets, "opencode").unwrap().root,
            home.join("xdg/opencode/skills")
        );
        assert_eq!(
            find_target(&targets, "codex").unwrap().root,
            home.join("codex-override/skills")
        );
        assert!(!find_target(&targets, "codex").unwrap().can_link);
        let qoder = find_target(&targets, "qoder").unwrap();
        assert_eq!(qoder.root, home.join(".qoder/skills"));
        assert!(qoder.can_link);
    }

    #[test]
    fn existing_custom_qoder_directory_is_not_duplicated_by_the_preset() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let root = home.join(".qoder/skills");
        let custom = CustomSkillTarget {
            id: "custom-1".into(),
            label: "My Qoder".into(),
            root: root.clone(),
        };
        let targets = with_custom_targets(builtin_targets(home, None, None, None), &[custom]);
        assert!(find_target(&targets, "qoder").is_err());
        assert_eq!(find_target(&targets, "custom-1").unwrap().root, root);
        assert_eq!(
            targets.iter().filter(|target| target.root == root).count(),
            1
        );
        let restored = with_custom_targets(builtin_targets(home, None, None, None), &[]);
        assert_eq!(find_target(&restored, "qoder").unwrap().root, root);
    }

    #[test]
    fn all_current_presets_link_the_same_skill_without_copying_or_deleting_it() {
        use crate::links::{
            create_directory_link, inspect_directory_link, model::LinkState, remove_directory_link,
        };

        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let source = home.join("library/skills/demo");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("SKILL.md"), "Original").unwrap();
        let targets = builtin_targets(home, None, None, None)
            .into_iter()
            .filter(|target| target.can_link)
            .collect::<Vec<_>>();
        for target in &targets {
            let destination = target.root.join("demo");
            create_directory_link(&source, &destination).unwrap();
            assert!(matches!(
                inspect_directory_link(&source, &destination).unwrap(),
                LinkState::Linked { .. }
            ));
        }
        fs::write(source.join("SKILL.md"), "Updated").unwrap();
        for target in &targets {
            let destination = target.root.join("demo");
            assert_eq!(
                fs::read_to_string(destination.join("SKILL.md")).unwrap(),
                "Updated"
            );
            remove_directory_link(&source, &destination).unwrap();
        }
        assert_eq!(
            fs::read_to_string(source.join("SKILL.md")).unwrap(),
            "Updated"
        );
    }

    #[test]
    fn custom_directories_are_not_limited_to_builtin_agents_and_reject_duplicates_or_recursion() {
        let temp = tempfile::tempdir().unwrap();
        let mut config = AppConfig {
            repository_path: Some(temp.path().join("library")),
            ..AppConfig::default()
        };
        fs::create_dir_all(config.repository_path.as_ref().unwrap()).unwrap();
        let mut targets = builtin_targets(temp.path(), None, None, None);
        assert!(
            add_custom_target(
                &mut config,
                &targets,
                "Editor",
                temp.path().join("library/links")
            )
            .is_err()
        );
        assert!(
            add_custom_target(
                &mut config,
                &targets,
                "Duplicate",
                temp.path().join(".agents/skills")
            )
            .is_err()
        );
        assert!(
            add_custom_target(&mut config, &targets, "Relative", "relative/skills".into()).is_err()
        );
        add_custom_target(
            &mut config,
            &targets,
            "Another editor",
            temp.path().join("another/skills"),
        )
        .unwrap();
        let custom = config.custom_skill_targets[0].clone();
        targets.push(SkillTarget {
            id: custom.id.clone(),
            label: custom.label.clone(),
            root: custom.root.clone(),
            hint: String::new(),
            custom: true,
            can_link: true,
        });
        assert!(add_custom_target(&mut config, &targets, "Again", custom.root.clone()).is_err());
        validate_custom_targets(&config.custom_skill_targets).unwrap();
        assert!(find_target(&targets, "unknown").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_targets_that_enter_the_library_through_a_symlink_parent() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().join("library");
        fs::create_dir(&library).unwrap();
        let alias = temp.path().join("alias");
        std::os::unix::fs::symlink(&library, &alias).unwrap();
        assert!(validate_link_root(&library, &alias.join("new/skills")).is_err());
    }
}
