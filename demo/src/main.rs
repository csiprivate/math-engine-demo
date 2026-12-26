//! A walk on the beach. No textures, no models, no recordings: everything on screen is
//! computed by the shaders in `crates/`.
//!
//! `cargo run --release` opens the window. `-- --shot FILE.png [--sun DEG] [--size WxH]`
//! renders one picture without a window.

mod stones;
mod world;

use glam::{Vec2, Vec3, Vec3Swizzles};
use grafik::{Geraet, GpuMessung, Vollbild, wgpu};
use std::{collections::HashSet, f32::consts::FRAC_PI_2, sync::Arc, time::Instant};
use szene::{Eingriff, Kamera, Sonne};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window},
};
use world::World;

const STEP: f64 = 1.0 / 120.0;
const EYE_HEIGHT: f32 = 1.7;
/// How far from the middle of the bay the player may walk, in m. Sand and water are only
/// simulated within 32 m.
const EDGE: f32 = 27.0;
/// The simulation runs this long before the first picture, so the surf is already going.
const WARM_UP: u32 = 20 * 120;

const HELP: &str = "\
WASD      walk (Shift: faster)
Mouse     look around, first click captures the mouse
1 2 3 4   dig, pile up, smooth, draw with a stick
Left      use the tool
Wheel     size of the tool
Arrows    move the sun
F11       full screen
Esc       release the mouse, again: quit";

const TOOLS: [(&str, f32, f32); 4] = [
    ("dig", Eingriff::GRABEN, 0.22),
    ("pile up", Eingriff::SCHUETTEN, 0.22),
    ("smooth", Eingriff::GLAETTEN, 0.35),
    ("draw", Eingriff::STOCK, 0.03),
];

struct Player {
    camera: Kamera,
    /// Height in degrees and direction, 0 over the sea.
    sun: [f32; 2],
    tool: usize,
    radius: f32,
    /// Where the tool was, on the ground.
    last_aim: Option<Vec3>,
    /// Path since the last footprint, and steps the current one still lasts.
    walked: f32,
    foot: Option<(Vec2, Vec2, u32)>,
    left_foot: bool,
}

impl Player {
    fn new(world: &World) -> Self {
        let p = Vec2::new(0.0, 7.5);
        Self {
            camera: Kamera {
                auge: Vec3::new(p.x, world.ground(p).max(0.0) + EYE_HEIGHT, p.y),
                gier: 0.35,
                nick: -0.16,
                blickwinkel: 55_f32.to_radians(),
            },
            sun: [16.0, -32.0],
            tool: 0,
            radius: TOOLS[0].2,
            last_aim: None,
            walked: 0.0,
            foot: None,
            left_foot: false,
        }
    }

    fn sun(&self) -> Sonne {
        Sonne::neu(self.sun[0], self.sun[1])
    }

    fn walk(&mut self, world: &World, input: Vec2, fast: bool, dt: f32) {
        let (s, c) = self.camera.gier.sin_cos();
        let way = Vec2::new(input.x * c - input.y * s, -input.x * s - input.y * c)
            .normalize_or_zero()
            * if fast { 3.6 } else { 1.5 }
            * dt;
        let eye = &mut self.camera.auge;
        let to = (eye.xz() + way).clamp(Vec2::splat(-EDGE), Vec2::splat(EDGE));
        // Deep water ends the walk, boulders too.
        let blocked = world.scene.bucht.steine.iter().any(|s| {
            let r = s.groesse.max_element();
            r > 0.35
                && s.ort.xz().distance(to) < r + 0.25
                && s.ort.xz().distance(to) < s.ort.xz().distance(eye.xz())
        });
        if way != Vec2::ZERO && !blocked && world.ground(to) > -1.1 {
            self.walked += eye.xz().distance(to);
            (eye.x, eye.z) = (to.x, to.y);
            if self.walked > 0.72 {
                self.walked = 0.0;
                self.left_foot = !self.left_foot;
                let ahead = way.normalize();
                let side = ahead.perp() * if self.left_foot { 0.10 } else { -0.10 };
                self.foot = Some((to + side, ahead, 40));
            }
        }
        let target = world.ground(eye.xz()) + EYE_HEIGHT;
        eye.y += (target - eye.y) * (1.0 - (-12.0 * dt).exp());
    }

