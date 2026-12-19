use crate::Workspace;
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

pub(crate) struct CompactStyle {
    pub label_width: f32,
    pub ramp: [Color; 3],
}

impl CompactStyle {
    fn color_at(&self, t: f32) -> Color {
        let [start, middle, end] = self.ramp;
        if t <= 0.5 {
            start.mix(middle, t * 2.)
        } else {
            middle.mix(end, t * 2. - 1.)
        }
    }

    // Reveal a fixed gradient so each stop keeps its color as the thumb moves.
    fn fill(&self, rail: El, full_width: f32) -> El {
        let [start, middle, end] = self.ramp;
        rail.clip_rounded(2.).child(
            el().absolute(0., 0.)
                .w(full_width)
                .h_full()
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [(0., start), (0.5, middle), (1., end)],
                ),
        )
    }
}

pub(crate) fn stepped_slider_compact(
    title: &'static str,
    track_key: &'static str,
    stops: &[Stop<'_>],
    style: CompactStyle,
    position: Position,
    on_select: impl Fn(&mut Workspace, Option<usize>) + Clone + 'static,
    k: &Kit,
) -> El {
    let (track, labels) = slider_controls(
        title,
        track_key,
        stops,
        position,
        Some(&style),
        on_select,
        k,
    );
    // Center the first and last ticks over their labels. The hit area follows the track.
    let inset = (style.label_width - THUMB) / 2.;
    col()
        .w_full()
        .gap(2.0)
        .child(row().w_full().px(inset).child(track))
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
    compact: Option<&CompactStyle>,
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
    let thumb = THUMB;
    let inset = thumb / 2.0;
    let usable = (track_width - thumb).max(1.0);
    let thumb_x = progress * usable;
    let selected_color = compact.map_or(k.c.text_base, |style| style.color_at(progress));
    let (rail_height, tick) = match compact {
        Some(_) => (2., 8.),
        None => (4., 5.),
    };
    let active = track_part(inset, thumb_x, 4.);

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
        .child(track_part(inset, usable, rail_height).fill(k.c.border_base))
        .child(match compact {
            Some(style) => style.fill(active, usable),
            None => active.fill(k.c.text_accent),
        });
    for i in 0..count {
        let t = i as f32 / max_index as f32;
        let x = inset + t * usable - tick / 2.;
        let color = if selected.is_some_and(|selected| i <= selected) {
            compact.map_or(k.c.text_accent, |style| style.color_at(t))
        } else {
            k.c.border_strong
        };
        track = track.child(track_part(x, tick, tick).fill(color));
    }
    let drag_select = on_select.clone();
    track = track
        .children(selected.map(|_| {
            if compact.is_some() {
                track_part(thumb_x, thumb, thumb)
                    .fill(selected_color)
                    .border(2., k.c.layer_01)
                    .shadow(0., 6., k.alpha(selected_color, 0.45))
            } else {
                track_part(thumb_x, thumb, thumb)
                    .fill(k.c.layer_01)
                    .border(2., k.c.text_accent)
                    .shadow(0., 2., k.alpha(Color::BLACK, 0.25))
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
                    let next = (((d.x - inset) / (d.w - thumb).max(1.)).clamp(0., 1.)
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
        if let Some(style) = compact {
            item = item.w(style.label_width);
            if selected.unwrap_or(0) == i {
                item = item.autofocus();
            }
        }
        labels = labels.child(item);
    }

    (track, labels)
}
