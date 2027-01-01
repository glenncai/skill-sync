use super::model::{LinkKind, LinkState};
use super::{display_path, inspect_link_target};
use crate::error::{AppError, display_error};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

pub fn inspect(source: &Path, destination: &Path) -> Result<LinkState, AppError> {
    inspect_at(source, destination, destination)
}

pub fn inspect_at(
    source: &Path,
    entry: &Path,
    logical_destination: &Path,
) -> Result<LinkState, AppError> {
    let metadata = match fs::symlink_metadata(entry) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LinkState::NotLinked);
        }
        Err(error) => {
            return Err(AppError::LinkInspectionFailed {
                detail: display_error(error),
            });
        }
    };

    if metadata.file_type().is_symlink() {
        let target = fs::read_link(entry).map_err(|error| AppError::LinkInspectionFailed {
            detail: display_error(error),
        })?;
        return inspect_link_target(source, logical_destination, LinkKind::Symlink, target);
    }

    let reason = if metadata.is_dir() {
        "A real directory already exists at the destination."
    } else {
        "A real file already exists at the destination."
    };
    Ok(LinkState::Conflict {
        reason: reason.to_string(),
    })
}

pub fn create(source: &Path, destination: &Path) -> Result<(), AppError> {
    symlink(source, destination).map_err(|error| AppError::LinkCreate {
        destination: display_path(destination),
        detail: display_error(error),
    })
}

pub fn delete(destination: &Path, _kind: LinkKind) -> Result<(), AppError> {
    fs::remove_file(destination).map_err(|error| AppError::LinkRemove {
        destination: display_path(destination),
        detail: display_error(error),
    })
}
