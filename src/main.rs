//! A procedural cloud generator: spheres, a distance field, layered noise and ray-marched
//! light, on top of `game-toolkit`.

#![forbid(unsafe_code)]

mod app;
mod camera;
mod cloud;
mod light;
mod renderer;
mod stage;
mod storm;
mod thunder;
mod ui;

#[cfg(not(target_arch = "wasm32"))]
mod shot;

use app::{App, Consent, Control, Request};
use game_toolkit::prelude::*;
use renderer::Renderer;
use thunder::Thunder;

/// The window: input in, picture out.
struct Clouds {
    /// The state behind the picture.
    app: App,
    /// Draws the cloud.
    renderer: Renderer,
    /// Draws the user interface.
    ui: Ui,
    /// Plays the thunder.
    thunder: Thunder,
    /// Distance between two fingers in the last frame, in pixels.
    pinch: Option<f32>,
    /// The photo of the last frame, to see whether it was saved.
    #[cfg(not(target_arch = "wasm32"))]
    photo: Option<std::path::PathBuf>,
    /// The picture that the command line asked for.
    #[cfg(not(target_arch = "wasm32"))]
    shot: Option<shot::Shot>,
}

impl Game for Clouds {
    fn init(ctx: &mut Context) -> Result<Self> {
        let ui = Ui::new(&ctx.gfx)?;
        ui::theme::apply(&ui.ctx);

        let mut app = App::new();
        app.soft_flashes = reduced_motion();
        ui::theme::set_motion(&ui.ctx, !app.soft_flashes);
        #[cfg(not(target_arch = "wasm32"))]
        let shot = shot::Shot::from_args(&mut app)?;

        Ok(Self {
            app,
            renderer: Renderer::new(&ctx.gfx),
            ui,
            thunder: Thunder::new(ctx.audio.as_mut()),
            pinch: None,
            #[cfg(not(target_arch = "wasm32"))]
            photo: None,
            #[cfg(not(target_arch = "wasm32"))]
            shot,
        })
    }

    fn raw_window_event(&mut self, _ctx: &mut Context, event: &winit::event::WindowEvent) -> bool {
        self.ui.on_window_event(event)
    }

    fn update(&mut self, ctx: &mut Context, dt: f32) {
        self.pointer(ctx);
        self.keys(ctx, dt);
        self.app.update(dt);
        self.thunder.set_muted(self.app.muted);
        for (kind, distance) in self.app.thunder.drain(..) {
            self.thunder.strike(kind, distance);
        }

        #[cfg(not(target_arch = "wasm32"))]
        self.check_photo();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(shot) = &mut self.shot {
            shot.update(ctx);
        }
    }

    fn render(&mut self, ctx: &mut Context, frame: &mut Frame) {
        let request = self.app.request.take();
        if request == Some(Request::Fullscreen) {
            toggle_fullscreen(ctx);
        }

        self.renderer.draw(&mut ctx.gfx, frame, &self.app.scene());

        // A photo shows the cloud alone: leave the user interface out of its frame.
        if request == Some(Request::Photo) {
            self.photo(ctx);
        } else if self.app.ui_visible {
            let app = &mut self.app;
            let rng = &mut ctx.rng;
            self.ui
                .run(&mut ctx.gfx, frame, |ectx| ui::show(ectx, app, rng));
        }
    }
}

impl Clouds {
    /// Turns, zooms and moves the sun with the mouse or the fingers.
    fn pointer(&mut self, ctx: &Context) {
        let scale = window_scale(ctx);
        let touches: Vec<_> = ctx.input.touches().map(Touch::pos).collect();

        if let [a, b] = touches[..] {
            let gap = (a.0 - b.0).hypot(a.1 - b.1).max(1.0);
            if let Some(last) = self.pinch {
                self.app.camera.zoom((gap / last).ln() * 8.0);
            }
            self.pinch = Some(gap);
            return;
        }
        self.pinch = None;

        if ctx.input.mouse_held(MouseButton::Left) && !ctx.input.mouse_pressed(MouseButton::Left) {
            let (dx, dy) = ctx.input.mouse_delta();
            self.app.drag(dx / scale, dy / scale);
        }
        let scroll = ctx.input.scroll().1;
        if scroll != 0.0 {
            self.app.camera.zoom(scroll);
        }
    }

