//! App-sized controls, including the same keyboard and disabled treatment everywhere.
use rune::{El, Icon, TextStyle};
use rune_kit::{ButtonSkin, ButtonVariant, Kit};

pub struct Button(pub(super) rune_kit::Button, ButtonVariant, bool);

impl Button {
    pub(crate) const RADIUS: f32 = 8.0;

    pub fn new(label: impl Into<String>) -> Self {
        Self(
            rune_kit::Button::new(label).control_size(rune_kit::ControlSize::Large),
            ButtonVariant::Neutral,
            false,
        )
    }

    pub fn variant(mut self, value: ButtonVariant) -> Self {
        self.0 = self.0.variant(value);
        self.1 = value;
        self
    }

    pub fn disabled(mut self, value: bool) -> Self {
        self.0 = self.0.disabled(value);
        self.2 = value;
        self
    }

    pub fn icon(mut self, value: &'static Icon) -> Self {
        self.0 = self.0.icon(value);
        self
    }

    pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
        self.0 = self.0.on_press(f);
        self
    }

    pub fn on_press_tx<S: 'static>(mut self, f: impl Fn(&mut S, &mut rune::Tx) + 'static) -> Self {
        self.0 = self.0.on_press(f);
        self
    }

    pub fn build(self, k: &Kit) -> El {
        use ButtonVariant as V;
        let Self(button, variant, disabled) = self;
        let mut skin = k.clone();
        skin.ty.ui = TextStyle {
            weight: 450.0,
            ..k.ty.small
        };
        skin.ty.ui_medium = TextStyle {
            weight: 550.0,
            ..k.ty.small_medium
        };
        skin.c.bg_button_neutral = match variant {
            V::Danger => k.alpha(k.c.danger.fg, 0.10),
            V::Warning => k.alpha(k.c.warning.fg, 0.10),
            _ => super::tonal_fill(k),
        };
        let mut surface = ButtonSkin::for_variant(&skin, variant);
        let raised = matches!(variant, V::Neutral | V::Outline | V::Contrast);
        surface.shadows = if raised && !k.dark && !disabled {
            vec![rune::Shadow {
                y: 1.,
                blur: 2.,
                color: k.dark_a(0.08),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        let border = match variant {
            V::Danger => k.alpha(k.c.danger.fg, 0.22),
            V::Warning => k.alpha(k.c.warning.fg, 0.22),
            V::Neutral if k.dark => k.alpha(k.c.text_base, 0.06),
            V::Outline => {
                surface.ring = None;
                k.c.border_base
            }
            V::Contrast => {
                surface.sheen = None;
                if disabled {
                    surface = surface
                        .fill(k.c.layer_03)
                        .ink(k.c.text_muted)
                        .icon(k.c.icon_muted)
                        .disabled_opacity(1.);
                }
                rune::Color::TRANSPARENT
            }
            _ => rune::Color::TRANSPARENT,
        };
        let element = button
            .skin(surface)
            .build(&skin)
            .h(32.0)
            .px(12.0)
            .radius(Self::RADIUS)
            .border(1.0, border)
            .shadow_outside()
            .focus_ring(1.5, 1.0, k.c.border_focus)
            .self_start();
        if variant == V::Outline && !disabled {
            element.hover_border(k.c.border_hover)
        } else {
            element
        }
    }
}
