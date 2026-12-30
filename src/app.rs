//! The state behind the picture: what the user chose, and what moves over time.

use crate::camera::{Camera, View};
use crate::cloud::{self, Shape, Sphere, Texture};
use crate::light::{self, Light};
use crate::renderer::Scene;
use crate::stage::{FINISHED, STAGES, Stage};
use crate::storm::{Kind, Segment, Storm, Struck, distance};

/// Seconds in which one cloud morphs into another.
const MORPH_SECONDS: f32 = 1.1;
/// Seconds after which a changed light has arrived.
const LIGHT_SECONDS: f32 = 1.5;
/// Speed of the wind at the start, in world units per second.
const WIND_SPEED: f32 = 0.02;
/// Seconds over which the app measures whether the GPU keeps up.
const TRIAL_SECONDS: f32 = 2.0;
/// Longest mean time for a frame, in seconds. If frames take longer, the quality goes down.
const SLOW_FRAME: f32 = 0.05;
/// Seconds for which a message stays.
const TOAST_SECONDS: f32 = 4.0;

/// What a drag in the picture moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Turns the camera around the cloud.
    Orbit,
    /// Moves the sun.
    Sun,
    /// Looks around in flight.
    Fly,
}

/// A panel of the user interface. At most one is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// The cloud presets.
    Clouds,
    /// The light presets.
    Lights,
    /// The stages.
    Stages,
    /// The sliders.
    Tune,
}

/// How much work the GPU does for each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// For phones and integrated graphics.
    Fast,
    /// A compromise.
    Good,
    /// For desktop graphics cards.
    Best,
}

impl Quality {
    /// All levels with their names.
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Fast, "Fast"),
        (Self::Good, "Good"),
        (Self::Best, "Best"),
    ];

    /// The next lower level, `None` for the lowest.
    const fn lower(self) -> Option<Self> {
        match self {
            Self::Fast => None,
            Self::Good => Some(Self::Fast),
            Self::Best => Some(Self::Good),
        }
    }

    /// Rendered pixels per window pixel, and the length of a step in world units.
    fn scale_and_step(self) -> (f32, f32) {
        match self {
            Self::Fast => (0.45, 0.036),
            Self::Good => (0.7, 0.028),
            Self::Best => (1.0, 0.02),
        }
    }
}

/// What the user said about flashing light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    /// Nobody has asked yet.
    Unasked,
    /// The warning is open. Remembers whether a single strike was the reason.
    Asking {
        /// Strike as soon as the user agrees.
        strike: bool,
    },
    /// The user agreed.
    Given,
}

/// Something the window has to do for the user interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Save a picture without the user interface.
    Photo,
    /// Enter or leave fullscreen.
    Fullscreen,
}