    /// Handles the keyboard.
    fn keys(&mut self, ctx: &Context, dt: f32) {
        let pressed = |key| ctx.input.key_pressed(key);
        let app = &mut self.app;

        for (key, control) in [
            (Key::Digit1, Control::Orbit),
            (Key::Digit2, Control::Sun),
            (Key::Digit3, Control::Fly),
        ] {
            if pressed(key) {
                app.set_control(control);
            }
        }
        if pressed(Key::Space) {
            app.playing = !app.playing;
        }
        if pressed(Key::KeyR) {
            app.reset();
        }
        if pressed(Key::KeyH) {
            app.ui_visible = !app.ui_visible;
        }
        if pressed(Key::KeyF) {
            app.request = Some(Request::Fullscreen);
        }
        if pressed(Key::KeyP) && cfg!(not(target_arch = "wasm32")) {
            app.request = Some(Request::Photo);
        }
        if pressed(Key::KeyL) {
            app.strike();
        }
        if pressed(Key::KeyM) {
            app.muted = !app.muted;
        }
        if pressed(Key::Escape) {
            if matches!(app.consent, Consent::Asking { .. }) {
                app.answer_warning(None);
            }
            app.panel = None;
            app.ui_visible = true;
        }
        if app.control == Control::Fly {
            fly(ctx, app, dt);
        }
    }

    /// Saves this frame as a PNG in the working directory.
    #[cfg(not(target_arch = "wasm32"))]
    fn photo(&mut self, ctx: &mut Context) {
        let path = shot::free_path();
        ctx.gfx.request_screenshot(&path);
        self.photo = Some(path);
    }

    /// Says whether the photo of the last frame is there: the toolkit only logs an error.
    #[cfg(not(target_arch = "wasm32"))]
    fn check_photo(&mut self) {
        use egui_phosphor::regular as icon;
        let Some(path) = self.photo.take() else {
            return;
        };

        let (symbol, result) = if path.exists() {
            (icon::CHECK_CIRCLE, "Saved")
        } else {
            (icon::WARNING, "Could not save")
        };
        self.app.say(symbol, format!("{result} {}", path.display()));
    }

    /// The browser cannot save pictures: the user interface does not offer it.
    #[cfg(target_arch = "wasm32")]
    #[expect(clippy::unused_self, reason = "same signature as the native version")]
    fn photo(&mut self, _ctx: &mut Context) {}
}

/// Moves a flying camera with W, A, S, D, Q and E. Shift is faster.
fn fly(ctx: &Context, app: &mut App, dt: f32) {
    let axis = |plus, minus| {
        f32::from(u8::from(ctx.input.key_held(plus)))
            - f32::from(u8::from(ctx.input.key_held(minus)))
    };
    let fast = ctx.input.key_held(Key::ShiftLeft);
    let speed = if fast { 3.0 } else { 1.0 } * dt;

    app.camera.fly([
        axis(Key::KeyD, Key::KeyA) * speed,
        axis(Key::KeyE, Key::KeyQ) * speed,
        axis(Key::KeyW, Key::KeyS) * speed,
    ]);
}

/// Pixels per point of the window.
#[expect(
    clippy::cast_possible_truncation,
    reason = "scale factors are small numbers such as 1.5"
)]
fn window_scale(ctx: &Context) -> f32 {
    ctx.window.scale_factor() as f32
}

/// Whether the browser asks pages to move less.
#[cfg(target_arch = "wasm32")]
fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()?
        })
        .is_some_and(|query| query.matches())
}

/// Desktops have no common way to ask: the user has a switch in the app.
#[cfg(not(target_arch = "wasm32"))]
fn reduced_motion() -> bool {
    false
}

/// A number that differs at each start, for the dice.
#[cfg(target_arch = "wasm32")]
fn seed() -> u64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0, |clock| (clock.time_origin() + clock.now()).to_bits())
}

/// A number that differs at each start, for the dice.
#[cfg(not(target_arch = "wasm32"))]
fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs_f64().to_bits())
}

/// Enters or leaves fullscreen.
fn toggle_fullscreen(ctx: &Context) {
    let next = match ctx.window.fullscreen() {
        Some(_) => None,
        None => Some(winit::window::Fullscreen::Borderless(None)),
    };
    ctx.window.set_fullscreen(next);
}

fn main() -> Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    env_logger::init();

    let config = AppConfig::new("Clouds")
        .with_size(1280, 800)
        .with_random_seed(seed())
        .with_touch_emulates_mouse(true)
        .with_asset_root(".")
        .with_canvas_id("clouds")
        .with_web_css_size(true)
        // Everything is inside the binary.
        .with_web_preload(Vec::new());
    // WebGL2 looks the same here. In a wide Chrome window on a virtual display it was a little
    // faster than WebGPU: 18 frames per second to 14.
    #[cfg(target_arch = "wasm32")]
    let config = config.with_backends(game_toolkit::prelude::wgpu::Backends::GL);
    run::<Clouds>(config)
}
