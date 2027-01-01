use super::app::{AppSnapshot, build_snapshot};
use super::repository::repository_links;
use crate::config;
use crate::error::{AppError, CommandError};
use crate::targets::{add_custom_target, find_target, skill_targets};
use serde::Deserialize;
use std::path::PathBuf;
use tauri::AppHandle;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSkillTargetInput {
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Deserialize)]
pub struct RemoveSkillTargetInput {
    pub id: String,
}

#[tauri::command]
pub async fn add_skill_target(
    app: AppHandle,
    input: AddSkillTargetInput,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let mut stored = config::load(&app)?;
        let targets = skill_targets(&app, &stored)?;
        add_custom_target(&mut stored, &targets, &input.label, input.path)?;
        config::save(&app, &stored)?;
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn remove_skill_target(
    app: AppHandle,
    input: RemoveSkillTargetInput,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let mut stored = config::load(&app)?;
        let targets = skill_targets(&app, &stored)?;
        remove_custom_target(&mut stored, &targets, &input.id)?;
        config::save(&app, &stored)?;
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}

fn remove_custom_target(
    stored: &mut config::AppConfig,
    targets: &[crate::targets::SkillTarget],
    id: &str,
) -> Result<(), AppError> {
    let target = find_target(targets, id)?;
    if !target.custom {
        return Err(AppError::InvalidInput {
            detail: "Only custom skill directories can be removed from settings.".into(),
        });
    }
    if let Some(repository) = &stored.repository_path
        && !repository_links(repository, std::slice::from_ref(target))?.is_empty()
    {
        return Err(AppError::InvalidInput { detail: "Remove this directory's active and broken skill links before removing it from settings.".into() });
    }
    stored.custom_skill_targets.retain(|target| target.id != id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{create_directory_link, remove_directory_link};
    use crate::targets::{CustomSkillTarget, SkillTarget};
    use std::fs;

    #[test]
    fn forgetting_a_directory_requires_owned_link_cleanup_and_keeps_unrelated_files() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("library");
        let root = temp.path().join("editor/skills");
        let source = repository.join("skills/demo");
        fs::create_dir_all(&source).unwrap();
        create_directory_link(&source, &root.join("demo")).unwrap();
        fs::write(root.join("keep.txt"), "User data").unwrap();
        let target = SkillTarget {
            id: "custom-1".into(),
            label: "Editor".into(),
            root: root.clone(),
            hint: String::new(),
            custom: true,
            can_link: true,
        };
        let mut stored = config::AppConfig {
            repository_path: Some(repository.clone()),
            custom_skill_targets: vec![CustomSkillTarget {
                id: target.id.clone(),
                label: target.label.clone(),
                root: root.clone(),
            }],
            ..config::AppConfig::default()
        };
        assert!(
            remove_custom_target(&mut stored, std::slice::from_ref(&target), &target.id).is_err()
        );
        fs::remove_dir_all(&repository).unwrap();
        assert!(
            remove_custom_target(&mut stored, std::slice::from_ref(&target), &target.id).is_err()
        );
        remove_directory_link(&source, &root.join("demo")).unwrap();
        remove_custom_target(&mut stored, &[target], "custom-1").unwrap();
        assert!(stored.custom_skill_targets.is_empty());
        assert_eq!(
            fs::read_to_string(root.join("keep.txt")).unwrap(),
            "User data"
        );

        fs::remove_dir_all(&root).unwrap();
        fs::write(&root, "Replacement file").unwrap();
        let target = SkillTarget {
            id: "custom-1".into(),
            label: "Editor".into(),
            root: root.clone(),
            hint: String::new(),
            custom: true,
            can_link: true,
        };
        stored.custom_skill_targets.push(CustomSkillTarget {
            id: target.id.clone(),
            label: target.label.clone(),
            root: root.clone(),
        });
        remove_custom_target(&mut stored, &[target], "custom-1").unwrap();
        assert!(stored.custom_skill_targets.is_empty());
        assert_eq!(fs::read_to_string(root).unwrap(), "Replacement file");
    }
}
