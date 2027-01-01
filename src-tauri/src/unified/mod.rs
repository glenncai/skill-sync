mod agents;
mod catalog;
mod files;
mod model;
mod planner;

use crate::commands::app::{AppSnapshot, build_snapshot};
use crate::config::{self, AppConfig};
use crate::error::{AppError, CommandError, display_error};
use crate::git::{GitRepository, executable};
use model::{Action, ImportInput, Ownership, PlanRow, PlanView, SyncInput};
pub use model::{Agent, ManagedEntry, ProjectBinding, UnifiedView};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, Manager};

fn invalid(detail: impl Into<String>) -> AppError {
    AppError::InvalidInput {
        detail: detail.into(),
    }
}

fn unique(agents: &[Agent]) -> bool {
    agents.iter().collect::<BTreeSet<_>>().len() == agents.len()
}

fn absolute(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
}

pub fn validate_config(config: &AppConfig) -> Result<(), AppError> {
    let mut ids = BTreeSet::new();
    let mut roots = BTreeSet::new();
    let mut destinations = BTreeSet::new();
    let valid = unique(&config.global_agents)
        && config.projects.iter().all(|binding| {
            catalog::valid_id(&binding.id)
                && binding.id != "global"
                && catalog::valid_id(&binding.project_id)
                && ids.insert(binding.id.as_str())
                && absolute(&binding.root)
                && roots.insert(&binding.root)
                && unique(&binding.agents)
        })
        && config.managed.iter().all(|entry| {
            (entry.scope == "global" || ids.contains(entry.scope.as_str()))
                && absolute(&entry.destination)
                && destinations.insert(&entry.destination)
                && match &entry.ownership {
                    Ownership::File { checksum, .. } => {
                        checksum.len() == 64
                            && checksum.bytes().all(|byte| byte.is_ascii_hexdigit())
                    }
                    Ownership::Link { source } => absolute(source),
                }
        });
    if !valid {
        return Err(AppError::ConfigInvalid {
            detail: "Invalid unified synchronization settings.".into(),
        });
    }
    Ok(())
}

pub fn view(config: &AppConfig) -> UnifiedView {
    UnifiedView {
        global_agents: config.global_agents.clone(),
        projects: config.projects.clone(),
        profiles: config
            .repository_path
            .as_deref()
            .and_then(|root| catalog::profiles(root).ok())
            .unwrap_or_default(),
        managed_count: config.managed.len(),
    }
}

fn library(config: &AppConfig) -> Result<GitRepository, AppError> {
    let root = config
        .repository_path
        .as_ref()
        .ok_or(AppError::RepositoryNotConfigured)?;
    let git = executable::detect(config.git_executable.as_deref()).ok_or(AppError::GitNotFound)?;
    GitRepository::open(git, root)
}

fn home(app: &AppHandle) -> Result<PathBuf, AppError> {
    let path = app
        .path()
        .home_dir()
        .map_err(|error| invalid(display_error(error)))?;
    fs::canonicalize(path).map_err(|error| invalid(display_error(error)))
}

fn binding<'a>(
    config: &'a AppConfig,
    id: Option<&str>,
) -> Result<Option<&'a ProjectBinding>, AppError> {
    id.map(|id| {
        config
            .projects
            .iter()
            .find(|binding| binding.id == id)
            .ok_or_else(|| invalid("Project binding not found."))
    })
    .transpose()
}

fn scope_name(id: Option<&str>) -> &str {
    id.unwrap_or("global")
}

fn validate_destinations(
    config: &AppConfig,
    home: &Path,
    project: Option<&Path>,
    scope: &str,
    repository: &Path,
) -> Result<(), AppError> {
    for entry in config.managed.iter().filter(|entry| entry.scope == scope) {
        let valid = Agent::ALL.iter().any(|agent| {
            let locations = agents::locations(*agent, home, project);
            entry.destination == locations.instructions
                || entry.destination.starts_with(locations.skills)
                || locations
                    .commands
                    .is_some_and(|root| entry.destination.starts_with(root))
                || locations
                    .prompts
                    .is_some_and(|root| entry.destination.starts_with(root))
                || (*agent == Agent::ClaudeCode
                    && project.is_some_and(|root| entry.destination == root.join("CLAUDE.md")))
        });
        if !valid
            || entry.destination.starts_with(repository)
            || matches!(&entry.ownership, Ownership::Link { source } if !source.starts_with(repository))
        {
            return Err(invalid(format!(
                "Managed path no longer belongs to a configured destination: {}",
                entry.destination.display()
            )));
        }
    }
    Ok(())
}

