//! Colours, fonts and shapes of the user interface.

use std::sync::Arc;

use game_toolkit::prelude::egui::{
    self, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, Painter, Pos2, RichText, Shadow, Stroke, TextStyle, vec2,
};

/// Ordinary text.
pub const TEXT: Color32 = Color32::from_rgb(238, 241, 247);
/// Text that explains other text.
pub const TEXT_DIM: Color32 = Color32::from_rgb(158, 167, 186);
/// The warm colour of what is chosen.
pub const ACCENT: Color32 = Color32::from_rgb(255, 196, 138);
/// Text on [`ACCENT`] or on white.
pub const INK: Color32 = Color32::from_rgb(18, 22, 33);
/// The dark glass behind the buttons.
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(11, 14, 22, 196);
/// The more solid glass behind text and sliders.
const CARD: Color32 = Color32::from_rgba_premultiplied(14, 18, 29, 236);
/// A faint light on hovered things.
pub const HOVER: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);
/// A stronger light on hovered buttons that have a background already.
pub const BUTTON_HOVER: Color32 = Color32::from_rgba_premultiplied(48, 48, 48, 48);
/// The fine line around glass.
pub const OUTLINE: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);

/// The font family for headlines.
fn strong_family() -> FontFamily {
    FontFamily::Name("strong".into())
}

/// Text in the headline font.
pub fn strong(text: &str, size: f32) -> RichText {
    RichText::new(text).font(strong_font(size)).color(TEXT)
}

/// The headline font at `size` points.
pub fn strong_font(size: f32) -> FontId {
    FontId::new(size, strong_family())
}

/// A card for text and sliders.
pub fn card() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, OUTLINE))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(18, 14))
        .shadow(Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(90),
        })
}

/// Paints a small label at `pos`.
pub fn tag(painter: &Painter, pos: Pos2, align: Align2, text: &str) {
    let galley = painter.layout_no_wrap(text.to_owned(), strong_font(15.0), TEXT);
    let padding = vec2(12.0, 7.0);
    let rect = align.anchor_size(pos, galley.size() + 2.0 * padding);

    painter.rect_filled(rect, 11.0, CARD);
    painter.galley(rect.min + padding, galley, TEXT);
}

/// Turns the animations of the user interface on or off.
pub fn set_motion(ctx: &Context, on: bool) {
    ctx.all_styles_mut(|style| style.animation_time = if on { 0.12 } else { 0.0 });
}

/// Installs the fonts and the style.
pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, 11.5),
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Heading, 20.0),
            (TextStyle::Monospace, 13.0),
        ]
        .map(|(name, size)| (name, FontId::proportional(size)))
        .into();
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.slider_rail_height = 4.0;

        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.window_fill = CARD;
        visuals.window_stroke = Stroke::new(1.0, OUTLINE);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, INK);
        visuals.slider_trailing_fill = true;
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(52, 60, 80);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        visuals.widgets.active.fg_stroke = Stroke::new(2.0, ACCENT);
    });
}

/// Geist for text, Phosphor for icons, and egui's own fonts for everything else.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "geist",
            include_bytes!("../../assets/fonts/Geist-Medium.ttf").as_slice(),
        ),
        (
            "geist-strong",
            include_bytes!("../../assets/fonts/Geist-SemiBold.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }

    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "geist".into());
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    let mut strong = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    strong.insert(0, "geist-strong".into());
    fonts.families.insert(strong_family(), strong);

    fonts
}
