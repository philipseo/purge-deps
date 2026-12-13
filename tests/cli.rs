use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::tempdir;

fn bin() -> Command {
    Command::new(bin_path())
}

fn bin_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_purge-deps"))
}

#[test]
fn help_lists_user_facing_flags() {
    let output = bin().arg("--help").output().expect("run --help");
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--preset"));
    assert!(stdout.contains("--dry-run"));
    assert!(stdout.contains("--replace-ignore"));
    assert!(stdout.contains("js,frontend"));
    assert!(!stdout.contains("Dash-less aliases"));
}

#[test]
fn preset_js_deletes_node_modules_but_keeps_next() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("node_modules")).unwrap();
    fs::create_dir(dir.path().join(".next")).unwrap();

    let output = bin()
        .args([
            "-p",
            dir.path().to_str().unwrap(),
            "--preset",
            "js",
            "-g",
            "false",
        ])
        .output()
        .expect("run --preset js");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!dir.path().join("node_modules").exists());
    assert!(dir.path().join(".next").exists());
}

#[test]
fn dry_run_lists_matches_without_deleting() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("node_modules")).unwrap();

    let output = bin()
        .args([
            "-p",
            dir.path().to_str().unwrap(),
            "--dry-run",
            "-g",
            "false",
        ])
        .output()
        .expect("run --dry-run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Would delete"));
    assert!(stdout.contains("Done: "), "{stdout}");
    assert!(dir.path().join("node_modules").exists());
}

#[test]
fn version_matches_package_json() {
    let output = bin().arg("--version").output().expect("run --version");
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected = env!("PURGE_DEPS_VERSION");
    assert!(stdout.contains(expected), "expected {expected} in {stdout}");

    let package_json =
        fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("package.json"))
            .expect("package.json");
    assert!(
        package_json.contains(&format!("\"version\": \"{expected}\"")),
        "package.json should contain version {expected}"
    );
}

#[test]
fn preset_mobile_deletes_expo() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join(".expo")).unwrap();

    let output = bin()
        .args([
            "-p",
            dir.path().to_str().unwrap(),
            "--preset",
            "js,frontend,mobile",
            "-g",
            "false",
        ])
        .output()
        .expect("run --preset mobile");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!dir.path().join(".expo").exists());
}

#[test]
fn extends_dist_deletes_every_dist() {
    let dir = tempdir().unwrap();
    let docs_dist = dir.path().join("docs").join("dist");
    fs::create_dir_all(&docs_dist).unwrap();
    fs::write(docs_dist.join("index.html"), "x").unwrap();

    let output = bin()
        .args([
            "-p",
            dir.path().to_str().unwrap(),
            "-e",
            "dist",
            "-g",
            "false",
        ])
        .output()
        .expect("run -e dist");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!docs_dist.exists());
}

#[test]
fn gitignore_invalid_value_fails() {
    let output = bin()
        .args(["--gitignore", "maybe"])
        .output()
        .expect("run --gitignore maybe");
    assert!(!output.status.success());
}

#[test]
fn starting_inside_android_keeps_native_build() {
    let dir = tempdir().unwrap();
    let android = dir.path().join("android");
    let build = android.join("app").join("build");
    fs::create_dir_all(&build).unwrap();
    fs::write(android.join("app").join("package.json"), "{}").unwrap();

    let output = bin()
        .current_dir(&android)
        .args(["-g", "false"])
        .output()
        .expect("run inside android");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(build.exists());
}

#[test]
fn lockfiles_are_deleted_only_with_the_flag() {
    let dir = tempdir().unwrap();
    let lockfile = dir.path().join("pnpm-lock.yaml");
    fs::write(&lockfile, "x").unwrap();
    let path = dir.path().to_str().unwrap();

    let output = bin().args(["-p", path, "-g", "false"]).output().unwrap();
    assert!(output.status.success());
    assert!(lockfile.exists());

    let output = bin()
        .args(["-p", path, "-g", "false", "--lockfiles"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(!lockfile.exists());
}

#[test]
fn tracked_dist_is_kept_and_reported() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .status()
            .expect("git");
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    fs::write(root.join("package.json"), "{}").unwrap();
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::write(root.join("dist").join("index.js"), "x").unwrap();
    git(&["add", "-A"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-q",
        "--no-verify",
        "-m",
        "t",
    ]);
    fs::create_dir_all(root.join("node_modules")).unwrap();

    let output = bin()
        .args(["-p", root.to_str().unwrap(), "-g", "false"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(root.join("dist").join("index.js").exists());
    assert!(!root.join("node_modules").exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("tracked by git"), "{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Done: 1 deleted, 1 skipped"), "{stdout}");
}

#[test]
fn without_git_matched_paths_in_a_repository_are_kept() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();

    let output = bin()
        .env("PATH", "")
        .args(["-p", root.to_str().unwrap(), "-g", "false"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(root.join("node_modules").exists());
}

#[test]
fn inherited_git_dir_does_not_change_what_is_tracked() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("repo");
    let other = dir.path().join("other");
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::create_dir_all(&other).unwrap();
    let git = |cwd: &std::path::Path, args: &[&str]| {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(cwd)
            .args(args)
            .status()
            .expect("git");
        assert!(status.success(), "git {args:?}");
    };
    git(&root, &["init", "-q"]);
    git(&other, &["init", "-q"]);
    fs::write(root.join("dist").join("index.js"), "x").unwrap();
    git(&root, &["add", "-A"]);

    let output = bin()
        .env("GIT_DIR", other.join(".git"))
        .env("GIT_INDEX_FILE", other.join(".git").join("index"))
        .args(["-p", root.to_str().unwrap(), "-g", "false", "-t", "dist"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(root.join("dist").join("index.js").exists());
}

#[cfg(unix)]
#[test]
fn failed_delete_continues_and_exits_1() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let locked = dir.path().join("a").join("node_modules").join("x");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("f"), "x").unwrap();
    fs::create_dir_all(dir.path().join("b").join("node_modules")).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

    let output = bin()
        .args(["-p", dir.path().to_str().unwrap(), "-g", "false"])
        .output()
        .unwrap();

    // Root can delete anything, so the failure only happens for other users.
    if locked.exists() {
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Failed to delete "), "{stderr}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Done: 1 deleted, 1 failed"), "{stdout}");
    }
    assert!(!dir.path().join("b").join("node_modules").exists());
}

#[test]
fn paths_are_printed_without_quotes() {
    let dir = tempdir().unwrap();
    fs::create_dir_all(dir.path().join("node_modules")).unwrap();

    let output = bin()
        .args([
            "-p",
            dir.path().to_str().unwrap(),
            "-g",
            "false",
            "--dry-run",
        ])
        .output()
        .unwrap();

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains('"'), "{stdout}");
    assert!(stdout.contains("Done: 1 would be deleted"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn deep_trees_are_deleted_under_a_low_open_file_limit() {
    let dir = tempdir().unwrap();
    for name in ["a", "b", "c", "d"] {
        let mut deep = dir.path().join(name).join("node_modules");
        for level in 0..28 {
            deep = deep.join(format!("l{level}"));
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("f"), "x").unwrap();
    }

    let output = std::process::Command::new("sh")
        .args(["-c", "ulimit -n 64 && exec \"$0\" -p \"$1\" -g false"])
        .arg(bin_path())
        .arg(dir.path())
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.matches("Deleting folder").count(), 4, "{stdout}");
    for name in ["a", "b", "c", "d"] {
        assert!(
            !dir.path().join(name).join("node_modules").exists(),
            "{name}"
        );
    }
}
