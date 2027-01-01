use super::{
    AgentCommand, CommandAgent, Frontmatter, ambiguous_yaml_string, explicit_string,
    parse_frontmatter, source_root,
};
use crate::error::{AppError, display_error};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const AGENT: CommandAgent = CommandAgent::OpenCode;

pub(super) fn scan(repository: &Path) -> Result<Vec<AgentCommand>, AppError> {
    let Some(root) = source_root(AGENT, repository)? else {
        return Ok(Vec::new());
    };
    let entries = fs::read_dir(&root).map_err(|error| invalid(&root, &display_error(error)))?;
    let mut commands = Vec::new();
    let mut names = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|error| invalid(&root, &display_error(error)))?;
        let path = entry.path();
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| invalid(&path, &display_error(error)))?;
        // The whole directory is linked. Do not silently enable nested commands or links
        // that are absent from the list shown to the user.
        if !crate::links::is_real_file(&metadata) {
            return Err(invalid(
                &path,
                "Keep command Markdown files directly in commands/opencode/; subdirectories and links are not supported.",
            ));
        }
        let filename = entry.file_name();
        let filename = filename
            .to_str()
            .ok_or_else(|| invalid(&path, "Use UTF-8 filenames."))?;
        if filename == ".md"
            || (filename.to_ascii_lowercase().ends_with(".md") && !filename.ends_with(".md"))
        {
            return Err(invalid(
                &path,
                "Use a non-blank name followed by the lowercase .md extension.",
            ));
        }
        if !filename.ends_with(".md") {
            continue;
        }
        if !crate::paths::is_portable_filename(filename) {
            return Err(invalid(
                &path,
                "Use a filename that is portable to Windows.",
            ));
        }
        let name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                invalid(
                    &path,
                    "The command filename must have a non-blank UTF-8 name.",
                )
            })?;
        if !names.insert(name.to_lowercase()) {
            return Err(invalid(
                &path,
                "Command names must be unique without relying on filesystem letter case.",
            ));
        }
        let content =
            fs::read_to_string(&path).map_err(|error| invalid(&path, &display_error(error)))?;
        let description = parse_command(&content).map_err(|detail| invalid(&path, &detail))?;
        commands.push(AgentCommand {
            name: name.to_owned(),
            source_path: path,
            description,
        });
    }
    commands.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(commands)
}

pub(super) fn parse_command(content: &str) -> Result<Option<String>, String> {
    let Some(Frontmatter {
        yaml,
        fields: metadata,
    }) = parse_frontmatter(content)?
    else {
        return Ok(None);
    };
    // Read untyped YAML values first so quoted booleans and nulls cannot be
    // coerced into valid options by typed deserialization.
    if metadata.contains_key("name") {
        return Err("Remove name from command frontmatter; the filename defines the command name in both OpenCode versions.".into());
    }
    for key in ["description", "agent", "model", "variant"] {
        if let Some(value) = metadata.get(key) {
            let text = value
                .value
                .as_str()
                .ok_or_else(|| format!("{key} must be a string."))?;
            if ambiguous_yaml_string(text) && !explicit_string(&yaml, value) {
                return Err(format!(
                    "Quote {key}: dates and base-60 numbers are not strings in OpenCode's YAML parser."
                ));
            }
            if key == "model" && !valid_model_selection(text) {
                return Err("model must use provider/model or provider/model#variant.".into());
            }
            if key != "description" && text.trim().is_empty() {
                return Err(format!("{key} must not be blank when supplied."));
            }
        }
    }
    for key in ["subtask", "subagent"] {
        if metadata
            .get(key)
            .is_some_and(|value| !value.value.is_boolean())
        {
            return Err(format!("{key} must be a boolean, not a string or null."));
        }
    }
    if let (Some(subtask), Some(subagent)) = (metadata.get("subtask"), metadata.get("subagent"))
        && subtask.value != subagent.value
    {
        return Err("subtask and subagent must agree when both are supplied.".into());
    }
    Ok(metadata
        .get("description")
        .and_then(|value| value.value.as_str())
        .map(str::to_owned))
}

