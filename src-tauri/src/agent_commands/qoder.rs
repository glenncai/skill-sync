use super::{
    AgentCommand, CommandAgent, Frontmatter, ambiguous_yaml_string, explicit_string,
    parse_frontmatter, source_root,
};
use crate::error::{AppError, display_error};
use std::fs;
use std::path::Path;

const AGENT: CommandAgent = CommandAgent::Qoder;

pub(super) fn scan(repository: &Path) -> Result<Vec<AgentCommand>, AppError> {
    let Some(root) = source_root(AGENT, repository)? else {
        return Ok(Vec::new());
    };

    let mut pending = vec![(root, String::new())];
    let mut commands = Vec::new();
    while let Some((directory, prefix)) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .map_err(|error| AGENT.invalid(&directory, &display_error(error)))?;
        for entry in entries {
            let entry = entry.map_err(|error| AGENT.invalid(&directory, &display_error(error)))?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| AGENT.invalid(&path, &display_error(error)))?;
            let filename = entry.file_name();
            let filename = filename
                .to_str()
                .ok_or_else(|| AGENT.invalid(&path, "Use UTF-8 filenames."))?;
            if crate::links::is_real_directory(&metadata) {
                validate_segment(filename).map_err(|detail| AGENT.invalid(&path, detail))?;
                pending.push((path, format!("{prefix}{filename}:")));
                continue;
            }
            if !crate::links::is_real_file(&metadata) {
                return Err(AGENT.invalid(&path, "Use real files and directories, not links."));
            }
            if filename.eq_ignore_ascii_case("SKILL.md") {
                return Err(AGENT.invalid(
                    &path,
                    "Put skill folders under skills/; SKILL.md changes Qoder's discovery of sibling commands.",
                ));
            }
            if !filename.to_ascii_lowercase().ends_with(".md") {
                continue;
            }
            let name = filename
                .strip_suffix(".md")
                .ok_or_else(|| AGENT.invalid(&path, "Use the lowercase .md extension."))?;
            validate_segment(name).map_err(|detail| AGENT.invalid(&path, detail))?;
            let name = format!("{prefix}{name}");
            if name.len() > 100 {
                return Err(AGENT.invalid(&path, "Use a command name of at most 100 characters."));
            }
            let content = fs::read_to_string(&path)
                .map_err(|error| AGENT.invalid(&path, &display_error(error)))?;
            let description =
                parse_command(&content).map_err(|detail| AGENT.invalid(&path, &detail))?;
            commands.push(AgentCommand {
                name,
                source_path: path,
                description: Some(description),
            });
        }
    }
    commands.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(commands)
}

fn validate_segment(name: &str) -> Result<(), &'static str> {
    if name.is_empty()
        || name.len() > 100
        || !name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
    {
        return Err("Use 1–100 lowercase ASCII letters, digits, hyphens or underscores.");
    }
    if !crate::paths::is_portable_filename(name) {
        return Err("Use a name that is not reserved on Windows.");
    }
    Ok(())
}

