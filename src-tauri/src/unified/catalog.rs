use super::agents::locations;
use super::files::{check_parents, executable, read_tree, real_dir, regular_file};
use super::{Action, Agent, PlanRow, invalid};
use crate::agent_commands::CommandAgent;
use crate::error::{AppError, display_error};
use crate::skills::{scan_skills, validate_skill};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    File { bytes: Vec<u8>, executable: bool },
    Link(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Desired {
    pub resource: String,
    pub destination: PathBuf,
    pub payload: Payload,
}

pub fn file(resource: &str, destination: PathBuf, bytes: Vec<u8>) -> Desired {
    Desired {
        resource: resource.to_owned(),
        destination,
        payload: Payload::File {
            bytes,
            executable: false,
        },
    }
}

pub fn conflict(resource: &str, destination: PathBuf, detail: String) -> PlanRow {
    PlanRow {
        resource: resource.into(),
        destination,
        action: Action::Conflict,
        detail,
        checksum: String::new(),
    }
}

pub fn profiles(repository: &Path) -> Result<Vec<String>, AppError> {
    let projects = repository.join("projects");
    if !real_dir(&projects)? {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(projects).map_err(|error| invalid(display_error(error)))? {
        let entry = entry.map_err(|error| invalid(display_error(error)))?;
        if crate::links::is_real_directory(
            &fs::symlink_metadata(entry.path()).map_err(|error| invalid(display_error(error)))?,
        ) && let Some(name) = entry.file_name().to_str()
            && valid_id(name)
        {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
        && crate::paths::is_portable_filename(id)
}

pub fn scope_path(repository: &Path, project_id: Option<&str>) -> Result<PathBuf, AppError> {
    if let Some(id) = project_id {
        if !valid_id(id) {
            return Err(invalid("Invalid project profile ID."));
        }
        let root = repository.join("projects");
        real_dir(&root)?;
        let scope = root.join(id);
        if !real_dir(&scope)? {
            return Err(invalid(format!("Project profile is missing: {id}")));
        }
        Ok(scope)
    } else {
        Ok(repository.to_path_buf())
    }
}

#[derive(Debug)]
struct Document {
    fields: BTreeMap<String, Value>,
    body: String,
}

fn parse(bytes: &[u8]) -> Result<Document, AppError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| invalid(display_error(error)))?
        .trim_start_matches('\u{feff}');
    let Some(first) = text.lines().next() else {
        return Err(invalid("Empty resource."));
    };
    if first.trim_end() != "---" {
        return Ok(Document {
            fields: BTreeMap::new(),
            body: text.to_owned(),
        });
    }
    let mut offset = text.find('\n').map_or(text.len(), |i| i + 1);
    let start = offset;
    for line in text[start..].split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']).trim_end() == "---" {
            let options = serde_saphyr::options! { no_schema: true, strict_booleans: true };
            let raw = &text[start..offset];
            let fields = if raw.trim().is_empty() {
                BTreeMap::new()
            } else {
                serde_saphyr::from_str_with_options(raw, options)
                    .map_err(|error| invalid(display_error(error)))?
            };
            return Ok(Document {
                fields,
                body: text[offset + line.len()..].to_owned(),
            });
        }
        offset += line.len();
    }
    Err(invalid("Missing closing frontmatter delimiter."))
}

pub fn equivalent_skill(left: &[u8], right: &[u8]) -> bool {
    match (parse(left), parse(right)) {
        (Ok(left), Ok(right)) => left.fields == right.fields && left.body == right.body,
        _ => false,
    }
}

