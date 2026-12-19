//! Automation form and toolbar controls.
use crate::ui::{self, Button};
use rune::{Color, El, Icon, icon, row, text};
use rune_kit::{ButtonVariant, Kit};

static CHEVRON: Icon = Icon {
    name: "automation-chevron",
    view: 14.,
    body: r#"<path d="m3 5 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

fn chevron(angle: f32, k: &Kit) -> El {
    icon(&CHEVRON, 14.)
        .color(k.c.icon_muted)
        .group_color(k.c.icon_base)
        .rotate(angle)
        .rotate_motion(k.motion.disclosure)
        .a11y_hidden()
}

pub(super) fn disclosure(expanded: bool, k: &Kit) -> El {
    chevron(
        if expanded {
            0.
        } else {
            -std::f32::consts::FRAC_PI_2
        },
        k,
    )
}

pub(super) enum Picker {
    Field,
    Filter(bool),
}

impl Picker {
    pub(super) fn render(self, value: &str, open: bool, k: &Kit) -> El {
        let font = if matches!(self, Self::Filter(true)) {
            k.ty.ui_medium
        } else {
            k.ty.ui
        };
        let ink = if !open && matches!(self, Self::Filter(false)) {
            k.c.text_muted
        } else {
            k.c.text_base
        };
        let surface = row()
            .gap(6.)
            .center_y()
            .radius(7.)
            .hover_group()
            .child(
                text(value)
                    .font(font)
                    .color(ink)
                    .group_color(k.c.text_base)
                    .min_w(0.)
                    .grow(1.)
                    .truncate(),
            )
            .child(chevron(if open { std::f32::consts::PI } else { 0. }, k));
        let surface = match self {
            Self::Field => surface
                .w_full()
                .h(34.)
                .px(10.)
                .fill(k.c.bg_base)
                .border(1., k.c.border_base)
                .hover_border(k.c.border_strong),
            Self::Filter(active) => {
                let width = rune::text::measure(value, &[], k.ty.ui_medium, None)
                    .0
                    .ceil()
                    + 38.;
                surface
                    .w(width.clamp(44., 220.))
                    .h(28.)
                    .px(8.)
                    .fill(if active || open {
                        ui::tonal_fill(k)
                    } else {
                        Color::TRANSPARENT
                    })
            }
        };
        let surface = if open {
            surface
                .border(1., k.c.border_focus)
                .hover_border(k.c.border_focus)
        } else {
            surface
        };
        k.interactive(surface).press_on_return()
    }
}

pub(super) fn primary(button: Button, disabled: bool, k: &Kit) -> El {
    let action = if disabled {
        let (fill, ink) = (k.c.layer_03, k.c.text_muted);
        button
            .skin_with(move |skin| skin.fill(fill).ink(ink).disabled_opacity(1.))
            .disabled(true)
            .build(k)
    } else {
        button.variant(ButtonVariant::Contrast).build(k)
    };
    action.min_w(76.).radius(7.).press_on_return()
}

pub(super) fn secondary(button: Button, k: &Kit) -> El {
    button
        .variant(ButtonVariant::Ghost)
        .build(k)
        .radius(7.)
        .border(1., k.c.border_base)
        .hover_border(k.c.border_strong)
        .press_on_return()
}

pub(super) fn action(button: Button, k: &Kit) -> El {
    button
        .build(k)
        .h(26.)
        .px(7.)
        .radius(k.radius.md)
        .focus_ring(1.5, -1.5, k.c.border_focus)
        .press_on_return()
}
