# Math-Engine Demo

**This is a demo copy of my own project.** The full engine is developed separately and is not public.
This repository shows a part of it, copied over without its history. That is why there are only a
few commits here.

**No textures. No assets. Just math.**

> [!NOTE]
> **Early version, not optimized much yet.** So far it has only been tested on an NVIDIA RTX 5080.
> Expect it to be demanding and to stutter, especially on slower cards. Optimization is in progress.

[![Watch the trailer on YouTube](docs/trailer.jpg)](https://youtu.be/KNrAzVQ8mno)

**[Watch the trailer on YouTube](https://youtu.be/KNrAzVQ8mno)** (85 seconds)

![Surf at sunset with a wave running up the beach](docs/beach.jpg)

There is no image file, no 3D model and no sound recording behind these pictures. Sky, clouds,
waves, foam, sand and rocks are computed while the program runs. The engine is written in Rust
and WGSL on top of [wgpu](https://wgpu.rs).

This repository holds two things:

| | What it is | Source |
| --- | --- | --- |
| **[Island demo](https://github.com/csiprivate/math-engine-demo/releases/latest)** | A playable island for Windows: palm trees you can fell, a sailing cutter, a forest, fire, weather, a stream you can dig out | closed, download only |
| **Beach demo** | The part of the engine that does sea, sand and light, with a small beach to walk on | open, right here |

![Palm trees behind the beach of the island demo](docs/palms.jpg)

![The cutter at anchor in the bay](docs/cutter.jpg)

The island demo is a 13 MB download, 35 MB unpacked. Everything else is computed on the first start
and stored on disk, about 900 MB.

### Menus in the island demo

Two menus are worth opening right away:

| Key | Menu |
| --- | --- |
| `F3` | **Weather and world.** Presets from clear sky to steady rain, sliders for wind, rain, clouds, visibility, dryness, time of day, speed of the sun and water in the stream. Buttons light a fire where you look, bring the cutter back undamaged or start a new world |
| `F4` | **The ship.** Sliders for sail area, cloth strength, mast height and thickness, ballast, rudder, draft and hull weight, with ready-made setups. Live values for speed, heel and the load on sail and mast show what your change does |

`F1` lists all other keys. The beach demo below has neither menu.

## Build the beach demo

You need [Rust](https://rustup.rs) and a graphics card with Vulkan.

```
git clone https://github.com/csiprivate/math-engine-demo
cd math-engine-demo
cargo run --release
```

The shaders compile at every first start, so the window takes a moment to come alive.

| Key | |
| --- | --- |
| `W` `A` `S` `D`, `Shift` | walk, faster |
| Mouse | look around, the first click captures the mouse |
| `1` `2` `3` `4` | dig, pile up, smooth, draw with a stick |
| Left button, wheel | use the tool, change its size |
| Arrow keys | move the sun |
| `F11`, `Esc` | full screen, release the mouse and quit |

Dig a trench below the high-water mark and wait for the next wave.

Render a picture without a window:

```
cargo run --release -- --shot beach.png --sun 6 --size 2560x1440
```

## How it works

Start reading in [`demo/src/world.rs`](demo/src/world.rs). It shows in about 200 lines how the
parts fit together and in which order they run.

| Crate | |
| --- | --- |
| `wasser` | Shallow-water simulation with breaking waves, foam, spray and caustics, plus a wave spectrum for the open sea |
| `sand` | Ground you can change: digging, piling, footprints, slumping, moisture |
| `licht` | Sky after Hillaire 2020, cumulus clouds, shadows, indirect light, reflections, antialiasing, exposure |
| `landbild`, `gelaende` | Terrain from a recipe, erosion, streams, coast |
| `szene` | Camera, render targets and the grids all parts share |
| `stoffe`, `stoffwerte` | Surface patterns and a catalogue of material properties |
| `schwimmkoerper`, `bauteile` | Floating bodies |
| `grafik`, `kern`, `spielstand` | Thin layer over wgpu, time and helpers, interface for saved games |

Simulation runs on the graphics card at 120 steps per second.

**The code is in German.** It was written for one developer's own use and is published as it
is. [`GLOSSARY.md`](GLOSSARY.md) has the words you need.

## Good to know

- Developed and tested on Windows 11. Other graphics cards than the one named above and Linux
  are untested.
- This is a cut-out. Physics, plants, fire, weather, sound, the ship and the game itself are
  not included. Some code here has no caller because its other half stayed behind, and comments
  may point to documents that are not part of this repository.
- The interfaces are not stable, and no support is promised. Questions in the issues are
  welcome.

## License

The source code is yours to use under either of

- [MIT license](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)

`third_party/` contains changed copies of `naga` and `wgpu-hal` under the same two licenses, see
[its README](third_party/README.md).

The island demo on the releases page is not open source. You may download it, play it and
publish videos and pictures of it.
