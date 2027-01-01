use crate::error::{AppError, display_error};
use command_group::CommandGroup;
use std::io::{Read, Seek, SeekFrom};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub fn output(command: &mut Command, operation: &str) -> Result<Output, AppError> {
    if matches!(operation, "clone" | "pull" | "push") {
        let transfer = crate::operations::GitTransfer::begin();
        run(
            command,
            operation,
            Duration::from_secs(300),
            &transfer.cancelled,
        )
    } else {
        run(
            command,
            operation,
            Duration::from_secs(15),
            &AtomicBool::new(false),
        )
    }
}

fn run(
    command: &mut Command,
    operation: &str,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<Output, AppError> {
    let failure = |error| AppError::GitCommandFailed {
        operation: operation.into(),
        exit_code: None,
        detail: display_error(error),
    };
    if cancelled.load(Ordering::SeqCst) {
        return Err(AppError::OperationCancelled);
    }
    // Files avoid pipe-buffer deadlocks, including helpers that inherit Git's handles.
    let mut stdout = tempfile::tempfile().map_err(failure)?;
    let mut stderr = tempfile::tempfile().map_err(failure)?;
    command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().map_err(failure)?)
        .stderr(stderr.try_clone().map_err(failure)?)
        .env("GIT_TERMINAL_PROMPT", "0");
    let mut group = command.group();
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        group.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = group.spawn().map_err(failure)?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failure(error));
            }
        }
        let stopped = cancelled.load(Ordering::SeqCst);
        if stopped || started.elapsed() >= timeout {
            if let Err(error) = child.kill() {
                if let Some(status) = child.try_wait().map_err(failure)? {
                    break status;
                }
                return Err(failure(error));
            }
            let status = child.wait().map_err(failure)?;
            if status.success() {
                break status;
            }
            return Err(if stopped {
                AppError::OperationCancelled
            } else {
                AppError::OperationTimedOut
            });
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    stdout.seek(SeekFrom::Start(0)).map_err(failure)?;
    stderr.seek(SeekFrom::Start(0)).map_err(failure)?;
    let mut out = Vec::new();
    let mut err = Vec::new();
    // Cap retained output; Git status output larger than this must not look clean.
    const LIMIT: u64 = 8 * 1024 * 1024;
    stdout
        .take(LIMIT + 1)
        .read_to_end(&mut out)
        .map_err(failure)?;
    stderr
        .take(LIMIT + 1)
        .read_to_end(&mut err)
        .map_err(failure)?;
    if out.len() as u64 > LIMIT || err.len() as u64 > LIMIT {
        return Err(AppError::GitCommandFailed {
            operation: operation.into(),
            exit_code: status.code(),
            detail:
                "Git output exceeded the supported size. Inspect this repository with system Git."
                    .into(),
        });
    }
    Ok(Output {
        status,
        stdout: out,
        stderr: err,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeper() -> Command {
        #[cfg(unix)]
        {
            let mut c = Command::new("sh");
            c.args(["-c", "sleep 30"]);
            c
        }
        #[cfg(windows)]
        {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"]);
            c
        }
    }

    #[cfg(windows)]
    #[test]
    fn child_runs_without_console() {
        const MARKER: &str = "SKILL_SYNC_TEST_NO_CONSOLE";
        if std::env::var_os(MARKER).is_some() {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                #[link_name = "GetConsoleCP"]
                fn get_console_cp() -> u32;
            }
            assert_eq!(unsafe { get_console_cp() }, 0);
            return;
        }

        let result = output(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "git::process::tests::child_runs_without_console"])
                .env(MARKER, "1"),
            "test",
        )
        .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    #[test]
    fn times_out_and_reaps_a_process_group() {
        let started = Instant::now();
        assert!(matches!(
            run(
                &mut sleeper(),
                "test",
                Duration::from_millis(100),
                &AtomicBool::new(false)
            ),
            Err(AppError::OperationTimedOut)
        ));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn cancels_a_running_process() {
        let cancelled = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                cancelled.store(true, Ordering::SeqCst);
            });
            assert!(matches!(
                run(&mut sleeper(), "test", Duration::from_secs(30), &cancelled),
                Err(AppError::OperationCancelled)
            ));
        });
    }
}
