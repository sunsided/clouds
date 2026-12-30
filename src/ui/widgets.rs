//! The buttons and sliders of the user interface.

use std::ops::RangeInclusive;

use game_toolkit::prelude::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Margin, Painter, Rect, Response, RichText,
    Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::{glide, theme};

/// Side of an icon button. Large enough for a finger.
const BUTTON: f32 = 40.0;

/// A row of buttons on dark glass.
pub fn glass(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::GLASS)
        .stroke(Stroke::new(1.0, theme::OUTLINE))
        .corner_radius(CornerRadius::same(26))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(content);
        });
}

/// Makes room for a painted button and tells screen readers about it.
fn button(ui: &mut Ui, size: egui::Vec2, name: &str, chosen: bool) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, name));

    if response.has_focus() {
        focus_ring(ui, rect);
    }

    (
        rect,
        response.on_hover_cursor(egui::CursorIcon::PointingHand),
    )
}

/// A round button with an icon. `chosen` paints it in the accent colour.
pub fn icon_button(ui: &mut Ui, icon: &str, hint: &str, chosen: bool) -> Response {
    let (rect, response) = button(ui, vec2(BUTTON, BUTTON), hint, chosen);
    if response.hovered() {
        ui.painter()
            .circle_filled(rect.center(), BUTTON / 2.0, theme::HOVER);
    }

    let color = if chosen { theme::ACCENT } else { theme::TEXT };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(20.0),
        color,
    );

    response.on_hover_text(hint)
}

/// An icon and a word without a background.
pub fn quiet_button(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let (rect, response) = button(ui, vec2(66.0, BUTTON), text, false);
    let color = if response.hovered() {
        theme::TEXT
    } else {
        theme::TEXT.gamma_multiply(0.75)
    };

    labelled_icon(ui.painter(), rect, icon, text, color);
    response
}

/// A row of choices. The highlight of the chosen one flows over to the next one, and the words
/// turn dark exactly where it covers them. Returns the choice that was clicked.
///
/// An item is its value, an icon, a word and a hint. The icon and the hint may be empty.
pub fn segments<T: Copy + PartialEq>(
    ui: &mut Ui,
    items: &[(T, &str, &str, &str)],
    chosen: T,
) -> Option<T> {
    let mut clicked = None;
    let mut target = None;
    let mut places = Vec::with_capacity(items.len());

    for (value, icon, text, hint) in items {
        let is_chosen = *value == chosen;
        let (rect, mut response) = button(ui, vec2(84.0, BUTTON), text, is_chosen);
        if is_chosen {
            target = Some((rect, response.has_focus()));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, BUTTON / 2.0, theme::HOVER);
        }
        if !hint.is_empty() {
            response = response.on_hover_text(*hint);
        }
        if response.clicked() {
            clicked = Some(*value);
        }
        places.push((rect, *icon, *text));
    }

    let pill = target.map_or(Rect::NOTHING, |(rect, _)| glide::flow(ui, rect));
    ui.painter()
        .rect_filled(pill, pill.height() / 2.0, Color32::from_gray(244));
    if let Some((rect, true)) = target {
        // The highlight has covered the ring that the button painted.
        focus_ring(ui, rect);
    }

    // The same words again in dark, only where the highlight is.
    let covered = ui.painter().with_clip_rect(pill.intersect(ui.clip_rect()));
    for (rect, icon, text) in places {
        labelled_icon(ui.painter(), rect, icon, text, theme::TEXT);
        labelled_icon(&covered, rect, icon, text, theme::INK);
    }

    clicked
}

/// A button as wide as its card. `main` paints it in the accent colour.
pub fn wide_button(ui: &mut Ui, text: &str, main: bool) -> Response {
    let (rect, response) = button(ui, vec2(ui.available_width(), BUTTON), text, false);
    let (fill, color) = match (main, response.hovered()) {
        (true, false) => (theme::ACCENT, theme::INK),
        (true, true) => (theme::TEXT, theme::INK),
        (false, true) => (theme::BUTTON_HOVER, theme::TEXT),
        (false, false) => (theme::HOVER, theme::TEXT),
    };

    ui.painter().rect_filled(rect, BUTTON / 2.0, fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::strong_font(15.0),
        color,
    );
    if response.has_focus() {
        focus_ring(ui, rect);
    }

    response
}