    /// Where the view meets the ground, at most 4 m away.
    fn aim(&self, world: &World) -> Option<Vec3> {
        let (from, r) = (self.camera.auge, self.camera.richtung());
        (0..200)
            .map(|i| from + r * (0.3 + i as f32 * 0.02))
            .find(|p| world.ground(p.xz()) > p.y)
    }

    /// What acts on the sand during the next `steps` steps.
    fn action(&mut self, world: &World, using: bool, steps: u32) -> Eingriff {
        let aim = if using { self.aim(world) } else { None };
        let before = std::mem::replace(&mut self.last_aim, aim);
        if let Some(p) = aim {
            let way = (p - before.unwrap_or(p)) / steps.max(1) as f32;
            return Eingriff {
                ort_radius: p.extend(self.radius),
                weg_art: Vec3::new(way.x, 0.0, way.z).extend(TOOLS[self.tool].1),
            };
        }
        if let Some((p, ahead, left)) = &mut self.foot {
            let print = Eingriff {
                ort_radius: Vec3::new(p.x, world.ground(*p), p.y).extend(0.14),
                weg_art: Vec3::new(ahead.x * 0.01, 0.0, ahead.y * 0.01).extend(Eingriff::FUSS),
            };
            *left = left.saturating_sub(steps);
            if *left == 0 {
                self.foot = None;
            }
            return print;
        }
        Eingriff::default()
    }
}

struct Screen {
    window: Arc<Window>,
    g: Geraet,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    output: Vollbild,
    timing: GpuMessung,
    world: World,
    player: Player,
}

impl Screen {
    fn open(events: &ActiveEventLoop) -> Result<Self, String> {
        let window = events
            .create_window(
                Window::default_attributes()
                    .with_title("Math-Engine Demo – compiling shaders …")
                    .with_inner_size(LogicalSize::new(1600, 900)),
            )
            .map_err(|e| e.to_string())?;
        let window = Arc::new(window);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let g = Geraet::oeffnen_mit(instance, Some(&surface))?;
        let size = window.inner_size();
        let size = [size.width.max(1), size.height.max(1)];
        let mut config = surface
            .get_default_config(&g.adapter, size[0], size[1])
            .ok_or("This window does not fit the graphics card")?;
        let formats = surface.get_capabilities(&g.adapter).formats;
        let srgb =
            |f: &wgpu::TextureFormat| f.add_srgb_suffix() == *f && f.remove_srgb_suffix() != *f;
        if let Some(f) = formats.into_iter().find(srgb) {
            config.format = f;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&g.device, &config);
        let module = g.shader(
            "output",
            &[
                Vollbild::WGSL,
                "@group(0) @binding(0) var picture: texture_2d<f32>;
                 @fragment fn show(e: VollbildAus) -> @location(0) vec4f {
                     return textureLoad(picture, vec2u(e.pos.xy), 0);
                 }",
            ],
        );
        let output = Vollbild::neu(&g, &module, "show", &[config.format], &[]);
        let mut world = World::new(&g, size);
        warm_up(&g, &mut world)?;
        let player = Player::new(&world);
        Ok(Self {
            timing: GpuMessung::neu(&g),
            window,
            surface,
            config,
            output,
            world,
            player,
            g,
        })
    }

