mod agent_commands;
mod commands;
mod config;
mod error;
mod git;
mod links;
mod operations;
mod paths;
mod skills;
mod targets;
mod unified;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            operations::cancel_operation,
            commands::app::get_app_snapshot,
            commands::app::reset_app_configuration,
            commands::repository::set_existing_repository,
            commands::repository::clone_repository,
            commands::repository::set_git_executable,
            commands::repository::git_pull,
            commands::repository::git_push,
            commands::skills::set_skill_link,
            commands::targets::add_skill_target,
            commands::targets::remove_skill_target,
            commands::agent_commands::set_commands_link,
            unified::add_project,
            unified::remove_project,
            unified::preview_sync,
            unified::apply_sync,
            unified::preview_import,
            unified::apply_import
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        eprintln!("failed to run Skill Sync: {error}");
    }
}