fn plan(app: &AppHandle, config: &AppConfig, input: &SyncInput) -> Result<planner::Plan, AppError> {
    if !unique(&input.agents) {
        return Err(invalid("Select each agent once."));
    }
    let project = binding(config, input.binding_id.as_deref())?;
    let home = home(app)?;
    let root = project.map(|binding| binding.root.as_path());
    let scope = scope_name(input.binding_id.as_deref());
    if input.agents.is_empty() {
        let repository = config
            .repository_path
            .as_deref()
            .ok_or(AppError::RepositoryNotConfigured)?;
        validate_destinations(config, &home, root, scope, repository)?;
        return Ok(planner::build(
            Vec::new(),
            Vec::new(),
            &config.managed,
            scope,
            false,
        ));
    }
    let repository = library(config)?;
    validate_destinations(config, &home, root, scope, &repository.root)?;
    if let Some(root) = root {
        let actual = crate::git::repository::project_root(&repository.git, root)?;
        if actual != *root {
            return Err(invalid(
                "The bound project is no longer its own Git checkout.",
            ));
        }
    }
    let source = catalog::scope_path(
        &repository.root,
        project.map(|binding| binding.project_id.as_str()),
    )?;
    let (desired, mut conflicts) = catalog::collect(&source, &home, root, &input.agents)?;
    let desired = desired
        .into_iter()
        .filter(|item| {
            if item.destination.parent().is_some_and(|parent| {
                crate::targets::resolved_path(parent)
                    .is_ok_and(|path| !path.starts_with(&repository.root))
            }) {
                true
            } else {
                conflicts.push(catalog::conflict(
                    &item.resource,
                    item.destination.clone(),
                    "Destination must be outside the library.".into(),
                ));
                false
            }
        })
        .collect();
    Ok(planner::build(
        desired,
        conflicts,
        &config.managed,
        scope,
        false,
    ))
}

fn import_plan(
    app: &AppHandle,
    config: &AppConfig,
    input: &ImportInput,
) -> Result<planner::Plan, AppError> {
    let repository = library(config)?;
    let project = binding(config, input.binding_id.as_deref())?;
    let source = catalog::scope_path(
        &repository.root,
        project.map(|binding| binding.project_id.as_str()),
    )?;
    let desired = catalog::import(
        &source,
        &home(app)?,
        project.map(|binding| binding.root.as_path()),
        input.agent,
    )?;
    Ok(planner::build(
        desired,
        vec![],
        &[],
        scope_name(input.binding_id.as_deref()),
        true,
    ))
}

fn check_token(plan: &planner::Plan, token: &str) -> Result<(), AppError> {
    if plan.view()?.token != token {
        return Err(invalid("Synchronization plan changed. Preview it again."));
    }
    Ok(())
}