    fn frame(&mut self, dt: f32, steps: u32, using: bool) {
        use wgpu::CurrentSurfaceTexture as Next;
        let picture = match self.surface.get_current_texture() {
            Next::Success(t) | Next::Suboptimal(t) => t,
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.g.device, &self.config);
                return;
            }
            _ => return,
        };
        let g = &self.g;
        let action = self.player.action(&self.world, using, steps);
        self.world.use_tool(g, action);
        self.world
            .focus(self.player.last_aim.unwrap_or(self.player.camera.auge).xz());
        self.timing.bild_beginnen();
        let mut b = g.device.create_command_encoder(&Default::default());
        for _ in 0..steps {
            self.world.simulate(g, &mut b);
        }
        let (camera, sun) = (self.player.camera, self.player.sun());
        self.world
            .draw(g, &mut b, &mut self.timing, &camera, sun, dt);
        let group = self
            .output
            .binden(g, 0, &[(0, (&self.world.targets.fertig).into())]);
        let view = picture.texture.create_view(&Default::default());
        self.output.zeichnen(&mut b, &[&view], &[&group]);
        self.timing.bild_abschliessen(&mut b);
        self.timing.einreichen(g, b);
        self.window.pre_present_notify();
        g.queue.present(picture);
        self.timing.eingereicht();
    }
}

/// Lets the surf run for a while before anyone looks.
fn warm_up(g: &Geraet, world: &mut World) -> Result<(), String> {
    world.use_tool(g, Eingriff::default());
    for _ in 0..WARM_UP / 40 {
        let mut b = g.device.create_command_encoder(&Default::default());
        for _ in 0..40 {
            world.simulate(g, &mut b);
        }
        g.sofort_einreichen([b.finish()]);
        g.abwarten()?;
    }
    Ok(())
}

struct App {
    screen: Option<Screen>,
    keys: HashSet<KeyCode>,
    captured: bool,
    using: bool,
    last: Instant,
    /// Time not yet simulated, in s.
    behind: f64,
    title: (Instant, u32),
    error: Option<String>,
}

