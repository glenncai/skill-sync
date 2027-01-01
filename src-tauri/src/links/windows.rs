use super::model::{LinkKind, LinkState};
use super::{display_path, inspect_link_target};
use crate::error::{AppError, display_error};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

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

    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        && let Ok(target) = junction::get_target(entry)
    {
        return inspect_link_target(source, logical_destination, LinkKind::Junction, target);
    }

    if metadata.file_type().is_symlink() {
        let target = fs::read_link(entry).map_err(|error| AppError::LinkInspectionFailed {
            detail: display_error(error),
        })?;
        return inspect_link_target(source, logical_destination, LinkKind::Symlink, target);
    }

    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Ok(LinkState::Conflict {
            reason: "An unrecognized Windows reparse point exists at the destination.".to_string(),
        });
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
    junction::create(source, destination).map_err(|error| AppError::LinkCreate {
        destination: display_path(destination),
        detail: display_error(error),
    })
}

pub fn delete(destination: &Path, kind: LinkKind) -> Result<(), AppError> {
    match kind {
        // RemoveDirectory removes the junction entry without touching its target.
        // junction::delete only clears the reparse point and leaves an empty directory.
        LinkKind::Junction => fs::remove_dir(destination).map_err(|error| AppError::LinkRemove {
            destination: display_path(destination),
            detail: display_error(error),
        }),
        LinkKind::Symlink => {
            if let Err(directory_error) = fs::remove_dir(destination) {
                fs::remove_file(destination).map_err(|file_error| AppError::LinkRemove {
                    destination: display_path(destination),
                    detail: format!(
                        "directory removal: {}; file removal: {}",
                        display_error(directory_error),
                        display_error(file_error)
                    ),
                })
            } else {
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{create_directory_link, inspect_directory_link, remove_directory_link};
    use tempfile::tempdir;

    #[test]
    fn junction_lifecycle_keeps_the_source_directory_intact() {
        let temporary = tempdir().expect("temporary directory should be created");
        let source = temporary.path().join("repo").join("skills").join("show-me");
        let destination = temporary.path().join("tool").join("skills").join("show-me");
        fs::create_dir_all(&source).expect("source directory should be created");
        fs::write(source.join("SKILL.md"), "# show me").expect("source file should be written");

        create_directory_link(&source, &destination).expect("junction should be created");
        assert!(matches!(
            inspect_directory_link(&source, &destination),
            Ok(LinkState::Linked {
                kind: LinkKind::Junction
            })
        ));
        remove_directory_link(&source, &destination).expect("junction should be removed");
        assert!(source.join("SKILL.md").is_file());
        assert!(fs::symlink_metadata(&destination).is_err());
        assert!(matches!(
            inspect_directory_link(&source, &destination),
            Ok(LinkState::NotLinked)
        ));
        remove_directory_link(&source, &destination).expect("repeated unlink should be harmless");
        create_directory_link(&source, &destination).expect("the path should be reusable");
        remove_directory_link(&source, &destination).unwrap();
        assert!(fs::symlink_metadata(&destination).is_err());
        assert_eq!(
            fs::read_to_string(source.join("SKILL.md")).unwrap(),
            "# show me"
        );
    }

    #[test]
    fn removes_a_broken_junction_without_removing_the_renamed_source() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let destination = temporary.path().join("commands");
        let renamed = temporary.path().join("renamed");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("review.md"), "Review changes").unwrap();
        create_directory_link(&source, &destination).unwrap();
        fs::rename(&source, &renamed).unwrap();
        assert!(matches!(
            inspect_directory_link(&source, &destination),
            Ok(LinkState::Broken { .. })
        ));
        remove_directory_link(&source, &destination).unwrap();
        assert!(fs::symlink_metadata(&destination).is_err());
        assert_eq!(
            fs::read_to_string(renamed.join("review.md")).unwrap(),
            "Review changes"
        );
        assert!(temporary.path().is_dir());
    }
}
