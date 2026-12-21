use rune::{El, Icon, TextStyle, icon, row, text};
use rune_kit::Kit;

#[derive(Clone, Copy)]
pub(crate) enum Shimmer {
    Still,
    Once,
    Loop,
}

/// A moving highlight over stationary ink. The two slides share a clock and cancel
/// each other's translation; Rune holds them still under reduced motion.
fn shimmer(base: El, highlight: El, width: f32, height: f32, motion: Shimmer) -> El {
    let label = row().size(width, height).clip_rounded(0.).child(base);
    let duration = match motion {
        Shimmer::Still => return label,
        Shimmer::Once => 0.8,
        Shimmer::Loop => 2.2,
    };
    let band = (width * 0.45).clamp(10.0, 42.0);
    let slide = |from, to| {
        let layer = rune::el().absolute(0., 0.).size(band, height).looping(
            rune::LoopSpec::slide(duration, [from, 0.], [to, 0.]).easing(rune::Easing::LINEAR),
        );
        if matches!(motion, Shimmer::Once) {
            layer.loop_times(1)
        } else {
            layer
        }
    };
    label.child(
        slide(-1., width / band)
            .key("shimmer-band")
            .a11y_hidden()
            .clip_fade(band / 2., 0., band / 2., 0.)
            .child(
                slide(1., -width / band)
                    .key("shimmer-ink")
                    .child(highlight.absolute(0., 0.)),
            ),
    )
}

pub fn busy_text(value: &str, font: TextStyle, k: &Kit) -> El {
    shimmer_text(value, font, Shimmer::Loop, k)
}

pub(crate) fn shimmer_text(value: &str, font: TextStyle, motion: Shimmer, k: &Kit) -> El {
    let (width, height) = rune::text::measure(value, &[], font, None);
    shimmer(
        text(value).font(font).color(k.c.text_muted),
        text(value).font(font).color(k.c.text_base),
        width.ceil(),
        height.ceil(),
        motion,
    )
    .label(value)
}

pub fn busy_icon(glyph: &'static Icon, size: f32, k: &Kit) -> El {
    shimmer(
        icon(glyph, size).color(k.c.icon_muted),
        icon(glyph, size).color(k.c.icon_base),
        size,
        size,
        Shimmer::Loop,
    )
    .label("Running")
    .key("status-running")
}
