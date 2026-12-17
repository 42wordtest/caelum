use super::{prepare_checkout, worktree};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

struct TestRepo {
    _temp: TempDir,
    root: PathBuf,
    base: String,
}

impl TestRepo {
    fn new() -> Self {
        Self::with_files(&[("tracked.txt", "tracked content\n")])
    }

    fn with_files(files: &[(&str, &str)]) -> Self {
        let temp = tempfile::tempdir().expect("create test directory");
        let root = temp.path().join("repo");
        fs::create_dir(&root).expect("create repository");
        git_output(&root, &["init", "-q"]);
        git_output(&root, &["config", "user.email", "test@example.com"]);
        git_output(&root, &["config", "user.name", "Test"]);
        for (path, contents) in files {
            let path = root.join(path);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create fixture directory");
            }
            fs::write(path, contents).expect("write fixture");
        }
        git_output(&root, &["add", "-A"]);
        git_output(&root, &["commit", "-qm", "initial"]);
        let base = git_text(&root, &["rev-parse", "HEAD"]);
        Self {
            _temp: temp,
            root,
            base,
        }
    }

    fn git(&self, args: &[&str]) -> String {
        git_text(&self.root, args)
    }
}

struct CheckoutGuard {
    repository: PathBuf,
    checkout: PathBuf,
}

impl CheckoutGuard {
    fn new(repository: &Path, checkout: &Path) -> Self {
        Self {
            repository: repository.to_path_buf(),
            checkout: checkout.to_path_buf(),
        }
    }
}

impl Drop for CheckoutGuard {
    fn drop(&mut self) {
        let _ = Command::new("git")
            .arg("-C")
            .arg(&self.repository)
            .args(["worktree", "remove", "--force", "--"])
            .arg(&self.checkout)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output();
        if let Some(parent) = self.checkout.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}

fn git_command(directory: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(directory)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0");
    command
}

fn git_output(directory: &Path, args: &[&str]) -> Output {
    let output = git_command(directory).args(args).output().expect("run Git");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn git_text(directory: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&git_output(directory, args).stdout)
        .trim()
        .to_owned()
}

#[test]
fn prepares_detached_checkout_at_verified_commit_without_hooks_or_filters() {
    let repo = TestRepo::with_files(&[
        ("tracked.txt", "tracked content\n"),
        (".gitattributes", "*.txt filter=evil\n"),
    ]);
    let filter_marker = repo.root.join("filter-marker");
    let hook_marker = repo.root.join("hook-marker");
    repo.git(&[
        "config",
        "filter.evil.smudge",
        &format!("sh -c 'echo filtered >> {}; cat'", filter_marker.display()),
    ]);
    repo.git(&["config", "filter.evil.required", "true"]);
    let hook = repo.root.join(".git/hooks/post-checkout");
    crate::test_support::write_executable(
        &hook,
        format!("#!/bin/sh\necho hooked > '{}'\n", hook_marker.display()),
    );

    let first = prepare_checkout(&repo.root, "run/one", Some(&repo.base), None, None).unwrap();
    let first_guard = CheckoutGuard::new(&repo.root, &first);
    let second = prepare_checkout(&repo.root, "run/two", None, None, None).unwrap();
    let second_guard = CheckoutGuard::new(&repo.root, &second);

    assert_ne!(first, second);
    assert!(!first.starts_with(&repo.root));
    assert!(!repo.root.starts_with(&first));
    assert!(!filter_marker.exists());
    assert!(!hook_marker.exists());
    assert_eq!(
        fs::read_to_string(first.join("tracked.txt")).unwrap(),
        "tracked content\n"
    );
    assert_eq!(git_text(&first, &["rev-parse", "HEAD"]), repo.base);
    assert_eq!(
        git_text(&first, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "HEAD"
    );
    drop(first_guard);
    drop(second_guard);
}

#[test]
fn rejects_tracked_symlinks_in_the_managed_checkout() {
    let repo = TestRepo::new();
    std::os::unix::fs::symlink("/etc/passwd", repo.root.join("escape")).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "add symlink"]);

    let error = prepare_checkout(&repo.root, "run-symlink", None, None, None).unwrap_err();
    assert!(error.contains("symlink"), "{error}");
}

