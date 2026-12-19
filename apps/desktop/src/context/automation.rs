use super::{Anchor, Item, Menu, show};
use crate::{
    Workspace, automations,
    live::{live, live_mut},
};

pub(crate) fn button(s: &mut Workspace, id: String) {
    let Some(definition) = live(s).automations.definition(&id) else {
        return;
    };
    let paused = definition.paused;
    let key = format!("automation-actions-{id}");
    let anchor = Anchor::Trigger {
        key: key.clone(),
        menu: "automation",
        label: "Automation actions",
    };
    let menu = Menu::new()
        .item(Item::new("edit", "Edit"))
        .item(Item::new("pause", if paused { "Resume" } else { "Pause" }))
        .item(Item::new("duplicate", "Duplicate"))
        .separator()
        .item(Item::new("delete", "Delete").danger(true));
    show(s, anchor, key, menu, move |s, pick, _| match pick {
        "edit" | "duplicate" => {
            automations::edit(s, &id);
            if let Some(editor) = &mut live_mut(s).automations.editor {
                editor.return_to = format!("automation-actions-{id}");
                if pick == "duplicate" {
                    editor.id = None;
                    editor
                        .name
                        .replace_text(format!("{} copy", editor.name.text));
                }
            }
        }
        "pause" => automations::pause(s, &id, !paused),
        "delete" => automations::request_delete(s, id),
        _ => {}
    });
}
