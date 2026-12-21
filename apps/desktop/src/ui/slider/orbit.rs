use super::{Position, Stop, TRACK_HEIGHT, slider_controls, track_part};
use crate::{Workspace, theme::palette_ink};
use rune::{Color, El, Icon, Shape, canvas, col, el, icon, row};
use rune_kit::Kit;

pub(crate) fn orbit_slider(
    title: &'static str,
    track_key: &'static str,
    stops: &[Stop<'_>],
    label_width: f32,
    position: Position,
    on_select: impl Fn(&mut Workspace, Option<usize>) + Clone + 'static,
    k: &Kit,
) -> El {
    let orbit = Orbit {
        label_width,
        // Teal through blue to violet.
        ramp: [1, 3, 0].map(|i| palette_ink(i, k)),
    };
    let (track, labels) = slider_controls(
        title,
        track_key,
        stops,
        position,
        Some(&orbit),
        on_select,
        k,
    );
    // Center the end stops over their labels with a full-height hit area.
    let inset = (label_width - TRACK_HEIGHT) / 2.;
    col()
        .w_full()
        .gap(2.)
        .child(row().w_full().px(inset).child(track))
        .child(labels)
}

pub(super) struct Orbit {
    pub(super) label_width: f32,
    ramp: [Color; 3],
}

const STAR: Icon = Icon {
    name: "effort-star",
    view: 12.,
    body: r#"<path fill="currentColor" d="M6 0C7 4.4 7.6 5 12 6C7.6 7 7 7.6 6 12C5 7.6 4.4 7 0 6C4.4 5 5 4.4 6 0Z"/>"#,
};

impl Orbit {
    pub(super) fn color_at(&self, t: f32) -> Color {
        let [start, middle, end] = self.ramp;
        if t <= 0.5 {
            start.mix(middle, t * 2.)
        } else {
            middle.mix(end, t * 2. - 1.)
        }
    }

    // Reveal a fixed gradient so each stop keeps its color as the thumb moves.
    pub(super) fn fill(&self, rail: El, full_width: f32) -> El {
        let [start, middle, end] = self.ramp;
        rail.clip_rounded(1.).child(
            el().absolute(0., 0.)
                .w(full_width)
                .h_full()
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [(0., start), (0.5, middle), (1., end)],
                ),
        )
    }

    pub(super) fn star(&self, center: f32, t: f32, lit: bool, k: &Kit) -> El {
        if !lit {
            return track_part(center - 2., 4., 4.).fill(k.c.border_strong);
        }
        icon(&STAR, 12.)
            .absolute(center - 6., TRACK_HEIGHT / 2. - 6.)
            .color(self.color_at(t))
            .a11y_hidden()
    }

    pub(super) fn sky(&self, width: f32, progress: f32, k: &Kit) -> El {
        // Keep two specks by Low, then reveal denser clusters along the filled rail.
        let points = [
            (0.01, 3.),
            (0.06, 21.),
            (0.19, 18.),
            (0.23, 2.),
            (0.31, 21.),
            (0.38, 3.),
            (0.44, 19.),
            (0.53, 2.),
            (0.61, 5.),
            (0.65, 20.),
            (0.71, 1.),
            (0.78, 21.),
            (0.83, 4.),
            (0.88, 18.),
            (0.92, 22.),
            (0.98, 3.),
        ];
        let usable = width - TRACK_HEIGHT;
        let mut sky = Shape::new();
        for (t, y) in points {
            if t > progress.max(0.06) {
                break;
            }
            let x = (TRACK_HEIGHT / 2. + usable * t).round();
            sky = sky.rounded_rect([x, y, 1.5, 1.5], 0.75, k.alpha(self.color_at(t), 0.55));
        }
        canvas(sky)
            .absolute(0., 0.)
            .size(width, TRACK_HEIGHT)
            .radial_gradient(
                [(TRACK_HEIGHT + usable * progress) / (2. * width), 0.5],
                [(TRACK_HEIGHT + usable * progress) / 2., TRACK_HEIGHT / 2.],
                [
                    (0., k.alpha(self.ramp[1], 0.18 * progress)),
                    (1., Color::TRANSPARENT),
                ],
            )
            .children(
                [
                    (0.14, 1.),
                    (0.35, 17.),
                    (0.57, 17.),
                    (0.69, 4.),
                    (0.8, 0.),
                    (0.94, 2.),
                ]
                .into_iter()
                .filter(|(t, _)| *t <= progress)
                .map(|(t, y)| {
                    icon(&STAR, 5.)
                        .absolute(TRACK_HEIGHT / 2. + usable * t - 2.5, y)
                        .color(k.alpha(self.color_at(t), 0.8))
                }),
            )
            .a11y_hidden()
    }
}
