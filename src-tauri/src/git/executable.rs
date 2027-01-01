use crate::error::AppError;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct GitExecutable {
    pub path: PathBuf,
    pub version: String,
}

pub fn validate(path: &Path) -> Result<GitExecutable, AppError> {
    if path.as_os_str().is_empty() {
        return Err(AppError::GitExecutableInvalid {
            detail: "The executable path is empty.".to_string(),
        });
    }

    let output = super::process::output(Command::new(path).arg("--version"), "detect")?;

    if !output.status.success() {
        return Err(AppError::GitExecutableInvalid {
            detail: command_detail(&output.stdout, &output.stderr),
        });
    }

    let version = parse_version(&output.stdout)?;

    Ok(GitExecutable {
        path: path.to_path_buf(),
        version,
    })
}

fn parse_version(stdout: &[u8]) -> Result<String, AppError> {
    String::from_utf8_lossy(stdout)
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| {
            line.strip_prefix("git version ").is_some_and(|version| {
                version
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
            })
        })
        .map(str::to_owned)
        .ok_or_else(|| AppError::GitExecutableInvalid {
            detail: "The selected executable did not return a Git version string.".into(),
        })
}

pub fn detect(saved_path: Option<&Path>) -> Option<GitExecutable> {
    candidates(saved_path)
        .into_iter()
        .find_map(|candidate| validate(&candidate).ok())
}

fn candidates(saved_path: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = saved_path.filter(|path| !path.as_os_str().is_empty()) {
        push_unique(&mut candidates, path.to_path_buf());
    }

    let executable_name = if cfg!(windows) { "git.exe" } else { "git" };
    if let Some(path_value) = env::var_os("PATH") {
        for directory in env::split_paths(&path_value) {
            push_unique(&mut candidates, directory.join(executable_name));
        }
    }

    if cfg!(target_os = "macos") {
        for path in [
            "/usr/bin/git",
            "/opt/homebrew/bin/git",
            "/usr/local/bin/git",
        ] {
            push_unique(&mut candidates, PathBuf::from(path));
        }
    }

    if cfg!(windows) {
        if let Some(program_files) = env::var_os("ProgramFiles") {
            let root = PathBuf::from(program_files);
            push_unique(
                &mut candidates,
                root.join("Git").join("cmd").join("git.exe"),
            );
            push_unique(
                &mut candidates,
                root.join("Git").join("bin").join("git.exe"),
            );
        }
        if let Some(local_app_data) = env::var_os("LocalAppData") {
            push_unique(
                &mut candidates,
                PathBuf::from(local_app_data)
                    .join("Programs")
                    .join("Git")
                    .join("cmd")
                    .join("git.exe"),
            );
        }
    }

    candidates
}

fn push_unique(candidates: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !candidates.iter().any(|existing| existing == &candidate) {
        candidates.push(candidate);
    }
}

fn command_detail(stdout: &[u8], stderr: &[u8]) -> String {
    let stderr_text = String::from_utf8_lossy(stderr).trim().to_string();
    if !stderr_text.is_empty() {
        return crate::error::sanitize_detail(&stderr_text);
    }
    crate::error::sanitize_detail(String::from_utf8_lossy(stdout).trim())
}

pub(crate) fn os_args(values: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    values.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_git_platform_variants_and_rejects_non_git_version_output() {
        for version in [
            "git version 2.50.0",
            "git version 2.50.0.windows.1",
            "git version 2.50.0 (Apple Git-159)",
        ] {
            assert_eq!(parse_version(version.as_bytes()).unwrap(), version);
        }
        for version in [
            "Python 3.12.14",
            "",
            "git version ",
            "git version unknown",
            "unrelated\ngit version 2.50.0",
        ] {
            assert!(parse_version(version.as_bytes()).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_successful_non_git_executable_is_rejected() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("not-git");
        std::fs::write(&path, "#!/bin/sh\nprintf 'Python 3.12.14\\n'\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            validate(&path),
            Err(AppError::GitExecutableInvalid { .. })
        ));
    }
}
