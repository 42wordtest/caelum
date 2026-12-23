use super::{Menu, Owner, Source, brand::Brand, effort, open};
use crate::{Workspace, live::live, ui};
use rune::{El, Icon, el, row, text};
use rune_kit::Kit;

pub(super) fn glyph(source: &Source) -> &'static Icon {
    match source.id() {
        "codex" => Brand::OpenAi.glyph(),
        "opencode" => Brand::OpenCode.glyph(),
        "antigravity" => &Icon {
            name: "provider-antigravity",
            view: 24.,
            body: r#"<path d="M2 18c4 0 5-13 10-13s6 13 10 13" fill="none" stroke="currentColor" stroke-width="3.5" stroke-linecap="round"/>"#,
        },
        _ => &Icon {
            name: "provider-pi",
            view: 24.,
            body: r#"<path d="M3 7h18M8 7v8c0 2-1 3-2 4m10-12v9c0 2 1 3 3 2" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"/>"#,
        },
    }
}

pub(crate) fn pill(s: &Workspace, k: &Kit, context: Option<El>) -> El {
    let l = live(s);
    let Some(owner) = Owner::composer(l) else {
        return context.unwrap_or_else(el);
    };
    let source = owner.source();
    let options = owner.options(l);
    let id = options.model.as_deref().or(source.default_model(&l.app));
    let model = source
        .models(&l.app)
        .iter()
        .find(|m| Some(m.id.as_str()) == id);
    let name =
        model
            .map(|m| m.name.as_str())
            .or(id)
            .unwrap_or(if matches!(source, Source::Boat(..)) {
                "Boat default"
            } else {
                "Provider default"
            });
    let enabled = owner.editable(l);
    let segment = |label: &str, value: &str, open: bool, content: El| {
        k.interactive(content)
            .role("combobox")
            .label(label)
            .a11y_value(value)
            .help(format!("{label}: {value}"))
            .expanded(open)
            .disabled(!enabled)
            .focusable(enabled)
            .focus_ring(1.5, 0., k.c.border_focus)
    };
    let has_effort = id.is_some_and(|id| effort::available(l, &owner, id));
    let left = if context.is_none() { k.radius.md } else { 0. };
    let right = if has_effort { 0. } else { k.radius.md };
    let part = row()
        .h(28.)
        .min_w(42.)
        .shrink()
        .center_y()
        .px(8.)
        .gap(6.)
        .corners([left, right, right, left])
        .child(
            text(name)
                .font(k.ty.small_medium)
                .color(k.c.text_base)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
    let has_context = context.is_some();
    let mut pill = row()
        .key("composer-model-effort")
        .min_w(0.)
        .shrink()
        .center_y()
        .padding(2.)
        .radius(ui::Button::RADIUS)
        .fill(ui::tonal_fill(k))
        .children(context)
        .children(has_context.then(|| el().w(1.).h(14.).fill(k.c.border_base)))
        .child(
            segment(
                "Model",
                name,
                l.models.browsing().is_some(),
                part.max_w(174.),
            )
            .key(owner.model_trigger())
            .on_press(|s: &mut Workspace| open(s, None)),
        );
    if has_effort {
        let value = effort::display(model, options.effort.as_deref());
        pill = pill.child(el().w(1.).h(14.).fill(k.c.border_base)).child(
            segment(
                "Reasoning effort",
                value,
                matches!(l.models.menu, Some(Menu::Effort(..))),
                row()
                    .h(28.)
                    .px(8.)
                    .center_y()
                    .min_w(36.)
                    .max_w(96.)
                    .shrink()
                    .corners([0., k.radius.md, k.radius.md, 0.])
                    .child(
                        text(value)
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .min_w(0.)
                            .shrink()
                            .truncate(),
                    ),
            )
            .key(owner.effort_trigger())
            .on_press(effort::open),
        );
    }
    pill
}
