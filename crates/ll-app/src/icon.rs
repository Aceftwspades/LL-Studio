//! The icons: Phosphor, regular weight (`assets/fonts/README.md`). An icon is
//! painted, in the colour of the words beside it, so it never becomes part of
//! a control's name: screen readers and tests hear the words alone.

use crate::theme;
use eframe::egui;
use egui::{Align2, Atom, Color32, FontId, Painter, Rect, Vec2};

/// One icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Icon(char);

impl Icon {
    pub(crate) const ARROW_COUNTER_CLOCKWISE: Self = Self('\u{e038}');
    pub(crate) const ARROW_DOWN: Self = Self('\u{e03e}');
    pub(crate) const ARROW_LEFT: Self = Self('\u{e058}');
    pub(crate) const ARROW_RIGHT: Self = Self('\u{e06c}');
    pub(crate) const ARROW_U_UP_LEFT: Self = Self('\u{e08a}');
    pub(crate) const ARROW_U_UP_RIGHT: Self = Self('\u{e08c}');
    pub(crate) const ARROW_UP: Self = Self('\u{e08e}');
    pub(crate) const CARET_DOWN: Self = Self('\u{e136}');
    pub(crate) const CARET_RIGHT: Self = Self('\u{e13a}');
    pub(crate) const CHECK: Self = Self('\u{e182}');
    pub(crate) const CHECK_CIRCLE: Self = Self('\u{e184}');
    pub(crate) const COPY: Self = Self('\u{e1ca}');
    pub(crate) const CORNERS_OUT: Self = Self('\u{e1d0}');
    pub(crate) const CUBE: Self = Self('\u{e1da}');
    pub(crate) const DICE_FIVE: Self = Self('\u{e1ee}');
    pub(crate) const DOTS_THREE: Self = Self('\u{e1fe}');
    pub(crate) const DOWNLOAD_SIMPLE: Self = Self('\u{e20c}');
    pub(crate) const EXPORT: Self = Self('\u{eaf0}');
    pub(crate) const EYE: Self = Self('\u{e220}');
    pub(crate) const EYE_SLASH: Self = Self('\u{e224}');
    pub(crate) const FILES: Self = Self('\u{e710}');
    pub(crate) const FILE_SVG: Self = Self('\u{ed08}');
    pub(crate) const FOLDER_OPEN: Self = Self('\u{e256}');
    pub(crate) const GEAR_SIX: Self = Self('\u{e272}');
    pub(crate) const GRID_NINE: Self = Self('\u{ec8c}');
    pub(crate) const HAMMER: Self = Self('\u{e80e}');
    pub(crate) const HEXAGON: Self = Self('\u{e2ae}');
    pub(crate) const HOUSE: Self = Self('\u{e2c2}');
    pub(crate) const INFO: Self = Self('\u{e2ce}');
    pub(crate) const INTERSECT: Self = Self('\u{e2d2}');
    pub(crate) const LAMP: Self = Self('\u{e638}');
    pub(crate) const LIST_CHECKS: Self = Self('\u{eadc}');
    pub(crate) const LOCK_SIMPLE: Self = Self('\u{e308}');
    pub(crate) const LOCK_SIMPLE_OPEN: Self = Self('\u{e30a}');
    pub(crate) const MAGNIFYING_GLASS: Self = Self('\u{e30c}');
    pub(crate) const MAP_TRIFOLD: Self = Self('\u{e31a}');
    pub(crate) const MINUS: Self = Self('\u{e32a}');
    pub(crate) const MOON_STARS: Self = Self('\u{e58e}');
    pub(crate) const PENCIL_SIMPLE: Self = Self('\u{e3b4}');
    pub(crate) const PLUS: Self = Self('\u{e3d4}');
    pub(crate) const RULER: Self = Self('\u{e6b8}');
    pub(crate) const SHUFFLE: Self = Self('\u{e422}');
    pub(crate) const SIDEBAR: Self = Self('\u{ec24}');
    pub(crate) const SQUARES_FOUR: Self = Self('\u{e464}');
    pub(crate) const STACK: Self = Self('\u{e466}');
    pub(crate) const STAR: Self = Self('\u{e46a}');
    pub(crate) const TARGET: Self = Self('\u{e47c}');
    pub(crate) const TEXT_AA: Self = Self('\u{e6ee}');
    pub(crate) const TRASH: Self = Self('\u{e4a6}');
    pub(crate) const WARNING: Self = Self('\u{e4e0}');
    pub(crate) const WAVEFORM: Self = Self('\u{e802}');
    pub(crate) const X: Self = Self('\u{e4f6}');
    pub(crate) const X_CIRCLE: Self = Self('\u{e4f8}');

