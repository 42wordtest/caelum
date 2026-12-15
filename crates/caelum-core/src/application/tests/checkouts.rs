use super::*;

#[test]
fn file_preview_keeps_svg_as_source_and_never_interprets_paths_as_media() {
    for path in [
        "src/file.rs",
        "logo.SvG",
        "https://example.org/image.png",
        "http://example.org/image.gif",
        "opencode-media:asset.jpg",
        "data:image/png;base64,asset.png",
    ] {
        assert!(matches!(Task::file_preview("/a", path), Task::File { path: p, .. } if p == path));
    }
    for ext in ["PNG", "jpg", "Jpeg", "gif", "webp", "bmp", "ICO", "avif"] {
        let path = format!("assets/file.{ext}");
        assert!(
            matches!(Task::file_preview("/a", &path), Task::Image { source, .. } if source == path)
        );
    }
}

#[test]
fn raster_preview_and_attachment_share_the_scoped_untruncated_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("checkout");
    std::fs::create_dir(&root).unwrap();
    let project = root.to_str().unwrap();
    let path = "photo.PnG";
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(80 * 1024, 0);
    std::fs::write(root.join(path), &bytes).unwrap();
    let runtime = ProviderRuntime::default();
    let mut app = Workspace::default();
    app.open_file(project.into(), path.into());
    app.open_file(project.into(), path.into());
    let commands = app.commands();
    let [(request, Command::Task(task))] = commands.as_slice() else {
        panic!("expected a single preview request")
    };
    app.apply(Event::Completed(
        *request,
        task.execute(&runtime).map(Reply::Task),
    ));
    let checkout = &app.services.checkouts[project];
    assert_eq!(checkout.tabs, [path]);
    assert!(checkout.files.is_empty());
    let data = &app.services.images[&(project.into(), path.into())];
    let snapshot = Attachment::image_data(path.into(), data.clone());
    assert_eq!(snapshot.kind, AttachmentKind::Image);
    assert!(!snapshot.truncated);
    assert_eq!(Attachment::image_bytes(&snapshot.content).unwrap().1, bytes);
    app.open_file(project.into(), path.into());
    assert!(app.commands().is_empty());

    let outside = dir.path().join("outside.gif");
    std::fs::write(&outside, b"GIF89a").unwrap();
    let external = outside.to_str().unwrap();
    assert!(Task::file_preview("ssh://checkout/ssh-test", external)
        .execute(&runtime)
        .is_err());
    assert!(matches!(
        Task::file_preview(project, external).execute(&runtime),
        Ok(TaskReply::Image(_))
    ));
    assert!(Task::Image {
        project: project.into(),
        source: external.into()
    }
    .execute(&runtime)
    .is_err());
    for path in [
        "../outside.gif",
        root.join("../outside.gif").to_str().unwrap(),
    ] {
        assert!(Task::file_preview(project, path).execute(&runtime).is_err());
    }
}

#[test]
fn image_preview_coalesces_invalidations_and_keeps_refresh_failures_scoped() {
    let mut app = Workspace::default();
    let project = "/a";
    let path = "preview.png";
    let key = (project.into(), path.into());
    let task = Task::file_preview(project, path);
    app.active_project = Some(project.into());
    app.open_file(project.into(), path.into());
    let first = app.commands().pop().unwrap().0;
    app.checkout_changed(project);
    app.refresh_files();
    assert!(app
        .commands()
        .iter()
        .all(|(_, c)| !matches!(c, Command::Task(Task::Image { .. } | Task::File { .. }))));
    app.apply(Event::Completed(
        first,
        Ok(Reply::Task(TaskReply::Image("stale".into()))),
    ));
    assert!(!app.services.images.contains_key(&key));
    let second = app.commands();
    let [(refresh, Command::Task(Task::Image { source, .. }))] = second.as_slice() else {
        panic!("expected one follow-up read")
    };
    assert_eq!(source, path);
    app.apply(Event::Completed(
        *refresh,
        Ok(Reply::Task(TaskReply::Image("fresh".into()))),
    ));
    assert_eq!(app.services.images[&key], "fresh");

    app.refresh_files();
    let (request, _) = app
        .commands()
        .into_iter()
        .find(|(_, c)| matches!(c, Command::Task(Task::Image { .. })))
        .unwrap();
    app.apply(Event::Completed(request, Err("deleted".into())));
    assert!(!app.services.images.contains_key(&key));
    assert_eq!(app.services.error(&task), Some("deleted"));
    assert!(app.services.checkouts[project].error.is_none());
    app.open_file(project.into(), path.into());
    assert!(app.services.busy(&task));
    assert!(app.services.error(&task).is_none());
}

