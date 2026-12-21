mod orbit;

use crate::Workspace;
use orbit::Orbit;
pub(crate) use orbit::orbit_slider;
use rune::{Color, Cursor, Drag, El, Phase, Tx, col, el, row, text};
use rune_kit::Kit;

const THUMB: f32 = 16.;
const TRACK_HEIGHT: f32 = 24.;

fn label(value: &str, k: &Kit) -> El {
    text(value).font(k.ty.small_medium).color(k.c.text_base)
}

pub(crate) struct Stop<'a> {
    pub key: String,
    pub label: &'a str,
    pub description: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub(crate) enum Position {
    Explicit(usize),
    Default(Option<usize>),
}

pub(crate) fn stepped_slider(
    title: &'static str,
    readout: &str,
    track_key: &'static str,
    stops: &[Stop<'_>],
    position: Position,
    on_select: impl Fn(&mut Workspace, Option<usize>) + Clone + 'static,
    k: &Kit,
) -> El {
    let (track, labels) = slider_controls(title, track_key, stops, position, None, on_select, k);
    col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(label(title, k))
                .child(el().grow(1.0))
                .child(text(readout).font(k.ty.small_medium).color(k.c.text_accent)),
        )
        .child(track)
        .child(labels)
}

fn track_part(x: f32, width: f32, height: f32) -> El {
    el().absolute(x, (TRACK_HEIGHT - height) / 2.)
        .size(width, height)
        .radius(height / 2.)
        .a11y_hidden()
}

fn slider_controls(
    title: &'static str,
    track_key: &'static str,
    stops: &[Stop<'_>],
    position: Position,
    orbit: Option<&Orbit>,
    on_select: impl Fn(&mut Workspace, Option<usize>) + Clone + 'static,
    k: &Kit,
) -> (El, El) {
    let count = stops.len();
    let selected = match position {
        Position::Explicit(i) => Some(i),
        Position::Default(i) => i,
    };
    let max_index = count.saturating_sub(1).max(1);
    let progress = selected.unwrap_or(0) as f32 / max_index as f32;
    let track_width = rune::memo::window_layout(track_key).map_or(320.0, |r| r[2].max(64.0));
    let (hit_size, rail_height) = match orbit {
        Some(_) => (TRACK_HEIGHT, 2.),
        None => (THUMB, 4.),
    };
    let inset = hit_size / 2.0;
    let usable = (track_width - hit_size).max(1.0);
    let filled = progress * usable;
    let selected_color = orbit.map_or(k.c.text_base, |style| style.color_at(progress));
    let active = track_part(inset, filled, rail_height);

    let mut track = el()
        .key(track_key)
        .w_full()
        .h(TRACK_HEIGHT)
        .role("slider")
        .label(title)
        .a11y_value(
            selected
                .and_then(|i| stops.get(i))
                .map_or("Default", |s| s.label),
        )
        .cursor(Cursor::Pointer)
        .children(orbit.map(|style| style.sky(track_width, progress, k)))
        .child(track_part(inset, usable, rail_height).fill(k.c.border_base))
        .child(match orbit {
            Some(style) => style.fill(active, usable),
            None => active.fill(k.c.text_accent),
        });
    for i in 0..count {
        let t = i as f32 / max_index as f32;
        let center = inset + t * usable;
        let lit = selected.is_some_and(|selected| i <= selected);
        track = track.child(match orbit {
            Some(style) => style.star(center, t, lit, k),
            None => track_part(center - 2.5, 5., 5.).fill(if lit {
                k.c.text_accent
            } else {
                k.c.border_strong
            }),
        });
    }
    let drag_select = on_select.clone();
    track = track
        .children(selected.map(|_| {
            let thumb = track_part(filled + (hit_size - THUMB) / 2., THUMB, THUMB);
            if orbit.is_some() {
                thumb
                    .key("orbit-thumb")
                    .fill(selected_color)
                    .border(2., k.c.layer_01)
                    .shadow(0., 6., k.alpha(selected_color, 0.45))
            } else {
                thumb.fill(k.c.layer_01).border(2., k.c.text_accent).shadow(
                    0.,
                    2.,
                    k.alpha(Color::BLACK, 0.25),
                )
            }
        }))
        .on_drag(
            move |s: &mut Workspace, d: &mut Drag, tx: &mut Tx| match d.phase {
                Phase::Down | Phase::Move => {
                    if d.phase == Phase::Down {
                        d.data = match position {
                            Position::Explicit(i) => i as f32,
                            Position::Default(_) => -1.,
                        };
                    }
                    tx.instant();
                    let next = (((d.x - inset) / (d.w - hit_size).max(1.)).clamp(0., 1.)
                        * count.saturating_sub(1) as f32)
                        .round() as usize;
                    drag_select(s, Some(next));
                }
                Phase::Up => {
                    if d.cancelled() {
                        drag_select(s, (d.data >= 0.).then_some(d.data as usize));
                    }
                }
            },
        );

    let mut labels = row()
        .w_full()
        .justify_between()
        .center_y()
        .role("radiogroup")
        .label(title);
    for (i, stop) in stops.iter().enumerate() {
        let is_selected = Some(i) == selected;
        let select = on_select.clone();
        let mut item = k
            .interactive(
                row()
                    .min_w(0.)
                    .shrink()
                    .px(4.0)
                    .py(2.0)
                    .radius(4.0)
                    .center()
                    .child(
                        text(stop.label)
                            .min_w(0.)
                            .truncate()
                            .font(if is_selected {
                                k.ty.small_medium
                            } else {
                                k.ty.small
                            })
                            .color(if is_selected {
                                selected_color.mix(k.c.text_base, 0.3)
                            } else {
                                k.c.text_muted
                            }),
                    ),
            )
            .role("radio")
            .label(stop.label)
            .checked(is_selected)
            .focusable(true)
            .focus_selected(is_selected)
            .focus_ring(1.5, 1.0, k.c.border_focus)
            .key(&stop.key)
            .on_press(move |s: &mut Workspace| select(s, Some(i)));
        if let Some(description) = stop.description {
            item = item.description(description);
        }
        if let Some(style) = orbit {
            item = item.w(style.label_width);
            if selected.unwrap_or(0) == i {
                item = item.autofocus();
            }
        }
        labels = labels.child(item);
    }

    (track, labels)
}
