use super::*;
use crate::live::{live, live_mut};
use caelum_core::application::{
    Attachment, AttachmentKind, Command, Event, Reply, Task, TaskReply,
};

const PROJECT: &str = "/projects/caelum";
const IMAGE: &str = "assets/black-hole-ascii-dark-background.png";

fn tab(path: &str) -> String {
    format!("file-tab-{}", crate::code_view::source_key(PROJECT, path))
}

#[test]
fn external_image_and_binary_previews_switch_without_stale_actions() {
    let mut rt = design_runtime("files-image", (800., 620.));
    let path = "/Downloads/02-latency.png";
    rt.update(|s, _| live_mut(s).app.open_file(PROJECT.into(), path.into()));
    let png = Attachment::image(path.into(), include_bytes!("../../../assets/icon.png")).unwrap();
    complete_preview(&mut rt, path, Ok(TaskReply::Image(png.content)));
    assert_eq!(
        element(&rt, "media-image").label.as_deref(),
        Some("02-latency.png")
    );
    click(&mut rt, "attach-preview");
    assert_eq!(live(&rt.state).app.sessions[0].attachments[0].path, path);
    let bin = "data.bin";
    rt.update(|s, _| live_mut(s).app.open_file(PROJECT.into(), bin.into()));
    complete_preview(
        &mut rt,
        bin,
        Ok(TaskReply::Binary {
            size: 3,
            prefix: vec![0, 127, 255],
        }),
    );
    assert!(rt.find("binary-preview").is_some());
    assert!(rt.find("attach-preview").is_none());
    click(&mut rt, "refresh-file-preview");
    complete_preview(&mut rt, bin, Err("File removed".into()));
    assert!(rt.find("binary-preview").is_none());
    assert_visible_once(&rt, "File removed");
}

#[test]
fn image_tabs_fit_expand_and_return_to_the_file_browser() {
    let mut rt = design_runtime("files-image", (1512., 982.));
    let canvas = element(&rt, "image-canvas").rect;
    let image = element(&rt, "media-image");
    assert_eq!(
        image.label.as_deref(),
        Some("black-hole-ascii-dark-background.png")
    );
    assert!((image.rect[2] / image.rect[3] - 2000. / 1122.).abs() < 0.01);
    assert!(image.rect[2] <= canvas[2] + 1. && image.rect[3] <= canvas[3] + 1.);
    assert!(rt.find("find-in-file").is_none());
    click(&mut rt, "media-expand");
    advance(&mut rt, 0.4);
    assert!(element(&rt, "media-image").rect[2] > image.rect[2] + 100.);
    click(&mut rt, "media-actual");
    advance(&mut rt, 0.3);
    assert_eq!(element(&rt, "media-image").rect[2..], [2000., 1122.]);
    click(&mut rt, "workspace-back");
    advance(&mut rt, 0.4);
    assert!(element(&rt, "media-expand").focused);
    assert!(element(&rt, &tab(IMAGE)).item_selected);
    assert_eq!(element(&rt, "media-image").rect[2..], [2000., 1122.]);
    click(&mut rt, &tab("src/main.rs"));
    click(&mut rt, "find-in-file");
    assert!(rt.find("local-file-search").is_some());
    click(&mut rt, &tab(IMAGE));
    advance(&mut rt, 0.4);
    assert!(rt.find("local-file-search").is_none());
    let fit = element(&rt, "media-image").rect;
    let canvas = element(&rt, "image-canvas").rect;
    assert!(
        fit[2] <= canvas[2] + 1. && fit[3] <= canvas[3] + 1.,
        "reopened image {fit:?} should fit the canvas {canvas:?}"
    );

    rt.set_viewport((800., 620.), 1.);
    rt.update(|s, _| s.inspector.set_width(s.inspector.min_width()));
    advance(&mut rt, 0.4);
    click(&mut rt, &format!("close-{}", tab("src/main.rs")));
    advance(&mut rt, 0.4);
    for key in [
        "attach-preview",
        "refresh-file-preview",
        "media-copy",
        "media-expand",
        "media-zoom",
    ] {
        let action = element(&rt, key);
        assert!(
            action.visible[2] >= action.rect[2] - 1. && action.visible[3] >= action.rect[3] - 1.,
            "{action:?}"
        );
    }
    click(&mut rt, &format!("close-{}", tab(IMAGE)));
    assert!(rt.find("media-image").is_none());
    assert!(rt.find("file-tabs").is_none());
}

fn complete_preview(rt: &mut Runtime<Workspace>, path: &str, result: Result<TaskReply, String>) {
    rt.update(|s, _| {
        let app = &mut live_mut(s).app;
        let (id, _) = app
            .commands()
            .into_iter()
            .find(|(_, command)| {
                matches!(
                    command, Command::Task(Task::Image { project, source } | Task::File { project, path: source })
                        if project == PROJECT && source == path
                )
            })
            .expect("read the selected image from its checkout");
        app.apply(Event::Completed(id, result.map(Reply::Task)));
    });
    advance(rt, 0.3);
}

