use super::model::Skill;
use crate::error::{AppError, display_error};
use std::fs;
use std::path::{Component, Path};

pub fn scan_skills(repository_root: &Path) -> Result<Vec<Skill>, AppError> {
    let skills_root = repository_root.join("skills");
    let metadata = match fs::symlink_metadata(&skills_root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(AppError::SkillScan {
                detail: display_error(error),
            });
        }
    };

    if !crate::links::is_real_directory(&metadata) {
        return Err(AppError::SkillsDirectoryInvalid);
    }

    let entries = fs::read_dir(&skills_root).map_err(|error| AppError::SkillScan {
        detail: display_error(error),
    })?;

    let mut skills = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| AppError::SkillScan {
            detail: display_error(error),
        })?;
        let entry_type =
            fs::symlink_metadata(entry.path()).map_err(|error| AppError::SkillScan {
                detail: display_error(error),
            })?;

        if !crate::links::is_real_directory(&entry_type) {
            continue;
        }

        let source_path = entry.path();
        let skill_file = source_path.join("SKILL.md");
        let skill_file_metadata = match fs::symlink_metadata(&skill_file) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(AppError::SkillScan {
                    detail: display_error(error),
                });
            }
        };

        if crate::links::is_real_file(&skill_file_metadata) {
            let name =
                entry
                    .file_name()
                    .into_string()
                    .map_err(|name| AppError::InvalidSkillName {
                        name: name.to_string_lossy().into_owned(),
                    })?;
            validate_skill_name(&name)?;
            skills.push(Skill { name, source_path });
        }
    }

    skills.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(skills)
}

pub fn validate_skill(skill: &Skill) -> Result<(), AppError> {
    if !is_portable_skill_name(&skill.name) {
        return Err(AppError::SkillInvalid {
            detail: format!(
                "Use a portable lowercase alphanumeric name with single hyphens (not a Windows-reserved name): {}",
                skill.name
            ),
        });
    }

    let content = fs::read_to_string(skill.source_path.join("SKILL.md")).map_err(|error| {
        AppError::SkillInvalid {
            detail: format!(
                "SKILL.md could not be read as UTF-8: {}",
                display_error(error)
            ),
        }
    })?;
    validate_frontmatter(&content, &skill.name)
}

fn validate_frontmatter(content: &str, skill_name: &str) -> Result<(), AppError> {
    #[derive(serde::Deserialize)]
    struct Frontmatter {
        name: String,
        description: String,
    }

    let incompatible = |detail: &str| AppError::SkillInvalid {
        detail: detail.into(),
    };
    let mut lines = content.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Err(incompatible("SKILL.md must begin with YAML frontmatter."));
    }
    let mut yaml = String::new();
    let mut closed = false;
    for line in lines {
        // An indented delimiter may be part of a YAML block scalar.
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        yaml.push_str(line);
        yaml.push('\n');
        if yaml.len() > 64 * 1024 {
            return Err(incompatible("SKILL.md frontmatter must not exceed 64 KiB."));
        }
    }
    if !closed {
        return Err(incompatible(
            "SKILL.md frontmatter is missing its closing delimiter.",
        ));
    }
    // Match the YAML types consumed by agent tools instead of coercing scalars to strings.
    let options = serde_saphyr::options! { no_schema: true, strict_booleans: true };
    let metadata: Frontmatter = serde_saphyr::from_str_with_options(&yaml, options)
        .map_err(|_| incompatible("Use valid YAML with top-level string fields name and description; duplicate keys are not allowed."))?;
    if metadata.name != skill_name {
        return Err(incompatible(
            "SKILL.md frontmatter name must match the skill directory name.",
        ));
    }
    if metadata.description.trim().is_empty() || metadata.description.chars().count() > 1024 {
        return Err(incompatible(
            "SKILL.md description must contain 1–1024 characters and not be blank.",
        ));
    }
    Ok(())
}