#[test]
fn image_refresh_replaces_in_place_and_checkout_changes_only_expire_its_closed_files() {
    let mut app = Workspace::default();
    let project = "/a";
    let path = "selected.png";
    app.active_project = Some(project.into());
    let open = (project.into(), path.into());
    let other = ("/b".into(), path.into());
    let media = (project.into(), "https://example.org/icon.png".into());
    for key in [open.clone(), other.clone(), media.clone()] {
        app.services.images.insert(key, "cached".into());
    }
    for n in 0..21 {
        app.services
            .images
            .insert((project.into(), format!("closed-{n}.png")), "cached".into());
    }
    app.open_file(project.into(), path.into());
    app.task(Task::file_preview(project, path));
    let request = app.commands().pop().unwrap().0;
    app.apply(Event::Completed(
        request,
        Ok(Reply::Task(TaskReply::Image("updated".into()))),
    ));
    assert_eq!(
        app.services.images.len(),
        24,
        "a replacement needs no eviction"
    );
    app.checkout_changed(project);
    assert_eq!(app.services.images.len(), 3);
    assert_eq!(app.services.images[&open], "updated");
    assert_eq!(app.services.images[&other], "cached");
    assert_eq!(app.services.images[&media], "cached");
    assert!(app.services.busy(&Task::file_preview(project, path)));
}

