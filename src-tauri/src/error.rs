use serde::Serialize;
use std::fmt::Display;
use thiserror::Error;

const MAX_DETAIL_CHARS: usize = 1_200;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Another operation is still running.")]
    OperationBusy,

    #[error("The background operation failed.")]
    OperationFailed,

    #[error("The Git operation was cancelled.")]
    OperationCancelled,

    #[error("The Git operation timed out.")]
    OperationTimedOut,

    #[error("Git was not found on this computer.")]
    GitNotFound,

    #[error("The selected Git executable could not be used.")]
    GitExecutableInvalid { detail: String },

    #[error("Git {operation} failed.")]
    GitCommandFailed {
        operation: String,
        exit_code: Option<i32>,
        detail: String,
    },

    #[error("Git authentication failed.")]
    GitAuthenticationFailed { operation: String, detail: String },

    #[error("The selected directory is not a valid Git repository.")]
    RepositoryInvalid { detail: String },

    #[error("The configured repository could not be found.")]
    RepositoryNotFound { path: String },

    #[error("The repository is not configured.")]
    RepositoryNotConfigured,

    #[error("The repository cannot be changed while skills or commands remain linked.")]
    RepositorySwitchBlocked { detail: String },

    #[error("The repository must contain AGENTS.md, skills/, commands/ or projects/.")]
    LibraryDirectoryMissing,

    #[error("The OpenCode commands directory is invalid.")]
    OpenCodeCommandsInvalid { detail: String },

    #[error("The Qoder commands directory is invalid.")]
    QoderCommandsInvalid { detail: String },

    #[error("The skills directory must be a real directory.")]
    SkillsDirectoryInvalid,

    #[error("The repository does not have an origin remote.")]
    OriginRemoteMissing,

    #[error("The repository has uncommitted changes.")]
    RepositoryDirty,

    #[error("The Git push destination changed.")]
    PushDestinationChanged,

    #[error("Pull was blocked because it was not a fast-forward.")]
    PullNotFastForward { detail: String },

    #[error("The repository URL contains embedded credentials.")]
    EmbeddedCredentials,

    #[error("The clone destination is invalid.")]
    CloneDestinationInvalid { detail: String },

    #[error("The application configuration is invalid.")]
    ConfigInvalid { detail: String },

    #[error("The application configuration could not be read.")]
    ConfigRead { detail: String },

    #[error("The application configuration could not be saved.")]
    ConfigWrite { detail: String },

    #[error("The application configuration could not be reset.")]
    ConfigReset { detail: String },

    #[error("The application configuration directory could not be resolved.")]
    ConfigDirectory { detail: String },

    #[error("The home directory could not be resolved.")]
    HomeDirectoryUnavailable { detail: String },

    #[error("The selected skill name is invalid.")]
    InvalidSkillName { name: String },

    #[error("The requested skill was not found.")]
    SkillNotFound { name: String },

    #[error("The selected skill does not have portable Agent Skills metadata.")]
    SkillInvalid { detail: String },

    #[error("The skills directory could not be scanned.")]
    SkillScan { detail: String },

    #[error("The source directory is invalid.")]
    LinkSourceInvalid { detail: String },

    #[error("The link destination could not be inspected safely.")]
    LinkInspectionFailed { detail: String },

    #[error("Skill Sync will not overwrite an existing file, folder, or unrelated link.")]
    LinkConflict { destination: String, reason: String },

    #[error("The link could not be created.")]
    LinkCreate { destination: String, detail: String },

    #[error("The link could not be removed.")]
    LinkRemove { destination: String, detail: String },

    #[error("The requested input is invalid.")]
    InvalidInput { detail: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AppError {
    pub fn command_error(&self) -> CommandError {
        let (code, message, detail) = match self {
            Self::OperationBusy => ("operation_busy", "Wait for the current operation to finish.", None),
            Self::OperationFailed => ("operation_failed", "The background operation failed. Refresh and try again.", None),
            Self::OperationCancelled => ("operation_cancelled", "The operation was cancelled. Refresh to check the repository state.", Some("Cancellation does not undo changes or commits already pushed. A cancelled clone may leave an incomplete destination; inspect it before retrying.".into())),
            Self::OperationTimedOut => ("operation_timed_out", "Git did not finish within the time limit.", Some("Check your network and Git authentication, then refresh. The operation may have partially completed.".into())),
            Self::GitNotFound => (
                "git_not_found",
                "Git was not found. Install Git or choose the Git executable used on this computer.",
                None,
            ),
            Self::GitExecutableInvalid { detail } => (
                "git_executable_invalid",
                "The selected Git executable could not be used. Choose the Git executable used on this computer.",
                Some(detail.clone()),
            ),
            Self::GitCommandFailed {
                operation,
                exit_code,
                detail,
            } => (
                match operation.as_str() {
                    "clone" => "clone_failed",
                    "pull" => "pull_failed",
                    "push" => "push_failed",
                    _ => "git_command_failed",
                },
                match operation.as_str() {
                    "clone" => "Git could not clone the repository.",
                    "pull" => "Git could not pull the repository.",
                    "push" => "Git could not push the repository.",
                    _ => "The Git command failed.",
                },
                Some(format_detail_with_exit_code(detail, *exit_code)),
            ),
            Self::GitAuthenticationFailed { operation, detail } => (
                match operation.as_str() {
                    "clone" => "clone_authentication_failed",
                    "pull" => "pull_authentication_failed",
                    "push" => "push_authentication_failed",
                    _ => "git_authentication_failed",
                },
                "Git authentication failed. Verify that the repository works with your existing Git/SSH configuration.",
                Some(detail.clone()),
            ),
            Self::RepositoryInvalid { detail } => (
                "repository_invalid",
                "The selected directory is not a valid Git repository.",
                Some(detail.clone()),
            ),
            Self::RepositoryNotFound { path } => (
                "repository_not_found",
                "The configured repository could not be found.",
                Some(path.clone()),
            ),
            Self::RepositoryNotConfigured => (
                "repository_not_configured",
                "Choose or clone a repository before continuing.",
                None,
            ),
            Self::RepositorySwitchBlocked { detail } => (
                "repository_switch_blocked",
                "Unlink the active skills and commands from the current repository before switching it.",
                Some(detail.clone()),
            ),
            Self::LibraryDirectoryMissing => (
                "library_directory_missing",
                "The repository is missing AGENTS.md, skills/, commands/ or projects/.",
                Some("Add at least one supported resource at the repository root.".into()),
            ),
            Self::OpenCodeCommandsInvalid { detail } => (
                "opencode_commands_invalid",
                "OpenCode commands could not be loaded. Fix the listed file before enabling the directory.",
                Some(detail.clone()),
            ),
            Self::QoderCommandsInvalid { detail } => (
                "qoder_commands_invalid",
                "Qoder commands could not be loaded. Fix the listed file before enabling the directory.",
                Some(detail.clone()),
            ),
            Self::SkillsDirectoryInvalid => (
                "skills_directory_invalid",
                "The skills directory is not a real directory.",
                Some("Replace skills/ with a real directory or remove it if the library only contains commands.".into()),
            ),
            Self::OriginRemoteMissing => (
                "repository_origin_missing",
                "The repository does not have an origin remote.",
                Some(
                    "Configure an origin remote with system Git, then choose the repository again."
                        .to_string(),
                ),
            ),
            Self::RepositoryDirty => (
                "repository_dirty",
                "Pull is blocked because the repository has uncommitted changes.",
                Some("Commit or discard the changes before pulling.".to_string()),
            ),
            Self::PushDestinationChanged => (
                "push_destination_changed",
                "The Git push destination changed or is unavailable.",
                Some("Review the updated push destination before trying again.".into()),
            ),
            Self::PullNotFastForward { detail } => (
                "pull_not_fast_forward",
                "Pull was blocked because it was not a fast-forward.",
                Some(detail.clone()),
            ),
            Self::EmbeddedCredentials => (
                "embedded_credentials",
                "Credentials embedded in the repository URL are not supported.",
                Some("Configure Git credentials outside Skill Sync.".to_string()),
            ),
            Self::CloneDestinationInvalid { detail } => (
                "clone_destination_invalid",
                "Choose an empty local folder for the repository clone.",
                Some(detail.clone()),
            ),
            Self::ConfigInvalid { detail } => (
                "config_invalid",
                "The Skill Sync configuration is invalid.",
                Some(detail.clone()),
            ),
            Self::ConfigRead { detail } => (
                "config_read_failed",
                "Skill Sync could not read its configuration.",
                Some(detail.clone()),
            ),
            Self::ConfigWrite { detail } => (
                "config_write_failed",
                "Skill Sync could not save its configuration.",
                Some(detail.clone()),
            ),
            Self::ConfigReset { detail } => (
                "config_reset_failed",
                "Skill Sync could not reset its configuration.",
                Some(detail.clone()),
            ),
            Self::ConfigDirectory { detail } => (
                "config_directory_unavailable",
                "Skill Sync could not resolve its configuration directory.",
                Some(detail.clone()),
            ),
            Self::HomeDirectoryUnavailable { detail } => (
                "home_directory_unavailable",
                "Skill Sync could not resolve the home directory for the AI tools.",
                Some(detail.clone()),
            ),
            Self::InvalidSkillName { name } => (
                "invalid_skill_name",
                "The requested skill name is invalid.",
                Some(name.clone()),
            ),
            Self::SkillNotFound { name } => (
                "skill_not_found",
                "The requested skill was not found in the repository.",
                Some(name.clone()),
            ),
            Self::SkillInvalid { detail } => (
                "skill_invalid",
                "This skill needs valid Agent Skills metadata before linking.",
                Some(detail.clone()),
            ),
            Self::SkillScan { detail } => (
                "skill_scan_failed",
                "Skill Sync could not scan the repository skills.",
                Some(detail.clone()),
            ),
            Self::LinkSourceInvalid { detail } => (
                "link_source_invalid",
                "The selected source is not a directory.",
                Some(detail.clone()),
            ),
            Self::LinkInspectionFailed { detail } => (
                "link_inspection_failed",
                "Skill Sync could not inspect a link safely.",
                Some(detail.clone()),
            ),
            Self::LinkConflict {
                destination,
                reason,
            } => (
                "link_conflict",
                "Skill Sync will not overwrite an existing file, folder, or unrelated link.",
                Some(format!("{destination}: {reason}")),
            ),
            Self::LinkCreate {
                destination,
                detail,
            } => (
                "link_create_failed",
                "Skill Sync could not create the link.",
                Some(format!("{destination}: {detail}")),
            ),
            Self::LinkRemove {
                destination,
                detail,
            } => (
                "link_remove_failed",
                "Skill Sync could not remove the link.",
                Some(format!("{destination}: {detail}")),
            ),
            Self::InvalidInput { detail } => (
                "invalid_input",
                "The request contains invalid input.",
                Some(detail.clone()),
            ),
        };

        CommandError {
            code: code.to_string(),
            message: message.to_string(),
            detail: detail.map(|value| sanitize_detail(&value)),
        }
    }
}

impl From<AppError> for CommandError {
    fn from(error: AppError) -> Self {
        error.command_error()
    }
}

pub fn sanitize_detail(value: &str) -> String {
    let redacted = redact_uri_userinfo(value);
    let normalized = redacted.replace('\r', "");
    truncate_chars(&normalized, MAX_DETAIL_CHARS)
}

fn format_detail_with_exit_code(detail: &str, exit_code: Option<i32>) -> String {
    match exit_code {
        Some(code) => format!("exit code {code}: {detail}"),
        None => detail.to_string(),
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut result = value.chars().take(max_chars).collect::<String>();
    if value.chars().count() > max_chars {
        result.push('…');
    }
    result
}

fn redact_uri_userinfo(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;

    while let Some((start, scheme_length)) = next_uri_scheme(&lower, cursor) {
        let authority_start = start + scheme_length;
        let authority_end = lower[authority_start..]
            .find(['/', '\\', ' ', '\n', '\t', '?', '#'])
            .map(|offset| authority_start + offset)
            .unwrap_or(lower.len());
        let authority = &value[authority_start..authority_end];

        if let Some(at_offset) = authority.rfind('@') {
            output.push_str(&value[cursor..authority_start]);
            output.push_str("[REDACTED]@");
            cursor = authority_start + at_offset + 1;
        } else {
            output.push_str(&value[cursor..authority_end]);
            cursor = authority_end;
        }
    }

    output.push_str(&value[cursor..]);
    output
}

fn next_uri_scheme(value: &str, cursor: usize) -> Option<(usize, usize)> {
    [
        "http://", "https://", "ssh://", "git://", "ftp://", "ftps://",
    ]
    .into_iter()
    .filter_map(|scheme| {
        value[cursor..]
            .find(scheme)
            .map(|offset| (cursor + offset, scheme.len()))
    })
    .min_by_key(|(start, _)| *start)
}

pub fn display_error(error: impl Display) -> String {
    sanitize_detail(&error.to_string())
}

#[cfg(test)]
mod tests {
    use super::sanitize_detail;

    #[test]
    fn redacts_http_userinfo_case_insensitively() {
        assert_eq!(
            sanitize_detail("clone failed for HTTPS://user:secret@example.com/skills.git"),
            "clone failed for HTTPS://[REDACTED]@example.com/skills.git"
        );
    }

    #[test]
    fn redacts_ssh_userinfo() {
        assert_eq!(
            sanitize_detail("clone failed for ssh://git:secret@example.com/skills.git"),
            "clone failed for ssh://[REDACTED]@example.com/skills.git"
        );
    }
}
