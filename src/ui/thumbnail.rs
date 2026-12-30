//! Small pictures of the presets. They are drawn once, on the CPU, and kept as textures.

use std::sync::Arc;

use game_toolkit::prelude::egui::{
    self, Color32, ColorImage, CornerRadius, Id, Image, Rect, TextureHandle, TextureOptions, Ui,
    pos2, vec2,
};

use crate::cloud::{self, HALF_EXTENT, Sphere};
use crate::light::{self, Light};

/// Size of a picture in pixels: twice the size of a tile, for sharp screens.
const SIZE: [u16; 2] = [208, 136];

/// The pictures of all presets.
struct Pictures {
    /// One for each cloud preset.
    clouds: Vec<TextureHandle>,
    /// One for each light preset.
    lights: Vec<TextureHandle>,
}

/// Shows the cloud preset `index`. A square `rect` shows it as a disc.
pub fn cloud(ui: &Ui, rect: Rect, index: usize) {
    show(ui, rect, pictures(ui).clouds.get(index));
}

/// Shows the light preset `index`. A square `rect` shows it as a disc.
pub fn light(ui: &Ui, rect: Rect, index: usize) {
    show(ui, rect, pictures(ui).lights.get(index));
}

/// The pictures, drawn at the first call.
fn pictures(ui: &Ui) -> Arc<Pictures> {
    let id = Id::unique("thumbnails");
    if let Some(pictures) = ui.data(|data| data.get_temp(id)) {
        return pictures;
    }

    let load = |name: &str, canvas: Canvas| {
        let size = SIZE.map(usize::from);
        let image = ColorImage::new(size, canvas.pixels);
        ui.ctx().load_texture(name, image, TextureOptions::LINEAR)
    };
    let pictures = Arc::new(Pictures {
        clouds: cloud::PRESETS
            .iter()
            .map(|preset| load(preset.name, cloud_picture(preset)))
            .collect(),
        lights: light::PRESETS
            .iter()
            .map(|preset| load(preset.name, light_picture(&preset.light)))
            .collect(),
    });

    ui.data_mut(|data| data.insert_temp(id, Arc::clone(&pictures)));
    pictures
}

/// Paints a picture into `rect`, cut to its shape, with rounded corners.
fn show(ui: &Ui, rect: Rect, picture: Option<&TextureHandle>) {
    let Some(picture) = picture else {
        return;
    };

    let [width, height] = SIZE.map(f32::from);
    // Show the middle of the picture, as wide as the shape of `rect` allows.
    let part = (rect.aspect_ratio() * height / width).min(1.0);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(part, 1.0));
    let round = (rect.width() - rect.height()).abs() < 1.0;
    let radius = if round {
        CornerRadius::same(u8::MAX)
    } else {
        CornerRadius::same(10)
    };

    Image::new((picture.id(), rect.size()))
        .uv(uv)
        .corner_radius(radius)
        .paint_at(ui, rect);
    let edge = if round { rect.height() / 2.0 } else { 10.0 };
    ui.painter().rect_stroke(
        rect,
        edge,
        (1.0, Color32::from_white_alpha(40)),
        egui::StrokeKind::Inside,
    );
}

/// A cloud preset in a blue sky, or a storm in a dark one.
fn cloud_picture(preset: &cloud::CloudPreset) -> Canvas {
    let storm = preset.lightning > 0.0;
    let (sky, shade) = if storm {
        (
            [Color32::from_rgb(20, 26, 36), Color32::from_rgb(72, 88, 86)],
            [
                Color32::from_rgb(26, 31, 42),
                Color32::from_rgb(112, 122, 138),
            ],
        )
    } else {
        (
            [
                Color32::from_rgb(60, 104, 160),
                Color32::from_rgb(150, 186, 216),
            ],
            [
                Color32::from_rgb(128, 146, 172),
                Color32::from_rgb(252, 252, 250),
            ],
        )
    };

    let mut canvas = Canvas::new(&sky);
    canvas.puffs(&cloud::spheres(&preset.shape), shade);
    if storm {
        let bolt = [(104.0, 78.0), (92.0, 98.0), (106.0, 102.0), (95.0, 128.0)];
        for pair in bolt.windows(2) {
            canvas.line(pair[0], pair[1], 1.8, Color32::from_rgb(226, 230, 255));
        }
    }
    canvas
}

