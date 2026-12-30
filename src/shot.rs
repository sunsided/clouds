//! Pictures as files: the photo button, and the `--shot` command line option.

use std::path::{Path, PathBuf};

use game_toolkit::prelude::{Context, Result};

use crate::app::{App, Consent, Panel, Quality};
use crate::storm::Kind;

/// Frames before the picture is taken, enough for the picture to settle.
const FRAMES: u32 = 200;

/// A picture to take without the user, for documentation and tests.
///
/// `clouds --shot FILE [CLOUD [LIGHT [STAGE [PANEL [STRIKE]]]]]`, all counted from 0.
/// STRIKE is an index into [`Kind::ALL`]. A PANEL past the end opens none.
pub struct Shot {
    /// The file to write.
    path: PathBuf,
    /// Frames since the start.
    frame: u32,
}

impl Shot {
    /// Reads the command line and sets up `app` for the picture. `None` without `--shot`.
    ///
    /// # Errors
    ///
    /// If `--shot` has no file name, or if a number after it is not a number.
    pub fn from_args(app: &mut App) -> Result<Option<Self>> {
        let mut args = std::env::args().skip_while(|arg| arg != "--shot").skip(1);
        if !std::env::args().any(|arg| arg == "--shot") {
            return Ok(None);
        }

        let path = args.next().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "`--shot` needs a file name",
            )
        })?;
        let numbers = args
            .map(|arg| arg.parse())
            .collect::<std::result::Result<Vec<usize>, _>>()?;
        let number = |i: usize| numbers.get(i).copied();

        app.playing = false;
        // A picture may take its time.
        app.set_quality(Quality::Best);
        app.choose_cloud(number(0).unwrap_or(0));
        if let Some(light) = number(1) {
            app.choose_light(light);
        }
        // Nobody looks at the window, so nobody has to be warned.
        app.consent = Consent::Given;
        app.muted = true;
        if let Some(stage) = number(2) {
            app.show_stage(stage);
        }
        app.panel = number(3).and_then(|i| {
            [Panel::Clouds, Panel::Lights, Panel::Stages, Panel::Tune]
                .get(i)
                .copied()
        });

        // Play all animations to their end: the frames come faster than real time.
        for _ in 0..1000 {
            app.update(0.01);
        }

        if let Some(kind) = number(4).and_then(|i| Kind::ALL.get(i)) {
            app.freeze_strike(*kind);
        }

        Ok(Some(Self {
            path: path.into(),
            frame: 0,
        }))
    }

    /// Takes the picture when it is time, then ends the app.
    pub fn update(&mut self, ctx: &mut Context) {
        self.frame += 1;
        if self.frame == FRAMES {
            ctx.gfx.request_screenshot(&self.path);
        } else if self.frame > FRAMES + 2 {
            ctx.quit();
        }
    }
}

/// The first of `cloud-001.png`, `cloud-002.png`, ... that does not exist yet.
pub fn free_path() -> PathBuf {
    (1..=u32::MAX)
        .map(|i| PathBuf::from(format!("cloud-{i:03}.png")))
        .find(|path| !Path::exists(path))
        .unwrap_or_else(|| "cloud.png".into())
}
