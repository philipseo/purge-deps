use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// The path is inside a git repository, but whether git tracks it is unknown.
    GitUnavailable,
    /// The real parent folder of the path could not be resolved.
    Unresolved,
    /// A folder inside could not be read, so it may hide a `.git`.
    Unreadable,
}

impl Keep {
    pub fn reason(self) -> &'static str {
        match self {
            Self::GitRepository => "holds a .git",
            Self::Tracked => "tracked by git",
            Self::GitUnavailable => {
                "inside a git repository, but could not tell whether git tracks it"
            }
            Self::Unresolved => "could not resolve its real path",
            Self::Unreadable => "could not read everything inside it",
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

    for (index, keep) in folders_holding_git(candidates) {
        results[index] = Err(keep);
    }

    // Each candidate is checked against every repository above it, because an
    // outer repository may track files inside a nested one.
    let mut by_root: BTreeMap<PathBuf, Vec<Entry>> = BTreeMap::new();
    for (index, (path, _)) in candidates.iter().enumerate() {
        if results[index].is_err() {
            continue;
        }
        let Some(real) = real_parent(path) else {
            results[index] = Err(Keep::Unresolved);
            continue;
        };
        for root in real.ancestors().skip(1).filter(|dir| has_git(dir)) {
            let relative = real.strip_prefix(root).expect("ancestor").to_path_buf();
            by_root.entry(root.to_path_buf()).or_default().push(Entry {
                index,
                relative,
                real: real.clone(),
            });
        }
    }

    for (root, entries) in by_root {
        for (index, tracked) in tracked_in(&root, &entries) {
            let current = &mut results[index];
            // A failed lookup wins over a found one, so the lockfile exception
            // below never deletes a path that some repository could not answer for.
            *current = match (tracked, *current) {
                (None, _) | (_, Err(Keep::GitUnavailable)) => Err(Keep::GitUnavailable),
                (Some(true), _) => Err(Keep::Tracked),
                (Some(false), current) => current,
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

/// A candidate to look up in one repository.
struct Entry {
    index: usize,
    /// Path from the repository root.
    relative: PathBuf,
    /// Real path of the candidate.
    real: PathBuf,
}

fn has_git(dir: &Path) -> bool {
    dir.join(".git").symlink_metadata().is_ok()
}

/// Folder candidates that hold a `.git` at any depth, or a folder that could
/// not be read.
///
/// Example: `node_modules/pkg/.git` keeps the whole `node_modules`.
fn folders_holding_git(candidates: &[(&Path, bool)]) -> Vec<(usize, Keep)> {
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

    let found = Arc::new(Mutex::new(Vec::<(PathBuf, Keep)>::new()));
    builder.build_parallel().run(|| {
        let found = Arc::clone(&found);
        let folders = folders.clone();
        // Git on a case-insensitive filesystem also treats `.GIT` as a repository.
        Box::new(move |entry| match entry {
            Ok(entry) if !entry.file_name().eq_ignore_ascii_case(".git") => WalkState::Continue,
            Ok(entry) => {
                let hit = (entry.into_path(), Keep::GitRepository);
                found.lock().expect("git folders").push(hit);
                WalkState::Skip
            }
            Err(error) => {
                let mut found = found.lock().expect("git folders");
                match error_path(&error) {
                    Some(path) => found.push((path, Keep::Unreadable)),
                    // Without a path the folder is unknown, so keep every folder.
                    None => {
                        found.extend(folders.iter().map(|path| (path.clone(), Keep::Unreadable)))
                    }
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
        .filter(|(_, (_, is_dir))| *is_dir)
        .filter_map(|(index, (path, _))| {
            let mut keeps = found
                .iter()
                .filter(|(hit, _)| hit.starts_with(path))
                .map(|(_, keep)| *keep)
                .peekable();
            keeps.peek()?;
            let keep = if keeps.any(|keep| keep == Keep::GitRepository) {
                Keep::GitRepository
            } else {
                Keep::Unreadable
            };
            Some((index, keep))
        })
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

/// Pathspec that matches the path and everything under it. `icase` only
/// folds ASCII letters; other spellings are left to [`IndexIds::holds`].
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

/// For each entry, `Some(true)` if git tracks it, `None` if that is unknown.
///
/// One call answers a whole batch when nothing in it is tracked, which is the
/// usual case; a batch with tracked files is asked again entry by entry.
fn tracked_in(root: &Path, entries: &[Entry]) -> Vec<(usize, Option<bool>)> {
    let mut answers = Vec::with_capacity(entries.len());
    let mut index: Option<Option<IndexIds>> = None;
    for batch in entries.chunks(PATHSPECS_PER_CALL) {
        let specs: Vec<OsString> = batch
            .iter()
            .map(|entry| pathspec(&entry.relative))
            .collect();
        let found = ls_files(root, &specs);
        for (entry, spec) in batch.iter().zip(&specs) {
            let mut tracked = match &found {
                Some(Some(_)) => ls_files(root, [spec]).map(|listed| listed.is_some()),
                other => other.as_ref().map(Option::is_some),
            };
            // `icase` folds ASCII letters only. A name the index spells another
            // way (NFC or NFD, `É` or `é`, Kelvin sign `K`) is found by asking
            // the filesystem whether both spellings open the same file.
            if tracked == Some(false) {
                let index = index.get_or_insert_with(|| IndexIds::load(root));
                tracked = index
                    .as_mut()
                    .and_then(|index| index.holds(root, &entry.relative, &entry.real));
            }
            answers.push((entry.index, tracked));
        }
    }
    answers
}

fn is_ascii(path: &Path) -> bool {
    path.to_str().is_some_and(str::is_ascii)
}

/// Index entries of one repository, with file IDs looked up once per prefix.
struct IndexIds {
    paths: Vec<PathBuf>,
    has_non_ascii: bool,
    /// File IDs of entry prefixes per (depth, ASCII entries included), and
    /// whether some prefix failed for a reason other than not existing.
    ids: HashMap<(usize, bool), (HashSet<FileId>, bool)>,
}

impl IndexIds {
    /// `None` if git failed.
    fn load(root: &Path) -> Option<Self> {
        let listed = ls_files(root, std::iter::empty::<&OsString>())?.unwrap_or_default();
        let paths: Vec<PathBuf> = listed
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(path_from_bytes)
            .collect();
        let has_non_ascii = paths.iter().any(|path| !is_ascii(path));
        Some(Self {
            paths,
            has_non_ascii,
            ids: HashMap::new(),
        })
    }

    /// Whether some index entry, or a folder above it, is the same file as
    /// `real`. `None` if a file ID needed for the answer cannot be read.
    ///
    /// An ASCII candidate can only differ from an ASCII entry by case, which
    /// the pathspec already covers, so only non-ASCII entries are compared.
    fn holds(&mut self, root: &Path, relative: &Path, real: &Path) -> Option<bool> {
        let with_ascii = !is_ascii(relative);
        if !with_ascii && !self.has_non_ascii {
            return Some(false);
        }
        let target = file_id(real).ok()?;
        let depth = relative.components().count();
        let paths = &self.paths;
        let (ids, unsure) = self.ids.entry((depth, with_ascii)).or_insert_with(|| {
            let prefixes: HashSet<PathBuf> = paths
                .iter()
                .filter(|path| with_ascii || !is_ascii(path))
                .filter(|path| path.components().count() >= depth)
                .map(|path| path.components().take(depth).collect())
                .collect();
            let mut ids = HashSet::new();
            let mut unsure = false;
            for prefix in &prefixes {
                match file_id(&root.join(prefix)) {
                    Ok(id) => {
                        ids.insert(id);
                    }
                    // A tracked file missing from disk cannot be the candidate.
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    // e.g. a name too long in another Unicode form.
                    Err(_) => unsure = true,
                }
            }
            (ids, unsure)
        });
        if ids.contains(&target) {
            Some(true)
        } else if *unsure {
            None
        } else {
            Some(false)
        }
    }
}

#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(unix)]
type FileId = (u64, u64);

#[cfg(not(unix))]
type FileId = PathBuf;

#[cfg(unix)]
fn file_id(path: &Path) -> std::io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    let metadata = path.symlink_metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn file_id(path: &Path) -> std::io::Result<FileId> {
    std::fs::canonicalize(path)
}

/// Bytes `git ls-files -z` prints for the pathspecs (every entry when there
/// are none): `Some(None)` when nothing matched, `None` if git failed.
fn ls_files<'a>(
    root: &Path,
    specs: impl IntoIterator<Item = &'a OsString>,
) -> Option<Option<Vec<u8>>> {
    let mut command = Command::new("git");
    // Inherited `GIT_DIR` / `GIT_INDEX_FILE` (set inside git hooks) would
    // point at another repository's index. Windows names ignore case.
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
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
    if !output.status.success() {
        return None;
    }
    Some((!output.stdout.is_empty()).then_some(output.stdout))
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

    #[test]
    fn failed_lookup_in_a_nested_repository_keeps_a_tracked_lockfile() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        let inner = root.join("inner");
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("yarn.lock"), "x").unwrap();
        commit_all(root);
        // A `.git` file pointing nowhere makes `git ls-files` fail there.
        fs::write(inner.join(".git"), "gitdir: missing").unwrap();

        let result = check_one(&inner.join("yarn.lock"), false, true);

        assert_eq!(result, Err(Keep::GitUnavailable));
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_folder_inside_is_kept_with_its_own_reason() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let locked = dir.path().join("node_modules").join("locked");
        fs::create_dir_all(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        // Root can read anything, so the folder is only unreadable for other users.
        let unreadable = fs::read_dir(&locked).is_err();
        let result = check_one(&dir.path().join("node_modules"), true, false);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        if unreadable {
            assert_eq!(result, Err(Keep::Unreadable));
        }
    }

    #[test]
    fn unknown_file_id_keeps_the_path() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        fs::create_dir_all(root.join("\u{e9}")).unwrap();
        fs::write(root.join("\u{e9}").join("f"), "x").unwrap();
        commit_all(root);

        // The parent exists, so only the candidate's own file ID is missing.
        fs::create_dir_all(root.join("\u{fc}")).unwrap();
        let missing = root.join("\u{fc}").join("dist");

        // As a file, so the folder walk does not report it first.
        assert_eq!(check_one(&missing, false, false), Err(Keep::GitUnavailable));
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_index_prefix_keeps_the_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        let locked = root.join("locked");
        fs::create_dir_all(locked.join("\u{e9}")).unwrap();
        fs::write(locked.join("\u{e9}").join("f"), "x").unwrap();
        commit_all(root);
        let candidate = root.join("\u{fc}").join("dist");
        fs::create_dir_all(&candidate).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        // Root can read anything, so the prefix is only unreadable for other users.
        let unreadable = locked.join("\u{e9}").symlink_metadata().is_err();
        let result = check_one(&candidate, true, false);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        if unreadable {
            assert_eq!(result, Err(Keep::GitUnavailable));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn upper_case_git_folder_is_a_repository() {
        let dir = tempdir().unwrap();
        let modules = dir.path().join("node_modules");
        fs::create_dir_all(modules.join("pkg").join(".GIT")).unwrap();

        assert_eq!(check_one(&modules, true, false), Err(Keep::GitRepository));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn non_ascii_names_match_whatever_form_the_index_uses() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        let nfd = root.join("\u{1112}\u{1161}\u{11ab}");
        fs::create_dir_all(nfd.join("dist")).unwrap();
        fs::write(nfd.join("dist").join("i.js"), "x").unwrap();
        let accented = root.join("\u{c9}cole");
        fs::create_dir_all(accented.join("dist")).unwrap();
        fs::write(accented.join("dist").join("i.js"), "x").unwrap();
        // Store the NFD spelling as is, the way a repository from another
        // machine or with `core.precomposeunicode=false` does.
        git(root, &["-c", "core.precomposeunicode=false", "add", "-A"]);

        assert_eq!(
            check_one(&nfd.join("dist"), true, false),
            Err(Keep::Tracked)
        );
        let lower = root.join("\u{e9}cole").join("dist");
        assert_eq!(check_one(&lower, true, false), Err(Keep::Tracked));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ascii_and_non_ascii_spellings_of_one_folder_match() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        // The Kelvin sign folds to `k`, so APFS opens the folder for `Kilo`,
        // and `git add Kilo/...` stores the ASCII spelling.
        let kelvin = root.join("\u{212a}ilo");
        fs::create_dir_all(kelvin.join("dist")).unwrap();
        fs::write(kelvin.join("dist").join("i.js"), "x").unwrap();
        git(root, &["add", "Kilo/dist/i.js"]);

        assert_eq!(
            check_one(&kelvin.join("dist"), true, false),
            Err(Keep::Tracked)
        );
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
