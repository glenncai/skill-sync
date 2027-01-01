use super::invalid;
use crate::error::{AppError, display_error};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

pub fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn regular_file(path: &Path) -> Result<Option<Vec<u8>>, AppError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if crate::links::is_real_file(&metadata) => fs::read(path)
            .map(Some)
            .map_err(|error| invalid(format!("{}: {}", path.display(), display_error(error)))),
        Ok(_) => Err(invalid(format!("Use a regular file: {}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(invalid(format!(
            "{}: {}",
            path.display(),
            display_error(error)
        ))),
    }
}

pub fn real_dir(path: &Path) -> Result<bool, AppError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if crate::links::is_real_directory(&metadata) => Ok(true),
        Ok(_) => Err(invalid(format!("Use a real directory: {}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(invalid(format!(
            "{}: {}",
            path.display(),
            display_error(error)
        ))),
    }
}

pub fn check_parents(path: &Path) -> Result<(), AppError> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(invalid("Use an absolute path without parent traversal."));
    }
    let mut parents = path.ancestors().skip(1).collect::<Vec<_>>();
    parents.reverse();
    for parent in parents {
        if !parent.as_os_str().is_empty() {
            real_dir(parent)?;
        }
    }
    Ok(())
}

pub fn read_tree(root: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, AppError> {
    let mut files = Vec::new();
    collect(root, root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn collect(
    root: &Path,
    directory: &Path,
    files: &mut Vec<(PathBuf, Vec<u8>)>,
) -> Result<(), AppError> {
    if !real_dir(directory)? {
        return Err(invalid(format!(
            "Missing directory: {}",
            directory.display()
        )));
    }
    for entry in fs::read_dir(directory).map_err(|error| invalid(display_error(error)))? {
        let path = entry.map_err(|error| invalid(display_error(error)))?.path();
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| invalid(display_error(error)))?;
        if crate::links::is_real_directory(&metadata) {
            collect(root, &path, files)?;
        } else if crate::links::is_real_file(&metadata) {
            let relative = path
                .strip_prefix(root)
                .map_err(|_| invalid("Invalid resource path."))?;
            files.push((
                relative.to_path_buf(),
                fs::read(&path).map_err(|error| invalid(display_error(error)))?,
            ));
        } else {
            return Err(invalid(format!(
                "Resource contains a link or special file: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

pub fn create_file(path: &Path, bytes: &[u8], executable: bool) -> Result<(), AppError> {
    check_parents(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Missing destination parent."))?;
    fs::create_dir_all(parent).map_err(|error| invalid(display_error(error)))?;
    check_parents(path)?;
    let mut temp =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| invalid(display_error(error)))?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|error| invalid(display_error(error)))?;
    #[cfg(unix)]
    if executable {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(|error| invalid(display_error(error)))?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    temp.persist_noclobber(path).map_err(|error| {
        invalid(format!(
            "{}: {}",
            path.display(),
            display_error(error.error)
        ))
    })?;
    Ok(())
}

pub fn quarantine(path: &Path, expected: &str) -> Result<PathBuf, AppError> {
    check_parents(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Missing destination parent."))?;
    let backup = tempfile::Builder::new()
        .prefix(".skill-sync-recovery-")
        .tempdir_in(parent)
        .map_err(|error| invalid(display_error(error)))?
        .keep();
    let moved = backup.join("entry");
    fs::rename(path, &moved).map_err(|error| invalid(display_error(error)))?;
    if regular_file(&moved)?.is_some_and(|bytes| checksum(&bytes) == expected) {
        Ok(moved)
    } else {
        Err(invalid(format!(
            "Destination changed during synchronization. Preserved at {}",
            moved.display()
        )))
    }
}

pub fn finish_backup(backup: &Path) -> Result<(), AppError> {
    fs::remove_file(backup).map_err(|error| invalid(display_error(error)))?;
    if let Some(parent) = backup.parent() {
        fs::remove_dir(parent).map_err(|error| invalid(display_error(error)))?;
    }
    Ok(())
}

pub fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}
