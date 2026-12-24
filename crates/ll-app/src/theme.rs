//! The app's look (UI_DESIGN §6): one set of colours for the dark theme and
//! one for the light, Inter in five sizes, and egui's styles made from them.
//!
//! Screens take their colours from [`colors`] and never name one of their
//! own, so both themes stay readable: the tests check every pair of colours
//! that is read against the contrast it needs.

use eframe::egui;
use egui::epaint::text::{FontData, FontDefinitions, FontTweak, VariationCoords};
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Shadow, Stroke, Style, TextStyle,
    Theme, ThemePreference, Vec2, Visuals,
};
use std::sync::Arc;

const INTER: &[u8] = include_bytes!("../assets/fonts/InterVariable.ttf");
const PHOSPHOR: &[u8] = include_bytes!("../assets/fonts/Phosphor.ttf");

/// The colours of one theme.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Colors {
    /// The top and status bars.
    pub(crate) bar: Color32,
    /// The side panels.
    pub(crate) panel: Color32,
    /// Windows, menus and the canvas toolbar, which lie over the rest.
    pub(crate) raised: Color32,
    /// Behind the piece.
    pub(crate) canvas: Color32,
    /// Inside a box you type in or drag.
    pub(crate) field: Color32,
    /// A button, and it under the mouse and held down.
    pub(crate) button: [Color32; 3],
    /// Lines between areas: they only decorate.
    pub(crate) line: Color32,
    /// The outline of a box you type in or drag.
    pub(crate) border: Color32,
    /// Text: what matters most, then labels and explanations.
    pub(crate) text: Color32,
    pub(crate) secondary: Color32,
    /// The one colour that means "this one": the main button, the focus
    /// ring, links; under the mouse, and held down.
    pub(crate) accent: [Color32; 3],
    pub(crate) on_accent: Color32,
    /// Behind what's selected, and the text on it.
    pub(crate) selection: Color32,
    pub(crate) on_selection: Color32,
    /// Something to look at, something to fix, and all well.
    pub(crate) warning: Color32,
    pub(crate) error: Color32,
    pub(crate) ok: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub(crate) const DARK: Colors = Colors {
    bar: rgb(0x16_17_1a),
    panel: rgb(0x1d_1f_23),
    raised: rgb(0x25_28_2d),
    canvas: rgb(0x11_12_14),
    field: rgb(0x14_15_18),
    button: [rgb(0x30_34_3b), rgb(0x3b_40_49), rgb(0x45_4b_56)],
    line: rgb(0x2f_33_39),
    border: rgb(0x76_7b_85),
    text: rgb(0xe8_ea_ed),
    secondary: rgb(0xa6_ab_b3),
    accent: [rgb(0x3e_c1_d3), rgb(0x6a_d4_e2), rgb(0x2d_a9_ba)],
    on_accent: rgb(0x11_12_14),
    selection: rgb(0x29_58_61),
    on_selection: rgb(0xec_f8_fa),
    warning: rgb(0xe8_b9_31),
    error: rgb(0xff_6b_6f),
    ok: rgb(0x3f_b9_7f),
};

pub(crate) const LIGHT: Colors = Colors {
    bar: rgb(0xff_ff_ff),
    panel: rgb(0xf6_f7_f9),
    raised: rgb(0xff_ff_ff),
    canvas: rgb(0xec_ee_f1),
    field: rgb(0xff_ff_ff),
    button: [rgb(0xe3_e6_eb), rgb(0xd7_db_e2), rgb(0xc9_cf_d8)],
    line: rgb(0xd9_dc_e2),
    border: rgb(0x7d_83_8c),
    text: rgb(0x1b_1d_21),
    secondary: rgb(0x4e_54_5c),
    accent: [rgb(0x0a_6b_79), rgb(0x0c_7a_8a), rgb(0x08_57_63)],
    on_accent: rgb(0xff_ff_ff),
    selection: rgb(0xcb_e3_e7),
    on_selection: rgb(0x08_40_49),
    warning: rgb(0x7a_60_00),
    error: rgb(0xb7_1c_1c),
    ok: rgb(0x18_6a_41),
};

/// The colours of the theme `ui` is drawn in.
pub(crate) fn colors(ui: &egui::Ui) -> &'static Colors {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// `top` laid over `under` at `k` (0 none … 1 all of it).
pub(crate) fn over(under: Color32, top: Color32, k: f32) -> Color32 {
    under.lerp_to_gamma(top, k)
}

/// Inter at its semi-bold weight: headings and what stands out.
pub(crate) fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// The icon font (see `icon.rs`).
pub(crate) fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

/// `words` in the semi-bold weight, at the size of the text around them.
pub(crate) fn strong(words: impl Into<String>) -> RichText {
    RichText::new(words).family(semibold())
}

/// `words` in the small size, for what's only there to be looked up.
pub(crate) fn small(words: impl Into<String>, ui: &egui::Ui) -> RichText {
    RichText::new(words).small().color(colors(ui).secondary)
}

