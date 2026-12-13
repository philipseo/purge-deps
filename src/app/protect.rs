use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use ignore::{WalkBuilder, WalkState};

use super::presets::LOCKFILES;

/// Why a matched path is kept instead of deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The folder holds a `.git` somewhere inside, e.g. a worktree or a clone.
    GitRepository,
    /// The path is, or contains, a file tracked by a git repository above it.
    Tracked,
    /// The path is inside a git repository, but its tracked files could not be listed.
    GitUnavailable,
    /// The real parent folder of the path could not be resolved.
    Unresolved,
}

impl Keep {
    pub fn reason(self) -> &'static str {
        match self {
            Self::GitRepository => "holds a .git",
            Self::Tracked => "tracked by git",
            Self::GitUnavailable => "inside a git repository, but git could not list tracked files",
            Self::Unresolved => "could not resolve its real path",
        }
    }
}

/// A matched path that may be deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allow {
    Untracked,
    /// A lockfile tracked by git, deleted because `--lockfiles` asked for it.
    TrackedLockfile,
}

/// Pathspecs per `git ls-files` call, well under command-line limits.
const PATHSPECS_PER_CALL: usize = 200;

/// Decide for every matched path whether it may be deleted.
///
/// Example: in a repo where `dist/index.js` is committed, `dist` is
/// `Err(Keep::Tracked)` and `node_modules` is `Ok(Allow::Untracked)`.
pub fn check(candidates: &[(&Path, bool)], tracked_lockfiles: bool) -> Vec<Result<Allow, Keep>> {
    let mut results = vec![Ok(Allow::Untracked); candidates.len()];

    for index in folders_holding_git(candidates) {
        results[index] = Err(Keep::GitRepository);
    }

    // Each candidate is checked against every repository above it, because an
    // outer repository may track files inside a nested one.
    let mut by_root: BTreeMap<PathBuf, Vec<(usize, OsString)>> = BTreeMap::new();
    for (index, (path, _)) in candidates.iter().enumerate() {
        if results[index].is_err() {
            continue;
        }
        let Some(real) = real_parent(path) else {
            results[index] = Err(Keep::Unresolved);
            continue;
        };
        for root in real.ancestors().skip(1).filter(|dir| has_git(dir)) {
            let relative = real.strip_prefix(root).expect("ancestor");
            by_root
                .entry(root.to_path_buf())
                .or_default()
                .push((index, pathspec(relative)));
        }
    }

    for (root, entries) in by_root {
        for (index, tracked) in tracked_in(&root, &entries) {
            let current = &mut results[index];
            *current = match (tracked, *current) {
                (_, Err(keep)) => Err(keep),
                (Some(false), allow) => allow,
                (Some(true), _) => Err(Keep::Tracked),
                (None, _) => Err(Keep::GitUnavailable),
            };
        }
    }

    for (index, (path, is_dir)) in candidates.iter().enumerate() {
        if results[index] == Err(Keep::Tracked) && tracked_lockfiles && !is_dir && is_lockfile(path)
        {
            results[index] = Ok(Allow::TrackedLockfile);
        }
    }
    results
}

fn is_lockfile(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| LOCKFILES.contains(&name))
}

fn has_git(dir: &Path) -> bool {
    dir.join(".git").symlink_metadata().is_ok()
}

/// Indexes of folder candidates that hold a `.git` at any depth.
///
/// Example: `node_modules/pkg/.git` keeps the whole `node_modules`.
fn folders_holding_git(candidates: &[(&Path, bool)]) -> Vec<usize> {
    let folders: Vec<PathBuf> = candidates
        .iter()
        .filter(|(_, is_dir)| *is_dir)
        .map(|(path, _)| path.to_path_buf())
        .collect();
    let Some((first, rest)) = folders.split_first() else {
        return Vec::new();
    };

    let mut builder = WalkBuilder::new(first);
    for path in rest {
        builder.add(path);
    }
    builder.standard_filters(false).follow_links(false);

    // A folder that cannot be read may hide a `.git`, so it counts as one.
    let found = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    builder.build_parallel().run(|| {
        let found = Arc::clone(&found);
        let folders = folders.clone();
        Box::new(move |entry| match entry {
            Ok(entry) if entry.file_name() != ".git" => WalkState::Continue,
            Ok(entry) => {
                found.lock().expect("git folders").push(entry.into_path());
                WalkState::Skip
            }
            Err(error) => {
                let mut found = found.lock().expect("git folders");
                match error_path(&error) {
                    Some(path) => found.push(path),
                    // Without a path the folder is unknown, so keep every folder.
                    None => found.extend(folders.iter().cloned()),
                }
                WalkState::Continue
            }
        })
    });

    let found = Arc::into_inner(found)
        .expect("walk finished")
        .into_inner()
        .expect("git folders");
    candidates
        .iter()
        .enumerate()
        .filter(|(_, (path, is_dir))| *is_dir && found.iter().any(|hit| hit.starts_with(path)))
        .map(|(index, _)| index)
        .collect()
}

fn error_path(error: &ignore::Error) -> Option<PathBuf> {
    match error {
        ignore::Error::WithPath { path, .. } => Some(path.clone()),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            error_path(err)
        }
        _ => None,
    }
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

/// Pathspec that matches the path and everything under it, letting git
/// compare case and Unicode forms the way the filesystem does.
///
/// Example: `pkg/dist` becomes `:(literal,icase)pkg/dist`.
fn pathspec(relative: &Path) -> OsString {
    let mut spec = OsString::from(":(literal,icase)");
    let mut first = true;
    for component in relative.components() {
        if let Component::Normal(part) = component {
            if !first {
                spec.push("/");
            }
            spec.push(part);
            first = false;
        }
    }
    spec
}