/// Everything the user can change, and the animations between the changes.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a separate switch of the user interface"
)]
pub struct App {
    /// Placement of the spheres.
    pub shape: Shape,
    /// Noise and density.
    pub texture: Texture,
    /// The chosen light. The visible light glides towards it.
    pub light: Light,
    /// Index of the last chosen cloud preset.
    pub cloud_preset: usize,
    /// Index of the last chosen light preset.
    pub light_preset: usize,
    /// What a drag does. Change it with [`Self::set_control`].
    pub control: Control,
    /// The camera.
    pub camera: Camera,
    /// Whether the wind and the film run.
    pub playing: bool,
    /// Speed of the wind in world units per second.
    pub wind_speed: f32,
    /// The wind that [`Self::toggle_wind`] brings back.
    last_wind_speed: f32,
    /// Index into [`STAGES`]. Change it with [`Self::show_stage`].
    pub stage: usize,
    /// Whether the stages play one after the other.
    pub film: bool,
    /// Where the user wants the cut, on the z axis.
    pub cut: f32,
    /// The open panel.
    pub panel: Option<Panel>,
    /// Whether the user interface shows.
    pub ui_visible: bool,
    /// Work for the GPU. Change it with [`Self::set_quality`].
    pub quality: Quality,
    /// Seconds and frames of the running speed test. `None` when the quality is settled.
    trial: Option<(f32, f32)>,
    /// How often lightning strikes, `0.0..=1.0`. 0 is never.
    pub lightning: f32,
    /// Whether lightning is a slow, dim pulse in place of a flicker.
    pub soft_flashes: bool,
    /// Whether lightning may show at all. Change it with [`Self::answer_warning`].
    pub consent: Consent,
    /// Whether the thunder is off.
    pub muted: bool,
    /// New strikes and their distances to the camera, for the thunder.
    pub thunder: Vec<(Kind, f32)>,
    /// Something for the window to do next.
    pub request: Option<Request>,
    /// The lightning.
    storm: Storm,
    /// The bolts on the screen.
    bolts: Vec<Segment>,
    /// The icon and the text of a short message, and its age in seconds.
    toast: Option<(&'static str, String, f32)>,
    /// Seconds since the stage started.
    stage_age: f32,
    /// How far the wind has moved the noise.
    wind: f32,
    /// The light on the screen.
    visible_light: Light,
    /// The light that [`Self::visible_light`] was last sent to, and seconds since then.
    light_goal: (Light, f32),
    /// The shape that [`Self::morph_to`] was made from.
    placed_shape: Shape,
    /// The spheres on the screen.
    visible_spheres: Vec<Sphere>,
    /// The spheres at the start of the morph.
    morph_from: Vec<Sphere>,
    /// The spheres at the end of the morph.
    morph_to: Vec<Sphere>,
    /// Seconds since the morph started.
    morph_age: f32,
    /// Duration of the morph. Slider changes are shorter than new clouds.
    morph_seconds: f32,
    /// The view of the last update.
    view: View,
}

impl App {
    /// The start: the first cloud in the first light.
    pub fn new() -> Self {
        let cloud = &cloud::PRESETS[0];
        let light = light::PRESETS[0].light;
        let spheres = cloud::spheres(&cloud.shape);
        let mut camera = Camera::new();
        let view = camera.update(0.0);

        Self {
            shape: cloud.shape,
            texture: cloud.texture,
            light,
            cloud_preset: 0,
            light_preset: 0,
            control: Control::Orbit,
            camera,
            playing: true,
            wind_speed: WIND_SPEED,
            last_wind_speed: WIND_SPEED,
            stage: FINISHED,
            film: false,
            cut: 0.0,
            panel: None,
            ui_visible: true,
            quality: if cfg!(target_arch = "wasm32") {
                Quality::Good
            } else {
                Quality::Best
            },
            trial: Some((0.0, 0.0)),
            lightning: cloud.lightning,
            soft_flashes: false,
            consent: Consent::Unasked,
            muted: false,
            thunder: Vec::new(),
            request: None,
            storm: Storm::new(2015),
            bolts: Vec::new(),
            toast: None,
            stage_age: 0.0,
            wind: 0.0,
            visible_light: light,
            light_goal: (light, 0.0),
            placed_shape: cloud.shape,
            visible_spheres: spheres.clone(),
            morph_from: spheres.clone(),
            morph_to: spheres,
            morph_age: MORPH_SECONDS,
            morph_seconds: MORPH_SECONDS,
            view,
        }
    }

    /// The current stage.
    pub fn stage(&self) -> &'static Stage {
        &STAGES[self.stage]
    }

    /// How much of the current stage's animation is over, `0.0..=1.0`.
    pub fn stage_progress(&self) -> f32 {
        self.stage().progress(self.stage_age)
    }

    /// The icon and the text of the message to show, if any.
    pub fn toast(&self) -> Option<(&'static str, &str)> {
        self.toast
            .as_ref()
            .map(|(icon, text, _)| (*icon, text.as_str()))
    }

    /// Chooses the quality. The speed test does not change it any more.
    pub fn set_quality(&mut self, quality: Quality) {
        self.quality = quality;
        self.trial = None;
    }

    /// Lowers the quality until the GPU keeps up. `dt` is the time of the last frame in seconds.
    fn try_speed(&mut self, dt: f32) {
        let Some((seconds, frames)) = self.trial else {
            return;
        };
        let (seconds, frames) = (seconds + dt, frames + 1.0);
        if seconds < TRIAL_SECONDS {
            self.trial = Some((seconds, frames));
            return;
        }

        let lower = self
            .quality
            .lower()
            .filter(|_| seconds / frames > SLOW_FRAME);
        self.trial = lower.map(|_| (0.0, 0.0));
        self.quality = lower.unwrap_or(self.quality);
    }

