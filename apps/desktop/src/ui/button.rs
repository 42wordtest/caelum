//! App-sized controls, including the same keyboard and disabled treatment everywhere.
use rune::{El, Icon, TextStyle};
use rune_kit::{ButtonVariant, Kit};

pub struct Button(pub(super) rune_kit::Button, ButtonVariant, bool);

impl Button {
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
        let mut skin = k.clone();
        skin.ty.ui = TextStyle {
            weight: 450.0,
            ..k.ty.small
        };
        skin.ty.ui_medium = TextStyle {
            weight: 550.0,
            ..k.ty.small_medium
        };
        skin.elevation.button_neutral.clear();
        skin.elevation.button_contrast.clear();
        skin.c.bg_button_neutral = match self.1 {
            V::Danger => k.alpha(k.c.danger.fg, 0.10),
            V::Warning => k.alpha(k.c.warning.fg, 0.10),
            _ => super::tonal_fill(k),
        };
        skin.c.bg_contrast = k.c.bg_accent;
        skin.c.text_contrast = k.c.submit_fg;
        let border = match self.1 {
            V::Danger => k.alpha(k.c.danger.fg, 0.22),
            V::Warning => k.alpha(k.c.warning.fg, 0.22),
            V::Outline => k.c.border_base,
            _ => rune::Color::TRANSPARENT,
        };
        let inner = if self.1 == V::Contrast && self.2 {
            let (fill, ink) = (k.c.layer_03, k.c.text_muted);
            self.0
                .skin_with(move |s| s.fill(fill).ink(ink).disabled_opacity(1.))
        } else {
            self.0
        };
        let element = inner
            .build(&skin)
            .h(32.0)
            .px(12.0)
            .radius(8.0)
            .border(1.0, border)
            .focus_ring(1.5, 1.0, k.c.border_focus)
            .self_start();
        if self.1 == V::Contrast {
            element.gradient(rune::Color::TRANSPARENT, rune::Color::TRANSPARENT)
        } else {
            element
        }
    }
}