/// Shows where the keyboard is.
fn focus_ring(ui: &Ui, rect: Rect) {
    let ring = Stroke::new(2.0, theme::ACCENT);
    ui.painter()
        .rect_stroke(rect, rect.height() / 2.0, ring, StrokeKind::Inside);
}

/// Paints an icon and a word, centered in `rect`.
fn labelled_icon(painter: &Painter, rect: Rect, icon: &str, text: &str, color: Color32) {
    let gap = if icon.is_empty() { 0.0 } else { 6.0 };
    let layout = |text: &str, size| {
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), color)
    };
    let icon = layout(icon, 18.0);
    let text = layout(text, 14.0);

    let left = rect.center().x - (icon.size().x + gap + text.size().x) / 2.0;
    let text_left = left + icon.size().x + gap;
    for (x, galley) in [(left, icon), (text_left, text)] {
        let y = rect.center().y - galley.size().y / 2.0;
        painter.galley(pos2(x, y), galley, color);
    }
}

/// A picture with a caption and the name of the chosen preset. `compact` leaves the words out.
pub fn preset_button(
    ui: &mut Ui,
    caption: &str,
    name: &str,
    open: bool,
    compact: bool,
    picture: impl FnOnce(&Ui, Rect),
) -> Response {
    let width = if compact { 40.0 } else { 160.0 };
    let (rect, response) = button(ui, vec2(width, BUTTON), &format!("{caption}: {name}"), open);
    if response.hovered() || open {
        ui.painter().rect_filled(rect, BUTTON / 2.0, theme::HOVER);
    }

    let thumb = Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(36.0, 36.0));
    picture(ui, thumb);

    if !compact {
        let x = thumb.right() + 10.0;
        let small = FontId::proportional(11.5);
        ui.painter().text(
            pos2(x, rect.top() + 11.0),
            Align2::LEFT_CENTER,
            caption,
            small,
            theme::TEXT_DIM,
        );
        ui.painter().text(
            pos2(x, rect.top() + 27.0),
            Align2::LEFT_CENTER,
            name,
            theme::strong_font(14.0),
            theme::TEXT,
        );
    }

    response
}

/// A large picture with its name below, for the preset panels.
pub fn preset_tile(
    ui: &mut Ui,
    name: &str,
    chosen: bool,
    picture: impl FnOnce(&Ui, Rect),
) -> Response {
    let (rect, response) = button(ui, vec2(104.0, 92.0), name, chosen);
    let thumb = Rect::from_min_size(rect.min, vec2(104.0, 68.0));
    picture(ui, thumb);

    if chosen || response.hovered() {
        let color = if chosen {
            theme::ACCENT
        } else {
            theme::TEXT_DIM
        };
        ui.painter()
            .rect_stroke(thumb, 10.0, Stroke::new(2.0, color), StrokeKind::Outside);
    }
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 9.0),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(13.0),
        if chosen { theme::ACCENT } else { theme::TEXT },
    );

    response
}

/// A fine line between two groups of buttons.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, BUTTON), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink2(vec2(0.0, 9.0)).y_range(),
        Stroke::new(1.0, theme::OUTLINE),
    );
}

/// The steps of a stage. The one that `progress` (`0.0..=1.0`) has reached is highlighted.
pub fn chips(ui: &mut Ui, chips: &[&str], progress: f32) {
    let count = f32::from(u8::try_from(chips.len()).unwrap_or(u8::MAX));
    let mut end = 0.0;

    ui.horizontal(|ui| {
        for chip in chips {
            let active =
                progress * count >= end && (progress * count < end + 1.0 || end + 1.0 >= count);
            end += 1.0;
            let (fill, text) = if active {
                (theme::ACCENT, theme::INK)
            } else {
                (theme::GLASS, theme::TEXT_DIM)
            };

            Frame::new()
                .fill(fill)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(11, 6))
                .show(ui, |ui| ui.label(theme::strong(chip, 14.0).color(text)));
        }
    });
}

/// A slider with its name on the left and its value on the right, above the rail.
pub fn slider(
    ui: &mut Ui,
    name: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    decimals: usize,
) {
    const WIDTH: f32 = 236.0;
    ui.vertical(|ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.horizontal(|ui| {
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{value:.decimals$}")).color(theme::TEXT_DIM));
            });
        });

        ui.spacing_mut().slider_width = WIDTH;
        let response = ui.add(egui::Slider::new(value, range).show_value(false));
        response.widget_info(|| WidgetInfo::slider(true, f64::from(*value), name));
    });
}