    /// Stops the wind, or brings back its last speed.
    pub fn toggle_wind(&mut self) {
        if self.wind_speed > 0.0 {
            self.last_wind_speed = self.wind_speed;
            self.wind_speed = 0.0;
        } else {
            self.wind_speed = self.last_wind_speed;
        }
    }

    /// Shows a short message with an icon.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "only photos use it")
    )]
    pub fn say(&mut self, icon: &'static str, text: String) {
        self.toast = Some((icon, text, 0.0));
    }

    /// Chooses a cloud preset, and for a storm also its light. An index past the end changes nothing.
    pub fn choose_cloud(&mut self, index: usize) {
        let Some(preset) = cloud::PRESETS.get(index) else {
            return;
        };
        self.cloud_preset = index;
        self.shape = preset.shape;
        self.texture = preset.texture;
        self.lightning = preset.lightning;
        if preset.lightning > 0.0 {
            self.choose_light(light::TEMPEST);
        }
        self.morph_seconds = MORPH_SECONDS;
    }

    /// Chooses a light preset. An index past the end changes nothing.
    pub fn choose_light(&mut self, index: usize) {
        let Some(preset) = light::PRESETS.get(index) else {
            return;
        };
        self.light_preset = index;
        self.light = preset.light;
    }

    /// Lets lightning strike now. The first time this opens the warning.
    pub fn strike(&mut self) {
        if self.consent != Consent::Given {
            self.consent = Consent::Asking { strike: true };
            return;
        }

        // Strikes only show on the finished cloud, and only while time runs.
        if self.stage != FINISHED {
            self.show_stage(FINISHED);
        }
        self.playing = true;
        let struck = self
            .storm
            .strike_any(self.soft_flashes, &self.visible_spheres);
        self.hear(struck);
    }

    /// Closes the warning. `soft` is the kind of flashes that the user agreed to, `None` if
    /// there must be none.
    pub fn answer_warning(&mut self, soft: Option<bool>) {
        let asked = self.consent;
        let Some(soft) = soft else {
            self.consent = Consent::Unasked;
            self.lightning = 0.0;
            return;
        };

        self.consent = Consent::Given;
        self.soft_flashes = soft;
        if asked == (Consent::Asking { strike: true }) {
            self.strike();
        }
    }

    /// Remembers the thunder of a new strike.
    fn hear(&mut self, struck: Option<Struck>) {
        self.thunder
            .extend(struck.map(|s| (s.kind, distance(s.position, self.view.eye))));
    }

    /// Lets the storm go on, or asks first whether it may.
    fn update_storm(&mut self, dt: f32) {
        if self.lightning > 0.0 && self.consent == Consent::Unasked {
            self.consent = Consent::Asking { strike: false };
        }
        if matches!(self.consent, Consent::Asking { .. }) {
            // A hidden question would get no answer.
            self.ui_visible = true;
        }

        if self.stage != FINISHED {
            self.storm.clear();
        } else if self.playing && self.consent == Consent::Given {
            let struck =
                self.storm
                    .update(dt, self.lightning, self.soft_flashes, &self.visible_spheres);
            self.hear(struck);
        }
        self.bolts = self.storm.segments();
    }

    /// Shows one strike at its brightest moment, and stops the time.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn freeze_strike(&mut self, kind: Kind) {
        self.storm.clear();
        self.storm
            .strike(kind, self.soft_flashes, &self.visible_spheres);
        self.storm.hold_peak();
        self.playing = false;
        self.bolts = self.storm.segments();
    }

    /// Makes a new cloud of the same kind.
    pub fn roll(&mut self, seed: u16) {
        self.shape.seed = seed;
        self.morph_seconds = MORPH_SECONDS;
    }

    /// Shows a stage and starts its animation. This ends the film.
    pub fn show_stage(&mut self, index: usize) {
        self.film = false;
        self.stage = index.min(FINISHED);
        self.stage_age = 0.0;
    }

    /// Starts the film, or ends it with the finished cloud.
    pub fn toggle_film(&mut self) {
        let start = !self.film;
        self.show_stage(if start { 0 } else { FINISHED });
        self.film = start;
        self.playing |= start;
        self.panel = None;
    }

    /// Opens `panel`, or closes it if it is open.
    pub fn toggle_panel(&mut self, panel: Panel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
    }

    /// Changes what a drag does.
    pub fn set_control(&mut self, control: Control) {
        match control {
            Control::Fly if self.control != Control::Fly => self.camera.enter_flight(),
            Control::Orbit | Control::Sun => self.camera.enter_orbit(),
            Control::Fly => {}
        }
        self.control = control;
    }

    /// Goes back to the first view of the cloud, with the settings of the presets.
    pub fn reset(&mut self) {
        // A storm brings its own light, but the user may have chosen another one since.
        let light = self.light_preset;
        self.choose_cloud(self.cloud_preset);
        self.choose_light(light);
        self.set_control(Control::Orbit);
        self.camera.reset();
        self.show_stage(FINISHED);
        self.cut = 0.0;
    }

    /// Applies a drag in the picture, in points.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        /// Radians for each point.
        const SUN_SPEED: f32 = 0.006;
        match self.control {
            Control::Orbit | Control::Fly => self.camera.turn(dx, dy),
            Control::Sun => {
                self.light.azimuth += dx * SUN_SPEED;
                self.light.elevation = (self.light.elevation - dy * SUN_SPEED).clamp(-0.05, 1.5);
            }
        }
    }

    /// Advances all animations by `dt` seconds.
    pub fn update(&mut self, dt: f32) {
        self.try_speed(dt);
        self.view = self.camera.update(dt);
        if self.playing {
            self.wind += self.wind_speed * dt;
        }

        self.update_stage(dt);
        self.update_spheres(dt);
        self.update_light(dt);
        self.update_storm(dt);

        if let Some((_, _, age)) = &mut self.toast {
            *age += dt;
            if *age > TOAST_SECONDS {
                self.toast = None;
            }
        }
    }

    /// Plays the stage, and in the film the next one after it.
    fn update_stage(&mut self, dt: f32) {
        if self.playing || !self.film {
            self.stage_age += dt;
        }

        if self.film && self.stage_age > self.stage().seconds {
            let next = self.stage + 1;
            self.show_stage(next);
            self.film = next < FINISHED;
        }
    }

    /// Morphs the visible spheres towards those of the chosen shape.
    fn update_spheres(&mut self, dt: f32) {
        /// Slider changes follow the pointer closely.
        const SLIDER_SECONDS: f32 = 0.15;
        if self.placed_shape != self.shape {
            self.placed_shape = self.shape;
            self.morph_from.clone_from(&self.visible_spheres);
            self.morph_to = cloud::spheres(&self.shape);
            self.morph_age = 0.0;
        } else if self.morph_age >= self.morph_seconds {
            self.morph_seconds = SLIDER_SECONDS;
            return;
        }

        self.morph_age += dt;
        if self.morph_age >= self.morph_seconds {
            // Land exactly on the goal, without the rounding of the blend.
            self.visible_spheres.clone_from(&self.morph_to);
            return;
        }

        let t = self.morph_age / self.morph_seconds;
        let eased = 1.0 - (1.0 - t).powi(3);
        let pairs = self.morph_from.iter().zip(&self.morph_to);
        self.visible_spheres = pairs.map(|(a, b)| a.lerp(*b, eased)).collect();
    }

    /// Moves the visible light towards the chosen one.
    fn update_light(&mut self, dt: f32) {
        let goal = self.stage().light(self.stage_progress(), &self.light);
        if self.light_goal.0 == goal {
            self.light_goal.1 += dt;
        } else {
            self.light_goal = (goal, 0.0);
        }

        self.visible_light = if self.light_goal.1 > LIGHT_SECONDS {
            goal
        } else {
            self.visible_light.lerp(&goal, 1.0 - (-6.0 * dt).exp())
        };
    }

    /// The picture of this moment.
    pub fn scene(&self) -> Scene<'_> {
        let stage = self.stage();
        let progress = self.stage_progress();
        let (scale, step) = self.quality.scale_and_step();

        Scene {
            view: self.view,
            light: self.visible_light,
            texture: stage.texture(progress, &self.texture),
            spheres: &self.visible_spheres,
            wind: [self.wind, 0.0, self.wind * 0.35],
            mode: stage.mode,
            cut: stage.cut(progress, self.cut),
            reveal: stage.reveal(progress),
            split: stage.split(progress),
            scale,
            step,
            flashes: self.storm.flashes(),
            bolts: &self.bolts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The film must reach the finished cloud and stop, and leave the user's light alone.
    #[test]
    fn the_film_ends_with_the_finished_cloud() {
        let mut app = App::new();
        app.toggle_film();
        let mut seen = vec![app.stage];

        for _ in 0..6000 {
            app.update(0.01);
            if seen.last() != Some(&app.stage) {
                seen.push(app.stage);
            }
        }

        assert_eq!(seen, (0..STAGES.len()).collect::<Vec<_>>());
        assert!(!app.film);
        assert_eq!(app.visible_light, light::PRESETS[0].light);
    }

    /// Flashing light can harm people: nothing may flash before the user agrees.
    #[test]
    fn no_lightning_before_the_user_agrees() {
        let storm_cloud = cloud::PRESETS.len() - 1;
        let run = |app: &mut App| {
            (0..3000).fold(0.0_f32, |max, _| {
                app.update(0.01);
                let flashes = app.scene().flashes;
                flashes.iter().fold(max, |max, f| max.max(f.strength))
            })
        };

        let mut app = App::new();
        app.choose_cloud(storm_cloud);
        app.strike();
        assert_eq!(run(&mut app), 0.0);
        assert_eq!(app.consent, Consent::Asking { strike: true });

        app.answer_warning(None);
        assert_eq!(run(&mut app), 0.0);

        app.choose_cloud(storm_cloud);
        app.answer_warning(Some(false));
        assert!(run(&mut app) > 0.5);
        assert_ne!(app.thunder, []);
    }

    /// With a hidden interface nobody could answer the question.
    #[test]
    fn the_warning_shows_a_hidden_interface() {
        let mut app = App::new();
        app.ui_visible = false;
        app.strike();
        app.update(0.01);
        assert!(app.ui_visible);
    }

    /// A storm cloud chooses a light, but a reset must keep the one that the user chose later.
    #[test]
    fn a_reset_keeps_the_chosen_light() {
        let mut app = App::new();
        app.choose_cloud(cloud::PRESETS.len() - 1);
        app.choose_light(3);
        app.light.exposure = 2.0;
        app.reset();
        assert_eq!(app.light_preset, 3);
        assert_eq!(app.light, light::PRESETS[3].light);
    }

    /// A slow GPU gets less work, a fast one keeps its quality, and the user has the last word.
    #[test]
    fn the_quality_follows_the_speed() {
        let run = |app: &mut App, dt| (0..1000).for_each(|_| app.update(dt));

        let mut app = App::new();
        run(&mut app, 0.016);
        run(&mut app, 0.2);
        assert_eq!(app.quality, Quality::Best);

        let mut app = App::new();
        run(&mut app, 0.2);
        assert_eq!(app.quality, Quality::Fast);

        let mut app = App::new();
        app.set_quality(Quality::Best);
        run(&mut app, 0.2);
        assert_eq!(app.quality, Quality::Best);
    }

    /// The button must bring back the speed of the slider.
    #[test]
    fn the_wind_comes_back() {
        let mut app = App::new();
        app.wind_speed = 0.1;
        app.toggle_wind();
        assert_eq!(app.wind_speed, 0.0);
        app.toggle_wind();
        assert_eq!(app.wind_speed, 0.1);
    }

    /// A morph must arrive exactly, or the volumes would bake forever.
    #[test]
    fn a_new_cloud_arrives() {
        let mut app = App::new();
        app.choose_cloud(1);
        for _ in 0..200 {
            app.update(0.01);
        }

        assert_eq!(
            app.visible_spheres,
            cloud::spheres(&cloud::PRESETS[1].shape)
        );
    }
}
