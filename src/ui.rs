//! The user interface: floating dark glass over the picture.

use game_toolkit::prelude::Rng;
use game_toolkit::prelude::egui::{
    self, Align2, Area, Context, Id, Layout, RichText, ScrollArea, Ui, Vec2, vec2,
};

use crate::app::{App, Consent, Control, Panel, Request};
use crate::stage::{Effect, FINISHED};
use crate::{cloud, light};

mod glide;
mod panels;
pub mod theme;
mod thumbnail;
mod widgets;

use egui_phosphor::regular as icon;
use widgets::{glass, icon_button, preset_button, segments};

/// Space between the user interface and the edge of the window, in points.
const EDGE: f32 = 16.0;
/// Windows narrower than this, in points, get the layout for phones.
const NARROW: f32 = 720.0;

/// Builds the user interface for this frame.
pub fn show(ctx: &Context, app: &mut App, rng: &mut Rng) {
    let narrow = ctx.content_rect().width() < NARROW;

    brand(ctx, app);
    actions(ctx, app);
    controls(ctx, app, narrow);
    stage_card(ctx, app, narrow);
    split_labels(ctx, app);
    let before = app.panel;
    bottom_bar(ctx, app, rng, narrow);
    // The click that opens a panel is outside of it, too.
    panel(ctx, app, narrow, app.panel == before);
    toast(ctx, app);
    warning(ctx, app);
}

/// An area at a fixed place of the window.
fn area(name: &str, anchor: Align2, offset: Vec2) -> Area {
    Area::new(Id::unique(name)).anchor(anchor, offset)
}

/// The name of the app and the film button.
fn brand(ctx: &Context, app: &mut App) {
    area("brand", Align2::LEFT_TOP, vec2(EDGE, EDGE)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.set_height(44.0);
            ui.label(RichText::new(icon::CLOUD).size(26.0).color(theme::TEXT));
            ui.label(theme::strong("Clouds", 19.0));
            ui.add_space(4.0);

            let (symbol, text) = if app.film {
                (icon::STOP_CIRCLE, "Stop")
            } else {
                (icon::PLAY_CIRCLE, "Film")
            };
            if widgets::quiet_button(ui, symbol, text)
                .on_hover_text("Watch how the cloud is made")
                .clicked()
            {
                app.toggle_film();
            }
        });
    });
}

/// Pause, reset, photo and fullscreen.
fn actions(ctx: &Context, app: &mut App) {
    area("actions", Align2::RIGHT_TOP, vec2(-EDGE, EDGE)).show(ctx, |ui| {
        glass(ui, |ui| {
            let (symbol, hint) = if app.playing {
                (icon::PAUSE, "Pause (Space)")
            } else {
                (icon::PLAY, "Play (Space)")
            };
            if icon_button(ui, symbol, hint, false).clicked() {
                app.playing = !app.playing;
            }
            let (symbol, hint) = if app.muted {
                (icon::SPEAKER_SLASH, "Thunder on (M)")
            } else {
                (icon::SPEAKER_HIGH, "Thunder off (M)")
            };
            if icon_button(ui, symbol, hint, false).clicked() {
                app.muted = !app.muted;
            }
            if icon_button(ui, icon::ARROW_COUNTER_CLOCKWISE, "Reset (R)", false).clicked() {
                app.reset();
            }
            // The browser has no way to save the picture.
            if cfg!(not(target_arch = "wasm32"))
                && icon_button(ui, icon::CAMERA, "Save a picture (P)", false).clicked()
            {
                app.request = Some(Request::Photo);
            }
            if icon_button(ui, icon::CORNERS_OUT, "Fullscreen (F)", false).clicked() {
                app.request = Some(Request::Fullscreen);
            }
        });
    });
}

