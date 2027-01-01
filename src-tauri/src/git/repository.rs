use super::executable::{GitExecutable, os_args};
use crate::agent_commands::CommandAgent;
use crate::error::{AppError, display_error, sanitize_detail};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct GitRepository {
    pub root: PathBuf,
    pub git: GitExecutable,
}

#[derive(Debug, Clone)]
pub struct RepositoryStatus {
    pub remote_display: String,
    pub push_destinations: Vec<String>,
    pub branch: Option<String>,
    pub dirty: bool,
    pub changed_file_count: usize,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
}

#[derive(Debug)]
struct GitOutput {
    success: bool,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl GitRepository {
    pub fn validate(git: GitExecutable, selected_path: &Path) -> Result<Self, AppError> {
        let root = discover_root(&git, selected_path)?;
        ensure_origin(&git, &root)?;
        let repository = Self { root, git };
        ensure_library_directory(&repository.root)?;
        Ok(repository)
    }

    // Configured clones must remain usable when a commit removes the last library file.
    pub fn open(git: GitExecutable, selected_path: &Path) -> Result<Self, AppError> {
        let expected =
            fs::canonicalize(selected_path).map_err(|error| AppError::RepositoryInvalid {
                detail: display_error(error),
            })?;
        let root = discover_root(&git, selected_path)?;
        if root != expected {
            return Err(AppError::RepositoryInvalid {
                detail: "The configured directory is no longer its own Git repository. Select the intended repository again; parent repositories will not be used.".into(),
            });
        }
        ensure_origin(&git, &root)?;
        Ok(Self { root, git })
    }

    pub fn status(&self) -> Result<RepositoryStatus, AppError> {
        let branch = self.branch()?;
        let changed_file_count = self.changed_file_count()?;
        let remote_output = run_required(
            &self.git,
            repo_args(&self.root, ["remote", "get-url", "origin"]),
            "status",
        )?;

        let (behind, ahead) = tracking_counts(&self.git, &self.root);

        let remote = remote_output.stdout.trim();
        validate_remote(remote)?;

        Ok(RepositoryStatus {
            remote_display: sanitize_remote_display(remote),
            push_destinations: self
                .push_destination(branch.as_deref())?
                .map_or_else(Vec::new, |(_, urls)| urls),
            branch,
            dirty: changed_file_count > 0,
            changed_file_count,
            ahead,
            behind,
        })
    }

    pub fn pull(&self) -> Result<(), AppError> {
        if self.changed_file_count()? > 0 {
            return Err(AppError::RepositoryDirty);
        }

        if self.branch()?.is_none() {
            return Err(AppError::InvalidInput {
                detail: "Check out a branch before pulling.".into(),
            });
        }
        run_required(
            &self.git,
            repo_args(&self.root, ["pull", "--ff-only"]),
            "pull",
        )?;
        Ok(())
    }

    pub fn push(&self, expected_destinations: &[String]) -> Result<(), AppError> {
        let branch = self.branch()?;
        let Some((remote, destinations)) = self.push_destination(branch.as_deref())? else {
            return Err(AppError::PushDestinationChanged);
        };
        if destinations.is_empty() || destinations != expected_destinations {
            return Err(AppError::PushDestinationChanged);
        }
        run_required(
            &self.git,
            repo_args(&self.root, ["push", "--", &remote]),
            "push",
        )?;
        Ok(())
    }

    fn branch(&self) -> Result<Option<String>, AppError> {
        let output = run_required(
            &self.git,
            repo_args(&self.root, ["branch", "--show-current"]),
            "status",
        )?;
        Ok(non_empty_line(&output.stdout))
    }

    fn changed_file_count(&self) -> Result<usize, AppError> {
        let output = run_required(
            &self.git,
            repo_args(
                &self.root,
                ["status", "--porcelain=v1", "--untracked-files=normal"],
            ),
            "status",
        )?;
        Ok(output
            .stdout
            .lines()
            .filter(|line| !line.is_empty())
            .count())
    }

    fn push_destination(
        &self,
        branch: Option<&str>,
    ) -> Result<Option<(String, Vec<String>)>, AppError> {
        let remote = match branch {
            Some(branch) => {
                let reference = format!("refs/heads/{branch}");
                let output = run_required(
                    &self.git,
                    repo_args(
                        &self.root,
                        ["for-each-ref", "--format=%(push:remotename)", &reference],
                    ),
                    "status",
                )?;
                let remote = git_path_line(&output.stdout);
                if remote.is_empty() {
                    return Ok(None);
                }
                remote.to_owned()
            }
            None => return Ok(None),
        };
        let output = execute(
            &self.git,
            repo_args(
                &self.root,
                ["remote", "get-url", "--push", "--all", "--", &remote],
            ),
            "status",
        )?;
        let urls = if output.success {
            output.stdout.lines().map(sanitize_remote_display).collect()
        } else {
            self.direct_push_urls(&remote)?
        };
        Ok(Some((remote, urls)))
    }

    fn direct_push_urls(&self, remote: &str) -> Result<Vec<String>, AppError> {
        let names = run_required(&self.git, repo_args(&self.root, ["remote"]), "status")?;
        let preview = (1..)
            .map(|number| format!("skill-sync-preview-{number}"))
            .find(|name| !names.stdout.lines().any(|existing| existing == name))
            .expect("a temporary remote name is available");
        // Let Git apply pushInsteadOf even when the configured destination is a raw URL.
        let setting = format!("remote.{preview}.url={remote}");
        let output = run_required(
            &self.git,
            repo_args(&self.root, ["-c", &setting, "remote", "-v"]),
            "status",
        )?;
        Ok(output
            .stdout
            .lines()
            .filter_map(|line| {
                let (name, location) = line.split_once('\t')?;
                if name != preview {
                    return None;
                }
                location
                    .strip_suffix(" (push)")
                    .map(sanitize_remote_display)
            })
            .collect())
    }
}

pub fn clone(
    git: GitExecutable,
    remote: &str,
    destination: &Path,
) -> Result<GitRepository, AppError> {
    validate_remote(remote)?;
    validate_clone_destination(destination)?;

    let args = os_args([
        OsString::from("clone"),
        OsString::from("--"),
        OsString::from(remote),
        destination.as_os_str().to_os_string(),
    ]);
    run_required(&git, args, "clone")?;
    GitRepository::validate(git, destination)
}

pub(crate) fn project_root(git: &GitExecutable, selected_path: &Path) -> Result<PathBuf, AppError> {
    discover_root(git, selected_path)
}

fn discover_root(git: &GitExecutable, selected_path: &Path) -> Result<PathBuf, AppError> {
    let output = execute(
        git,
        os_args([
            OsString::from("-C"),
            selected_path.as_os_str().to_os_string(),
            OsString::from("rev-parse"),
            OsString::from("--show-toplevel"),
        ]),
        "validate",
    )?;
    if !output.success {
        return Err(AppError::RepositoryInvalid {
            detail: output_detail(&output),
        });
    }

    let root_text = git_path_line(&output.stdout);
    if root_text.is_empty() {
        return Err(AppError::RepositoryInvalid {
            detail: "Git did not return the repository root.".to_string(),
        });
    }

    fs::canonicalize(root_text).map_err(|error| AppError::RepositoryInvalid {
        detail: display_error(error),
    })
}

fn git_path_line(output: &str) -> &str {
    if cfg!(windows)
        && let Some(path) = output.strip_suffix("\r\n")
    {
        return path;
    }
    output.strip_suffix('\n').unwrap_or(output)
}

fn ensure_library_directory(root: &Path) -> Result<(), AppError> {
    let mut invalid = None;
    match fs::symlink_metadata(root.join("AGENTS.md")) {
        Ok(metadata) if crate::links::is_real_file(&metadata) => return Ok(()),
        Ok(_) => {
            invalid = Some(AppError::RepositoryInvalid {
                detail: "AGENTS.md must be a regular file, not a symbolic link.".into(),
            });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            invalid = Some(AppError::RepositoryInvalid {
                detail: display_error(error),
            });
        }
    }
    for path in ["projects", "skills"] {
        match real_library_directory(root, &root.join(path)) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                invalid.get_or_insert(error);
            }
        }
    }
    match real_library_directory(root, &root.join("commands")) {
        Ok(true) => {}
        Ok(false) => return Err(invalid.unwrap_or(AppError::LibraryDirectoryMissing)),
        Err(error) => return Err(invalid.unwrap_or(error)),
    }
    for path in ["shared", "claude-code", "copilot", "codex"]
        .into_iter()
        .map(|name| root.join("commands").join(name))
        .chain(
            CommandAgent::ALL
                .into_iter()
                .map(|agent| agent.source_directory(root)),
        )
    {
        match real_library_directory(root, &path) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                invalid.get_or_insert(error);
            }
        }
    }
    Err(invalid.unwrap_or(AppError::LibraryDirectoryMissing))
}