#[test]
fn fetches_an_unmerged_pull_request_head_without_writing_refs_or_fetch_head() {
    let repo = TestRepo::new();
    let remote = repo._temp.path().join("remote.git");
    let output = git_command(repo._temp.path())
        .args(["init", "--bare", "-q"])
        .arg(&remote)
        .output()
        .unwrap();
    assert!(output.status.success());
    repo.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    repo.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);

    let contributor = repo._temp.path().join("contributor");
    let output = git_command(repo._temp.path())
        .args(["clone", "-q"])
        .arg(&remote)
        .arg(&contributor)
        .output()
        .unwrap();
    assert!(output.status.success());
    git_output(&contributor, &["config", "user.email", "test@example.com"]);
    git_output(&contributor, &["config", "user.name", "Test"]);
    fs::write(contributor.join("pull-request.txt"), "unmerged\n").unwrap();
    git_output(&contributor, &["add", "-A"]);
    git_output(&contributor, &["commit", "-qm", "pull request head"]);
    let head = git_text(&contributor, &["rev-parse", "HEAD"]);
    git_output(
        &contributor,
        &["push", "-q", "origin", "HEAD:refs/pull/7/head"],
    );

    let before = repo.git(&["for-each-ref", "--format=%(refname)"]);
    assert!(!repo.root.join(".git/FETCH_HEAD").exists());
    let absent = git_command(&repo.root)
        .args(["cat-file", "-e", &format!("{head}^{{commit}}")])
        .output()
        .unwrap();
    assert!(!absent.status.success());

    worktree::fetch_pull_request_for_test(&repo.root, 7).unwrap();

    assert_eq!(git_text(&repo.root, &["cat-file", "-t", &head]), "commit");
    let after = repo.git(&["for-each-ref", "--format=%(refname)"]);
    assert_eq!(before, after);
    assert!(!repo.root.join(".git/FETCH_HEAD").exists());
}

#[test]
fn event_base_fetch_validates_origin_and_rejects_a_force_pushed_head() {
    let repo = TestRepo::new();
    let remote = repo._temp.path().join("event-remote.git");
    let output = git_command(repo._temp.path())
        .args(["init", "--bare", "-q"])
        .arg(&remote)
        .output()
        .unwrap();
    assert!(output.status.success());
    repo.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    repo.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);

    let contributor = repo._temp.path().join("event-contributor");
    let output = git_command(repo._temp.path())
        .args(["clone", "-q"])
        .arg(&remote)
        .arg(&contributor)
        .output()
        .unwrap();
    assert!(output.status.success());
    git_output(&contributor, &["config", "user.email", "test@example.com"]);
    git_output(&contributor, &["config", "user.name", "Test"]);
    fs::write(contributor.join("first.txt"), "first\n").unwrap();
    git_output(&contributor, &["add", "-A"]);
    git_output(&contributor, &["commit", "-qm", "first head"]);
    let first = git_text(&contributor, &["rev-parse", "HEAD"]);
    git_output(
        &contributor,
        &["push", "-q", "origin", "HEAD:refs/pull/7/head"],
    );
    git_output(
        &contributor,
        &["push", "-q", "origin", "HEAD:refs/pull/8/head"],
    );

    git_output(&contributor, &["checkout", "-q", "--orphan", "rewrite"]);
    git_output(&contributor, &["rm", "-q", "-rf", "."]);
    fs::write(contributor.join("second.txt"), "second\n").unwrap();
    git_output(&contributor, &["add", "-A"]);
    git_output(&contributor, &["commit", "-qm", "unrelated rewrite"]);
    git_output(
        &contributor,
        &["push", "-q", "--force", "origin", "HEAD:refs/pull/7/head"],
    );

    let error = worktree::fetch_event_base_for_test(
        &repo.root,
        &repo.root,
        Some(&first),
        Some("example/repo"),
        Some(7),
        Some("other/repo"),
    )
    .unwrap_err();
    assert!(error.contains("does not match"), "{error}");

    let error = worktree::fetch_event_base_for_test(
        &repo.root,
        &repo.root,
        Some(&first),
        Some("example/repo"),
        Some(7),
        Some("example/repo"),
    )
    .unwrap_err();
    assert!(error.contains("no longer points"), "{error}");

    worktree::fetch_event_base_for_test(
        &repo.root,
        &repo.root,
        Some(&first),
        Some("example/repo"),
        Some(8),
        Some("example/repo"),
    )
    .unwrap();
    assert_eq!(git_text(&repo.root, &["cat-file", "-t", &first]), "commit");
}

#[test]
fn rejects_invalid_bases_and_unsafe_roots() {
    let repo = TestRepo::new();
    for base in ["deadbeef", &"0".repeat(40)] {
        let error = prepare_checkout(&repo.root, "run", Some(base), None, None).unwrap_err();
        assert!(!error.is_empty());
    }
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    assert!(prepare_checkout(&repo.root, "run", Some(&tree), None, None).is_err());
    let unsafe_root = repo.root.join("managed");
    let error = worktree::prepare(
        &repo.root,
        "run",
        None,
        None,
        None,
        Some(std::slice::from_ref(&unsafe_root)),
    )
    .err()
    .expect("unsafe root must fail");
    assert!(error.contains("inside"));
    assert!(!unsafe_root.exists());

    let not_repository = tempfile::tempdir().unwrap();
    assert!(prepare_checkout(not_repository.path(), "run", None, None, None).is_err());
}
