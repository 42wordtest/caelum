use super::{Menu, Owner, Source, blur, close};
use crate::{
    Workspace,
    live::{Live, live, live_mut},
    select::choice_label,
    theme::palette_ink,
    ui::{
        self,
        slider::{CompactStyle, Position, Stop, stepped_slider_compact},
    },
};
use caelum_core::remote::ModelCatalogue;
use caelum_protocol::{ProviderChoice, ProviderModelChoice};
use rune::{El, Key, KeyEvent, Tx, col, row, text};
use rune_kit::{Kit, Placement, ScrollBar, popover};
use std::rc::Rc;

fn effective_id(l: &Live, owner: &Owner) -> Option<String> {
    owner
        .options(l)
        .model
        .or_else(|| owner.source().default_model(&l.app).map(str::to_owned))
}

pub(super) fn available(l: &Live, owner: &Owner, id: &str) -> bool {
    effective_id(l, owner).as_deref() == Some(id)
        && (owner
            .source()
            .models(&l.app)
            .iter()
            .any(|m| m.id == id && !m.efforts.is_empty())
            || matches!(owner, Owner::Boat { .. })
                && !matches!(l.app.remote.models, ModelCatalogue::Ready(_)))
}

pub(crate) fn open(s: &mut Workspace) {
    let l = live_mut(s);
    let Some(owner) = Owner::composer(l).filter(|o| o.active(l)) else {
        return;
    };
    let Some(id) = effective_id(l, &owner).filter(|id| available(l, &owner, id)) else {
        return;
    };
    blur(l, &owner);
    owner.source().refresh(&mut l.app);
    l.models.menu = Some(Menu::Effort(owner, id));
}

fn levels(model: &ProviderModelChoice) -> Vec<&ProviderChoice> {
    const ORDER: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
    let rank = |e: &ProviderChoice| ORDER.iter().position(|id| id.eq_ignore_ascii_case(&e.id));
    let mut levels: Vec<_> = model.efforts.iter().collect();
    if levels.iter().all(|e| rank(e).is_some()) {
        levels.sort_by_key(|e| rank(e));
    }
    levels
}

fn selected<'a>(model: &'a ProviderModelChoice, current: Option<&'a str>) -> Option<&'a str> {
    current
        .filter(|s| !s.is_empty())
        .or(model.default_effort.as_deref())
}

pub(super) fn display<'a>(
    model: Option<&'a ProviderModelChoice>,
    current: Option<&'a str>,
) -> &'a str {
    model
        .and_then(|m| {
            m.efforts
                .iter()
                .find(|e| Some(e.id.as_str()) == selected(m, current))
                .map(choice_label)
        })
        .or(current.filter(|s| !s.is_empty()))
        .unwrap_or("Default")
}

fn apply(s: &mut Workspace, level: Option<&str>) {
    let l = live_mut(s);
    let Some(Menu::Effort(owner, id)) = &l.models.menu else {
        return;
    };
    if !owner.active(l)
        || !available(l, owner, id)
        || level.is_some_and(|v| {
            !owner
                .source()
                .models(&l.app)
                .iter()
                .any(|m| &m.id == id && m.efforts.iter().any(|e| e.id == v))
        })
    {
        return;
    }
    match owner {
        Owner::Home(scope, _) => {
            let mut options = l.app.home_options();
            options.effort = level.map(str::to_owned);
            l.app.home.draft.options = options;
            l.app.home.draft.provider = Some(scope.provider);
        }
        Owner::Session(i, _) => l.app.set_effort(*i, level.map(str::to_owned)),
        Owner::Boat {
            checkout,
            thread,
            provider,
            ..
        } => {
            l.app.set_vm_effort(checkout, thread, *provider, id, level);
        }
        Owner::Defaults(_) | Owner::Subagent(..) => {}
    }
}

pub(super) fn key(s: &mut Workspace, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let l = live(s);
    let Some(Menu::Effort(owner, id)) = &l.models.menu else {
        return false;
    };
    if ev.key == Key::Enter {
        close(s);
        return true;
    }
    let source = owner.source();
    let Some(m) = source
        .models(&l.app)
        .iter()
        .find(|m| &m.id == id && !m.efforts.is_empty())
    else {
        return false;
    };
    let levels = levels(m);
    let options = owner.options(l);
    let at = levels
        .iter()
        .position(|e| Some(e.id.as_str()) == selected(m, options.effort.as_deref()));
    let last = levels.len() - 1;
    let vertical = tx.focus_within("effort-list");
    let next = match (&ev.key, vertical) {
        (Key::Right, _) | (Key::Up, false) | (Key::Down, true) => {
            at.map_or(0, |i| (i + 1).min(last))
        }
        (Key::Left, _) | (Key::Down, false) | (Key::Up, true) => at.unwrap_or(0).saturating_sub(1),
        (Key::Home, _) => 0,
        (Key::End, _) => last,
        _ => return false,
    };
    let value = levels[next].id.clone();
    apply(s, Some(&value));
    if vertical {
        tx.focus(format!("effort-stop-{value}"), true);
    }
    true
}