fn render(document: &Document) -> Vec<u8> {
    let mut text = String::from("---\n");
    for (key, value) in &document.fields {
        text.push_str(&format!("{}: {}\n", Value::String(key.clone()), value));
    }
    text.push_str("---\n");
    text.push_str(&document.body);
    text.into_bytes()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Overlay {
    #[serde(default)]
    set: BTreeMap<String, Value>,
    #[serde(default)]
    remove: Vec<String>,
}

fn overlay(
    scope: &Path,
    agent: Agent,
    kind: &str,
    name: &str,
    bytes: &[u8],
) -> Result<Option<Vec<u8>>, AppError> {
    let path = scope
        .join(".skill-sync/overrides")
        .join(agent.id())
        .join(kind)
        .join(format!("{name}.yaml"));
    check_parents(&path)?;
    let Some(patch) = regular_file(&path)? else {
        return Ok(None);
    };
    let patch = std::str::from_utf8(&patch).map_err(|error| invalid(display_error(error)))?;
    let patch: Overlay = serde_saphyr::from_str_with_options(
        patch,
        serde_saphyr::options! { no_schema: true, strict_booleans: true },
    )
    .map_err(|error| invalid(display_error(error)))?;
    let mut doc = parse(bytes)?;
    for name in patch.remove {
        doc.fields.remove(&name);
    }
    doc.fields.extend(patch.set);
    if kind == "skills"
        && (doc.fields.get("name").and_then(Value::as_str) != Some(name)
            || !doc
                .fields
                .get("description")
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty() && text.chars().count() <= 1024))
    {
        return Err(invalid(
            "Overlay must preserve a matching skill name and valid description.",
        ));
    }
    Ok(Some(render(&doc)))
}

pub fn collect(
    scope: &Path,
    home: &Path,
    project: Option<&Path>,
    agents: &[Agent],
) -> Result<(Vec<Desired>, Vec<PlanRow>), AppError> {
    let mut desired = Vec::new();
    let mut conflicts = Vec::new();
    let instructions = regular_file(&scope.join("AGENTS.md"))?;
    let skills = scan_skills(scope)?;
    for agent in agents {
        let target = locations(*agent, home, project);
        if let Some(bytes) = &instructions {
            desired.push(file(
                "AGENTS.md",
                target.instructions.clone(),
                bytes.clone(),
            ));
            if *agent == Agent::ClaudeCode
                && let Some(root) = project
            {
                desired.push(file(
                    "AGENTS.md",
                    root.join("CLAUDE.md"),
                    b"@AGENTS.md\n".to_vec(),
                ));
            }
        }
        for skill in &skills {
            let label = format!("{} ({})", skill.name, agent.id());
            let mut destination = target.skills.join(&skill.name);
            let result = (|| {
                if *agent == Agent::Qoder
                    && project.is_some()
                    && fs::symlink_metadata(locations(*agent, home, None).skills.join(&skill.name))
                        .is_ok()
                {
                    return Err(invalid(
                        "A global Qoder skill has this name; rename the project skill to avoid shadowing.",
                    ));
                }
                validate_skill(skill)?;
                let tree = read_tree(&skill.source_path)?;
                let source = tree
                    .iter()
                    .find(|(path, _)| path == Path::new("SKILL.md"))
                    .ok_or_else(|| invalid("Missing SKILL.md."))?;
                let patched = overlay(scope, *agent, "skills", &skill.name, &source.1)?;
                let content = patched.as_deref().unwrap_or(&source.1);
                if matches!(agent, Agent::OpenCode | Agent::GithubCopilot)
                    && agents.contains(&Agent::Codex)
                    && patched.is_none()
                    && overlay(scope, Agent::Codex, "skills", &skill.name, &source.1)?.is_none()
                {
                    destination = locations(Agent::Codex, home, project)
                        .skills
                        .join(&skill.name);
                }
                let document = parse(content)?;
                let foreign = document
                    .fields
                    .keys()
                    .filter(|key| !skill_field(*agent, key))
                    .cloned()
                    .collect::<Vec<_>>();
                if !foreign.is_empty() {
                    return Err(invalid(format!(
                        "Review agent-specific metadata: {}. Use an explicit override if needed.",
                        foreign.join(", ")
                    )));
                }
                if project.is_none()
                    && patched.is_none()
                    && !fs::symlink_metadata(&destination)
                        .is_ok_and(|metadata| crate::links::is_real_directory(&metadata))
                {
                    desired.push(Desired {
                        resource: label.clone(),
                        destination: destination.clone(),
                        payload: Payload::Link(skill.source_path.clone()),
                    });
                } else {
                    for (relative, bytes) in tree {
                        let bytes = if relative == Path::new("SKILL.md") {
                            patched.clone().unwrap_or(bytes)
                        } else {
                            bytes
                        };
                        desired.push(Desired {
                            resource: label.clone(),
                            destination: destination.join(&relative),
                            payload: Payload::File {
                                bytes,
                                executable: executable(&skill.source_path.join(relative)),
                            },
                        });
                    }
                }
                Ok::<(), AppError>(())
            })();
            if let Err(error) = result {
                conflicts.push(conflict(
                    &label,
                    destination,
                    error
                        .command_error()
                        .detail
                        .unwrap_or_else(|| error.to_string()),
                ));
            }
        }
        collect_commands(scope, *agent, &target, &mut desired, &mut conflicts)?;
    }
    Ok((desired, conflicts))
}