/// Orbit, sun or flight.
fn controls(ctx: &Context, app: &mut App, narrow: bool) {
    let top = if narrow { EDGE + 60.0 } else { EDGE };
    area("controls", Align2::CENTER_TOP, vec2(0.0, top)).show(ctx, |ui| {
        glass(ui, |ui| {
            let items = [
                (
                    Control::Orbit,
                    icon::PLANET,
                    "Orbit",
                    "Drag to turn, scroll to zoom (1)",
                ),
                (Control::Sun, icon::SUN, "Sun", "Drag to move the sun (2)"),
                (
                    Control::Fly,
                    icon::PAPER_PLANE_TILT,
                    "Fly",
                    "Drag to look, W A S D Q E to move (3)",
                ),
            ];
            if let Some(control) = segments(ui, &items, app.control) {
                app.set_control(control);
            }
        });
    });
}

/// Headline, steps and slider of the current stage. The finished cloud has none.
fn stage_card(ctx: &Context, app: &mut App, narrow: bool) {
    if app.stage == FINISHED {
        return;
    }

    let stage = app.stage();
    let progress = app.stage_progress();
    let top = if narrow { 136.0 } else { 84.0 };

    area("stage", Align2::CENTER_TOP, vec2(0.0, top)).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            theme::card().show(ui, |ui| {
                ui.vertical(|ui| {
                    let title = format!("{}. {}", app.stage + 1, stage.title);
                    ui.label(theme::strong(&title, 26.0));
                    ui.label(theme::strong(stage.subtitle, 15.0).color(theme::ACCENT));
                    if stage.effect == Effect::Cut {
                        ui.add_space(6.0);
                        widgets::slider(ui, "Cut", &mut app.cut, -0.9..=0.9, 2);
                    }
                });
            });

            // The split shows these as labels on its two sides.
            if !stage.chips.is_empty() && stage.effect != Effect::Compare {
                ui.add_space(8.0);
                widgets::chips(ui, stage.chips, progress);
            }
        });
    });
}

/// The line between straight and bounced light, with a label on each side.
fn split_labels(ctx: &Context, app: &App) {
    let stage = app.stage();
    let split = stage.split(app.stage_progress());
    let [left, right] = stage.chips else {
        return;
    };
    if split < 0.0 {
        return;
    }

    let screen = ctx.content_rect();
    let x = screen.left() + screen.width() * split;
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.vline(x, screen.y_range(), (2.0, egui::Color32::WHITE));

    let y = screen.top() + screen.height() * 0.3;
    for (align, text, offset) in [
        (Align2::RIGHT_CENTER, *left, -14.0),
        (Align2::LEFT_CENTER, *right, 14.0),
    ] {
        theme::tag(&painter, egui::pos2(x + offset, y), align, text);
    }
}

/// Presets, dice, wind, stages and sliders.
fn bottom_bar(ctx: &Context, app: &mut App, rng: &mut Rng, narrow: bool) {
    area("bar", Align2::CENTER_BOTTOM, vec2(0.0, -EDGE)).show(ctx, |ui| {
        glass(ui, |ui| {
            let cloud = &cloud::PRESETS[app.cloud_preset];
            let light = &light::PRESETS[app.light_preset];

            let open = app.panel == Some(Panel::Clouds);
            let thumb = |ui: &Ui, rect| thumbnail::cloud(ui, rect, app.cloud_preset);
            if preset_button(ui, "Clouds", cloud.name, open, narrow, thumb).clicked() {
                app.toggle_panel(Panel::Clouds);
            }
            let open = app.panel == Some(Panel::Lights);
            let thumb = |ui: &Ui, rect| thumbnail::light(ui, rect, app.light_preset);
            if preset_button(ui, "Light", light.name, open, narrow, thumb).clicked() {
                app.toggle_panel(Panel::Lights);
            }
            widgets::divider(ui);

            if icon_button(ui, icon::DICE_FIVE, "Another cloud of this kind", false).clicked() {
                let seed = rng.range_u32(0..u32::from(u16::MAX));
                app.roll(u16::try_from(seed).unwrap_or(0));
            }
            let windy = app.wind_speed > 0.0;
            if icon_button(ui, icon::WIND, "Wind", windy).clicked() {
                app.wind_speed = if windy { 0.0 } else { 0.02 };
            }
            if icon_button(ui, icon::LIGHTNING, "Strike (L)", app.lightning > 0.0).clicked() {
                app.strike();
            }
            for (panel, symbol, hint) in [
                (Panel::Stages, icon::STACK, "How it is made"),
                (Panel::Tune, icon::SLIDERS_HORIZONTAL, "Tune"),
            ] {
                if icon_button(ui, symbol, hint, app.panel == Some(panel)).clicked() {
                    app.toggle_panel(panel);
                }
            }
        });
    });
}