fn is_portable_skill_name(name: &str) -> bool {
    crate::paths::is_portable_filename(name)
        && name.len() <= 64
        && name.split('-').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

pub fn validate_skill_name(name: &str) -> Result<(), AppError> {
    let mut components = Path::new(name).components();
    if name.contains(['/', '\\'])
        || !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
        || (cfg!(windows) && !crate::paths::is_portable_filename(name))
    {
        return Err(AppError::InvalidSkillName {
            name: name.to_string(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn scans_only_immediate_directories_with_regular_skill_files() {
        let temporary = tempdir().expect("temporary directory should be created");
        let skills = temporary.path().join("skills");
        fs::create_dir_all(skills.join("valid")).expect("skill directory should be created");
        fs::write(skills.join("valid").join("SKILL.md"), "# valid")
            .expect("skill file should be written");
        fs::create_dir_all(skills.join("missing-file")).expect("directory should be created");
        fs::write(skills.join("README.md"), "not a skill").expect("file should be written");
        fs::create_dir_all(skills.join("nested").join("deep"))
            .expect("directory should be created");
        fs::write(
            skills.join("nested").join("deep").join("SKILL.md"),
            "# nested",
        )
        .expect("nested skill file should be written");

        let result = scan_skills(temporary.path()).expect("scan should succeed");

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "valid");
    }

    #[test]
    fn sorts_skills_by_name_and_supports_spaces_and_unicode_paths() {
        let temporary = tempdir().expect("temporary directory should be created");
        let repository = temporary.path().join("repo with spaces").join("技能库");
        fs::create_dir_all(repository.join("skills").join("zeta"))
            .expect("directory should be created");
        fs::create_dir_all(repository.join("skills").join("alpha"))
            .expect("directory should be created");
        fs::write(
            repository.join("skills").join("zeta").join("SKILL.md"),
            "# zeta",
        )
        .expect("skill file should be written");
        fs::write(
            repository.join("skills").join("alpha").join("SKILL.md"),
            "# alpha",
        )
        .expect("skill file should be written");

        let result = scan_skills(&repository).expect("scan should succeed");

        assert_eq!(
            result
                .iter()
                .map(|skill| skill.name.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "zeta"]
        );
    }

    #[test]
    fn validates_portable_skill_name_and_frontmatter() {
        let temporary = tempdir().expect("temporary directory should be created");
        let source_path = temporary.path().join("skills").join("git-release");
        fs::create_dir_all(&source_path).expect("skill directory should be created");
        fs::write(
            source_path.join("SKILL.md"),
            "---\nname: git-release\ndescription: Create releases\n---\n# Git release",
        )
        .expect("skill should be written");
        let valid = Skill {
            name: "git-release".to_string(),
            source_path: source_path.clone(),
        };
        assert!(validate_skill(&valid).is_ok());

        let invalid_name = Skill {
            name: "Git Release".to_string(),
            source_path: source_path.clone(),
        };
        assert!(validate_skill(&invalid_name).is_err());

        fs::write(
            source_path.join("SKILL.md"),
            "---\nname: git-release\n---\n# Git release",
        )
        .expect("invalid skill should be written");
        assert!(validate_skill(&valid).is_err());
    }

    #[test]
    fn parses_yaml_and_rejects_invalid_metadata() {
        for yaml in [
            "name: demo # comment\ndescription: 'Review: code'",
            "name: demo\ndescription: |\n  First line\n  ---\n  Last line",
            "name: demo\ndescription: >\n  Review code\n  carefully",
        ] {
            assert!(validate_frontmatter(&format!("---\n{yaml}\n---\n# Body"), "demo").is_ok());
        }
        for yaml in [
            "metadata:\n  name: demo\n  description: nested",
            "name: demo\ndescription: []",
            "name: demo\ndescription: null",
            "name: demo\ndescription: true",
            "name: demo\ndescription: 42",
            "name: demo\ndescription: '   '",
            "name: demo\nname: other\ndescription: Review",
            "name: demo\ndescription: [broken",
        ] {
            assert!(
                validate_frontmatter(&format!("---\n{yaml}\n---"), "demo").is_err(),
                "{yaml}"
            );
        }
        assert!(
            validate_frontmatter(
                &format!("---\nname: demo\ndescription: {}\n---", "a".repeat(1025)),
                "demo"
            )
            .is_err()
        );
        assert!(validate_frontmatter("---\nname: demo\ndescription: Review", "demo").is_err());
        assert!(
            validate_frontmatter("---\nname: demo\ndescription: Review\n...\n# Body", "demo")
                .is_err()
        );
    }

    #[test]
    fn linked_skill_roots_and_linked_entries_are_not_scanned() {
        let temporary = tempdir().unwrap();
        let outside = temporary.path().join("outside");
        let repository = temporary.path().join("library");
        fs::create_dir_all(outside.join("demo")).unwrap();
        fs::create_dir(&repository).unwrap();
        fs::write(outside.join("demo/SKILL.md"), "# Demo").unwrap();
        crate::links::create_directory_link(&outside, &repository.join("skills")).unwrap();
        assert!(matches!(
            scan_skills(&repository),
            Err(AppError::SkillsDirectoryInvalid)
        ));
        crate::links::remove_directory_link(&outside, &repository.join("skills")).unwrap();
        fs::create_dir(repository.join("skills")).unwrap();
        crate::links::create_directory_link(&outside.join("demo"), &repository.join("skills/demo"))
            .unwrap();
        assert!(scan_skills(&repository).unwrap().is_empty());
    }

    #[test]
    fn reserved_windows_names_cannot_be_enabled_on_any_platform() {
        for name in ["con", "prn", "aux", "nul", "com1", "lpt9"] {
            assert!(!is_portable_skill_name(name));
        }
        assert!(is_portable_skill_name("com10"));
    }

    #[test]
    fn validates_names_before_they_reach_path_operations() {
        assert!(validate_skill_name("show-me").is_ok());
        assert!(validate_skill_name("../outside").is_err());
        assert!(validate_skill_name("nested/name").is_err());
        assert!(validate_skill_name("nested\\name").is_err());
        assert!(validate_skill_name("").is_err());
    }
}
