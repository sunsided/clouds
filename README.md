# Clouds

[![Built with game-toolkit](https://img.shields.io/badge/built%20with-game--toolkit-ffb85c)](https://game-toolkit.dev/)

A procedural cloud generator on top of [game-toolkit](https://github.com/sunsided/game-toolkit).
It places 225 spheres, melts them into a distance field, roughens that with layered noise, and
ray-marches sunlight through the result.

**[Try it in the browser](https://sunsided.github.io/clouds/)**

![A cumulus cloud at golden hour](docs/golden-hour.jpg)

| | |
|---|---|
| ![A supercell with lightning to the ground](docs/supercell.jpg) | ![A squall line with a red sprite above it](docs/sprite.jpg) |
| ![The cloud presets in front of a congestus at sunset](docs/presets.jpg) | ![The distance field that the spheres melt into](docs/distance-field.jpg) |

```sh
task run PROFILE=release   # desktop
task web PROFILE=release   # browser, http://localhost:8080
```

On Linux, the thunder needs the ALSA and D-Bus headers to build (Debian and Ubuntu:
`libasound2-dev libdbus-1-dev`).

| Input | Does |
|---|---|
| Drag, scroll or pinch | Turn and zoom, move the sun, or look around |
| `1` `2` `3` | Orbit, sun, fly |
| `W` `A` `S` `D` `Q` `E`, `Shift` | Fly, faster |
| `L` `M` | Strike lightning, mute the thunder |
| `Space` `R` `F` `P` `H` | Pause, reset, fullscreen, save a picture, hide the interface |

`clouds --shot FILE [CLOUD [LIGHT [STAGE [PANEL [STRIKE]]]]]` saves one picture and exits. Numbers
count from 0. STRIKE is internal, crawler, ground or skyward, and a PANEL of 9 opens none.

## Lightning

**Supercell** and **Squall line** bring their own light and lightning. The slider in the settings
adds lightning to any other cloud.

The full storm flashes fast and bright, so the app asks before the first strike. **Softer
flashes** shows one slow, dim pulse per strike, at most three per second. It is on from the start
if the browser asks for reduced motion.

## GitHub Pages

`.github/workflows/pages.yml` tests, builds and deploys on every push to `main`. In the repository
settings, set **Pages → Source** to **GitHub Actions** once.

## Credits

The idea and the look follow Cloud Lab by Lovis Odin.
The code here is written from scratch. The font is [Geist](assets/fonts/OFL.txt) (OFL 1.1), the
icons are [Phosphor](https://phosphoricons.com) (MIT).

## License

Licensed under the [EUPL-1.2](LICENSE).