pub fn reconcile(app: &AppHandle) -> Result<(), AppError> {
    let mut config = config::load(app)?;
    let inputs = std::iter::once(SyncInput {
        binding_id: None,
        agents: config.global_agents.clone(),
    })
    .chain(config.projects.iter().map(|binding| SyncInput {
        binding_id: Some(binding.id.clone()),
        agents: binding.agents.clone(),
    }))
    .collect::<Vec<_>>();
    let mut problems = Vec::new();
    for input in inputs {
        if input.agents.is_empty()
            && !config
                .managed
                .iter()
                .any(|entry| entry.scope == scope_name(input.binding_id.as_deref()))
        {
            continue;
        }
        match plan(app, &config, &input).and_then(|plan| {
            plan.apply(
                app,
                &mut config,
                scope_name(input.binding_id.as_deref()),
                false,
            )?;
            if plan.has_conflicts() {
                Err(invalid("Some resources conflict; preview synchronization."))
            } else {
                Ok(())
            }
        }) {
            Ok(()) => {}
            Err(error) => problems.push(format!(
                "{}: {}",
                scope_name(input.binding_id.as_deref()),
                error
                    .command_error()
                    .detail
                    .unwrap_or_else(|| error.to_string())
            )),
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(invalid(format!(
            "Git pull completed. Synchronization needs attention: {}",
            problems.join("; ")
        )))
    }
}

#[tauri::command]
pub async fn add_project(
    app: AppHandle,
    path: String,
    project_id: String,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let mut config = config::load(&app)?;
        let repository = library(&config)?;
        if !catalog::valid_id(&project_id) {
            return Err(invalid("Use a lowercase kebab-case project ID.").into());
        }
        let selected =
            fs::canonicalize(Path::new(&path)).map_err(|error| invalid(display_error(error)))?;
        let root = crate::git::repository::project_root(&repository.git, &selected)?;
        if selected != root
            || root.starts_with(&repository.root)
            || repository.root.starts_with(&root)
            || config
                .projects
                .iter()
                .any(|binding| binding.root.starts_with(&root) || root.starts_with(&binding.root))
        {
            return Err(
                invalid("Choose a distinct project checkout root outside the library.").into(),
            );
        }
        let projects = repository.root.join("projects");
        files::real_dir(&projects)?;
        let profile = projects.join(&project_id);
        files::real_dir(&profile)?;
        fs::create_dir_all(&profile).map_err(|error| invalid(display_error(error)))?;
        let mut number = 1;
        while config
            .projects
            .iter()
            .any(|binding| binding.id == format!("project-{number}"))
        {
            number += 1;
        }
        config.projects.push(ProjectBinding {
            id: format!("project-{number}"),
            project_id,
            root,
            agents: Vec::new(),
        });
        config::save(&app, &config)?;
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn remove_project(
    app: AppHandle,
    binding_id: String,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let mut config = config::load(&app)?;
        let project =
            binding(&config, Some(&binding_id))?.ok_or_else(|| invalid("Project not found."))?;
        if !project.agents.is_empty()
            || config.managed.iter().any(|entry| entry.scope == binding_id)
        {
            return Err(invalid(
                "Disable all agents and apply synchronization before removing this binding.",
            )
            .into());
        }
        config.projects.retain(|binding| binding.id != binding_id);
        config::save(&app, &config)?;
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn preview_sync(app: AppHandle, input: SyncInput) -> Result<PlanView, CommandError> {
    crate::operations::run(move || Ok(plan(&app, &config::load(&app)?, &input)?.view()?)).await
}

#[tauri::command]
pub async fn apply_sync(
    app: AppHandle,
    input: SyncInput,
    token: String,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let mut config = config::load(&app)?;
        let plan = plan(&app, &config, &input)?;
        check_token(&plan, &token)?;
        if let Some(id) = &input.binding_id {
            let binding = config
                .projects
                .iter_mut()
                .find(|binding| &binding.id == id)
                .ok_or_else(|| invalid("Project binding not found."))?;
            binding.agents = input.agents;
        } else {
            config.global_agents = input.agents;
        }
        config::save(&app, &config)?;
        plan.apply(
            &app,
            &mut config,
            scope_name(input.binding_id.as_deref()),
            true,
        )?;
        if plan.has_conflicts() {
            return Err(invalid(
                "Compatible resources were applied. Conflicting destinations were preserved.",
            )
            .into());
        }
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn preview_import(app: AppHandle, input: ImportInput) -> Result<PlanView, CommandError> {
    crate::operations::run(move || Ok(import_plan(&app, &config::load(&app)?, &input)?.view()?))
        .await
}

#[tauri::command]
pub async fn apply_import(
    app: AppHandle,
    input: ImportInput,
    token: String,
) -> Result<AppSnapshot, CommandError> {
    crate::operations::run(move || {
        let plan = import_plan(&app, &config::load(&app)?, &input)?;
        check_token(&plan, &token)?;
        plan.apply_import()?;
        if plan.has_conflicts() {
            return Err(invalid(
                "Non-conflicting resources were imported. Conflicting files were preserved.",
            )
            .into());
        }
        build_snapshot(&app).map_err(Into::into)
    })
    .await
}