fn assert_visible_once(rt: &Runtime<Workspace>, text: &str) {
    assert_eq!(
        rt.elements()
            .iter()
            .filter(|e| !e.exiting && e.text.as_deref() == Some(text) && e.visible[3] > 0.)
            .count(),
        1,
        "{text}"
    );
}

#[test]
fn closing_a_text_tab_reloads_the_image_if_it_was_evicted() {
    let mut rt = design_runtime("files-image", (800., 620.));
    click(&mut rt, &tab("src/main.rs"));
    // Evict the decoded image too, then let the production decoder wake the idle view.
    let (wake, ready) = std::sync::mpsc::channel();
    let l = live_mut(&mut rt.state);
    l.fixture = false;
    l.media = crate::media::State::new(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    let data = l
        .app
        .services
        .images
        .remove(&(PROJECT.into(), IMAGE.into()))
        .unwrap();
    click(&mut rt, &format!("close-{}", tab("src/main.rs")));
    assert!(rt.find("media-image").is_none());
    complete_preview(&mut rt, IMAGE, Ok(TaskReply::Image(data)));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        ready
            .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .expect("a completed image must wake the Files inspector");
        advance(&mut rt, 0.3);
        if rt.find("media-image").is_some() {
            break;
        }
    }
}

#[test]
fn image_refresh_retries_failed_reads_and_corrupt_data_without_changing_the_attachment() {
    let mut rt = design_runtime("files-image", (800., 620.));
    click(&mut rt, "attach-preview");
    let original = &live(&rt.state).app.sessions[0].attachments[0];
    assert_eq!(original.kind, AttachmentKind::Image);
    assert_eq!(original.path, IMAGE);
    assert_eq!(
        original.content,
        live(&rt.state).app.services.images[&(PROJECT.into(), IMAGE.into())]
    );
    assert!(original.content.len() > 64 * 1024 && !original.truncated);
    let snapshot = original.content.clone();
    click(&mut rt, "refresh-file-preview");
    complete_preview(&mut rt, IMAGE, Err("Image is larger than 10 MB".into()));
    assert_visible_once(&rt, "Image is larger than 10 MB");
    assert!(rt.find("attach-preview").is_none());
    click(&mut rt, "retry-file-preview");
    complete_preview(
        &mut rt,
        IMAGE,
        Ok(TaskReply::Image("data:image/png;base64,AQ==".into())),
    );
    assert!(rt.find("media-image").is_none());
    click(&mut rt, "retry-file-preview");
    let replacement =
        Attachment::image(IMAGE.into(), include_bytes!("../../../assets/icon.png")).unwrap();
    complete_preview(&mut rt, IMAGE, Ok(TaskReply::Image(replacement.content)));
    let [_, _, w, h] = element(&rt, "media-image").rect;
    assert!((w - h).abs() < 1.);
    assert_eq!(
        live(&rt.state).app.sessions[0].attachments[0].content,
        snapshot
    );
}

#[test]
fn svg_files_render_by_default_and_find_reveals_the_source() {
    let mut rt = design_runtime("files-tree", (800., 620.));
    let path = "assets/logo.SVG";
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 50 25"><circle cx="10" cy="10" r="5"/></svg>"#;
    rt.update(|s, _| {
        let app = &mut live_mut(s).app;
        app.services
            .checkouts
            .get_mut(PROJECT)
            .unwrap()
            .files
            .insert(
                path.into(),
                caelum_protocol::ProjectFileContent {
                    path: path.into(),
                    content: svg.into(),
                    size_bytes: svg.len() as u64,
                    truncated: false,
                },
            );
        app.open_file(PROJECT.into(), path.into());
    });
    advance(&mut rt, 0.4);
    let [_, _, w, h] = element(&rt, "media-image").rect;
    assert!((w - 2. * h).abs() < 1.);
    key(
        &mut rt,
        Key::Command('f'),
        Mods {
            cmd: true,
            ..Default::default()
        },
    );
    advance(&mut rt, 0.3);
    assert!(rt.find("local-file-search").is_some());
    assert!(rt.find("media-image").is_none());
    click(&mut rt, "file-view-rendered");
    assert!(rt.find("media-image").is_some());
    assert!(rt.find("local-file-search").is_none());

    click(&mut rt, "refresh-file-preview");
    complete_preview(&mut rt, path, Err("Missing SVG".into()));
    assert_visible_once(&rt, "Missing SVG");
    assert!(rt.find("media-image").is_none());
    click(&mut rt, "retry-file-preview");
    let file = caelum_protocol::ProjectFileContent {
        path: path.into(),
        content: svg.into(),
        size_bytes: 2 * 1024 * 1024,
        truncated: true,
    };
    complete_preview(&mut rt, path, Ok(TaskReply::File(file)));
    assert_visible_once(&rt, "Partial file · preview size limit reached");
    assert!(rt.find("file-view-rendered").is_none());
    assert!(rt.find("media-image").is_none());
    assert!(rt.find("find-in-file").is_some());
}