impl App {
    fn capture(&mut self, on: bool) {
        let Some(s) = &self.screen else { return };
        let mode = if on {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        if s.window.set_cursor_grab(mode).is_err() && on {
            let _ = s.window.set_cursor_grab(CursorGrabMode::Confined);
        }
        s.window.set_cursor_visible(!on);
        self.captured = on;
        self.using &= on;
    }

    fn redraw(&mut self) {
        let dt = self.last.elapsed().as_secs_f64().min(0.1);
        self.last = Instant::now();
        // At most 6 steps per picture. A slow card sees slower waves, not a frozen window.
        self.behind = (self.behind + dt).min(6.0 * STEP);
        let steps = (self.behind / STEP) as u32;
        self.behind -= f64::from(steps) * STEP;
        let held = |k| f32::from(u8::from(self.keys.contains(&k)));
        let Some(s) = &mut self.screen else { return };
        let input = Vec2::new(
            held(KeyCode::KeyD) - held(KeyCode::KeyA),
            held(KeyCode::KeyW) - held(KeyCode::KeyS),
        );
        let fast = self.keys.contains(&KeyCode::ShiftLeft);
        s.player.walk(&s.world, input, fast, dt as f32);
        let turn = 12.0 * dt as f32;
        let sun = &mut s.player.sun;
        sun[0] =
            (sun[0] + turn * (held(KeyCode::ArrowUp) - held(KeyCode::ArrowDown))).clamp(-4.0, 75.0);
        sun[1] += 2.0 * turn * (held(KeyCode::ArrowRight) - held(KeyCode::ArrowLeft));
        s.frame(dt as f32, steps, self.using);
        self.title.1 += 1;
        let passed = self.title.0.elapsed().as_secs_f32();
        if passed > 0.5 {
            let fps = self.title.1 as f32 / passed;
            s.window.set_title(&format!(
                "Math-Engine Demo · {fps:.0} fps · {} · 1-4 tool, arrows sun",
                TOOLS[s.player.tool].0
            ));
            self.title = (Instant::now(), 0);
        }
    }

    fn key(&mut self, events: &ActiveEventLoop, code: KeyCode) {
        let tool = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
        ]
        .iter()
        .position(|k| *k == code);
        match code {
            KeyCode::Escape if self.captured => self.capture(false),
            KeyCode::Escape => events.exit(),
            KeyCode::F11 => {
                if let Some(s) = &self.screen {
                    let full = s.window.fullscreen().is_none();
                    s.window
                        .set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
                }
            }
            _ => {}
        }
        if let (Some(nr), Some(s)) = (tool, &mut self.screen) {
            (s.player.tool, s.player.radius) = (nr, TOOLS[nr].2);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        match Screen::open(events) {
            Ok(s) => {
                s.window.request_redraw();
                self.screen = Some(s);
                self.last = Instant::now();
            }
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        events: &ActiveEventLoop,
        _: winit::window::WindowId,
        e: WindowEvent,
    ) {
        match e {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                if let Some(s) = &mut self.screen {
                    (s.config.width, s.config.height) = (size.width, size.height);
                    s.surface.configure(&s.g.device, &s.config);
                    s.world.resize(&s.g, [size.width, size.height]);
                }
            }
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.capture(false);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if event.state == ElementState::Released {
                        self.keys.remove(&code);
                    } else if self.keys.insert(code) {
                        self.key(events, code);
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if self.captured {
                    self.using = state == ElementState::Pressed;
                } else if state == ElementState::Pressed {
                    self.capture(true);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let turns = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                if let Some(s) = &mut self.screen {
                    s.player.radius = (s.player.radius * 1.12_f32.powf(turns)).clamp(0.02, 0.6);
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
                if let Some(s) = &self.screen {
                    s.window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, e: DeviceEvent) {
        if let (DeviceEvent::MouseMotion { delta }, true, Some(s)) =
            (e, self.captured, &mut self.screen)
        {
            let c = &mut s.player.camera;
            c.gier -= delta.0 as f32 * 0.0022;
            c.nick = (c.nick - delta.1 as f32 * 0.0022).clamp(-FRAC_PI_2 + 0.02, FRAC_PI_2 - 0.02);
        }
    }
}

/// One picture without a window, after digging a short trench so there is something to see.
fn shot(file: &str, sun: Option<f32>, size: [u32; 2]) -> Result<(), String> {
    let g = Geraet::oeffnen()?;
    let mut world = World::new(&g, size);
    warm_up(&g, &mut world)?;
    let mut player = Player::new(&world);
    if let Some(h) = sun {
        player.sun[0] = h;
    }
    let (from, to) = (Vec2::new(-2.6, 4.6), Vec2::new(-0.6, 5.0));
    world.focus(from.midpoint(to));
    for i in 0..240 {
        let p = from.lerp(to, i as f32 / 240.0);
        let way = (to - from) / 240.0;
        world.use_tool(
            &g,
            Eingriff {
                ort_radius: Vec3::new(p.x, world.ground(p), p.y).extend(0.2),
                weg_art: Vec3::new(way.x, 0.0, way.y).extend(Eingriff::GRABEN),
            },
        );
        let mut b = g.device.create_command_encoder(&Default::default());
        world.simulate(&g, &mut b);
        g.sofort_einreichen([b.finish()]);
    }
    world.use_tool(&g, Eingriff::default());
    g.abwarten()?;
    let mut timing = GpuMessung::neu(&g);
    // Light and antialiasing gather over many frames.
    for _ in 0..90 {
        let mut b = g.device.create_command_encoder(&Default::default());
        for _ in 0..2 {
            world.simulate(&g, &mut b);
        }
        let camera = player.camera;
        world.draw(&g, &mut b, &mut timing, &camera, player.sun(), 1.0 / 60.0);
        g.sofort_einreichen([b.finish()]);
        g.abwarten()?;
    }
    grafik::bild::speichern(&g, &world.targets.fertig.textur, std::path::Path::new(file))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    if args.iter().any(|a| a == "--help") {
        println!("{HELP}");
        return Ok(());
    }
    if let Some(file) = value("--shot") {
        let size = value("--size")
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))
            .unwrap_or([1920, 1080]);
        return shot(file, value("--sun").and_then(|s| s.parse().ok()), size);
    }
    println!("{HELP}");
    let mut app = App {
        screen: None,
        keys: HashSet::new(),
        captured: false,
        using: false,
        last: Instant::now(),
        behind: 0.0,
        title: (Instant::now(), 0),
        error: None,
    };
    EventLoop::new()
        .and_then(|e| e.run_app(&mut app))
        .map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}
