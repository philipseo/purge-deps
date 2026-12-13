use std::collections::{BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::presets::LOCKFILES;

/// Why a matched path is kept instead of deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The folder has its own `.git`, e.g. a worktree checked out into `dist/`.
    GitRepository,
    /// The path is, or contains, a file tracked by git.
    Tracked,
    /// The path is inside a git repository, but `git ls-files` did not run.
    GitUnavailable,
}

impl Keep {
    pub fn reason(self) -> &'static str {
        match self {
            Self::GitRepository => "contains a .git",
            Self::Tracked => "contains files tracked by git",
            Self::GitUnavailable => "inside a git repository, but git ls-files failed",
        }
    }
}

/// Answers whether a matched path may be deleted, caching `git ls-files`
/// per repository.
///
/// Example: in a repo where `dist/index.js` is committed, `dist` is kept.
#[derive(Default)]
pub struct Guard {
    tracked: HashMap<PathBuf, Option<BTreeSet<PathBuf>>>,
}

/// Result of [`Guard::check`] for a path that may be deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allow {
    Untracked,
    /// A lockfile tracked by git, deleted because it was asked for by name.
    TrackedLockfile,
}

impl Guard {
    pub fn check(&mut self, path: &Path, is_dir: bool) -> Result<Allow, Keep> {
        if is_dir && path.join(".git").symlink_metadata().is_ok() {
            return Err(Keep::GitRepository);
        }

        // Without a real parent path the repository cannot be found, so keep it.
        let Some(path) = real_parent(path) else {
            return Err(Keep::GitUnavailable);
        };
        let Some(root) = repository_root(&path) else {
            return Ok(Allow::Untracked);
        };
        let Some(tracked) = self
            .tracked
            .entry(root.clone())
            .or_insert_with(|| tracked_files(&root))
        else {
            return Err(Keep::GitUnavailable);
        };

        let is_tracked = if is_dir {
            tracked
                .range(path.clone()..)
                .next()
                .is_some_and(|first| first.starts_with(&path))
        } else {
            tracked.contains(&path)
        };
        if !is_tracked {
            return Ok(Allow::Untracked);
        }
        if !is_dir && is_lockfile(&path) {
            return Ok(Allow::TrackedLockfile);
        }
        Err(Keep::Tracked)
    }
}

fn is_lockfile(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| LOCKFILES.contains(&name))
}

/// Resolve the parent folder but keep the last component as is, so a
/// symlink is checked as the link itself.
fn real_parent(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    Some(std::fs::canonicalize(parent).ok()?.join(name))
}

/// Nearest folder above `path` that has a `.git` file or folder.
fn repository_root(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .find(|dir| dir.join(".git").symlink_metadata().is_ok())
        .map(Path::to_path_buf)
}

fn tracked_files(root: &Path) -> Option<BTreeSet<PathBuf>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let listed = String::from_utf8(output.stdout).ok()?;
    Some(
        listed
            .split('\0')
            .filter(|name| !name.is_empty())
            .map(|name| root.join(name))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .expect("git");
        assert!(status.success(), "git {args:?}");
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        dir
    }

    fn commit_all(dir: &Path) {
        git(dir, &["add", "-A"]);
        git(
            dir,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--no-verify",
                "-m",
                "t",
            ],
        );
    }

    #[test]
    fn keeps_folder_with_its_own_git() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("dist").join(".git")).unwrap();

        let result = Guard::default().check(&dir.path().join("dist"), true);

        assert_eq!(result, Err(Keep::GitRepository));
    }

    #[test]
    fn keeps_folders_and_files_tracked_by_git() {
        let dir = repo();
        let root = dir.path();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(root.join("dist").join("index.js"), "x").unwrap();
        fs::write(root.join("notes"), "x").unwrap();
        commit_all(root);
        fs::create_dir_all(root.join("build")).unwrap();
        fs::write(root.join("build").join("out.js"), "x").unwrap();
        fs::create_dir_all(root.join("dist-old")).unwrap();

        let mut guard = Guard::default();

        assert_eq!(guard.check(&root.join("dist"), true), Err(Keep::Tracked));
        assert_eq!(guard.check(&root.join("notes"), false), Err(Keep::Tracked));
        assert_eq!(guard.check(&root.join("build"), true), Ok(Allow::Untracked));
        assert_eq!(
            guard.check(&root.join("dist-old"), true),
            Ok(Allow::Untracked)
        );
    }

    #[test]
    fn deletes_tracked_lockfiles_asked_for_by_name() {
        let dir = repo();
        fs::write(dir.path().join("pnpm-lock.yaml"), "x").unwrap();
        commit_all(dir.path());

        let result = Guard::default().check(&dir.path().join("pnpm-lock.yaml"), false);

        assert_eq!(result, Ok(Allow::TrackedLockfile));
    }

    #[test]
    fn outside_a_repository_nothing_is_tracked() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("dist")).unwrap();

        let result = Guard::default().check(&dir.path().join("dist"), true);

        assert_eq!(result, Ok(Allow::Untracked));
    }
}
