use super::app::{AppSnapshot, build_snapshot};
use crate::config;
use crate::error::{AppError, CommandError};
use crate::links::{create_directory_link, remove_directory_link};
use crate::skills::{scan_skills, validate_skill, validate_skill_name};
use crate::targets::{find_target, skill_targets, validate_link_root};
use serde::Deserialize;
use tauri::AppHandle;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSkillLinkInput {
    pub skill_name: String,
    pub target: String,
    pub enabled: bool,
}

fn set_skill_link_blocking(
    app: AppHandle,
    input: SetSkillLinkInput,
) -> Result<AppSnapshot, CommandError> {
    validate_skill_name(&input.skill_name).map_err(CommandError::from)?;

    let stored_config = config::load(&app).map_err(CommandError::from)?;
    let targets = skill_targets(&app, &stored_config)?;
    let target = find_target(&targets, &input.target)?;
    let repository_path = stored_config
        .repository_path
        .ok_or(AppError::RepositoryNotConfigured)
        .map_err(CommandError::from)?;
    let destination = target.root.join(&input.skill_name);
    if stored_config.managed.iter().any(|entry| {
        entry.destination.starts_with(&destination) || destination.starts_with(&entry.destination)
    }) {
        return Err(AppError::InvalidInput {
            detail: "Manage this skill in Agent configuration.".into(),
        }
        .into());
    }
    if input.enabled {
        let skill = scan_skills(&repository_path)?
            .into_iter()
            .find(|skill| skill.name == input.skill_name)
            .ok_or_else(|| AppError::SkillNotFound {
                name: input.skill_name.clone(),
            })?;
        if !target.can_link {
            return Err(AppError::InvalidInput { detail: "Use Shared agents for new Codex links; this legacy directory supports cleanup only.".into() }.into());
        }
        validate_skill(&skill)?;
        validate_link_root(&repository_path, &target.root)?;
        create_directory_link(&skill.source_path, &destination)?;
    } else {
        // Unlinking must remain possible after a skill or repository disappears.
        let source = repository_path.join("skills").join(&input.skill_name);
        remove_directory_link(&source, &destination)?;
    }

    build_snapshot(&app).map_err(Into::into)
}

#[tauri::command]
pub async fn set_skill_link(
    app: AppHandle,
    input: SetSkillLinkInput,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || set_skill_link_blocking(app, input)).await
}
