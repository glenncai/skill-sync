pub mod model;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use crate::error::{AppError, display_error};
use model::{LinkKind, LinkState};
use std::fs;
use std::path::{Path, PathBuf};

fn is_linked_entry(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

pub(crate) fn is_real_directory(metadata: &fs::Metadata) -> bool {
    metadata.is_dir() && !is_linked_entry(metadata)
}

pub(crate) fn is_real_file(metadata: &fs::Metadata) -> bool {
    metadata.is_file() && !is_linked_entry(metadata)
}

pub fn inspect_directory_link(source: &Path, destination: &Path) -> Result<LinkState, AppError> {
    platform::inspect(source, destination)
}

pub fn create_directory_link(source: &Path, destination: &Path) -> Result<(), AppError> {
    ensure_source_directory(source)?;
    create_destination_parent(destination)?;

    match inspect_directory_link(source, destination)? {
        LinkState::NotLinked => platform::create(source, destination),
        LinkState::Linked { .. } => Ok(()),
        LinkState::Broken { .. } => {
            remove_directory_link(source, destination)?;
            platform::create(source, destination)
        }
        LinkState::Conflict { reason } => Err(AppError::LinkConflict {
            destination: display_path(destination),
            reason,
        }),
    }
}

pub fn remove_directory_link(source: &Path, destination: &Path) -> Result<(), AppError> {
    remove_link_with(source, destination, |_| {})
}

fn remove_link_with(
    source: &Path,
    destination: &Path,
    before_move: impl FnOnce(&Path),
) -> Result<(), AppError> {
    match inspect_directory_link(source, destination)? {
        LinkState::NotLinked => return Ok(()),
        LinkState::Conflict { reason } => {
            return Err(AppError::LinkConflict {
                destination: display_path(destination),
                reason,
            });
        }
        LinkState::Linked { .. } | LinkState::Broken { .. } => {}
    }

    let failure = |error| AppError::LinkRemove {
        destination: display_path(destination),
        detail: display_error(error),
    };
    let parent = fs::canonicalize(destination.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(failure)?;
    let filename = destination
        .file_name()
        .ok_or_else(|| AppError::InvalidInput {
            detail: "The link destination must have a filename.".into(),
        })?;
    let destination = parent.join(filename);
    // Keep the directory explicitly: TempDir's recursive Drop must never delete an
    // unexpected file/directory moved here by a concurrent destination replacement.
    let quarantine = tempfile::Builder::new()
        .prefix(".skill-sync-unlink-")
        .tempdir_in(&parent)
        .map_err(failure)?
        .keep();
    let moved = quarantine.join("entry");
    before_move(&destination);
    if let Err(error) = fs::rename(&destination, &moved) {
        let _ = fs::remove_dir(&quarantine);
        return Err(failure(error));
    }

    let result = match platform::inspect_at(source, &moved, &destination) {
        Ok(LinkState::Linked { kind } | LinkState::Broken { kind, .. }) => {
            platform::delete(&moved, kind)
        }
        Ok(_) => Err(AppError::LinkConflict {
            destination: display_path(&destination),
            reason: "The destination changed during unlinking.".into(),
        }),
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        return Err(AppError::LinkRemove {
            destination: display_path(&destination),
            detail: format!(
                "{} Preserved the moved entry at {}. Inspect it before restoring it; do not overwrite a new destination.",
                display_error(error),
                display_path(&moved)
            ),
        });
    }
    fs::remove_dir(quarantine).map_err(failure)
}

pub(crate) fn inspect_link_target(
    source: &Path,
    destination: &Path,
    kind: LinkKind,
    raw_target: PathBuf,
) -> Result<LinkState, AppError> {
    let resolved_target = if raw_target.is_absolute() {
        raw_target
    } else {
        destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .join(raw_target)
    };

    // Only an exact source match grants ownership of an unresolved link. Never
    // take over another application's link simply because its target is missing.
    let expected_source = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    match fs::canonicalize(&resolved_target) {
        Ok(actual_target) if actual_target == expected_source => Ok(LinkState::Linked { kind }),
        Err(_) if comparable_path(&resolved_target) == comparable_path(source) => {
            Ok(LinkState::Broken { kind, current_target: Some(resolved_target) })
        }
        Ok(_) => Ok(LinkState::Conflict { reason: "The existing link points to a different location.".into() }),
        Err(_) => Ok(LinkState::Conflict { reason: "The existing link does not point to this source, or its target cannot be resolved safely. It will not be replaced.".into() }),
    }
}

#[cfg(not(windows))]
fn comparable_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

#[cfg(windows)]
fn comparable_path(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::path::{Component, Prefix};
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path.to_path_buf();
    };
    let mut normalized = match prefix.kind() {
        Prefix::VerbatimDisk(disk) => PathBuf::from(format!(r"{}:\", char::from(disk))),
        Prefix::VerbatimUNC(server, share) => {
            let mut base = OsString::from(r"\\");
            base.push(server);
            base.push(r"\");
            base.push(share);
            base.push(r"\");
            PathBuf::from(base)
        }
        _ => return path.to_path_buf(),
    };
    for component in components {
        if component != Component::RootDir {
            normalized.push(component.as_os_str());
        }
    }
    normalized
}

fn ensure_source_directory(source: &Path) -> Result<(), AppError> {
    let metadata = fs::metadata(source).map_err(|error| AppError::LinkSourceInvalid {
        detail: display_error(error),
    })?;
    if !metadata.is_dir() {
        return Err(AppError::LinkSourceInvalid {
            detail: format!("{} is not a directory", display_path(source)),
        });
    }
    Ok(())
}

fn create_destination_parent(destination: &Path) -> Result<(), AppError> {
    if let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| AppError::LinkCreate {
            destination: display_path(destination),
            detail: display_error(error),
        })?;
    }
    Ok(())
}

pub(crate) fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    fn source_and_destination() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temporary = tempdir().expect("temporary directory should be created");
        let source = temporary.path().join("repo").join("skills").join("show-me");
        let destination = temporary
            .path()
            .join("codex")
            .join("skills")
            .join("show-me");
        fs::create_dir_all(&source).expect("source directory should be created");
        fs::write(source.join("SKILL.md"), "# show me").expect("source file should be written");
        (temporary, source, destination)
    }

    #[test]
    fn creates_idempotent_links_and_removes_only_the_link() {
        let (_temporary, source, destination) = source_and_destination();

        assert!(matches!(
            inspect_directory_link(&source, &destination),
            Ok(LinkState::NotLinked)
        ));
        create_directory_link(&source, &destination).expect("link should be created");
        create_directory_link(&source, &destination).expect("second create should be idempotent");
        assert!(matches!(
            inspect_directory_link(&source, &destination),
            Ok(LinkState::Linked { .. })
        ));
        assert_eq!(
            fs::read_to_string(destination.join("SKILL.md"))
                .expect("linked file should be readable"),
            "# show me"
        );

        remove_directory_link(&source, &destination).expect("link should be removed");
        assert!(!destination.exists());
        assert!(source.join("SKILL.md").is_file());
    }

    #[test]
    fn preserves_real_directory_and_file_conflicts() {
        let (_temporary, source, destination) = source_and_destination();
        fs::create_dir_all(&destination).expect("conflicting directory should be created");
        fs::write(destination.join("keep.txt"), "keep")
            .expect("conflicting file should be written");

        let result = create_directory_link(&source, &destination);
        assert!(matches!(result, Err(AppError::LinkConflict { .. })));
        assert_eq!(
            fs::read_to_string(destination.join("keep.txt")).expect("conflict should remain"),
            "keep"
        );

        fs::remove_dir_all(&destination).expect("test directory should be removed");
        fs::write(&destination, "keep file").expect("conflicting file should be written");
        let result = create_directory_link(&source, &destination);
        assert!(matches!(result, Err(AppError::LinkConflict { .. })));
        assert_eq!(
            fs::read_to_string(&destination).expect("conflict should remain"),
            "keep file"
        );
    }

    #[test]
    fn does_not_replace_a_link_to_another_existing_location() {
        let (_temporary, source, destination) = source_and_destination();
        let other_source = destination
            .parent()
            .expect("destination should have a parent")
            .join("other");
        fs::create_dir_all(&other_source).expect("other source should be created");
        fs::write(other_source.join("SKILL.md"), "# other").expect("other file should be written");
        fs::create_dir_all(
            destination
                .parent()
                .expect("destination should have a parent"),
        )
        .expect("destination parent should be created");
        symlink(&other_source, &destination).expect("wrong link should be created");

        let result = create_directory_link(&source, &destination);
        assert!(matches!(result, Err(AppError::LinkConflict { .. })));
        assert_eq!(
            fs::read_to_string(destination.join("SKILL.md")).expect("wrong link should remain"),
            "# other"
        );
    }

    #[test]
    fn preserves_unrelated_broken_links() {
        let (_temporary, source, destination) = source_and_destination();
        fs::create_dir_all(
            destination
                .parent()
                .expect("destination should have a parent"),
        )
        .expect("destination parent should be created");
        symlink(destination.with_file_name("old-location"), &destination)
            .expect("broken link should be created");

        assert!(matches!(
            inspect_directory_link(&source, &destination),
            Ok(LinkState::Conflict { .. })
        ));
        assert!(create_directory_link(&source, &destination).is_err());
        assert!(remove_directory_link(&source, &destination).is_err());
        assert_eq!(
            fs::read_link(&destination).unwrap(),
            destination.with_file_name("old-location")
        );
        assert!(source.join("SKILL.md").is_file());
    }
}

#[cfg(test)]
mod safety_tests {
    use super::*;

    #[test]
    fn canonical_source_remains_owned_after_source_and_repository_disappear() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("library with spaces 資料");
        fs::create_dir_all(repository.join("commands/opencode")).unwrap();
        let repository = fs::canonicalize(repository).unwrap();
        let source = repository.join("commands/opencode");
        fs::write(source.join("review.md"), "Keep source").unwrap();
        let destination = temp.path().join("config/commands");
        create_directory_link(&source, &destination).unwrap();
        let renamed = repository.with_file_name("renamed");
        fs::rename(&repository, &renamed).unwrap();
        assert!(matches!(
            inspect_directory_link(&source, &destination).unwrap(),
            LinkState::Broken { .. }
        ));
        remove_directory_link(&source, &destination).unwrap();
        remove_directory_link(&source, &destination).unwrap();
        assert!(fs::symlink_metadata(&destination).is_err());
        assert_eq!(
            fs::read_to_string(renamed.join("commands/opencode/review.md")).unwrap(),
            "Keep source"
        );
    }

    #[test]
    fn repository_replaced_by_a_file_still_allows_owned_link_cleanup() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("repository");
        let source = repository.join("commands/opencode");
        let destination = temp.path().join("config/commands");
        fs::create_dir_all(&source).unwrap();
        let source = fs::canonicalize(source).unwrap();
        create_directory_link(&source, &destination).unwrap();
        fs::remove_dir_all(&repository).unwrap();
        fs::write(&repository, "Replacement file").unwrap();
        assert!(matches!(
            inspect_directory_link(&source, &destination).unwrap(),
            LinkState::Broken { .. }
        ));
        remove_directory_link(&source, &destination).unwrap();
        assert_eq!(fs::read_to_string(repository).unwrap(), "Replacement file");
        assert!(fs::symlink_metadata(destination).is_err());
    }

    #[test]
    fn preserves_a_file_replacing_the_inspected_link() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("config/commands");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("review.md"), "Source data").unwrap();
        create_directory_link(&source, &destination).unwrap();
        let error = remove_link_with(&source, &destination, |destination| {
            #[cfg(unix)]
            fs::remove_file(destination).unwrap();
            #[cfg(windows)]
            fs::remove_dir(destination).unwrap();
            fs::write(destination, "Unrelated user data").unwrap();
        })
        .unwrap_err();
        assert!(matches!(error, AppError::LinkRemove { .. }));
        let quarantine = fs::read_dir(destination.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".skill-sync-unlink-")
            })
            .unwrap();
        assert_eq!(
            fs::read_to_string(quarantine.join("entry")).unwrap(),
            "Unrelated user data"
        );
        assert_eq!(
            fs::read_to_string(source.join("review.md")).unwrap(),
            "Source data"
        );
        assert!(error.to_string().contains("could not be removed"));
        // Only the test owns this data and may remove it.
        fs::remove_file(quarantine.join("entry")).unwrap();
        fs::remove_dir(quarantine).unwrap();
    }

    #[test]
    fn preserves_a_directory_replacing_the_inspected_link() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("config/commands");
        fs::create_dir_all(&source).unwrap();
        create_directory_link(&source, &destination).unwrap();
        assert!(
            remove_link_with(&source, &destination, |destination| {
                #[cfg(unix)]
                fs::remove_file(destination).unwrap();
                #[cfg(windows)]
                fs::remove_dir(destination).unwrap();
                fs::create_dir(destination).unwrap();
                fs::write(destination.join("keep.txt"), "User directory content").unwrap();
            })
            .is_err()
        );
        let quarantine = fs::read_dir(destination.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".skill-sync-unlink-")
            })
            .unwrap();
        assert_eq!(
            fs::read_to_string(quarantine.join("entry/keep.txt")).unwrap(),
            "User directory content"
        );
        assert!(source.is_dir());
    }

    #[test]
    fn parent_replacement_does_not_delete_a_new_destination() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let parent = temp.path().join("config");
        let renamed = temp.path().join("old-config");
        let destination = parent.join("commands");
        fs::create_dir(&source).unwrap();
        create_directory_link(&source, &destination).unwrap();
        assert!(
            remove_link_with(&source, &destination, |destination| {
                fs::rename(&parent, &renamed).unwrap();
                fs::create_dir(&parent).unwrap();
                fs::write(destination, "New destination").unwrap();
            })
            .is_err()
        );
        assert_eq!(fs::read_to_string(destination).unwrap(), "New destination");
        assert!(matches!(
            inspect_directory_link(&source, &renamed.join("commands")).unwrap(),
            LinkState::Linked { .. }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn moving_a_relative_link_does_not_change_its_ownership_base() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let destination = temp.path().join("config/commands");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir(destination.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("../source", &destination).unwrap();
        remove_directory_link(&source, &destination).unwrap();
        assert!(fs::symlink_metadata(destination).is_err());
        assert!(source.is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn compares_extended_disk_and_unc_paths_without_case_folding() {
        assert_eq!(
            comparable_path(Path::new(r"\\?\C:\repo\commands")),
            Path::new(r"C:\repo\commands")
        );
        assert_eq!(
            comparable_path(Path::new(r"\\?\UNC\server\share\repo")),
            Path::new(r"\\server\share\repo")
        );
        assert_ne!(
            comparable_path(Path::new(r"\\?\C:\repo")),
            Path::new(r"C:\other")
        );
        assert_ne!(
            comparable_path(Path::new(r"\\?\C:\repo")),
            Path::new(r"C:\REPO")
        );
    }
}
