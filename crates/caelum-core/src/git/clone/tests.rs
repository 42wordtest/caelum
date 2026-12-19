use super::*;
use std::os::unix::fs::PermissionsExt;
use tempfile::tempdir;

#[test]
fn normalize_portable_git_addresses_and_reject_unsafe_inputs() {
    let shorthand = Repository::parse("org/Repo").unwrap();
    assert_eq!(shorthand.url, "https://github.com/org/Repo");
    assert_eq!(shorthand.destination(""), "~/Projects/Repo");
    for address in [
        "git@github.com:org/Repo.git",
        "ssh://git@github.com/org/Repo",
        "https://github.com/Org/Repo.git/",
    ] {
        let repo = Repository::parse(address).unwrap();
        assert_eq!(repo.identity(), shorthand.identity());
        assert_eq!(repo.destination("/my projects"), "/my projects/Repo");
    }
    for bad in [
        "--upload-pack=run",
        "-flag/repo",
        "../repo",
        "owner/..",
        "file:///tmp/r",
        "https://token@host/a/b",
        "https://github.com/a/b/pull/1",
        "git@host:r;cmd",
        "org/.git",
        "https://host/r?token=secret",
    ] {
        assert!(Repository::parse(bad).is_none(), "{bad}");
    }
    for bad in [
        "relative",
        "/",
        "/tmp/../repo",
        "/tmp/.git/objects",
        "~/../test",
    ] {
        assert!(destination(bad).is_err());
    }
}

fn inspect(path: &Path, projects: Vec<String>) -> Result<Plan, String> {
    let request = Request::inspect(
        Repository::parse("org/repo").unwrap(),
        path.display().to_string(),
        projects,
        || {},
    )
    .unwrap();
    let Outcome::Ready(plan) = request
        .result
        .recv_timeout(Duration::from_secs(5))
        .unwrap()?
    else {
        panic!()
    };
    Ok(plan)
}

#[test]
fn existing_matches_are_rechecked_before_opening_and_collisions_are_preserved() {
    let root = tempdir().unwrap();
    let path = root.path().join("repo");
    fs::create_dir(&path).unwrap();
    assert!(inspect(&path, vec![]).is_err());
    let git = |args: &[&str]| {
        assert!(Command::new("git")
            .current_dir(&path)
            .args(args)
            .status()
            .unwrap()
            .success())
    };
    git(&["init", "-q"]);
    git(&["remote", "add", "origin", "git@github.com:Org/Repo.git"]);
    assert!(inspect(&path, vec![]).unwrap().existing);
    let plan = inspect(&root.path().join("other"), vec![path.display().to_string()]).unwrap();
    assert!(plan.existing);
    assert_eq!(plan.path, path);
    git(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/other/repo",
    ]);
    let request = Request::open(plan, || {}).unwrap();
    assert!(request
        .result
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .is_err());
    assert!(path.join(".git").exists());
}

fn fixture(root: &Path, script: &str) -> GitClient {
    let path = root.join("fake-git");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    GitClient::with_executable(path)
}

#[test]
fn cancellation_and_failure_leave_the_destination_free_for_retry() {
    let root = tempdir().unwrap();
    let path = root.path().join("my checkout");
    let plan = inspect(&path, vec![]).unwrap();
    let flag = Arc::new(Worker::default());
    let git = fixture(root.path(), "echo 'https://private-token@host' >&2; exit 1");
    assert!(!git
        .clone_into(&plan, &flag)
        .unwrap_err()
        .contains("private-token"));
    let git = fixture(root.path(), "exec sleep 30");
    thread::scope(|scope| {
        let job = scope.spawn(|| git.clone_into(&plan, &flag));
        let start = std::time::Instant::now();
        while fs::read_dir(root.path()).unwrap().count() == 1 {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        flag.cancel.store(true, Ordering::Release);
        assert!(job.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    });
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    let git = fixture(
        root.path(),
        r#"
        test "$6" = --
        test "$7" = https://github.com/org/repo
        mkdir -p "$8/.git"
        echo ready > "$8/README"
    "#,
    );
    flag.cancel.store(false, Ordering::Release);
    git.clone_into(&plan, &flag).unwrap();
    assert_eq!(fs::read_to_string(path.join("README")).unwrap(), "ready\n");
    assert!(git.clone_into(&plan, &flag).is_err());
}

#[test]
fn progress_exposes_only_git_phase_and_percentage() {
    let worker = Worker::default();
    assert!(diagnostics(&b"Receiving objects:   3% (1/30)\rResolving deltas:  50% private\rpermission denied: https://secret@host\n"[..], &worker));
    assert_eq!(
        worker.progress.lock().unwrap().as_deref(),
        Some("Resolving deltas · 50%")
    );
}