fn portable_field(field: &str) -> bool {
    matches!(
        field,
        "name" | "description" | "license" | "compatibility" | "metadata"
    )
}

fn skill_field(agent: Agent, field: &str) -> bool {
    portable_field(field)
        || match agent {
            Agent::ClaudeCode => matches!(
                field,
                "disallowed-tools"
                    | "model"
                    | "context"
                    | "agent"
                    | "disable-model-invocation"
                    | "user-invocable"
                    | "argument-hint"
                    | "hooks"
                    | "paths"
                    | "arguments"
            ),
            Agent::GithubCopilot => matches!(field, "disable-model-invocation" | "user-invocable"),
            Agent::OpenCode => field == "disable-model-invocation",
            _ => false,
        }
}

fn flat_commands(root: &Path) -> Result<Vec<(String, Vec<u8>)>, AppError> {
    check_parents(root)?;
    if !real_dir(root)? {
        return Ok(Vec::new());
    }
    let mut commands: Vec<(String, Vec<u8>)> = Vec::new();
    for entry in fs::read_dir(root).map_err(|error| invalid(display_error(error)))? {
        let entry = entry.map_err(|error| invalid(display_error(error)))?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("md") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|name| valid_id(name))
            .ok_or_else(|| invalid(format!("Use a portable command name: {}", path.display())))?;
        let bytes = regular_file(&path)?.ok_or_else(|| invalid("Command disappeared."))?;
        commands.push((name.into(), bytes));
    }
    commands.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(commands)
}

fn shared_document(bytes: &[u8]) -> Result<Document, AppError> {
    let doc = parse(bytes)?;
    if doc.fields.len() != 1
        || !doc
            .fields
            .get("description")
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty() && text.chars().count() <= 1024)
        || doc.body.trim().is_empty()
    {
        return Err(invalid(
            "Shared commands require a non-empty description and prompt. Keep other fields in an agent-specific command.",
        ));
    }
    if doc.body.contains("$ARGUMENTS")
        || doc.body.contains("${")
        || doc.body.contains("!`")
        || doc
            .body
            .split_whitespace()
            .any(|word| word.starts_with('@') && word.len() > 1)
        || doc
            .body
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'$' && pair[1].is_ascii_digit())
    {
        return Err(invalid(
            "Argument expansion, file references, and shell interpolation require an agent-specific command.",
        ));
    }
    Ok(doc)
}