fn valid_model_selection(text: &str) -> bool {
    let Some((provider, selection)) = text.split_once('/') else {
        return false;
    };
    let valid_part = |value: &str| !value.trim().is_empty() && !value.contains('#');
    let (model, variant) = selection
        .split_once('#')
        .map_or((selection, None), |(model, variant)| (model, Some(variant)));
    valid_part(provider) && valid_part(model) && variant.is_none_or(valid_part)
}

fn invalid(path: &Path, detail: &str) -> AppError {
    AGENT.invalid(path, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{
        create_directory_link, inspect_directory_link, model::LinkState, remove_directory_link,
    };

    #[test]
    fn rejects_language_headers_that_would_bypass_metadata_validation() {
        for content in [
            "---yaml\nname: hidden-name\n---\nReview",
            "---unknown\nReview",
            "---json\n{\"description\": []}\n---\nReview",
            "--- yaml\nvariant: []\n---\nReview",
        ] {
            assert!(parse_command(content).is_err(), "{content}");
        }
        assert_eq!(parse_command("----\nReview").unwrap(), None);
        assert_eq!(
            parse_command("--- \ndescription: Review\n---\nPrompt").unwrap(),
            Some("Review".into())
        );
    }

    #[test]
    fn validates_the_shared_v1_v2_command_contract() {
        for yaml in [
            "variant: []",
            "subagent: []",
            "subtask: true\nsubagent: false",
            "model: missing-provider",
            "unused: |\ndescription: 2026-01-01",
            "variant: null",
            "name: hidden",
            "description: 2026-01-01",
            "description: 1:20",
            "variant: 42",
        ] {
            assert!(
                parse_command(&format!("---\n{yaml}\n---\nReview")).is_err(),
                "{yaml}"
            );
        }
        for yaml in [
            "variant: high",
            "model: provider/model",
            "subtask: true\nsubagent: true",
            "description: |-\n  2026-01-01",
            "description: '2026-01-01'",
            "description: \"1:20\"",
            "description: |\n  2026-01-01",
            "description: >\n  1:20",
            "custom: keep\nsubtask: false",
        ] {
            assert!(
                parse_command(&format!(
                    "---\n{yaml}\n---\nReview $ARGUMENTS @README.md !`git diff`"
                ))
                .is_ok(),
                "{yaml}"
            );
        }
        assert!(parse_command("---\ndescription: Review\n...\nReview").is_err());
    }

    #[test]
    fn validates_v2_model_variants_before_linking() {
        for model in [
            "provider/model",
            "provider/group/model",
            "provider/model#high",
        ] {
            let command = format!("---\nmodel: '{model}'\n---\nReview changes.");
            assert!(parse_command(&command).is_ok(), "{model}");
        }
        for model in [
            "provider/model#",
            "provider/model#high#low",
            "provider/#high",
            " /model",
            "provider/ #high",
            "provider#/model",
        ] {
            let command = format!("---\nmodel: '{model}'\n---\nReview changes.");
            assert!(
                parse_command(&command)
                    .unwrap_err()
                    .starts_with("model must"),
                "{model}"
            );
        }
    }

    #[test]
    fn rejects_filenames_that_would_make_the_displayed_command_set_incomplete() {
        for filename in [".md", "upper.MD"] {
            let temp = tempfile::tempdir().unwrap();
            let source = AGENT.source_directory(temp.path());
            fs::create_dir_all(&source).unwrap();
            fs::write(source.join("review.md"), "Review").unwrap();
            fs::write(source.join(filename), "Hidden command").unwrap();
            assert!(scan(temp.path()).is_err(), "{filename}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_windows_reserved_filenames_on_unix() {
        let temp = tempfile::tempdir().unwrap();
        let root = AGENT.source_directory(temp.path());
        fs::create_dir_all(&root).unwrap();
        for name in ["aux.md", "review?.md", "COM1.md"] {
            fs::write(root.join(name), "Review").unwrap();
            assert!(scan(temp.path()).is_err(), "{name}");
            fs::remove_file(root.join(name)).unwrap();
        }
    }

    #[test]
    fn scans_sorted_commands_and_preserves_prompt_templates() {
        let repository = tempfile::tempdir().unwrap();
        let root = AGENT.source_directory(repository.path());
        fs::create_dir_all(&root).unwrap();
        let template = "---\ndescription: Review changes\nagent: plan\nsubtask: true\n---\nReview $ARGUMENTS and @README.md.\n!`git diff`\n";
        fs::write(root.join("review.md"), template).unwrap();
        fs::write(root.join("build.md"), "Build the project.").unwrap();
        fs::write(root.join(".gitkeep"), "").unwrap();
        let commands = scan(repository.path()).unwrap();
        assert_eq!(
            commands.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["build", "review"]
        );
        assert_eq!(commands[1].description.as_deref(), Some("Review changes"));
        assert_eq!(
            fs::read_to_string(root.join("review.md")).unwrap(),
            template
        );
    }

    #[test]
    fn rejects_malformed_metadata_and_empty_prompts() {
        for content in [
            "",
            " \n",
            "---\ndescription: Review",
            "---\ndescription: []\n---\nReview",
            "---\ndescription: null\n---\nReview",
            "---\ndescription: true\n---\nReview",
            "---\ndescription: 42\n---\nReview",
            "---\nsubtask: null\n---\nReview",
            "---\nsubtask: yes\n---\nReview",
            "---\nsubtask: 'true'\n---\nReview",
            "---\nagent: plan\nagent: build\n---\nReview",
            "---\nmodel: ' '\n---\nReview",
            "---\ndescription: Review\n---\n ",
        ] {
            assert!(parse_command(content).is_err(), "{content}");
        }
        assert_eq!(
            parse_command("---\ndescription: |\n  Review changes\n---\nReview.")
                .unwrap()
                .as_deref(),
            Some("Review changes\n")
        );
    }

    #[test]
    fn missing_directory_is_optional_but_nested_directories_are_reported() {
        let repository = tempfile::tempdir().unwrap();
        assert!(scan(repository.path()).unwrap().is_empty());
        fs::create_dir_all(AGENT.source_directory(repository.path()).join("nested")).unwrap();
        assert!(scan(repository.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_linked_command_files_and_linked_source_parents() {
        use std::os::unix::fs::symlink;
        let temporary = tempfile::tempdir().unwrap();
        let repository = temporary.path().join("repo");
        let source = AGENT.source_directory(&repository);
        let external = temporary.path().join("external");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir(&external).unwrap();
        fs::write(external.join("review.md"), "Review").unwrap();
        symlink(external.join("review.md"), source.join("review.md")).unwrap();
        assert!(scan(&repository).is_err());
        fs::remove_dir_all(repository.join("commands")).unwrap();
        symlink(&external, repository.join("commands")).unwrap();
        assert!(scan(&repository).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn rejects_a_junction_as_the_source_parent() {
        let temporary = tempfile::tempdir().unwrap();
        let repository = temporary.path().join("repo");
        let external = temporary.path().join("external");
        fs::create_dir_all(&repository).unwrap();
        fs::create_dir_all(external.join("opencode")).unwrap();
        junction::create(&external, repository.join("commands")).unwrap();
        assert!(scan(&repository).is_err());
        junction::delete(repository.join("commands")).unwrap();
    }

    // Runs against symlinks on Unix and junctions on Windows in the native CI matrix.
    #[test]
    fn command_directory_link_tracks_updates_and_unlinks_without_deleting_content() {
        let temporary = tempfile::tempdir().unwrap();
        let repository = temporary.path().join("repo with spaces");
        let source = AGENT.source_directory(&repository);
        let destination = temporary.path().join("config/opencode/commands");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("review.md"), "Review v1").unwrap();
        create_directory_link(&source, &destination).unwrap();
        fs::write(source.join("review.md"), "Review v2").unwrap();
        fs::write(source.join("test.md"), "Test").unwrap();
        assert_eq!(
            fs::read_to_string(destination.join("review.md")).unwrap(),
            "Review v2"
        );
        assert!(destination.join("test.md").is_file());
        fs::rename(&source, source.with_file_name("renamed")).unwrap();
        assert!(matches!(
            inspect_directory_link(&source, &destination).unwrap(),
            LinkState::Broken { .. }
        ));
        remove_directory_link(&source, &destination).unwrap();
        assert!(fs::symlink_metadata(destination).is_err());
        assert!(source.with_file_name("renamed").join("review.md").is_file());
    }
}
