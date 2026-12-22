use super::{Item, Menu, show};
use crate::{
    Workspace,
    composer::chrome::Draft,
    live::{live, live_mut},
    ui,
};
use caelum_core::application::{FeedSession, Task};
use rune::{El, PointerPress, Tx};
use rune_kit::glyphs;

pub(crate) fn link(s: &mut Workspace, owner: FeedSession, url: &str, at: PointerPress, _: &mut Tx) {
    let url = url.to_owned();
    let origin = live(s).focus_key.clone().unwrap_or_else(|| match &owner {
        FeedSession::Local(index) => format!("live-draft-{index}"),
        FeedSession::Vm(link) => format!("remote-draft-{}", link.thread),
    });
    let menu = Menu::new()
        .item(Item::new("open", "Open link").icon(&ui::EXTERNAL))
        .item(Item::new("copy", "Copy link address").icon(&glyphs::COPY));
    show(s, at, origin, menu, move |s, pick, tx| match pick {
        "open" => crate::panels::open_chat_link(s, &owner, &url, tx),
        "copy" => tx.copy(url),
        _ => {}
    });
}

/// The menu's Open action should use the same target (including a search
/// result's line number) as a primary click. A folder always opens.
pub(crate) fn path(
    el: El,
    project: String,
    path: String,
    directory: bool,
    origin: String,
    press: impl Fn(&mut Workspace, &mut Tx) + Clone + 'static,
) -> El {
    el.key(&origin)
        .on_press(press.clone())
        .on_secondary_press(move |s: &mut Workspace, at, _| {
            let l = live(s);
            let press = press.clone();
            let owner = Draft::for_file(l, &project).filter(|draft| {
                !matches!(draft, Draft::Boat(..))
                    || l.app
                        .services
                        .checkouts
                        .get(&project)
                        .is_some_and(|c| c.files.contains_key(&path))
            });
            let project = project.clone();
            let path = path.clone();
            let opened = l
                .app
                .services
                .checkouts
                .get(&project)
                .is_some_and(|c| c.tabs.contains(&path));
            let mut menu = Menu::new()
                .item(
                    Item::new(
                        "open",
                        if directory {
                            "Open folder"
                        } else {
                            "Open file"
                        },
                    )
                    .icon(if directory { &ui::FOLDER } else { &ui::FILE }),
                )
                .separator()
                .item(Item::new("relative", "Copy relative path").icon(&glyphs::COPY))
                .item(Item::new("full", "Copy full path"))
                .item(
                    Item::new("reveal", "Reveal in Finder")
                        .icon(&ui::FOLDER)
                        .enabled(caelum_core::remote::native::checkout_id(&project).is_none()),
                );
            if !directory {
                menu = menu.separator().item(
                    Item::new("attach", "Add to prompt")
                        .icon(&ui::EDIT)
                        .enabled(owner.is_some()),
                );
            }
            if opened {
                menu = menu.item(Item::new("close", "Close file").icon(&glyphs::CLOSE));
            }
            show(s, at, origin.clone(), menu, move |s, pick, tx| match pick {
                "open" if directory => {
                    let l = live_mut(s);
                    l.app
                        .preferences
                        .files
                        .entry(project.clone())
                        .or_default()
                        .expanded
                        .insert(path.clone());
                    l.app.task(Task::Directory {
                        project,
                        path,
                        offset: 0,
                    });
                }
                "open" => press(s, tx),
                "relative" => tx.copy(path),
                "full" => tx.copy(
                    std::path::Path::new(live(s).app.checkout_directory(&project).as_ref())
                        .join(path)
                        .to_string_lossy(),
                ),
                "reveal" => live_mut(s).app.task(Task::Reveal { project, path }),
                "attach" if Draft::for_file(live(s), &project) == owner => {
                    let l = live_mut(s);
                    match owner {
                        Some(Draft::Home(_)) => l.app.home_attach_file(path),
                        Some(Draft::Session(i)) => l.app.attach_file(i, path),
                        Some(draft @ Draft::Boat(..)) => {
                            if let Some(file) = l
                                .app
                                .services
                                .checkouts
                                .get(&project)
                                .and_then(|c| c.files.get(&path))
                            {
                                let snapshot = caelum_core::application::Attachment::new(
                                    path,
                                    file.content.clone(),
                                    None,
                                    file.truncated,
                                );
                                draft.attach_snapshot(l, &project, snapshot);
                            }
                        }
                        _ => {}
                    }
                }
                "close" => crate::panels::close_file(live_mut(s), &project, &path),
                _ => {}
            });
        })
}