/// The first cloud in `light`.
fn light_picture(light: &Light) -> Canvas {
    let sky = [light.zenith, light.horizon, light.ground].map(|c| display(c, 1.3));
    let mut canvas = Canvas::new(&sky);
    let [width, height] = SIZE.map(f32::from);

    // Behind the cloud the sun shows in the sky, else it only lights the front.
    let behind = light.azimuth.cos() > 0.5;
    if behind {
        let x = width * (0.5 + light.azimuth.sin() * 0.45);
        let y = height * (0.5 - light.elevation * 0.45);
        canvas.disc((x, y), height * 0.11, display(light.sun, 0.5));
    }

    let dark = display(light.ground, if behind { 0.8 } else { 1.2 });
    let bright = display(light.sun, if behind { 0.1 } else { 0.2 });
    canvas.puffs(&cloud::spheres(&cloud::PRESETS[0].shape), [dark, bright]);
    canvas
}

/// A picture of [`SIZE`] pixels.
struct Canvas {
    /// The pixels, row by row from the top.
    pixels: Vec<Color32>,
}

impl Canvas {
    /// A vertical gradient through evenly spaced `colors`. There must be at least two.
    fn new(colors: &[Color32]) -> Self {
        let bands = f32::from(u8::try_from(colors.len()).unwrap_or(u8::MAX)) - 1.0;
        let color = |y: u16| {
            let mut at = f32::from(y) / f32::from(SIZE[1]) * bands;
            for pair in colors.windows(2) {
                if at <= 1.0 {
                    return pair[0].lerp_to_gamma(pair[1], at);
                }
                at -= 1.0;
            }
            Color32::BLACK
        };

        Self {
            pixels: (0..SIZE[1])
                .flat_map(|y| std::iter::repeat_n(color(y), usize::from(SIZE[0])))
                .collect(),
        }
    }

    /// Paints spheres as discs, from the back to the front and from `shade[0]` at the base to
    /// `shade[1]` at the top.
    fn puffs(&mut self, spheres: &[Sphere], shade: [Color32; 2]) {
        let [width, height] = SIZE.map(f32::from);
        let scale = width / (2.0 * HALF_EXTENT[0]);
        let mut spheres = spheres.to_vec();
        spheres.sort_by(|a, b| a.center[2].total_cmp(&b.center[2]));

        for s in spheres {
            let x = width / 2.0 + s.center[0] * scale;
            let y = height / 2.0 - (s.center[1] + 0.05) * scale;
            let up = ((s.center[1] + 0.75) / 1.3).clamp(0.0, 1.0);
            let color = shade[0].lerp_to_gamma(shade[1], up.sqrt());
            self.disc((x, y), s.radius * scale, color);
        }
    }

    /// Paints a disc with a smooth edge.
    fn disc(&mut self, center: (f32, f32), radius: f32, color: Color32) {
        self.line(center, center, radius, color);
    }

    /// Paints a line with round ends and a smooth edge.
    fn line(&mut self, from: (f32, f32), to: (f32, f32), radius: f32, color: Color32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).max(1e-6);
        let rows = from.1.min(to.1) - radius - 1.0..=from.1.max(to.1) + radius + 1.0;
        let columns = from.0.min(to.0) - radius - 1.0..=from.0.max(to.0) + radius + 1.0;

        for (y, row) in (0_u16..).zip(self.pixels.chunks_exact_mut(usize::from(SIZE[0]))) {
            let y = f32::from(y) + 0.5;
            if !rows.contains(&y) {
                continue;
            }
            for (x, pixel) in (0_u16..).zip(row) {
                let x = f32::from(x) + 0.5;
                if !columns.contains(&x) {
                    continue;
                }

                let t = (((x - from.0) * dx + (y - from.1) * dy) / length).clamp(0.0, 1.0);
                let away = (x - from.0 - dx * t).hypot(y - from.1 - dy * t);
                let cover = (radius + 0.5 - away).clamp(0.0, 1.0);
                *pixel = pixel.lerp_to_gamma(color, cover);
            }
        }
    }
}

/// Turns linear light into a colour for the screen.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 0..=255"
)]
fn display(linear: [f32; 3], scale: f32) -> Color32 {
    let [r, g, b] =
        linear.map(|c| ((c * scale).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}