fn native_commands(
    scope: &Path,
    agent: Agent,
) -> Result<Vec<(String, PathBuf, Vec<u8>)>, AppError> {
    let root = scope.join("commands").join(agent.id());
    let native = match agent {
        Agent::OpenCode => Some(CommandAgent::OpenCode),
        Agent::Qoder => Some(CommandAgent::Qoder),
        _ => None,
    };
    if let Some(native) = native {
        return native
            .scan(scope)?
            .into_iter()
            .map(|command| {
                let path = command
                    .source_path
                    .strip_prefix(&root)
                    .map_err(|_| invalid("Invalid command path."))?
                    .to_path_buf();
                let bytes = regular_file(&command.source_path)?
                    .ok_or_else(|| invalid("Command disappeared."))?;
                Ok((command.name, path, bytes))
            })
            .collect();
    }
    if agent == Agent::ClaudeCode {
        check_parents(&root)?;
        if !real_dir(&root)? {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for (relative, bytes) in read_tree(&root)? {
            if relative.extension().and_then(|value| value.to_str()) != Some("md") {
                continue;
            }
            let name = relative
                .with_extension("")
                .components()
                .map(|part| {
                    part.as_os_str()
                        .to_str()
                        .filter(|name| valid_id(name))
                        .map(str::to_owned)
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| invalid("Use portable Claude command names."))?
                .join(":");
            items.push((name, relative, bytes));
        }
        return Ok(items);
    }
    flat_commands(&root).map(|items| {
        items
            .into_iter()
            .map(|(name, bytes)| {
                let path = PathBuf::from(format!("{name}.md"));
                (name, path, bytes)
            })
            .collect()
    })
}

fn collect_commands(
    scope: &Path,
    agent: Agent,
    target: &super::agents::Locations,
    desired: &mut Vec<Desired>,
    conflicts: &mut Vec<PlanRow>,
) -> Result<(), AppError> {
    let native = native_commands(scope, agent)?;
    let names = native
        .iter()
        .map(|(name, _, _)| name.clone())
        .collect::<BTreeSet<_>>();
    for (name, bytes) in flat_commands(&scope.join("commands/shared"))? {
        if names.contains(&name) {
            continue;
        }
        let result =
            (|| {
                shared_document(&bytes)?;
                let patched = overlay(scope, agent, "commands", &name, &bytes)?;
                let doc = parse(patched.as_deref().unwrap_or(&bytes))?;
                if !doc
                    .fields
                    .get("description")
                    .and_then(Value::as_str)
                    .is_some_and(|value| !value.trim().is_empty() && value.chars().count() <= 1024)
                {
                    return Err(invalid(
                        "Command override must preserve a valid description.",
                    ));
                }
                if doc.fields.iter().any(|(field, value)| {
                    field != "description" && !command_field(agent, field, value)
                }) {
                    return Err(invalid(
                        "Unsupported command override field. Use a native command instead.",
                    ));
                }
                deploy_shared(&name, doc, agent, target, desired)
            })();
        if let Err(error) = result {
            conflicts.push(conflict(
                &format!("Command: {name}"),
                target
                    .commands
                    .clone()
                    .unwrap_or_else(|| target.skills.clone()),
                error
                    .command_error()
                    .detail
                    .unwrap_or_else(|| error.to_string()),
            ));
        }
    }
    for (name, relative, bytes) in native {
        let label = format!("Command: {name}");
        if let Some(root) = &target.commands {
            parse(&bytes)?;
            desired.push(file(&label, root.join(relative), bytes));
        } else if agent == Agent::GithubCopilot
            && let Some(root) = &target.prompts
        {
            desired.push(file(&label, root.join(format!("{name}.prompt.md")), bytes));
        } else {
            match shared_document(&bytes)
                .and_then(|doc| deploy_shared(&name, doc, agent, target, desired))
            {
                Ok(()) => {}
                Err(error) => {
                    conflicts.push(conflict(&label, target.skills.clone(), error.to_string()))
                }
            }
        }
    }
    Ok(())
}

fn command_field(agent: Agent, field: &str, value: &Value) -> bool {
    match (agent, field) {
        (Agent::OpenCode, "subtask" | "subagent") => value.is_boolean(),
        (Agent::OpenCode, "agent" | "model" | "variant")
        | (Agent::Qoder, "name")
        | (Agent::ClaudeCode, "model" | "argument-hint") => {
            value.as_str().is_some_and(|text| !text.trim().is_empty())
        }
        (Agent::ClaudeCode, "allowed-tools") => {
            value.is_string()
                || value
                    .as_array()
                    .is_some_and(|items| items.iter().all(Value::is_string))
        }
        _ => false,
    }
}

fn deploy_shared(
    name: &str,
    mut doc: Document,
    agent: Agent,
    target: &super::agents::Locations,
    desired: &mut Vec<Desired>,
) -> Result<(), AppError> {
    let label = format!("Command: {name}");
    if let Some(root) = &target.commands {
        if agent == Agent::ClaudeCode {
            doc.fields
                .insert("disable-model-invocation".into(), Value::Bool(true));
        }
        let destination = root.join(format!("{name}.md"));
        let bytes = render(&doc);
        let native = match agent {
            Agent::OpenCode => Some(CommandAgent::OpenCode),
            Agent::Qoder => Some(CommandAgent::Qoder),
            _ => None,
        };
        if let Some(native) = native {
            let content =
                std::str::from_utf8(&bytes).map_err(|error| invalid(display_error(error)))?;
            native.validate_content(&destination, content)?;
        }
        desired.push(file(&label, destination, bytes));
    } else {
        if let Some(root) = &target.prompts {
            desired.push(file(
                &label,
                root.join(format!("{name}.prompt.md")),
                render(&doc),
            ));
        }
        doc.fields.insert("name".into(), Value::String(name.into()));
        if agent == Agent::GithubCopilot {
            doc.fields
                .insert("disable-model-invocation".into(), Value::Bool(true));
        }
        let root = target.skills.join(name);
        desired.push(file(&label, root.join("SKILL.md"), render(&doc)));
        if agent == Agent::Codex {
            desired.push(file(
                &label,
                root.join("agents/openai.yaml"),
                b"policy:\n  allow_implicit_invocation: false\n".to_vec(),
            ));
        }
    }
    Ok(())
}

pub fn import(
    scope: &Path,
    home: &Path,
    project: Option<&Path>,
    agent: Agent,
) -> Result<Vec<Desired>, AppError> {
    let target = locations(agent, home, project);
    let mut desired = Vec::new();
    let instructions = if target.instructions.exists() {
        target.instructions.clone()
    } else if agent == Agent::ClaudeCode {
        project.map_or(target.instructions.clone(), |root| root.join("CLAUDE.md"))
    } else if agent == Agent::GithubCopilot {
        project.map_or(target.instructions.clone(), |root| {
            root.join(".github/copilot-instructions.md")
        })
    } else {
        target.instructions.clone()
    };
    check_parents(&instructions)?;
    if let Some(bytes) = regular_file(&instructions)? {
        desired.push(file("AGENTS.md", scope.join("AGENTS.md"), bytes));
    }
    check_parents(&target.skills)?;
    if real_dir(&target.skills)? {
        for entry in fs::read_dir(&target.skills).map_err(|error| invalid(display_error(error)))? {
            let entry = entry.map_err(|error| invalid(display_error(error)))?;
            let path = entry.path();
            let Some(name) = entry
                .file_name()
                .to_str()
                .filter(|name| valid_id(name))
                .map(str::to_owned)
            else {
                continue;
            };
            if !crate::links::is_real_directory(
                &fs::symlink_metadata(&path).map_err(|error| invalid(display_error(error)))?,
            ) {
                continue;
            }
            if !path.join("SKILL.md").is_file() {
                continue;
            }
            for (relative, bytes) in read_tree(&path)? {
                let bytes = if relative == Path::new("SKILL.md") {
                    let mut doc = parse(&bytes)?;
                    let native = doc
                        .fields
                        .iter()
                        .filter(|(key, _)| !portable_field(key))
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect::<BTreeMap<_, _>>();
                    if native.is_empty() {
                        bytes
                    } else {
                        for key in native.keys() {
                            doc.fields.remove(key);
                        }
                        let patch =
                            serde_json::to_vec_pretty(&serde_json::json!({ "set": native }))
                                .map_err(|error| invalid(display_error(error)))?;
                        let destination = scope
                            .join(".skill-sync/overrides")
                            .join(agent.id())
                            .join("skills")
                            .join(format!("{name}.yaml"));
                        desired.push(file(&name, destination, patch));
                        render(&doc)
                    }
                } else {
                    bytes
                };
                desired.push(Desired {
                    resource: name.clone(),
                    destination: scope.join("skills").join(&name).join(&relative),
                    payload: Payload::File {
                        bytes,
                        executable: executable(&path.join(relative)),
                    },
                });
            }
        }
    }
    if let Some(commands) = target.commands {
        check_parents(&commands)?;
        let linked_to_library = matches!(
            crate::links::inspect_directory_link(
                &scope.join("commands").join(agent.id()),
                &commands
            )?,
            crate::links::model::LinkState::Linked { .. }
        );
        if !linked_to_library && real_dir(&commands)? {
            for (relative, bytes) in read_tree(&commands)? {
                if relative.extension().and_then(|value| value.to_str()) != Some("md") {
                    continue;
                }
                let name = relative
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .unwrap_or("");
                if !valid_id(name) {
                    continue;
                }
                let target =
                    if relative.components().count() == 1 && shared_document(&bytes).is_ok() {
                        scope.join("commands/shared").join(&relative)
                    } else {
                        scope.join("commands").join(agent.id()).join(&relative)
                    };
                desired.push(file(&format!("Command: {name}"), target, bytes));
            }
        }
    }
    if let Some(prompts) = target.prompts {
        check_parents(&prompts)?;
        if real_dir(&prompts)? {
            for (relative, bytes) in read_tree(&prompts)? {
                let Some(name) = relative
                    .to_str()
                    .and_then(|path| path.strip_suffix(".prompt.md"))
                    .filter(|name| valid_id(name))
                else {
                    continue;
                };
                let destination = if shared_document(&bytes).is_ok() {
                    scope.join("commands/shared")
                } else {
                    scope.join("commands").join(agent.id())
                };
                desired.push(file(
                    &format!("Command: {name}"),
                    destination.join(format!("{name}.md")),
                    bytes,
                ));
            }
        }
    }
    Ok(desired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materializes_shared_commands_in_native_formats() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let library = root.join("library");
        let project = root.join("project");
        fs::create_dir_all(library.join("commands/shared")).unwrap();
        fs::create_dir(&project).unwrap();
        fs::write(library.join("AGENTS.md"), "Instructions").unwrap();
        fs::write(
            library.join("commands/shared/review.md"),
            "---\ndescription: Review changes\n---\nReview.",
        )
        .unwrap();
        let (desired, conflicts) = collect(&library, &root, Some(&project), &Agent::ALL).unwrap();
        assert!(conflicts.is_empty());
        for path in [
            ".opencode/commands/review.md",
            ".qoder/commands/review.md",
            ".claude/commands/review.md",
            ".agents/skills/review/SKILL.md",
            ".github/prompts/review.prompt.md",
            ".github/skills/review/SKILL.md",
            "AGENTS.md",
        ] {
            assert!(
                desired
                    .iter()
                    .any(|item| item.destination == project.join(path)),
                "{path}"
            );
        }
    }

    #[test]
    fn generated_commands_use_native_metadata_validation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let library = root.join("library");
        let shared = library.join("commands/shared");
        let overrides = library.join(".skill-sync/overrides/opencode/commands");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&overrides).unwrap();
        fs::write(
            shared.join("review.md"),
            "---\ndescription: Review\n---\nReview changes.",
        )
        .unwrap();
        fs::write(overrides.join("review.yaml"), "set:\n  model: sonnet\n").unwrap();
        let (desired, conflicts) = collect(
            &library,
            &root,
            Some(&root.join("checkout")),
            &[Agent::OpenCode],
        )
        .unwrap();
        assert!(desired.is_empty());
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].detail.contains("provider/model"));
    }

    #[test]
    fn shared_commands_reject_agent_specific_expansion() {
        for body in [
            "Do $ARGUMENTS",
            "Do $1",
            "Run !`echo hi`",
            "Read @src/main.rs",
            "Review ${selection}",
        ] {
            assert!(
                shared_document(format!("---\ndescription: Review\n---\n{body}").as_bytes())
                    .is_err()
            );
        }
        assert!(shared_document(b"---\ndescription: Review\n---\nReview changes.").is_ok());
    }

    #[test]
    fn metadata_override_preserves_body_and_name() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let path = root.join(".skill-sync/overrides/claude-code/skills");
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("review.yaml"),
            "set:\n  model: sonnet\nremove: [metadata]\n",
        )
        .unwrap();
        let original = b"---\nname: review\ndescription: Review changes\nmetadata: {}\n---\nReview carefully.\n";
        let patched = overlay(&root, Agent::ClaudeCode, "skills", "review", original)
            .unwrap()
            .unwrap();
        let doc = parse(&patched).unwrap();
        assert_eq!(doc.body, "Review carefully.\n");
        assert_eq!(doc.fields["model"], Value::String("sonnet".into()));
        assert!(!doc.fields.contains_key("metadata"));
        assert!(
            overlay(&root, Agent::Codex, "skills", "review", original)
                .unwrap()
                .is_none()
        );
        fs::write(path.join("review.yaml"), "set:\n  name: other\n").unwrap();
        assert!(overlay(&root, Agent::ClaudeCode, "skills", "review", original).is_err());
    }

    #[test]
    fn import_extracts_agent_metadata_without_copying_the_skill_body() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let profile = root.join("profile");
        let checkout = root.join("checkout");
        let skill = checkout.join(".claude/skills/review");
        fs::create_dir_all(&skill).unwrap();
        let original =
            b"---\nname: review\ndescription: Review\nmodel: sonnet\n---\nReview changes.\n";
        fs::write(skill.join("SKILL.md"), original).unwrap();
        let desired = import(&profile, &root, Some(&checkout), Agent::ClaudeCode).unwrap();
        for item in desired {
            if let Payload::File { bytes, executable } = item.payload {
                super::super::files::create_file(&item.destination, &bytes, executable).unwrap();
            }
        }
        let base = fs::read(profile.join("skills/review/SKILL.md")).unwrap();
        assert!(!parse(&base).unwrap().fields.contains_key("model"));
        let rendered = overlay(&profile, Agent::ClaudeCode, "skills", "review", &base)
            .unwrap()
            .unwrap();
        assert!(equivalent_skill(original, &rendered));
    }

    #[test]
    fn project_resources_do_not_use_global_library_contents() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let profile = root.join("projects/backend");
        let checkout = root.join("checkout");
        fs::create_dir_all(&profile).unwrap();
        fs::write(root.join("AGENTS.md"), "Global rules").unwrap();
        fs::write(profile.join("AGENTS.md"), "Project rules").unwrap();
        let (desired, conflicts) = collect(
            &profile,
            &root,
            Some(&checkout),
            &[Agent::OpenCode, Agent::ClaudeCode],
        )
        .unwrap();
        assert!(conflicts.is_empty());
        assert!(
            desired
                .iter()
                .any(|item| item.destination == checkout.join("AGENTS.md")
                    && item.payload
                        == (Payload::File {
                            bytes: b"Project rules".to_vec(),
                            executable: false
                        }))
        );
        assert!(
            desired
                .iter()
                .any(|item| item.destination == checkout.join("CLAUDE.md"))
        );
    }
}