/// A window's or a page's own name.
pub(crate) fn title() -> TextStyle {
    TextStyle::Name("title".into())
}

/// The name on Home.
pub(crate) fn display() -> TextStyle {
    TextStyle::Name("display".into())
}

fn fonts() -> FontDefinitions {
    // egui's own fonts stay behind Inter, and the system's behind those:
    // a file's name can be in any script.
    let mut f = FontDefinitions::default();
    let inter = |weight: f32| {
        Arc::new(FontData::from_static(INTER).tweak(FontTweak {
            coords: VariationCoords::new([("wght", weight)]),
            ..FontTweak::default()
        }))
    };
    f.font_data.insert("inter".to_owned(), inter(400.0));
    f.font_data
        .insert("inter-semibold".to_owned(), inter(600.0));
    f.font_data.insert(
        "phosphor".to_owned(),
        Arc::new(FontData::from_static(PHOSPHOR)),
    );
    let behind = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with = |first: &str| {
        let mut list = vec![first.to_owned()];
        list.extend(behind.iter().cloned());
        list
    };
    f.families.insert(FontFamily::Proportional, with("inter"));
    f.families.insert(semibold(), with("inter-semibold"));
    f.families.insert(icons(), vec!["phosphor".to_owned()]);
    f
}

fn style(s: &mut Style, c: &Colors, dark: bool) {
    let text = |size: f32| FontId::new(size, FontFamily::Proportional);
    let bold = |size: f32| FontId::new(size, semibold());
    s.text_styles = [
        (TextStyle::Small, text(12.0)),
        (TextStyle::Body, text(14.0)),
        (TextStyle::Button, text(14.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
        (TextStyle::Heading, bold(16.0)),
        (title(), bold(20.0)),
        (display(), bold(26.0)),
    ]
    .into();
    s.animation_time = 0.12;
    s.interaction.tooltip_delay = 0.4;
    // Words on a panel aren't for selecting: no text cursor over them.
    s.interaction.selectable_labels = false;

    let p = &mut s.spacing;
    p.item_spacing = Vec2::new(8.0, 6.0);
    p.button_padding = Vec2::new(10.0, 4.0);
    p.interact_size = Vec2::new(40.0, 26.0);
    p.window_margin = Margin::same(16);
    p.menu_margin = Margin::same(6);
    p.indent = 16.0;
    p.icon_width = 16.0;
    p.icon_width_inner = 10.0;
    p.icon_spacing = 6.0;
    p.combo_width = 120.0;
    p.combo_height = 360.0;
    p.slider_width = 140.0;
    p.slider_rail_height = 4.0;
    p.tooltip_width = 320.0;

    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let radius = CornerRadius::same(6);
    let none = Stroke::NONE;
    let ring = Stroke::new(2.0, c.accent[0]);
    let ink = Stroke::new(1.5, c.text);
    let w = &mut v.widgets;
    for x in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        x.corner_radius = radius;
        x.expansion = 0.0;
        x.fg_stroke = ink;
        x.bg_stroke = none;
    }
    w.noninteractive.bg_fill = c.panel;
    w.noninteractive.weak_bg_fill = c.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
    w.inactive.bg_fill = over(c.panel, c.border, 0.45);
    w.inactive.weak_bg_fill = c.button[0];
    w.hovered.bg_fill = over(c.panel, c.border, 0.7);
    w.hovered.weak_bg_fill = c.button[1];
    // egui draws what has the keyboard's focus as if it were held down: its
    // outline is the focus ring.
    w.active.bg_fill = c.accent[0];
    w.active.weak_bg_fill = c.button[2];
    w.active.bg_stroke = ring;
    w.open.bg_fill = c.button[1];
    w.open.weak_bg_fill = c.button[1];

    v.selection.bg_fill = c.selection;
    v.selection.stroke = Stroke::new(1.5, c.on_selection);
    v.hyperlink_color = c.accent[0];
    v.weak_text_color = Some(c.secondary);
    v.warn_fg_color = c.warning;
    v.error_fg_color = c.error;
    v.panel_fill = c.panel;
    v.window_fill = c.raised;
    v.window_stroke = Stroke::new(1.0, over(c.raised, c.border, 0.35));
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.faint_bg_color = over(c.panel, c.border, 0.08);
    v.extreme_bg_color = c.field;
    v.text_edit_bg_color = Some(c.field);
    v.code_bg_color = c.field;
    v.slider_trailing_fill = true;
    v.indent_has_left_vline = false;
    v.disabled_alpha = 0.45;
    let shade = if dark { 150 } else { 50 };
    v.window_shadow = Shadow {
        offset: [0, 10],
        blur: 30,
        spread: 0,
        color: Color32::from_black_alpha(shade),
    };
    v.popup_shadow = Shadow {
        offset: [0, 5],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(shade),
    };
    s.visuals = v;
}

/// Which theme the app is drawn in, as it's saved.
pub(crate) const THEMES: [(&str, &str); 3] = [
    ("system", "Like the computer"),
    ("dark", "Dark"),
    ("light", "Light"),
];

/// The interface sizes on offer, in percent.
pub(crate) const SCALES: [u32; 8] = [80, 90, 100, 110, 125, 150, 175, 200];

/// Switches to a saved theme (anything unknown: like the computer).
pub(crate) fn set_theme(ctx: &egui::Context, saved: &str) {
    ctx.set_theme(match saved {
        "dark" => ThemePreference::Dark,
        "light" => ThemePreference::Light,
        _ => ThemePreference::System,
    });
}

/// Draws everything at `percent` of its size.
#[expect(clippy::cast_precision_loss, reason = "80–200 percent")]
pub(crate) fn set_scale(ctx: &egui::Context, percent: u32) {
    ctx.set_zoom_factor(percent.clamp(SCALES[0], 200) as f32 / 100.0);
}

/// Puts the fonts and both themes into `ctx`, once at the start.
pub(crate) fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.style_mut_of(Theme::Dark, |s| style(s, &DARK, true));
    ctx.style_mut_of(Theme::Light, |s| style(s, &LIGHT, false));
    // Ctrl + and − zoom the piece; the interface has its own keys.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

/// Runs an empty frame: fonts are only there after the first.
#[cfg(test)]
pub(crate) fn one_frame(ctx: &egui::Context) {
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.label("");
    });
    // Nothing here paints: egui wants to know its textures are dropped.
    out.textures_delta.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG's relative luminance.
    fn luminance(c: Color32) -> f64 {
        let f = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                libm::pow((v + 0.055) / 1.055, 2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Text needs 4.5:1 on what it's written on; outlines, icons and the
    /// focus ring 3:1 (WCAG 2.2 §1.4.3, §1.4.11).
    #[test]
    fn everything_that_is_read_stands_out() {
        for (name, c) in [("dark", &DARK), ("light", &LIGHT)] {
            let areas = [
                ("bar", c.bar),
                ("panel", c.panel),
                ("raised", c.raised),
                ("canvas", c.canvas),
                ("field", c.field),
            ];
            for (area, bg) in areas {
                for (what, fg) in [
                    ("text", c.text),
                    ("secondary", c.secondary),
                    ("accent", c.accent[0]),
                    ("warning", c.warning),
                    ("error", c.error),
                    ("ok", c.ok),
                ] {
                    let k = contrast(fg, bg);
                    assert!(k >= 4.5, "{name}: {what} on {area} is {k:.2}");
                }
                let k = contrast(c.border, bg);
                assert!(k >= 3.0, "{name}: border on {area} is {k:.2}");
            }
            for (k, b) in c.button.iter().enumerate() {
                let got = contrast(c.text, *b);
                assert!(got >= 4.5, "{name}: text on button {k} is {got:.2}");
            }
            for (k, a) in c.accent.iter().enumerate() {
                let got = contrast(c.on_accent, *a);
                assert!(got >= 4.5, "{name}: text on accent {k} is {got:.2}");
            }
            let got = contrast(c.on_selection, c.selection);
            assert!(got >= 4.5, "{name}: text on selection is {got:.2}");
        }
    }

    /// A context with the app's fonts, one frame in.
    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        install(&ctx);
        one_frame(&ctx);
        ctx
    }

    #[test]
    fn digits_are_all_one_width() {
        let ctx = ctx();
        for family in [FontFamily::Proportional, semibold()] {
            let font = FontId::new(14.0, family);
            let w: Vec<f32> =
                ctx.fonts_mut(|f| ('0'..='9').map(|c| f.glyph_width(&font, c)).collect());
            assert!(w[0] > 5.0, "{font:?}: {w:?}");
            assert!(w.iter().all(|x| (x - w[0]).abs() < 0.01), "{font:?}: {w:?}");
        }
    }

    /// The words the app uses, in its own font (none from the computer's,
    /// which would look different on each).
    #[test]
    fn inter_has_every_character_the_app_writes() {
        let ctx = egui::Context::default();
        let mut only = fonts();
        only.families
            .insert(FontFamily::Proportional, vec!["inter".to_owned()]);
        ctx.set_fonts(only);
        one_frame(&ctx);
        let more = "–—…·×−±°µ″′~≈≤≥→←↑↓½¼¾²³€£“”‘’éüöñç•";
        let font = FontId::proportional(14.0);
        ctx.fonts_mut(|f| {
            for c in (' '..='~').chain(more.chars()) {
                assert!(f.has_glyph(&font, c), "Inter has no {c:?}");
            }
        });
    }

    #[test]
    fn a_saved_theme_is_used_and_an_unknown_one_follows_the_computer() {
        let ctx = ctx();
        set_theme(&ctx, "light");
        assert_eq!(ctx.theme(), Theme::Light);
        set_theme(&ctx, "dark");
        assert_eq!(ctx.theme(), Theme::Dark);
        set_theme(&ctx, "sepia");
        assert_eq!(ctx.options(|o| o.theme_preference), ThemePreference::System);
        for (id, _) in THEMES {
            set_theme(&ctx, id);
        }
    }
}
