//! What is inside the panels.

use game_toolkit::prelude::egui::{self, Grid, RichText, Sense, Ui, vec2};

use super::{theme, thumbnail, widgets};
use crate::app::{App, Quality};
use crate::cloud::{self, MAX_TOWERS};
use crate::light;
use crate::stage::STAGES;
use widgets::slider;

/// Tiles in one row of the preset panels.
const COLUMNS: usize = 3;

/// The cloud presets.
pub fn clouds(ui: &mut Ui, app: &mut App) {
    tiles(ui, "clouds", cloud::PRESETS.len(), |ui, i| {
        let picture = |ui: &Ui, rect| thumbnail::cloud(ui, rect, i);
        let name = cloud::PRESETS[i].name;
        if widgets::preset_tile(ui, name, app.cloud_preset == i, picture).clicked() {
            app.choose_cloud(i);
        }
    });
}

/// The light presets.
pub fn lights(ui: &mut Ui, app: &mut App) {
    tiles(ui, "lights", light::PRESETS.len(), |ui, i| {
        let preset = &light::PRESETS[i];
        let picture = |ui: &Ui, rect| thumbnail::light(ui, rect, i);
        if widgets::preset_tile(ui, preset.name, app.light_preset == i, picture).clicked() {
            app.choose_light(i);
        }
    });
}

/// Lays out `count` tiles in a grid.
fn tiles(ui: &mut Ui, name: &str, count: usize, mut tile: impl FnMut(&mut Ui, usize)) {
    Grid::new(name).spacing(vec2(12.0, 10.0)).show(ui, |ui| {
        for i in 0..count {
            tile(ui, i);
            if i % COLUMNS == COLUMNS - 1 {
                ui.end_row();
            }
        }
    });
}

/// The stages, from the spheres to the finished cloud.
pub fn stages(ui: &mut Ui, app: &mut App) {
    ui.spacing_mut().item_spacing.y = 2.0;
    for (i, stage) in STAGES.iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(vec2(270.0, 32.0), Sense::click());
        let chosen = app.stage == i;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, stage.title)
        });

        let (fill, text) = if chosen {
            (theme::ACCENT, theme::INK)
        } else if response.hovered() || response.has_focus() {
            (theme::HOVER, theme::TEXT)
        } else {
            (egui::Color32::TRANSPARENT, theme::TEXT)
        };
        ui.painter().rect_filled(rect, 9.0, fill);
        for (x, align, label) in [
            (24.0, egui::Align2::RIGHT_CENTER, (i + 1).to_string()),
            (38.0, egui::Align2::LEFT_CENTER, stage.title.to_owned()),
        ] {
            let pos = egui::pos2(rect.left() + x, rect.center().y);
            ui.painter()
                .text(pos, align, label, theme::strong_font(14.0), text);
        }

        if response.clicked() {
            app.show_stage(i);
        }
    }
}

/// All sliders.
pub fn tune(ui: &mut Ui, app: &mut App) {
    heading(ui, "Shape");
    let shape = &mut app.shape;
    slider(ui, "Width", &mut shape.width, 0.5..=2.2, 2);
    slider(ui, "Depth", &mut shape.depth, 0.2..=0.95, 2);
    slider(ui, "Height", &mut shape.height, 0.3..=1.75, 2);
    let mut towers = f32::from(shape.towers);
    slider(ui, "Towers", &mut towers, 1.0..=f32::from(MAX_TOWERS), 0);
    shape.towers = whole(towers);
    slider(ui, "Puffiness", &mut shape.puff, 0.5..=1.5, 2);
    slider(ui, "Anvil", &mut shape.anvil, 0.0..=1.0, 2);

    let texture = &mut app.texture;
    slider(ui, "Melt", &mut texture.blend, 0.015..=0.15, 3);

    heading(ui, "Noise");
    slider(ui, "Big lumps", &mut texture.lumps, 0.0..=0.5, 2);
    slider(ui, "Smaller", &mut texture.smaller, 0.0..=0.35, 2);
    slider(ui, "Wisps", &mut texture.wisps, 0.0..=0.15, 3);
    slider(ui, "Softness", &mut texture.softness, 0.02..=0.3, 2);
    slider(ui, "Density", &mut texture.extinction, 4.0..=120.0, 0);

    heading(ui, "Light");
    let light = &mut app.light;
    slider(ui, "Sun height", &mut light.elevation, -0.05..=1.5, 2);
    slider(ui, "Sunlight that bounces", &mut light.bounce, 0.0..=1.4, 2);
    slider(ui, "Glowing edges", &mut light.forward, 0.0..=0.9, 2);
    slider(ui, "Sky light", &mut light.ambient, 0.0..=2.0, 2);
    slider(ui, "Exposure", &mut light.exposure, 0.3..=2.5, 2);

    heading(ui, "Storm");
    slider(ui, "Lightning", &mut app.lightning, 0.0..=1.0, 2);
    ui.checkbox(&mut app.soft_flashes, "Softer flashes");

    heading(ui, "Picture");
    slider(ui, "Wind", &mut app.wind_speed, 0.0..=0.15, 2);
    ui.horizontal(|ui| {
        let items = Quality::ALL.map(|(quality, name)| (quality, "", name, ""));
        if let Some(quality) = widgets::segments(ui, &items, app.quality) {
            app.set_quality(quality);
        }
    });
}

/// The name of a group of sliders.
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(
        RichText::new(text)
            .font(theme::strong_font(16.0))
            .color(theme::ACCENT),
    );
}

/// The nearest whole number of towers.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 1..=MAX_TOWERS"
)]
fn whole(towers: f32) -> u8 {
    towers.round().clamp(1.0, f32::from(MAX_TOWERS)) as u8
}
