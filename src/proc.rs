//! The one place that spawns a subprocess and captures its output.
//! All args are argv elements. Nothing goes through a shell.

use std::ffi::OsStr;
use std::fmt;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcError {
    /// Program missing or not executable. The message names the program, so
    /// "tmux is not installed" reaches the user as is. `message` is the
    /// `io::Error` text.
    Spawn {
        program: String,
        kind: std::io::ErrorKind,
        message: String,
    },
    Exit {
        program: String,
        code: Option<i32>,
        stderr: String,
    },
    NotUtf8 {
        program: String,
    },
}

impl ProcError {
    pub fn spawn(program: &str, source: &std::io::Error) -> ProcError {
        ProcError::Spawn { program: program.to_string(), kind: source.kind(), message: source.to_string() }
    }

    /// For callers that treat one exit code as an empty result
    /// (`git config --get-regexp` exits 1 when nothing matches).
    pub fn exit_code(&self) -> Option<i32> {
        match self {
            ProcError::Exit { code, .. } => *code,
            _ => None,
        }
    }

    /// The stderr text of a failed exit, empty for the other variants.
    pub fn stderr(&self) -> &str {
        match self {
            ProcError::Exit { stderr, .. } => stderr,
            _ => "",
        }
    }
}

impl fmt::Display for ProcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProcError::Spawn { program, message, .. } => write!(f, "cannot run {program}: {message}"),
            ProcError::Exit { program, code, stderr } => {
                let code = code.map_or_else(|| "a signal".to_string(), |c| format!("code {c}"));
                if stderr.is_empty() {
                    write!(f, "{program} failed with {code}")
                } else {
                    write!(f, "{program} failed with {code}: {stderr}")
                }
            }
            ProcError::NotUtf8 { program } => write!(f, "{program} printed text that is not UTF-8"),
        }
    }
}

/// Variables that point git at another repository than the one at `cwd`.
/// Every call names its repository by `cwd`, so a child never gets them. A
/// git hook sets `GIT_DIR` and `GIT_INDEX_FILE`, so without this the tests
/// that `scripts/check.sh` runs from the pre-push hook would commit into
/// the checkout being pushed. The list is `git rev-parse --local-env-vars`:
/// <https://git-scm.com/docs/git-rev-parse#Documentation/git-rev-parse.txt---local-env-vars>
const REPO_VARS: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

pub fn run<I, S>(program: &str, args: I, cwd: &Path) -> Result<String, ProcError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<_> = args.into_iter().collect();
    #[cfg(test)]
    if let Some(result) = fake::intercept(program, &args, cwd) {
        return result;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place `run` spawns a child; everything else calls `proc::run`"
    )]
    let mut command = Command::new(program);
    for var in REPO_VARS {
        command.env_remove(var);
    }
    let output = command
        .args(&args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|source| ProcError::spawn(program, &source))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail =
            if stderr.is_empty() { String::from_utf8_lossy(&output.stdout).trim().to_string() } else { stderr };
        return Err(ProcError::Exit { program: program.to_string(), code: output.status.code(), stderr: detail });
    }
    String::from_utf8(output.stdout).map_err(|_| ProcError::NotUtf8 { program: program.to_string() })
}

/// A process group of its own keeps it alive when the terminal that started
/// dispatch closes.
pub fn spawn_detached<I, S>(program: &str, args: I, cwd: &Path) -> Result<(), ProcError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<_> = args.into_iter().collect();
    #[cfg(test)]
    if let Some(result) = fake::intercept_spawn(program, &args) {
        return result.map(|_| ());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place `spawn_detached` spawns a child; everything else calls `proc::spawn_detached`"
    )]
    let mut command = Command::new(program);
    command.args(&args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().map(|_| ()).map_err(|source| ProcError::spawn(program, &source))
}

/// The test seam. A test installs a script for its own thread, and `run`
/// answers from it instead of spawning. Each test runs on its own thread, so
/// scripts never leak between tests.
#[cfg(test)]
pub mod fake {
    use super::ProcError;
    use std::cell::RefCell;
    use std::ffi::OsStr;
    use std::path::Path;

    /// One recorded call: `program arg arg ...`.
    pub type Call = String;
    type Script = Box<dyn FnMut(&str) -> Result<String, ProcError>>;

    thread_local! {
        static SCRIPT: RefCell<Option<Script>> = const { RefCell::new(None) };
        static CALLS: RefCell<Vec<Call>> = const { RefCell::new(Vec::new()) };
        static REAL: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }

    /// Runs `programs` for real on this thread, while the script answers the
    /// rest, so a test can drive a real git repository with a fake tmux.
    /// Their calls are not in `calls`. Call it after `install`, which clears it.
    pub fn run_for_real(programs: &[&'static str]) {
        REAL.with(|r| *r.borrow_mut() = programs.to_vec());
    }

    /// Installs `script` for this thread and clears the call log. The script
    /// gets the call as one string and returns its output.
    pub fn install(script: impl FnMut(&str) -> Result<String, ProcError> + 'static) {
        SCRIPT.with(|s| *s.borrow_mut() = Some(Box::new(script)));
        CALLS.with(|c| c.borrow_mut().clear());
        REAL.with(|r| r.borrow_mut().clear());
    }

    pub fn calls() -> Vec<Call> {
        CALLS.with(|c| c.borrow().clone())
    }

    pub fn fail(program: &str, code: i32, stderr: &str) -> ProcError {
        ProcError::Exit { program: program.to_string(), code: Some(code), stderr: stderr.to_string() }
    }

    pub(super) fn intercept<S: AsRef<OsStr>>(
        program: &str,
        args: &[S],
        _cwd: &Path,
    ) -> Option<Result<String, ProcError>> {
        if REAL.with(|r| r.borrow().contains(&program)) {
            return None;
        }
        record(program.to_string(), args)
    }

    pub(super) fn intercept_spawn<S: AsRef<OsStr>>(program: &str, args: &[S]) -> Option<Result<String, ProcError>> {
        record(format!("spawn {program}"), args)
    }

    fn record<S: AsRef<OsStr>>(head: String, args: &[S]) -> Option<Result<String, ProcError>> {
        let mut call = head;
        for a in args {
            call.push(' ');
            call.push_str(&a.as_ref().to_string_lossy());
        }
        SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            let script = s.as_mut()?;
            CALLS.with(|c| c.borrow_mut().push(call.clone()));
            Some(script(&call))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_stdout_and_reports_exit_codes() {
        let out = run("sh", ["-c", "printf hi"], Path::new("/")).expect("ok");
        assert_eq!(out, "hi");
        let err = run("sh", ["-c", "echo bad >&2; exit 3"], Path::new("/")).expect_err("fails");
        assert_eq!(err.exit_code(), Some(3));
        assert_eq!(err.stderr(), "bad");
        assert!(err.to_string().contains("code 3: bad"));
    }

    #[test]
    fn a_failure_with_only_stdout_reports_the_stdout() {
        let err = run("sh", ["-c", "echo '{\"error\":\"no such space\"}'; exit 1"], Path::new("/")).expect_err("fails");
        assert!(err.to_string().contains("no such space"), "{err}");
    }

    #[test]
    fn missing_program_names_it() {
        let err = run("dispatch-no-such-program", ["x"], Path::new("/")).expect_err("fails");
        assert!(matches!(err, ProcError::Spawn { kind: std::io::ErrorKind::NotFound, .. }));
        assert!(err.to_string().contains("dispatch-no-such-program"));
    }
}