fn real_library_directory(root: &Path, path: &Path) -> Result<bool, AppError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if crate::links::is_real_directory(&metadata) => Ok(true),
        Ok(_) => Err(AppError::RepositoryInvalid {
            detail: format!(
                "{}/ must be a real directory, not a file or symbolic link.",
                path.strip_prefix(root).unwrap_or(path).display(),
            ),
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(AppError::RepositoryInvalid {
            detail: display_error(error),
        }),
    }
}

fn ensure_origin(git: &GitExecutable, root: &Path) -> Result<(), AppError> {
    let output = execute(
        git,
        repo_args(root, ["remote", "get-url", "origin"]),
        "status",
    )?;
    if output.success {
        validate_remote(output.stdout.trim())
    } else {
        Err(AppError::OriginRemoteMissing)
    }
}

fn tracking_counts(git: &GitExecutable, root: &Path) -> (Option<u64>, Option<u64>) {
    let output = match execute(
        git,
        repo_args(
            root,
            ["rev-list", "--left-right", "--count", "@{upstream}...HEAD"],
        ),
        "status",
    ) {
        Ok(output) if output.success => output,
        _ => return (None, None),
    };

    let mut values = output
        .stdout
        .split_whitespace()
        .filter_map(|value| value.parse::<u64>().ok());
    let behind = values.next();
    let ahead = values.next();
    (behind, ahead)
}