fn effort_list(
    stops: &[Stop<'_>],
    selected: Option<usize>,
    select: impl Fn(&mut Workspace, Option<usize>) + Clone + 'static,
    k: &Kit,
) -> El {
    let mut list = col()
        .w_full()
        .key("effort-list")
        .focus_group()
        .role("radiogroup")
        .label("Reasoning effort");
    for (i, stop) in stops.iter().enumerate() {
        let select = select.clone();
        let key = stop.key.clone();
        let checked = Some(i) == selected;
        let mut item = ui::choice(stop.label, "", checked, k)
            .min_h(32.)
            .py(4.)
            .key(&stop.key)
            .role("radio")
            .checked(checked)
            .focus_selected(checked)
            .on_focus_change_any(move |focused, tx| {
                if focused {
                    tx.scroll_into_view(&key);
                }
            })
            .on_press(move |s: &mut Workspace| select(s, Some(i)));
        if i == selected.unwrap_or(0) {
            item = item.autofocus();
        }
        list = list.child(item);
    }
    popover::fit_scroll(list).max_h(224.).scroll_bar(k)
}

pub(super) fn overlay(s: &Workspace, k: &Kit, layers: &mut Vec<El>, owner: &Owner, id: &str) {
    let l = live(s);
    let source = owner.source();
    let model = source.models(&l.app).iter().find(|m| m.id == id);
    let options = owner.options(l);
    let current = options.effort.as_deref();
    let customized = current.is_some_and(|s| !s.is_empty());
    let available =
        rune::memo::window_layout("shell").map_or(560., |r| (r[2] - 16.).clamp(1., 560.));
    let reset_label = if matches!(source, Source::Boat(..)) {
        "Reset to Boat default"
    } else {
        "Reset to model default"
    };
    let reset = k
        .interactive(row().h(24.).px(6.).center_y().radius(5.).child(
            text("Reset").font(k.ty.small).color(if customized {
                k.c.text_muted
            } else {
                k.c.text_faint
            }),
        ))
        .key("effort-reset")
        .role("button")
        .label(reset_label)
        .help(reset_label)
        .focusable(true)
        .focus_ring(1.5, 0., k.c.border_focus)
        .on_press(|s: &mut Workspace| {
            apply(s, None);
            close(s);
        });
    let header = row()
        .w_full()
        .center_y()
        .gap(8.)
        .child(
            col()
                .min_w(0.)
                .grow(1.)
                .gap(2.)
                .child(
                    text("Reasoning effort")
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(model.map_or(id, |m| &m.name))
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate(),
                ),
        )
        .child(reset);
    let mut body = col()
        .key("effort-content")
        .w(available.min(280.))
        .padding(12.)
        .gap(10.)
        .label("Reasoning effort")
        .role("dialog")
        .modal(true, close)
        .focus_return(owner.editor_key())
        .child(header);
    if let Some(m) = model.filter(|m| !m.efforts.is_empty()) {
        let ordered = levels(m);
        let at = ordered
            .iter()
            .position(|e| Some(e.id.as_str()) == selected(m, current));
        let stops: Vec<_> = ordered
            .iter()
            .map(|e| Stop {
                key: format!("effort-stop-{}", e.id),
                label: choice_label(e),
                description: None,
            })
            .collect();
        let levels: Rc<[_]> = ordered.iter().map(|e| e.id.clone()).collect();
        let position = match (at, current.filter(|s| !s.is_empty())) {
            (Some(i), Some(_)) => Position::Explicit(i),
            _ => Position::Default(at),
        };
        let target = (owner.clone(), id.to_owned());
        let select = move |s: &mut Workspace, i: Option<usize>| {
            if matches!(&live(s).models.menu, Some(Menu::Effort(o,m)) if o == &target.0 && m == &target.1)
            {
                apply(s, i.and_then(|i| levels.get(i)).map(String::as_str));
            }
        };
        // Reserve the selected weight at every stop so a drag never shifts the track.
        let label_width = stops
            .iter()
            .map(|stop| {
                rune::text::measure(stop.label, &[], k.ty.small_medium, None)
                    .0
                    .ceil()
                    + 12.
            })
            .fold(24., f32::max);
        let width = label_width * stops.len() as f32 + 24.;
        if stops.len() > 1 && width <= available {
            body = body
                .w(width.max(280.).min(available))
                .child(stepped_slider_compact(
                    "Reasoning effort",
                    "effort-slider",
                    &stops,
                    CompactStyle {
                        label_width,
                        // Teal through blue to violet.
                        ramp: [1, 3, 0].map(|i| palette_ink(i, k)),
                    },
                    position,
                    select,
                    k,
                ));
        } else {
            body = body
                .w((label_width + 64.).max(280.).min(available))
                .child(effort_list(&stops, at, select, k));
        }
    } else if let Some(detail) = source.notice(&l.app) {
        body = body.child(ui::caption(detail, k));
    }
    layers.push(ui::popup_scrim("effort-scrim", close));
    // Both edges must stay put if the popover flips alignment in a narrow pane.
    // The effort label resizes during a drag and Stop joins Send during a turn.
    let anchor = match owner {
        Owner::Session(..) => "send",
        _ => "composer-submit-actions",
    };
    layers.push(popover::anchored(
        k,
        popover::raised(k, body, ui::POPUP_RADIUS),
        anchor,
        Placement::TopEnd,
        ui::POPUP_OFFSET,
    ));
}