pub(super) fn parse_command(content: &str) -> Result<String, String> {
    let Some(Frontmatter { yaml, fields }) = parse_frontmatter(content)? else {
        return Err("Qoder commands require YAML frontmatter with a description.".into());
    };
    for key in ["description", "name"] {
        if let Some(value) = fields.get(key) {
            let text = value
                .value
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| format!("{key} must be a non-blank string."))?;
            if ambiguous_yaml_string(text) && !explicit_string(&yaml, value) {
                return Err(format!("Quote {key} to keep it a string in YAML parsers."));
            }
        }
    }
    fields
        .get("description")
        .and_then(|value| value.value.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "Qoder commands require a description.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{
        create_directory_link, inspect_directory_link, model::LinkState, remove_directory_link,
    };

    const PROMPT: &str = "---\nname: Display name\ndescription: Review changes\n---\nReview.";

    #[test]
    fn discovers_namespace_commands_by_file_path_not_display_name() {
        let temp = tempfile::tempdir().unwrap();
        let root = AGENT.source_directory(temp.path());
        fs::create_dir_all(root.join("git/changes")).unwrap();
        fs::write(root.join("git/changes/review.md"), PROMPT).unwrap();
        fs::write(root.join("check_tests.md"), PROMPT).unwrap();
        fs::write(root.join(".gitkeep"), "").unwrap();
        let commands = scan(temp.path()).unwrap();
        assert_eq!(
            commands
                .iter()
                .map(|command| command.name.as_str())
                .collect::<Vec<_>>(),
            ["check_tests", "git:changes:review"]
        );
        assert_eq!(commands[1].description.as_deref(), Some("Review changes"));
        assert_eq!(
            fs::read_to_string(root.join("git/changes/review.md")).unwrap(),
            PROMPT
        );
    }

    #[test]
    fn validates_qoder_metadata_without_changing_opencode_rules() {
        assert_eq!(parse_command(PROMPT).unwrap(), "Review changes");
        assert_eq!(
            parse_command("\u{feff}---\r\ndescription: |\r\n  Review\r\n---\r\nPrompt").unwrap(),
            "Review\n"
        );
        for content in [
            "Plain prompt",
            "---\nname: review\n---\nReview",
            "---\ndescription: []\n---\nReview",
            "---\ndescription: null\n---\nReview",
            "---\ndescription: true\n---\nReview",
            "---\ndescription: ' '\n---\nReview",
            "---\nname: []\ndescription: Review\n---\nReview",
            "---\ndescription: Review\ndescription: Duplicate\n---\nReview",
            "---\ndescription: Review\n---\n ",
            "---yaml\ndescription: Review\n---\nReview",
        ] {
            assert!(parse_command(content).is_err(), "{content}");
        }
    }

    #[test]
    fn missing_source_is_optional_and_invalid_command_names_are_rejected() {
        let temp = tempfile::tempdir().unwrap();
        assert!(scan(temp.path()).unwrap().is_empty());
        let root = AGENT.source_directory(temp.path());
        fs::create_dir_all(&root).unwrap();
        for filename in [
            "Upper.md",
            ".md",
            "review.MD",
            "SKILL.md",
            "con.md",
            "bad name.md",
        ] {
            // Reserved Windows filenames cannot even be written on Windows.
            if cfg!(windows) && filename == "con.md" {
                assert!(validate_segment("con").is_err());
                continue;
            }
            let path = root.join(filename);
            fs::write(&path, PROMPT).unwrap();
            assert!(scan(temp.path()).is_err(), "{filename}");
            fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn nested_links_and_linked_source_parents_are_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let external = temp.path().join("external");
        fs::create_dir_all(external.join("qoder")).unwrap();
        let repository = temp.path().join("repo");
        let source = AGENT.source_directory(&repository);
        fs::create_dir_all(&source).unwrap();
        let nested = source.join("nested");
        create_directory_link(&external, &nested).unwrap();
        assert!(scan(&repository).is_err());
        remove_directory_link(&external, &nested).unwrap();
        fs::remove_dir_all(repository.join("commands")).unwrap();
        create_directory_link(&external, &repository.join("commands")).unwrap();
        assert!(scan(&repository).is_err());
        remove_directory_link(&external, &repository.join("commands")).unwrap();
    }

    #[test]
    fn linked_qoder_directory_reflects_edits_and_can_be_cleaned_up() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("repo");
        let source = AGENT.source_directory(&repository);
        let destination = temp.path().join(".qoder/commands");
        fs::create_dir_all(source.join("git")).unwrap();
        fs::write(source.join("git/review.md"), PROMPT).unwrap();
        create_directory_link(&source, &destination).unwrap();
        fs::write(destination.join("git/review.md"), "Edited via Qoder.").unwrap();
        assert_eq!(
            fs::read_to_string(source.join("git/review.md")).unwrap(),
            "Edited via Qoder."
        );
        fs::rename(&source, source.with_file_name("renamed")).unwrap();
        assert!(matches!(
            inspect_directory_link(&source, &destination).unwrap(),
            LinkState::Broken { .. }
        ));
        remove_directory_link(&source, &destination).unwrap();
        assert!(
            source
                .with_file_name("renamed")
                .join("git/review.md")
                .is_file()
        );
    }
}