fn repo_args<'a>(root: &Path, arguments: impl IntoIterator<Item = &'a str>) -> Vec<OsString> {
    let mut args = vec![OsString::from("-C"), root.as_os_str().to_os_string()];
    args.extend(arguments.into_iter().map(OsString::from));
    args
}

fn execute(
    git: &GitExecutable,
    args: Vec<OsString>,
    operation: &str,
) -> Result<GitOutput, AppError> {
    let output = super::process::output(Command::new(&git.path).args(args), operation)?;

    Ok(GitOutput {
        success: output.status.success(),
        exit_code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn run_required(
    git: &GitExecutable,
    args: Vec<OsString>,
    operation: &str,
) -> Result<GitOutput, AppError> {
    let output = execute(git, args, operation)?;
    if output.success {
        return Ok(output);
    }

    let detail = output_detail(&output);
    let lower_detail = detail.to_ascii_lowercase();
    if lower_detail.contains("authentication failed")
        || lower_detail.contains("could not read username")
        || lower_detail.contains("permission denied (publickey)")
        || lower_detail.contains("terminal prompts disabled")
        || lower_detail.contains("repository not found")
    {
        return Err(AppError::GitAuthenticationFailed {
            operation: operation.to_string(),
            detail,
        });
    }

    if operation == "pull"
        && (lower_detail.contains("not possible to fast-forward")
            || lower_detail.contains("divergent branches"))
    {
        return Err(AppError::PullNotFastForward { detail });
    }

    Err(AppError::GitCommandFailed {
        operation: operation.to_string(),
        exit_code: output.exit_code,
        detail,
    })
}

fn output_detail(output: &GitOutput) -> String {
    let stderr = output.stderr.trim();
    if !stderr.is_empty() {
        return sanitize_detail(stderr);
    }
    sanitize_detail(output.stdout.trim())
}

fn non_empty_line(value: &str) -> Option<String> {
    value
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
}

fn validate_remote(remote: &str) -> Result<(), AppError> {
    if remote.trim().is_empty() {
        return Err(AppError::InvalidInput {
            detail: "The repository URL is required.".to_string(),
        });
    }
    if has_embedded_credentials(remote) {
        return Err(AppError::EmbeddedCredentials);
    }
    Ok(())
}

fn has_embedded_credentials(remote: &str) -> bool {
    let trimmed = remote.trim();
    let lower = trimmed.to_ascii_lowercase();
    let Some(scheme_end) = trimmed.find("://") else {
        return false;
    };

    let scheme = &lower[..scheme_end];
    let authority_start = scheme_end + 3;
    let authority = trimmed[authority_start..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let Some((userinfo, _)) = authority.rsplit_once('@') else {
        return false;
    };

    matches!(scheme, "http" | "https") || userinfo.contains(':')
}

fn validate_clone_destination(destination: &Path) -> Result<(), AppError> {
    if !destination.is_absolute() {
        return Err(AppError::CloneDestinationInvalid {
            detail: "Choose an absolute destination path.".into(),
        });
    }

    match fs::symlink_metadata(destination) {
        Ok(metadata) => {
            if !crate::links::is_real_directory(&metadata) {
                return Err(AppError::CloneDestinationInvalid {
                    detail: "The destination must be a real directory, not a file or link.".into(),
                });
            }
            let mut entries =
                fs::read_dir(destination).map_err(|error| AppError::CloneDestinationInvalid {
                    detail: display_error(error),
                })?;
            if entries
                .next()
                .transpose()
                .map_err(|error| AppError::CloneDestinationInvalid {
                    detail: display_error(error),
                })?
                .is_some()
            {
                return Err(AppError::CloneDestinationInvalid {
                    detail: "The destination directory is not empty.".to_string(),
                });
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Some(parent) = destination
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent).map_err(|create_error| {
                    AppError::CloneDestinationInvalid {
                        detail: display_error(create_error),
                    }
                })?;
            }
        }
        Err(error) => {
            return Err(AppError::CloneDestinationInvalid {
                detail: display_error(error),
            });
        }
    }
    Ok(())
}

pub fn sanitize_remote_display(remote: &str) -> String {
    sanitize_detail(remote)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::executable;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn configured_repository_never_falls_back_to_a_parent_repository() {
        let temp = tempdir().unwrap();
        let outer = temp.path().join("outer");
        let inner = outer.join("library");
        fs::create_dir_all(inner.join("skills")).unwrap();
        run_git(&outer, &["init"]);
        run_git(
            &outer,
            &[
                "remote",
                "add",
                "origin",
                "https://example.invalid/outer.git",
            ],
        );
        run_git(&inner, &["init"]);
        run_git(
            &inner,
            &[
                "remote",
                "add",
                "origin",
                "https://example.invalid/inner.git",
            ],
        );
        let git = executable::detect(None).unwrap();
        let root = GitRepository::validate(git.clone(), &inner.join("skills"))
            .unwrap()
            .root;
        assert_eq!(root, fs::canonicalize(&inner).unwrap());
        GitRepository::open(git.clone(), &root).unwrap();
        fs::remove_dir_all(inner.join(".git")).unwrap();
        assert!(matches!(
            GitRepository::open(git, &root),
            Err(AppError::RepositoryInvalid { .. })
        ));
    }

    #[test]
    fn configured_clone_can_pull_again_after_the_last_command_was_deleted() {
        let temp = tempdir().unwrap();
        let remote = temp.path().join("remote.git");
        let a = temp.path().join("a");
        let b = temp.path().join("b");
        fs::create_dir_all(a.join("commands/opencode")).unwrap();
        fs::write(a.join("commands/opencode/review.md"), "Review").unwrap();
        run_git(
            temp.path(),
            &[
                "init",
                "--bare",
                "--initial-branch=main",
                remote.to_str().unwrap(),
            ],
        );
        run_git(&a, &["init", "--initial-branch=main"]);
        run_git(&a, &["config", "user.name", "Skill Sync Test"]);
        run_git(&a, &["config", "user.email", "test@example.invalid"]);
        run_git(&a, &["add", "."]);
        run_git(&a, &["commit", "-m", "initial"]);
        run_git(&a, &["remote", "add", "origin", remote.to_str().unwrap()]);
        run_git(&a, &["push", "--set-upstream", "origin", "main"]);
        let git = executable::detect(None).unwrap();
        let stored_root = super::clone(git.clone(), remote.to_str().unwrap(), &b)
            .unwrap()
            .root;
        run_git(&a, &["rm", "commands/opencode/review.md"]);
        run_git(&a, &["commit", "-m", "delete last command"]);
        run_git(&a, &["push"]);
        GitRepository::open(git.clone(), &stored_root)
            .unwrap()
            .pull()
            .unwrap();
        assert!(
            !GitRepository::open(git.clone(), &stored_root)
                .unwrap()
                .status()
                .unwrap()
                .dirty
        );
        fs::create_dir_all(a.join("commands/opencode")).unwrap();
        fs::write(a.join("commands/opencode/restored.md"), "Restore").unwrap();
        run_git(&a, &["add", "."]);
        run_git(&a, &["commit", "-m", "restore commands"]);
        run_git(&a, &["push"]);
        // A new command invocation reopens the stored path, just like the IPC handler.
        GitRepository::open(git, &stored_root)
            .unwrap()
            .pull()
            .unwrap();
        assert!(stored_root.join("commands/opencode/restored.md").is_file());
    }

    #[test]
    fn accepts_skills_commands_or_both_and_rejects_missing_library() {
        let temporary = tempdir().unwrap();
        let root = temporary.path();
        assert!(matches!(
            ensure_library_directory(root),
            Err(AppError::LibraryDirectoryMissing)
        ));
        fs::create_dir_all(root.join("commands/opencode")).unwrap();
        ensure_library_directory(root).unwrap();
        fs::remove_dir_all(root.join("commands/opencode")).unwrap();
        fs::create_dir_all(root.join("commands/qoder")).unwrap();
        ensure_library_directory(root).unwrap();
        fs::write(root.join("commands/opencode"), "invalid OpenCode source").unwrap();
        ensure_library_directory(root).unwrap();
        fs::create_dir(root.join("skills")).unwrap();
        ensure_library_directory(root).unwrap();
        fs::remove_dir_all(root.join("commands")).unwrap();
        ensure_library_directory(root).unwrap();
        fs::write(root.join("commands"), "invalid optional commands").unwrap();
        ensure_library_directory(root).unwrap();
        fs::remove_file(root.join("commands")).unwrap();
        fs::remove_dir(root.join("skills")).unwrap();
        fs::write(root.join("skills"), "not a directory").unwrap();
        assert!(matches!(
            ensure_library_directory(root),
            Err(AppError::RepositoryInvalid { .. })
        ));
    }

    #[test]
    fn commands_only_clone_pull_and_push_update_the_linked_commands() {
        for agent in CommandAgent::ALL {
            verify_commands_git_lifecycle(agent);
        }
    }

    fn verify_commands_git_lifecycle(agent: CommandAgent) {
        let temporary = tempdir().unwrap();
        let remote = temporary.path().join("remote.git");
        let source = temporary.path().join("computer-a");
        let clone_path = temporary.path().join("computer-b");
        let destination = temporary.path().join("agent/commands");
        let commands = agent.source_directory(&source);
        let git = executable::detect(None).unwrap();
        run_git(
            temporary.path(),
            &["init", "--bare", remote.to_str().unwrap()],
        );
        fs::create_dir_all(&commands).unwrap();
        fs::write(commands.join("review.md"), "Review v1").unwrap();
        run_git(&source, &["init"]);
        run_git(&source, &["config", "user.name", "Skill Sync Test"]);
        run_git(&source, &["config", "user.email", "test@example.invalid"]);
        run_git(&source, &["add", "."]);
        run_git(&source, &["commit", "-m", "initial commands"]);
        run_git(
            &source,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        run_git(&source, &["push", "--set-upstream", "origin", "HEAD"]);
        let a = GitRepository::validate(git.clone(), &source).unwrap();
        let b = super::clone(git, remote.to_str().unwrap(), &clone_path).unwrap();
        assert!(crate::skills::scan_skills(&clone_path).unwrap().is_empty());
        crate::links::create_directory_link(&agent.source_directory(&clone_path), &destination)
            .unwrap();
        fs::write(commands.join("review.md"), "Review $ARGUMENTS v2").unwrap();
        fs::write(commands.join("test.md"), "Test").unwrap();
        run_git(&source, &["add", "."]);
        run_git(&source, &["commit", "-m", "update commands"]);
        a.push(&a.status().unwrap().push_destinations).unwrap();
        b.pull().unwrap();
        assert_eq!(
            fs::read_to_string(destination.join("review.md")).unwrap(),
            "Review $ARGUMENTS v2"
        );
        assert!(destination.join("test.md").is_file());
        fs::rename(commands.join("review.md"), commands.join("review-diff.md")).unwrap();
        fs::remove_file(commands.join("test.md")).unwrap();
        run_git(&source, &["add", "-A"]);
        run_git(&source, &["commit", "-m", "rename and remove commands"]);
        a.push(&a.status().unwrap().push_destinations).unwrap();
        b.pull().unwrap();
        assert!(!destination.join("review.md").exists());
        assert!(!destination.join("test.md").exists());
        assert!(destination.join("review-diff.md").is_file());
        crate::links::remove_directory_link(&agent.source_directory(&clone_path), &destination)
            .unwrap();
        assert!(
            agent
                .source_directory(&clone_path)
                .join("review-diff.md")
                .is_file()
        );
    }

    #[test]
    fn accepts_a_valid_command_library_even_if_skills_is_invalid() {
        let temp = tempdir().unwrap();
        fs::write(temp.path().join("skills"), "not a directory").unwrap();
        assert!(ensure_library_directory(temp.path()).is_err());
        fs::create_dir_all(temp.path().join("commands/qoder")).unwrap();
        ensure_library_directory(temp.path()).unwrap();
    }

    #[test]
    fn accepts_unified_libraries_even_if_other_sections_are_invalid() {
        for path in [
            "projects",
            "commands/shared",
            "commands/claude-code",
            "commands/copilot",
            "commands/codex",
        ] {
            let temp = tempdir().unwrap();
            fs::create_dir(temp.path().join("AGENTS.md")).unwrap();
            fs::write(temp.path().join("skills"), "not a directory").unwrap();
            fs::create_dir_all(temp.path().join(path)).unwrap();
            ensure_library_directory(temp.path()).unwrap();
        }
        let temp = tempdir().unwrap();
        fs::write(temp.path().join("AGENTS.md"), "shared instructions").unwrap();
        fs::write(temp.path().join("projects"), "not a directory").unwrap();
        ensure_library_directory(temp.path()).unwrap();
    }

    #[test]
    fn rejects_relative_and_linked_clone_destinations_without_touching_the_target() {
        assert!(validate_clone_destination(Path::new("relative")).is_err());
        let temp = tempdir().unwrap();
        let target = temp.path().join("target");
        let destination = temp.path().join("destination");
        fs::create_dir(&target).unwrap();
        crate::links::create_directory_link(&target, &destination).unwrap();
        assert!(validate_clone_destination(&destination).is_err());
        assert!(target.is_dir());
        validate_clone_destination(&target).unwrap();
    }

    #[test]
    fn detached_head_does_not_offer_or_execute_transfers() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        run_git(root, &["init", "--initial-branch=main"]);
        run_git(root, &["config", "user.name", "Skill Sync Test"]);
        run_git(root, &["config", "user.email", "test@example.invalid"]);
        fs::create_dir(root.join("skills")).unwrap();
        fs::write(root.join("skills/library.md"), "test").unwrap();
        run_git(root, &["add", "."]);
        run_git(root, &["commit", "-m", "initial"]);
        run_git(root, &["remote", "add", "origin", "."]);
        run_git(root, &["config", "push.default", "matching"]);
        run_git(root, &["checkout", "--detach"]);
        let repository = GitRepository::validate(executable::detect(None).unwrap(), root).unwrap();
        let status = repository.status().unwrap();
        assert!(status.branch.is_none());
        assert!(status.push_destinations.is_empty());
        assert!(repository.pull().is_err());
        assert!(repository.push(&[".".into()]).is_err());
    }

    #[test]
    fn rejects_embedded_http_credentials() {
        assert!(matches!(
            validate_remote("https://user:secret@example.com/skills.git"),
            Err(AppError::EmbeddedCredentials)
        ));
        assert!(matches!(
            validate_remote("HTTPS://user:secret@example.com/skills.git"),
            Err(AppError::EmbeddedCredentials)
        ));
        assert!(matches!(
            validate_remote("https://example.com/skills.git"),
            Ok(())
        ));
        assert!(matches!(
            validate_remote("git@github.com:user/skills.git"),
            Ok(())
        ));
        assert!(matches!(
            validate_remote("ssh://git:secret@github.com/user/skills.git"),
            Err(AppError::EmbeddedCredentials)
        ));
        assert!(matches!(
            validate_remote("ssh://git@github.com/user/skills.git"),
            Ok(())
        ));
    }

    #[test]
    fn rejects_existing_repository_origin_with_embedded_credentials() {
        let temporary = tempdir().expect("temporary directory should be created");
        let repository = temporary.path().join("repository");
        let git = executable::detect(None).expect("system Git should be available in CI");

        fs::create_dir_all(repository.join("skills").join("foo"))
            .expect("skills directory should be created");
        run_git(&repository, &["init"]);
        run_git(
            &repository,
            &[
                "remote",
                "add",
                "origin",
                "HTTPS://user:secret@example.com/skills.git",
            ],
        );

        assert!(matches!(
            GitRepository::validate(git, &repository),
            Err(AppError::EmbeddedCredentials)
        ));
    }

    #[test]
    fn local_clone_status_dirty_pull_and_push_work_without_global_identity() {
        let temporary = tempdir().expect("temporary directory should be created");
        let remote = temporary.path().join("remote.git");
        let source = temporary.path().join("source");
        let clone_path = temporary.path().join("clone with spaces");
        let git = executable::detect(None).expect("system Git should be available in CI");

        let remote_text = remote.to_string_lossy().into_owned();
        run_git(temporary.path(), &["init", "--bare", remote_text.as_str()]);
        fs::create_dir_all(source.join("skills").join("foo")).expect("source should be created");
        run_git(&source, &["init"]);
        run_git(&source, &["config", "user.name", "Skill Sync Test"]);
        run_git(
            &source,
            &["config", "user.email", "skill-sync-test@example.invalid"],
        );
        fs::write(source.join("skills").join("foo").join("SKILL.md"), "# foo")
            .expect("skill should be written");
        run_git(&source, &["add", "skills/foo/SKILL.md"]);
        run_git(&source, &["commit", "-m", "initial"]);
        run_git(&source, &["remote", "add", "origin", remote_text.as_str()]);
        run_git(&source, &["push", "--set-upstream", "origin", "HEAD"]);

        let repository =
            GitRepository::validate(git.clone(), &source).expect("source should validate");
        let clone =
            super::clone(git, remote_text.as_str(), &clone_path).expect("clone should succeed");
        let clean_status = clone.status().expect("status should succeed");
        assert!(!clean_status.dirty);
        assert_eq!(clean_status.changed_file_count, 0);
        assert!(
            repository
                .status()
                .expect("source status should succeed")
                .branch
                .is_some()
        );

        fs::write(
            clone_path.join("skills").join("foo").join("SKILL.md"),
            "# local change",
        )
        .expect("local change should be written");
        let dirty_status = clone.status().expect("dirty status should succeed");
        assert!(dirty_status.dirty);
        assert_eq!(dirty_status.changed_file_count, 1);
        assert!(matches!(clone.pull(), Err(AppError::RepositoryDirty)));

        run_git(&clone_path, &["config", "user.name", "Skill Sync Test"]);
        run_git(
            &clone_path,
            &["config", "user.email", "skill-sync-test@example.invalid"],
        );
        run_git(&clone_path, &["add", "skills/foo/SKILL.md"]);
        run_git(&clone_path, &["commit", "-m", "local"]);
        clone
            .push(&clone.status().unwrap().push_destinations)
            .expect("push should succeed");
    }

    #[test]
    fn push_rechecks_destinations_and_preserves_git_remote_selection() {
        let temp = tempdir().unwrap();
        let source = temp.path().join("library");
        fs::create_dir_all(source.join("skills/example")).unwrap();
        let origin = temp.path().join("origin.git");
        let fork = temp.path().join("fork.git");
        let mirror = temp.path().join("mirror.git");
        let [origin, fork, mirror] =
            [origin.as_path(), fork.as_path(), mirror.as_path()].map(|path| path.to_str().unwrap());
        for remote in [origin, fork, mirror] {
            run_git(
                temp.path(),
                &["init", "--bare", "--initial-branch=main", remote],
            );
        }
        run_git(&source, &["init", "--initial-branch=main"]);
        run_git(&source, &["config", "user.name", "Skill Sync Test"]);
        run_git(
            &source,
            &["config", "user.email", "skill-sync-test@example.invalid"],
        );
        run_git(&source, &["commit", "--allow-empty", "-m", "Initial"]);
        run_git(&source, &["remote", "add", "origin", origin]);
        run_git(&source, &["push", "--set-upstream", "origin", "main"]);
        run_git(&source, &["remote", "add", "fork", fork]);
        let repository =
            GitRepository::validate(executable::detect(None).unwrap(), &source).unwrap();
        let previous = repository.status().unwrap().push_destinations;
        assert_eq!(previous, [origin]);
        run_git(&source, &["config", "remote.pushDefault", "fork"]);
        run_git(&source, &["commit", "--allow-empty", "-m", "Next"]);
        assert!(matches!(
            repository.push(&previous),
            Err(AppError::PushDestinationChanged)
        ));
        assert_eq!(repository.status().unwrap().push_destinations, [fork]);

        run_git(&source, &["config", "branch.main.pushRemote", "origin"]);
        for url in [fork, mirror] {
            run_git(
                &source,
                &["remote", "set-url", "--add", "--push", "origin", url],
            );
        }
        let status = repository.status().unwrap();
        assert_eq!(status.remote_display, origin);
        assert_eq!(status.push_destinations, [fork, mirror]);
        repository.push(&status.push_destinations).unwrap();
        let current = git_stdout(&source, &["rev-parse", "HEAD"]);
        assert_eq!(git_stdout(Path::new(fork), &["rev-parse", "HEAD"]), current);
        assert_eq!(
            git_stdout(Path::new(mirror), &["rev-parse", "HEAD"]),
            current
        );
        assert_ne!(
            git_stdout(Path::new(origin), &["rev-parse", "HEAD"]),
            current
        );

        run_git(
            &source,
            &["config", "branch.main.pushRemote", "audit:mirror.git"],
        );
        let portable_mirror = mirror.replace('\\', "/");
        let mirror_prefix = portable_mirror.strip_suffix("mirror.git").unwrap();
        run_git(
            &source,
            &[
                "config",
                &format!("url.{mirror_prefix}.pushInsteadOf"),
                "audit:",
            ],
        );
        assert_eq!(
            repository.status().unwrap().push_destinations,
            [portable_mirror]
        );
    }

    #[test]
    fn dirty_check_includes_untracked_files_even_if_git_config_hides_them() {
        let temp = tempdir().unwrap();
        let repository = temp.path();
        fs::create_dir_all(repository.join("skills")).unwrap();
        run_git(repository, &["init"]);
        run_git(repository, &["remote", "add", "origin", "."]);
        run_git(repository, &["config", "status.showUntrackedFiles", "no"]);
        let repo = GitRepository::validate(executable::detect(None).unwrap(), repository).unwrap();
        assert!(!repo.status().unwrap().dirty);
        fs::write(repository.join("untracked.txt"), "new file").unwrap();
        assert!(repo.status().unwrap().dirty);
        assert!(matches!(repo.pull(), Err(AppError::RepositoryDirty)));
    }

    #[cfg(unix)]
    #[test]
    fn reopens_repository_with_a_trailing_space_in_its_path() {
        let temp = tempdir().unwrap();
        let location = temp.path().join("répository with spaces ");
        fs::create_dir_all(location.join("skills")).unwrap();
        run_git(&location, &["init"]);
        run_git(&location, &["remote", "add", "origin", "."]);
        let repo = GitRepository::validate(executable::detect(None).unwrap(), &location).unwrap();
        assert_eq!(repo.root, fs::canonicalize(location).unwrap());
        assert!(GitRepository::open(repo.git, &repo.root).is_ok());
    }

    fn run_git(repository: &Path, arguments: &[&str]) {
        git_stdout(repository, arguments);
    }

    fn git_stdout(repository: &Path, arguments: &[&str]) -> String {
        let mut command = Command::new("git");
        command.args(arguments).env("GIT_TERMINAL_PROMPT", "0");
        command.current_dir(repository);
        let output = command.output().expect("git process should start");
        assert!(
            output.status.success(),
            "git failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
}