/// The open panel: above the bar, or at the right side of a wide window.
///
/// If `can_close`, a click outside closes it. The sliders stay open, as the user looks at the
/// cloud while they tune it.
fn panel(ctx: &Context, app: &mut App, narrow: bool, can_close: bool) {
    let Some(panel) = app.panel else {
        return;
    };

    let at_side = panel == Panel::Tune && !narrow;
    let (anchor, offset) = if at_side {
        (Align2::RIGHT_TOP, vec2(-EDGE, EDGE + 64.0))
    } else {
        (Align2::CENTER_BOTTOM, vec2(0.0, -EDGE - 72.0))
    };
    let screen = ctx.content_rect();
    let max_height = if at_side {
        screen.height() - 2.0 * EDGE - 100.0
    } else {
        // Leave the cloud visible while the user tunes it.
        screen.height() * 0.5
    };

    // The name has the side in it: an area keeps its size, and the layouts differ.
    let name = format!("panel {panel:?} {narrow}");
    let shown = area(&name, anchor, offset).show(ctx, |ui| {
        theme::card().show(ui, |ui| {
            ScrollArea::vertical()
                .max_height(max_height.max(120.0))
                // Without this, the area never grows past its first size.
                .min_scrolled_height(max_height.max(120.0))
                .show(ui, |ui| match panel {
                    Panel::Clouds => panels::clouds(ui, app),
                    Panel::Lights => panels::lights(ui, app),
                    Panel::Stages => panels::stages(ui, app),
                    Panel::Tune => panels::tune(ui, app),
                });
        });
    });

    if can_close && panel != Panel::Tune && shown.response.clicked_elsewhere() {
        app.panel = None;
    }
}

/// A short message above the bar.
fn toast(ctx: &Context, app: &App) {
    let Some(text) = app.toast() else {
        return;
    };

    area("toast", Align2::CENTER_BOTTOM, vec2(0.0, -EDGE - 76.0)).show(ctx, |ui| {
        theme::card().show(ui, |ui| {
            ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(RichText::new(icon::CHECK_CIRCLE).color(theme::ACCENT));
                ui.label(text);
            });
        });
    });
}

/// Asks before the first lightning whether flashing light is fine.
fn warning(ctx: &Context, app: &mut App) {
    if !matches!(app.consent, Consent::Asking { .. }) {
        return;
    }

    let mut answer = None;
    egui::Modal::new(Id::unique("warning"))
        // Not glass: nothing may shine through a warning.
        .frame(theme::card().fill(theme::INK))
        .show(ctx, |ui| {
            ui.set_width(300.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icon::LIGHTNING)
                        .size(26.0)
                        .color(theme::ACCENT),
                );
                ui.label(theme::strong("Flashing light ahead", 20.0));
            });
            ui.add_space(4.0);
            ui.label(
                "The full storm flickers fast and bright. This can trigger seizures in people \
                 with photosensitive epilepsy.",
            );
            ui.add_space(10.0);

            // The careful choice comes first where the system asks for less motion.
            let mut choices = [
                ("Full storm", Some(false)),
                ("Softer flashes", Some(true)),
                ("No lightning", None),
            ];
            if app.soft_flashes {
                choices.swap(0, 1);
            }
            for (i, (text, choice)) in choices.into_iter().enumerate() {
                if widgets::wide_button(ui, text, i == 0).clicked() {
                    answer = Some(choice);
                }
            }
        });

    if let Some(choice) = answer {
        app.answer_warning(choice);
    }
}