/// For each entry, `Some(true)` if git tracks it, `None` if git failed.
///
/// One call answers a whole batch when nothing in it is tracked, which is the
/// usual case; a batch with tracked files is asked again entry by entry.
fn tracked_in(root: &Path, entries: &[(usize, OsString)]) -> Vec<(usize, Option<bool>)> {
    let mut answers = Vec::with_capacity(entries.len());
    for batch in entries.chunks(PATHSPECS_PER_CALL) {
        match ls_files(root, batch.iter().map(|(_, spec)| spec)) {
            Some(false) => answers.extend(batch.iter().map(|(index, _)| (*index, Some(false)))),
            None => answers.extend(batch.iter().map(|(index, _)| (*index, None))),
            Some(true) => answers.extend(
                batch
                    .iter()
                    .map(|(index, spec)| (*index, ls_files(root, [spec]))),
            ),
        }
    }
    answers
}

/// Whether `git ls-files` lists anything for the pathspecs. `None` if git failed.
fn ls_files<'a>(root: &Path, specs: impl IntoIterator<Item = &'a OsString>) -> Option<bool> {
    let mut command = Command::new("git");
    // Inherited `GIT_DIR` / `GIT_INDEX_FILE` (set inside git hooks) would
    // point at another repository's index.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    // `core.fsmonitor` in a repository's config is a command git would run.
    let output = command
        .args(["-c", "core.fsmonitor=false", "-C"])
        .arg(root)
        .args(["ls-files", "-z", "--"])
        .args(specs)
        .output()
        .ok()?;
    output.status.success().then_some(!output.stdout.is_empty())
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

    fn check_one(path: &Path, is_dir: bool, tracked_lockfiles: bool) -> Result<Allow, Keep> {
        check(&[(path, is_dir)], tracked_lockfiles)[0]
    }

    #[test]
    fn keeps_folder_holding_git_at_any_depth() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("dist").join(".git")).unwrap();
        let deep = dir.path().join("node_modules").join("pkg");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join(".git"), "gitdir: elsewhere").unwrap();
        fs::create_dir_all(dir.path().join("build").join("out")).unwrap();

        let dist = dir.path().join("dist");
        let modules = dir.path().join("node_modules");
        let build = dir.path().join("build");
        let results = check(&[(&dist, true), (&modules, true), (&build, true)], false);

        assert_eq!(
            results,
            vec![
                Err(Keep::GitRepository),
                Err(Keep::GitRepository),
                Ok(Allow::Untracked),
            ]
        );
    }

    #[test]
    fn keeps_folders_and_files_tracked_by_git() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(root.join("dist").join("index.js"), "x").unwrap();
        fs::write(root.join("notes"), "x").unwrap();
        commit_all(root);
        fs::create_dir_all(root.join("build")).unwrap();
        fs::create_dir_all(root.join("dist-old")).unwrap();

        let (dist, notes) = (root.join("dist"), root.join("notes"));
        let (build, old) = (root.join("build"), root.join("dist-old"));
        let results = check(
            &[(&dist, true), (&notes, false), (&build, true), (&old, true)],
            false,
        );

        assert_eq!(
            results,
            vec![
                Err(Keep::Tracked),
                Err(Keep::Tracked),
                Ok(Allow::Untracked),
                Ok(Allow::Untracked),
            ]
        );
    }

    #[test]
    fn outer_repository_tracking_inside_a_nested_one_keeps_the_path() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        let app = root.join("app");
        fs::create_dir_all(app.join("dist")).unwrap();
        fs::write(app.join("dist").join("index.js"), "x").unwrap();
        commit_all(root);
        git(&app, &["init", "-q"]);

        assert_eq!(
            check_one(&app.join("dist"), true, false),
            Err(Keep::Tracked)
        );
    }

    #[test]
    fn tracked_lockfiles_are_deleted_only_with_the_lockfiles_flag() {
        let dir = tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        let lockfile = dir.path().join("pnpm-lock.yaml");
        fs::write(&lockfile, "x").unwrap();
        commit_all(dir.path());

        assert_eq!(
            check_one(&lockfile, false, true),
            Ok(Allow::TrackedLockfile)
        );
        assert_eq!(check_one(&lockfile, false, false), Err(Keep::Tracked));
    }

    #[test]
    fn outside_a_repository_nothing_is_tracked() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("dist")).unwrap();

        assert_eq!(
            check_one(&dir.path().join("dist"), true, false),
            Ok(Allow::Untracked)
        );
    }

    #[cfg(unix)]
    #[test]
    fn repository_fsmonitor_command_is_not_run() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        let marker = root.join("ran");
        let command = format!("touch '{}'; false", marker.display());
        git(root, &["config", "core.fsmonitor", &command]);
        fs::create_dir_all(root.join("dist")).unwrap();

        let _ = check_one(&root.join("dist"), true, false);

        assert!(!marker.exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn tracked_path_matches_across_case_and_unicode_forms() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        // NFD spelling of the folder name; git stores it as NFC in the index.
        let app = root.join("\u{1112}\u{1161}\u{11ab}");
        fs::create_dir_all(app.join("dist")).unwrap();
        fs::write(app.join("dist").join("i.js"), "x").unwrap();
        fs::create_dir_all(root.join("Pkg").join("Dist")).unwrap();
        fs::write(root.join("Pkg").join("Dist").join("i.js"), "x").unwrap();
        commit_all(root);

        assert_eq!(
            check_one(&app.join("dist"), true, false),
            Err(Keep::Tracked)
        );
        let lower = root.join("pkg").join("dist");
        assert_eq!(check_one(&lower, true, false), Err(Keep::Tracked));
    }
}
