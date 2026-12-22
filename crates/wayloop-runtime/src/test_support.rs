//! Temporary projects for tests: the runtime's own and those of the adapters, which enable the
//! feature `test-support` as a development dependency. Not part of a release.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::project::without_local_git;

pub mod ledger;

/// The number of the next temporary project of this process. Tests run in parallel, and two of
/// them may give the same name (a shared helper does): the number keeps their folders apart, so
/// that one never removes the folder another is reading.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder in the temporary folder of the platform with files, emptied first and removed when
/// dropped.
#[derive(Debug)]
pub struct TempProject(PathBuf);

impl TempProject {
    /// A project named `name`, in a folder of its own even when another project of this process
    /// has the same name, holding `files` (path relative to the root, content).
    ///
    /// # Panics
    ///
    /// When the folder or a file cannot be written: a test stops there.
    #[must_use]
    #[expect(
        clippy::unwrap_used,
        reason = "a helper of tests stops at the line that failed"
    )]
    pub fn new(name: &str, files: &[(&str, &[u8])]) -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let root = std::env::temp_dir().join(format!("wayloop-{process}-{number}-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (path, content) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        Self(root)
    }

    /// The root of the project.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.0
    }

    /// `program`, run in the root, with `GIT_CEILING_DIRECTORIES` set to the folder that holds
    /// the root, so that git never finds a repository above the project, the temporary folder
    /// of a machine inside a repository included, and without the variables of
    /// `LOCAL_GIT_VARIABLES`, through `without_local_git`. It reads no configuration of the
    /// person who runs the tests (SPEC-0004 R7, R35): no variable that starts with `WAYLOOP_`,
    /// and `XDG_CONFIG_HOME` at a folder of the project that does not exist, so that no user
    /// file is found.
    #[must_use]
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        without_local_git(&mut command).current_dir(&self.0);
        if let Some(parent) = self.0.parent() {
            command.env("GIT_CEILING_DIRECTORIES", parent);
        }
        for (name, _) in std::env::vars_os() {
            if crate::config::is_configuration_variable(&name) {
                command.env_remove(name);
            }
        }
        command.env(crate::config::XDG_CONFIG_HOME, self.0.join(".no-config"));
        command
    }

    /// Runs git with `args` in the root, as [`command`](Self::command) does, with an identity
    /// and a default branch `main` of its own and no signing.
    ///
    /// # Panics
    ///
    /// When git fails: a test stops there.
    #[expect(
        clippy::unwrap_used,
        reason = "a helper of tests stops at the line that failed"
    )]
    pub fn git(&self, args: &[&str]) {
        let output = self
            .command("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    }
}

/// A project file that `wayloop init` accepts: the approvers, the name of the project, every
/// token budget and the checks of `verify` (SPEC-0002 R53, R78), shared by the tests of `init`
/// of every crate.
pub const FILLED_PROJECT_FILE: &str = "approvers = [\"@maintainer\"]\n\n[project]\nname = \
     \"demo\"\n\n[budgets]\ncouncil = 1000000\nplanning = 1000000\nsprint = 1000000\n\
     milestone = 1000000\nissue = 1000000\n\n[policy]\nverify_checks = [\"rust\"]\n";

impl TempProject {
    /// A git repository named `name` that holds `files` and nothing else, for the tests of
    /// `wayloop init`.
    #[must_use]
    pub fn repository(name: &str, files: &[(&str, &[u8])]) -> Self {
        let project = Self::new(name, files);
        project.git(&["init", "-q"]);
        project
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Whether the envelope of `validate` lists `check` in `diagnostics.checks` and not in
/// `diagnostics.not_done`: the check ran.
#[must_use]
pub fn ran(envelope: &serde_json::Value, check: &str) -> bool {
    let diagnostics = &envelope["diagnostics"];
    let listed = |member: &str| {
        diagnostics[member]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    listed("checks").iter().any(|c| c == check)
        && !listed("not_done").iter().any(|n| n["check"] == check)
}

#[cfg(test)]
mod tests {
    use super::TempProject;

    #[test]
    fn two_projects_of_the_same_name_have_folders_of_their_own() {
        // A race between two tests that built "read-examples" at once (#260): one removed the
        // folder the other was reading.
        let first = TempProject::new("same", &[("a.txt", b"1")]);
        let second = TempProject::new("same", &[("a.txt", b"2")]);
        assert_ne!(first.root(), second.root());
        drop(second);
        assert_eq!(std::fs::read(first.root().join("a.txt")).unwrap(), b"1");
    }
}