#[test]
fn real_checkout_watcher_refreshes_edits_and_staging_without_losing_the_draft() {
    use std::{fs, process::Command as Process, time::Instant};
    let directory =
        std::env::temp_dir().join(format!("caelum-live-checkout-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let directory = directory.canonicalize().unwrap();
    let git = |args: &[&str]| {
        let result = Process::new("git")
            .args(args)
            .current_dir(&directory)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    git(&["init", "-q"]);
    fs::write(directory.join("Cargo.lock"), "before\n").unwrap();
    git(&["add", "Cargo.lock"]);
    git(&[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.com",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-qm",
        "fixture",
    ]);
    git(&["checkout", "--detach", "-q"]);
    let project = directory.to_string_lossy().into_owned();
    let mut runtime = Runtime::new(|| {});
    runtime.watch_checkouts(vec![project.clone()]);
    let mut app = Workspace::default();
    app.projects.push(ProjectInfo {
        path: project.clone(),
        name: "Fixture".into(),
    });
    let index = app.new_session(scope(Provider::Codex, &project));
    app.sessions[index].draft = "Keep this independent draft".into();
    app.commands();
    app.open_file(project.clone(), "Cargo.lock".into());
    app.checkout_changed(&project);
    let mut wait = |app: &mut Workspace, ready: &dyn Fn(&Workspace) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            for (id, command) in app.commands() {
                runtime.submit(id, command).unwrap();
            }
            for event in runtime.drain() {
                app.apply(event);
            }
            if ready(app) {
                break;
            }
            assert!(Instant::now() < deadline, "checkout refresh timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait(&mut app, &|a| {
        a.services.checkouts[&project].git.is_some()
            && a.services.checkouts[&project]
                .files
                .contains_key("Cargo.lock")
    });
    fs::write(directory.join("Cargo.lock"), "after\n").unwrap();
    wait(&mut app, &|a| {
        let c = &a.services.checkouts[&project];
        c.files["Cargo.lock"].content == "after\n" && c.git.as_ref().unwrap().changes.len() == 1
    });
    app.task(Task::Diff {
        project: project.clone(),
        path: "Cargo.lock".into(),
    });
    wait(&mut app, &|a| {
        a.services.checkouts[&project]
            .diffs
            .contains_key("Cargo.lock")
    });
    git(&["add", "Cargo.lock"]);
    wait(&mut app, &|a| {
        a.services.checkouts[&project].diffs["Cargo.lock"]
            .staged
            .contains("+after")
    });
    assert_eq!(app.sessions[index].draft, "Keep this independent draft");
    assert_eq!(
        app.services.checkouts[&project].selected_file.as_deref(),
        Some("Cargo.lock")
    );
    drop(runtime);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn checkout_refresh_coalesces_edits_without_losing_inflight_file_updates() {
    let mut app = Workspace::default();
    app.projects.push(ProjectInfo {
        path: "/a".into(),
        name: "a".into(),
    });
    let checkout = app.services.checkouts.entry("/a".into()).or_default();
    checkout.tabs.push("file.rs".into());
    checkout.selected_file = Some("file.rs".into());
    app.checkout_changed("/a");
    let first = app.commands();
    let git = first
        .iter()
        .find(|(_, c)| matches!(c, Command::Task(Task::Git { .. })))
        .unwrap()
        .0;
    let file = first
        .iter()
        .find(|(_, c)| matches!(c, Command::Task(Task::File { .. })))
        .unwrap()
        .0;
    for _ in 0..20 {
        app.checkout_changed("/a");
    }
    assert!(app.commands().is_empty());
    let status = serde_json::from_value(json!({"projectPath":"/a","repositoryRoot":"/a","branch":null,"changes":[{"path":"file.rs","indexStatus":" ","worktreeStatus":"M"}]})).unwrap();
    app.apply(Event::Completed(
        git,
        Ok(Reply::Task(TaskReply::Git(status, vec![]))),
    ));
    let second = app.commands();
    assert_eq!(
        second
            .iter()
            .filter(|(_, c)| matches!(c, Command::Task(Task::Git { .. })))
            .count(),
        1
    );
    assert!(!second
        .iter()
        .any(|(_, c)| matches!(c, Command::Task(Task::File { .. }))));
    app.apply(Event::Completed(
        file,
        Ok(Reply::Task(TaskReply::File(
            caelum_protocol::ProjectFileContent {
                path: "file.rs".into(),
                content: "older snapshot".into(),
                size_bytes: 14,
                truncated: false,
            },
        ))),
    ));
    assert!(
        app.commands()
            .iter()
            .any(|(_, c)| matches!(c, Command::Task(Task::File { path, .. }) if path == "file.rs")),
        "a change during an in-flight read must refresh again"
    );
    assert_eq!(
        app.services.checkouts["/a"].selected_file.as_deref(),
        Some("file.rs")
    );
}

#[test]
fn partial_checkpoint_restore_refreshes_the_remaining_diff() {
    let project = "/checkpoint";
    let tree = "a".repeat(40);
    let mut app = Workspace::default();

    app.task(Task::RestoreCheckpoint {
        project: project.into(),
        tree_oid: tree.clone(),
        expected_worktree: Some("b".repeat(40)),
        paths: Some(vec!["src/session.rs".into()]),
        edits: None,
    });
    let (request, _) = app.commands().pop().expect("partial restore");
    app.apply(Event::Completed(
        request,
        Ok(Reply::Task(TaskReply::CheckpointRestored(vec![
            "src/session.rs".into(),
        ]))),
    ));
    let next = app.commands();
    assert!(app.services.checkouts[project].checkpoint_diff.is_none());
    assert!(next.iter().any(|(_, command)| matches!(
        command,
        Command::Task(Task::CheckpointDiff { project: p, tree_oid })
            if p == project && tree_oid == &tree
    )));
    assert!(next.iter().any(|(_, command)| matches!(
        command,
        Command::Task(Task::Git { project: p }) if p == project
    )));

    app.task(Task::RestoreCheckpoint {
        project: project.into(),
        tree_oid: tree.clone(),
        expected_worktree: Some("c".repeat(40)),
        paths: None,
        edits: None,
    });
    let (request, _) = app.commands().pop().expect("full restore");
    app.apply(Event::Completed(
        request,
        Ok(Reply::Task(TaskReply::CheckpointRestored(Vec::new()))),
    ));
    assert!(app
        .commands()
        .iter()
        .all(|(_, command)| !matches!(command, Command::Task(Task::CheckpointDiff { .. }))));
    assert_eq!(
        app.services.checkouts[project]
            .checkpoint_diff
            .as_ref()
            .map(|(oid, _)| oid.as_str()),
        Some(tree.as_str())
    );
}
