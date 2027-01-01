use super::catalog::{Desired, Payload, conflict};
use super::files::{check_parents, checksum, create_file, finish_backup, quarantine, regular_file};
use super::{Action, ManagedEntry, Ownership, PlanRow, PlanView, invalid};
use crate::config::{self, AppConfig};
use crate::error::AppError;
use crate::links::{
    create_directory_link, inspect_directory_link, model::LinkState, remove_directory_link,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tauri::AppHandle;

pub struct Step {
    pub row: PlanRow,
    payload: Option<Payload>,
    previous: Option<Ownership>,
}

pub struct Plan {
    steps: Vec<Step>,
}

impl Plan {
    pub fn view(&self) -> Result<PlanView, AppError> {
        let rows = self
            .steps
            .iter()
            .map(|step| step.row.clone())
            .collect::<Vec<_>>();
        let bytes = serde_json::to_vec(&rows).map_err(|error| invalid(error.to_string()))?;
        Ok(PlanView {
            token: checksum(&bytes),
            rows,
        })
    }

    pub fn has_conflicts(&self) -> bool {
        self.steps
            .iter()
            .any(|step| step.row.action == Action::Conflict)
    }

    pub fn apply_import(&self) -> Result<(), AppError> {
        for step in &self.steps {
            if step.row.action == Action::Create
                && let Some(Payload::File { bytes, executable }) = &step.payload
            {
                create_file(&step.row.destination, bytes, *executable)?;
            }
        }
        Ok(())
    }

    pub fn apply(
        &self,
        app: &AppHandle,
        config: &mut AppConfig,
        scope: &str,
        adopt: bool,
    ) -> Result<(), AppError> {
        for step in &self.steps {
            let path = &step.row.destination;
            let action = step.row.action;
            if matches!(action, Action::Conflict | Action::Keep)
                || (action == Action::Adopt && !adopt)
            {
                continue;
            }
            check_parents(path)?;
            let mut backup = None;
            let ownership = match (action, &step.payload, &step.previous) {
                (Action::Create, Some(Payload::File { bytes, executable }), _) => {
                    create_file(path, bytes, *executable)?;
                    Some(Ownership::File {
                        checksum: checksum(bytes),
                        created: true,
                    })
                }
                (Action::Adopt, Some(Payload::File { bytes, .. }), previous) => {
                    let existing = regular_file(path)?
                        .ok_or_else(|| invalid("Destination changed. Preview again."))?;
                    if !same_content(path, &existing, bytes) {
                        return Err(invalid("Destination changed. Preview again."));
                    }
                    Some(Ownership::File {
                        checksum: checksum(&existing),
                        created: matches!(previous, Some(Ownership::File { created: true, .. })),
                    })
                }
                (
                    Action::Update,
                    Some(Payload::File { bytes, executable }),
                    Some(Ownership::File {
                        checksum: expected,
                        created,
                    }),
                ) => {
                    let moved = quarantine(path, expected)?;
                    if let Err(error) = create_file(path, bytes, *executable) {
                        return Err(invalid(format!(
                            "{} Previous file preserved at {}",
                            error,
                            moved.display()
                        )));
                    }
                    backup = Some(moved);
                    Some(Ownership::File {
                        checksum: checksum(bytes),
                        created: *created,
                    })
                }
                (Action::Create | Action::Adopt, Some(Payload::Link(source)), _) => {
                    if action == Action::Create {
                        create_directory_link(source, path)?;
                    } else if !matches!(
                        inspect_directory_link(source, path)?,
                        LinkState::Linked { .. }
                    ) {
                        return Err(invalid("Link changed. Preview again."));
                    }
                    Some(Ownership::Link {
                        source: source.clone(),
                    })
                }
                (Action::Remove, _, Some(Ownership::Link { source })) => {
                    remove_directory_link(source, path)?;
                    None
                }
                (
                    Action::Remove,
                    _,
                    Some(Ownership::File {
                        checksum: expected, ..
                    }),
                ) => {
                    if regular_file(path)?.is_some() {
                        backup = Some(quarantine(path, expected)?);
                    }
                    None
                }
                (Action::Preserve, _, _) => None,
                _ => return Err(invalid("Invalid synchronization operation.")),
            };
            config
                .managed
                .retain(|entry| !(entry.scope == scope && entry.destination == *path));
            if let Some(ownership) = ownership {
                config.managed.push(ManagedEntry {
                    scope: scope.into(),
                    destination: path.clone(),
                    ownership,
                });
            }
            if let Err(error) = config::save(app, config) {
                return Err(invalid(format!(
                    "{}{}",
                    error,
                    backup
                        .as_ref()
                        .map(|path| format!(" Recovery: {}", path.display()))
                        .unwrap_or_default()
                )));
            }
            if let Some(backup) = backup {
                finish_backup(&backup)?;
            }
        }
        Ok(())
    }
}

fn step(
    item: Desired,
    previous: Option<Ownership>,
    action: Action,
    detail: String,
    digest: String,
) -> Step {
    Step {
        row: PlanRow {
            resource: item.resource,
            destination: item.destination,
            action,
            detail,
            checksum: digest,
        },
        payload: Some(item.payload),
        previous,
    }
}

fn blocked(row: PlanRow) -> Step {
    Step {
        row,
        payload: None,
        previous: None,
    }
}

fn same_content(path: &std::path::Path, existing: &[u8], desired: &[u8]) -> bool {
    existing == desired
        || (path.file_name().is_some_and(|name| name == "SKILL.md")
            && super::catalog::equivalent_skill(existing, desired))
}

fn inspect(item: Desired, previous: Option<Ownership>, importing: bool) -> Step {
    let result: Result<(Action, String, String), AppError> = (|| {
        check_parents(&item.destination)?;
        match &item.payload {
            Payload::File { bytes, .. } => {
                let digest = checksum(bytes);
                let existing = regular_file(&item.destination)?;
                if let Some(existing) = existing {
                    let existing_hash = checksum(&existing);
                    if same_content(&item.destination, &existing, bytes) {
                        return Ok((
                            if importing
                                || matches!(&previous, Some(Ownership::File { checksum, .. }) if checksum == &existing_hash)
                            {
                                Action::Keep
                            } else {
                                Action::Adopt
                            },
                            "Equivalent content".into(),
                            format!("{existing_hash}:{digest}"),
                        ));
                    }
                    if !importing
                        && matches!(&previous, Some(Ownership::File { checksum, .. }) if checksum == &existing_hash)
                    {
                        Ok((Action::Update, "Update managed file".into(), digest))
                    } else {
                        Ok((
                            Action::Conflict,
                            "Existing file differs. Preserve it or import it into the library."
                                .into(),
                            existing_hash,
                        ))
                    }
                } else if matches!(&previous, Some(Ownership::Link { .. })) {
                    Ok((
                        Action::Conflict,
                        "Remove the managed link before changing its format.".into(),
                        digest,
                    ))
                } else {
                    Ok((Action::Create, "Create file".into(), digest))
                }
            }
            Payload::Link(source) => match inspect_directory_link(source, &item.destination)? {
                LinkState::Linked { .. } => Ok((
                    if matches!(&previous, Some(Ownership::Link { source: owned }) if owned == source)
                    {
                        Action::Keep
                    } else {
                        Action::Adopt
                    },
                    "Link already points to library".into(),
                    source.to_string_lossy().into_owned(),
                )),
                LinkState::NotLinked | LinkState::Broken { .. } => Ok((
                    Action::Create,
                    "Create directory link".into(),
                    source.to_string_lossy().into_owned(),
                )),
                LinkState::Conflict { reason } => Ok((Action::Conflict, reason, String::new())),
            },
        }
    })();
    match result {
        Ok((action, detail, digest)) => step(item, previous, action, detail, digest),
        Err(error) => blocked(conflict(
            &item.resource,
            item.destination,
            error
                .command_error()
                .detail
                .unwrap_or_else(|| error.to_string()),
        )),
    }
}

fn remove(entry: &ManagedEntry) -> Step {
    let result: Result<(Action, &str), AppError> = (|| {
        check_parents(&entry.destination)?;
        match &entry.ownership {
            Ownership::File { .. }
                if std::fs::symlink_metadata(&entry.destination).is_ok_and(|metadata| {
                    !metadata.is_file() || metadata.file_type().is_symlink()
                }) =>
            {
                Ok((
                    Action::Preserve,
                    "File was replaced; keep the destination and stop managing it.",
                ))
            }
            Ownership::File {
                checksum: expected,
                created,
            } => match regular_file(&entry.destination)? {
                None => Ok((Action::Preserve, "File is already absent.")),
                Some(bytes) if checksum(&bytes) != *expected => Ok((
                    Action::Preserve,
                    "Managed file was edited; keep it and stop managing it.",
                )),
                Some(_) if *created => Ok((Action::Remove, "Remove unchanged managed file.")),
                Some(_) => Ok((
                    Action::Preserve,
                    "Keep the original file and stop managing it.",
                )),
            },
            Ownership::Link { source } => match inspect_directory_link(source, &entry.destination)?
            {
                LinkState::NotLinked => Ok((Action::Preserve, "Link is already absent.")),
                LinkState::Linked { .. } | LinkState::Broken { .. } => {
                    Ok((Action::Remove, "Remove managed link."))
                }
                LinkState::Conflict { .. } => Ok((
                    Action::Preserve,
                    "Link was replaced; keep the destination and stop managing it.",
                )),
            },
        }
    })();
    let (action, detail) =
        result.unwrap_or((Action::Conflict, "Destination cannot be inspected safely."));
    Step {
        row: PlanRow {
            resource: "Managed resource".into(),
            destination: entry.destination.clone(),
            action,
            detail: detail.into(),
            checksum: match &entry.ownership {
                Ownership::File { checksum, .. } => checksum.clone(),
                Ownership::Link { source } => source.to_string_lossy().into_owned(),
            },
        },
        payload: None,
        previous: Some(entry.ownership.clone()),
    }
}

pub fn build(
    desired: Vec<Desired>,
    warnings: Vec<PlanRow>,
    managed: &[ManagedEntry],
    scope: &str,
    importing: bool,
) -> Plan {
    let mut entries: BTreeMap<PathBuf, Desired> = BTreeMap::new();
    let mut blocked_paths = BTreeSet::new();
    let mut steps = warnings.into_iter().map(blocked).collect::<Vec<_>>();
    for item in desired {
        if let Some(existing) = entries.get(&item.destination) {
            if existing.payload != item.payload {
                blocked_paths.insert(item.destination.clone());
                for resource in [&item.resource, &existing.resource] {
                    steps.push(blocked(conflict(
                        resource,
                        item.destination.clone(),
                        "Multiple resources target the same path.".into(),
                    )));
                }
            }
        } else {
            entries.insert(item.destination.clone(), item);
        }
    }
    for (path, item) in &entries {
        if matches!(item.payload, Payload::Link(_))
            && entries
                .keys()
                .any(|other| other != path && other.starts_with(path))
        {
            blocked_paths.insert(path.clone());
            blocked_paths.extend(
                entries
                    .keys()
                    .filter(|other| other.starts_with(path))
                    .cloned(),
            );
            steps.push(blocked(conflict(
                &item.resource,
                path.clone(),
                "A linked skill overlaps another generated resource.".into(),
            )));
        }
    }
    let wanted = entries.keys().cloned().collect::<BTreeSet<_>>();
    for (path, item) in entries {
        if blocked_paths.contains(&path) {
            continue;
        }
        if managed
            .iter()
            .any(|entry| entry.scope != scope && entry.destination == path)
        {
            steps.push(blocked(conflict(
                &item.resource,
                path,
                "Another scope manages this destination.".into(),
            )));
            continue;
        }
        let previous = managed
            .iter()
            .find(|entry| entry.scope == scope && entry.destination == path)
            .map(|entry| entry.ownership.clone());
        steps.push(inspect(item, previous, importing));
    }
    let conflicted: BTreeSet<_> = steps
        .iter()
        .filter(|step| step.row.action == Action::Conflict)
        .map(|step| step.row.resource.clone())
        .collect();
    for step in &mut steps {
        if conflicted.contains(&step.row.resource)
            && matches!(
                step.row.action,
                Action::Create | Action::Update | Action::Adopt
            )
        {
            step.row.action = Action::Conflict;
            step.row.detail = "Another file in this resource conflicts.".into();
        }
    }
    if !importing && !steps.iter().any(|step| step.row.action == Action::Conflict) {
        steps.extend(
            managed
                .iter()
                .filter(|entry| entry.scope == scope && !wanted.contains(&entry.destination))
                .map(remove),
        );
    }
    steps.sort_by(|a, b| a.row.destination.cmp(&b.row.destination));
    Plan { steps }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unified::catalog::file;

    #[test]
    fn import_preserves_conflicting_files_and_creates_only_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let original = root.join("AGENTS.md");
        let new = root.join("skills/demo/SKILL.md");
        std::fs::write(&original, "original").unwrap();
        let plan = build(
            vec![
                file("Instructions", original.clone(), b"new".to_vec()),
                file("Skill", new.clone(), b"skill".to_vec()),
            ],
            Vec::new(),
            &[],
            "global",
            true,
        );
        assert!(plan.has_conflicts());
        plan.apply_import().unwrap();
        assert_eq!(std::fs::read(&original).unwrap(), b"original");
        assert_eq!(std::fs::read(&new).unwrap(), b"skill");
    }

    #[test]
    fn conflicting_skill_attachment_blocks_the_entire_skill() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let attachment = root.join("reference.md");
        let main = root.join("SKILL.md");
        std::fs::write(&attachment, "old").unwrap();
        let plan = build(
            vec![
                file("review", attachment, b"new".to_vec()),
                file("review", main.clone(), b"prompt".to_vec()),
            ],
            vec![],
            &[],
            "global",
            true,
        );
        assert!(plan.has_conflicts());
        plan.apply_import().unwrap();
        assert!(!main.exists());
    }

    #[test]
    fn existing_identical_skill_link_can_be_adopted() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let source = root.join("library/skills/review");
        let destination = root.join("agent/skills/review");
        std::fs::create_dir_all(&source).unwrap();
        create_directory_link(&source, &destination).unwrap();
        let plan = build(
            vec![Desired {
                resource: "review".into(),
                destination,
                payload: Payload::Link(source),
            }],
            vec![],
            &[],
            "global",
            false,
        );
        assert_eq!(plan.view().unwrap().rows[0].action, Action::Adopt);
    }

    #[test]
    fn edited_managed_file_is_not_overwritten_or_removed() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let path = root.join("AGENTS.md");
        std::fs::write(&path, "edited").unwrap();
        let managed = [ManagedEntry {
            scope: "global".into(),
            destination: path.clone(),
            ownership: Ownership::File {
                checksum: checksum(b"previous"),
                created: true,
            },
        }];
        let plan = build(
            vec![file("Instructions", path, b"new".to_vec())],
            vec![],
            &managed,
            "global",
            false,
        );
        assert!(plan.has_conflicts());
        assert_eq!(
            build(vec![], vec![], &managed, "global", false)
                .view()
                .unwrap()
                .rows[0]
                .action,
            Action::Preserve
        );
    }
}