    /// Every icon the app uses.
    #[cfg(test)]
    const ALL: [Self; 53] = [
        Self::ARROW_COUNTER_CLOCKWISE,
        Self::ARROW_DOWN,
        Self::ARROW_LEFT,
        Self::ARROW_RIGHT,
        Self::ARROW_U_UP_LEFT,
        Self::ARROW_U_UP_RIGHT,
        Self::ARROW_UP,
        Self::CARET_DOWN,
        Self::CARET_RIGHT,
        Self::CHECK,
        Self::CHECK_CIRCLE,
        Self::COPY,
        Self::CORNERS_OUT,
        Self::CUBE,
        Self::DICE_FIVE,
        Self::DOTS_THREE,
        Self::DOWNLOAD_SIMPLE,
        Self::EXPORT,
        Self::EYE,
        Self::EYE_SLASH,
        Self::FILES,
        Self::FILE_SVG,
        Self::FOLDER_OPEN,
        Self::GEAR_SIX,
        Self::GRID_NINE,
        Self::HAMMER,
        Self::HEXAGON,
        Self::HOUSE,
        Self::INFO,
        Self::INTERSECT,
        Self::LAMP,
        Self::LIST_CHECKS,
        Self::LOCK_SIMPLE,
        Self::LOCK_SIMPLE_OPEN,
        Self::MAGNIFYING_GLASS,
        Self::MAP_TRIFOLD,
        Self::MINUS,
        Self::MOON_STARS,
        Self::PENCIL_SIMPLE,
        Self::PLUS,
        Self::RULER,
        Self::SHUFFLE,
        Self::SIDEBAR,
        Self::SQUARES_FOUR,
        Self::STACK,
        Self::STAR,
        Self::TARGET,
        Self::TEXT_AA,
        Self::TRASH,
        Self::WARNING,
        Self::WAVEFORM,
        Self::X,
        Self::X_CIRCLE,
    ];

    /// The icon as part of a button, `size` points square.
    pub(crate) fn atom(self, size: f32) -> Atom<'static> {
        Atom::paint(Vec2::splat(size), move |ui, at| {
            self.paint(ui.painter(), at.rect, at.fallback_text_color);
        })
    }

    /// [`Self::atom`] in a colour of its own.
    pub(crate) fn colored(self, color: Color32, size: f32) -> Atom<'static> {
        Atom::paint(Vec2::splat(size), move |ui, at| {
            self.paint(ui.painter(), at.rect, color);
        })
    }

    /// Paints the icon as big as fits in `rect`, in its middle.
    pub(crate) fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        let size = rect.width().min(rect.height());
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.0,
            FontId::new(size, theme::icons()),
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing icon would show as a box, or as nothing.
    #[test]
    fn the_font_has_every_icon() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        theme::one_frame(&ctx);
        let font = FontId::new(16.0, theme::icons());
        ctx.fonts_mut(|f| {
            for i in Icon::ALL {
                assert!(f.has_glyph(&font, i.0), "{i:?}");
                let w = f.glyph_width(&font, i.0);
                assert!((w - 16.0).abs() < 0.01, "{i:?} is {w} wide");
            }
        });
    }
}
