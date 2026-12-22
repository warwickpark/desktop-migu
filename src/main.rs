#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod acting;
mod audio;
mod brain;
mod contact;
mod desktop;
mod doodles;
mod effects;
mod foley;
mod gesture;
mod guide;
mod ledges;
mod lesson;
mod pet;
mod physics;
mod render;
mod rig;
mod settings;
mod staging;
mod strings;
mod suspension;
mod tails;
#[cfg(test)]
mod tests;
mod text;
mod timing;
mod touch;
mod tray;
mod tutorial;
mod voice;

use anyhow::{Context, Result};
use desktop::Desktop;
use glam::Vec2;
use guide::{Card, Guide};
use lesson::Lesson;
use pet::Pet;
use render::{Renderer, View};
use rig::Rig;
use settings::Settings;
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use strings::Language;
use tray::{Command, Proxy, Tray};
use tutorial::Tutorial;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

/// A native window and what it shows.
struct Pane {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}
impl Pane {
    fn new(
        window: Arc<Window>,
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        transparent: bool,
    ) -> Result<Self> {
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(adapter, size.width.max(1), size.height.max(1))
            .context("No supported window format")?;
        let capabilities = surface.get_capabilities(adapter);
        if transparent {
            use wgpu::CompositeAlphaMode::{PostMultiplied, PreMultiplied};
            // On X11, Vulkan can inherit the alpha channel from the
            // transparent 32-bit visual selected by winit.
            config.alpha_mode = [
                PreMultiplied,
                PostMultiplied,
                #[cfg(target_os = "linux")]
                wgpu::CompositeAlphaMode::Inherit,
            ]
            .into_iter()
            .find(|a| capabilities.alpha_modes.contains(a))
            .context("Transparent window unavailable. Try --windowed")?;
        }
        if let Some(&format) = capabilities.formats.iter().find(|t| !t.is_srgb()) {
            config.format = format;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        surface.configure(device, &config);
        Ok(Self {
            window,
            surface,
            config,
        })
    }
    fn size(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }
    fn dpi(&self) -> f32 {
        self.window.scale_factor() as f32
    }
    /// Returns false while there is nothing to draw on.
    fn resize(&mut self, device: &wgpu::Device) -> bool {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return false;
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(device, &self.config);
        true
    }
}

// The tutorial window, once she has been lifted out of it.
struct Leaving {
    pane: Pane,
    view: View,
    tutorial: Tutorial,
    age: f32,
}
// Both windows show her at the same place for a moment, so she never blinks
// while the system puts the new one on screen.
const OVERLAP: f32 = 0.12;

struct Stage {
    pane: Pane,
    desktop: Option<Desktop>,
    // Her transparent desktop window, hidden while the tutorial is open.
    waiting: Option<(Pane, Desktop)>,
    leaving: Option<Leaving>,
    renderer: Renderer,
    view: View,
    rig: Rig,
    pet: Pet,
    touch: touch::TouchInput,
    // When the mouse was last heard of.
    seen: f32,
    start: Instant,
    last: Instant,
    next: Instant,
    hidden: bool,
    settings: Settings,
    tutorial: Option<Tutorial>,
    output: Option<audio::Output>,
    retry_audio: Instant,
}
impl Stage {
    /// On the desktop, `lesson` is the ordinary window for the tutorial.
    /// Without a desktop, everything happens in `window`.
    async fn new(
        window: Arc<Window>,
        mut desktop: Option<Desktop>,
        lesson: Option<Arc<Window>>,
        settings: Settings,
        language: Option<Language>,
    ) -> Result<Self> {
        let transparent = desktop.is_some();
        if transparent {
            window.set_cursor_hittest(false)?;
        }
        let instance = desktop::instance(transparent);
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = render::device(&instance, Some(&surface)).await?;
        let mut pane = Pane::new(window, surface, &adapter, &device, transparent)?;
        let mut waiting = None;
        if let Some(window) = lesson {
            let surface = instance.create_surface(window.clone())?;
            let front = Pane::new(window, surface, &adapter, &device, false)?;
            // The same pipelines draw into both.
            anyhow::ensure!(
                front.config.format == pane.config.format,
                "The two windows need different formats"
            );
            waiting = Some(std::mem::replace(&mut pane, front)).zip(desktop.take());
        }
        let rig = Rig::load()?;
        let card = language.map(|_| Card::new(pane.size(), pane.dpi()));
        let (view, limits) = stage(&pane, desktop.is_some(), waiting.as_ref());
        let mut pet = Pet::new(
            &rig,
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64,
            limits,
        );
        if desktop.is_some() {
            pet.brain.x = pet.brain.edge() * 0.82;
            pet.pose(&rig);
        }
        let mut renderer = Renderer::new(device, queue, &rig, pane.config.format);
        renderer.frugal = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        #[cfg(windows)]
        if renderer.frugal {
            desktop::give_way();
        }
        let tutorial = language.zip(card).map(|(language, card)| {
            let guide = Guide::new(&renderer.d, pane.config.format, language);
            Tutorial::new(Lesson::new(&mut pet), guide, card)
        });
        let start = Instant::now();
        Ok(Self {
            pane,
            desktop,
            waiting,
            leaving: None,
            renderer,
            view,
            rig,
            pet,
            touch: Default::default(),
            seen: 0.,
            start,
            last: start,
            next: start,
            hidden: false,
            settings,
            tutorial,
            output: None,
            retry_audio: start,
        })
    }
    fn resize(&mut self) {
        if !self.pane.resize(&self.renderer.d) {
            return;
        }
        let old_scale = self.view.scale;
        (self.view, self.pet.brain.limits) =
            stage(&self.pane, self.desktop.is_some(), self.waiting.as_ref());
        if let Some(tutorial) = &mut self.tutorial {
            tutorial.card = Card::new(self.pane.size(), self.pane.dpi());
        }
        if let Some(desktop) = &self.desktop {
            desktop.update_surfaces(&mut self.pet.brain, &self.view, old_scale / self.view.scale);
            let edge = self.pet.brain.edge();
            self.pet.brain.x = self.pet.brain.x.clamp(-edge, edge);
            self.pet.pose(&self.rig);
        }
    }
    fn fullscreen(&self) -> bool {
        self.desktop.as_ref().is_some_and(|d| d.fullscreen)
    }
    fn toggle_sound(&mut self) {
        self.settings.sound = !self.settings.sound;
        self.settings.save();
        self.sync_audio();
    }
    // Swap the windows around her. Only the origin of her world changes, so
    // the hand keeps its grip while the tutorial disappears.
    fn graduate(&mut self) {
        self.settings.tutorial_done = true;
        self.settings.save();
        let Some((pane, mut desktop)) = self.waiting.take() else {
            // Without a desktop she stays in the window, and the words fade.
            if let Some(tutorial) = &mut self.tutorial {
                tutorial.dismiss();
            }
            return;
        };
        let now = Instant::now();
        desktop.refresh(&pane.window, now);
        pane.window.set_visible(true);
        // An X11 window manager ignores the level of a window it has not seen.
        #[cfg(target_os = "linux")]
        pane.window
            .set_window_level(winit::window::WindowLevel::AlwaysOnTop);
        let pane = std::mem::replace(&mut self.pane, pane);
        self.pane.resize(&self.renderer.d);
        let (view, limits) = stage(&self.pane, true, None);
        let hand = self.pet.brain.pointer.unwrap_or_default();
        let at = desktop
            .locate(
                &pane.window,
                self.view.screen(hand),
                self.pane.window.scale_factor(),
            )
            .unwrap_or(view.origin);
        let (by, old) = desktop::hand_over(&self.view, &view, hand, at);
        self.pet.relocate(by);
        self.view = view;
        self.pet.brain.limits = limits;
        desktop.scan(now, false);
        desktop.update_surfaces(&mut self.pet.brain, &self.view, 1.);
        (desktop.pressed, desktop.carried) = (true, true);
        self.desktop = Some(desktop);
        self.hidden = false;
        self.leaving = self.tutorial.take().map(|tutorial| Leaving {
            pane,
            view: old,
            tutorial,
            age: 0.,
        });
    }
    fn teach(&mut self, dt: f32) {
        if let Some(leaving) = &mut self.leaving {
            let shown = leaving.age < OVERLAP;
            leaving.age += dt;
            if shown && leaving.age >= OVERLAP {
                leaving.pane.window.set_visible(false);
            }
            // Leaving the Dock can take the focus with it. Wait until she
            // is put down, so the first lift is never cut short.
            if let Some(desktop) = self.desktop.as_ref().filter(|d| !d.pressed)
                && leaving.age >= OVERLAP
            {
                desktop.become_pet();
                self.leaving = None;
            }
            self.pane.window.request_redraw();
        }
        let Some(tutorial) = &mut self.tutorial else {
            return;
        };
        if tutorial.open() {
            if tutorial.lesson.advance(&mut self.pet, dt) {
                self.graduate();
            }
        } else if tutorial.faded(dt) {
            self.tutorial = None;
        }
        self.pane.window.request_redraw();
    }
    // The window covers one display. Bring it along when the hand takes her to
    // another one. Only the origin of her world changes, as in `graduate`.
    #[cfg(target_os = "linux")]
    fn cross(&mut self) {
        if !matches!(
            self.pet.brain.act,
            brain::Action::Hold | brain::Action::Hang
        ) {
            return;
        }
        let (Some(desktop), Some(hand)) = (&mut self.desktop, self.pet.brain.pointer) else {
            return;
        };
        let now = Instant::now();
        let Some(([w, h], at)) = desktop.cross(&self.pane.window, now) else {
            return;
        };
        let view = desktop::view(w, h, self.pane.dpi(), 1.);
        let (by, _) = desktop::hand_over(&self.view, &view, hand, at);
        self.pet.relocate(by);
        self.pet.brain.limits = view.limits();
        // The surface keeps its size until the system has resized the window.
        self.view = View {
            size: self.pane.size(),
            ..view
        };
        desktop.scan(now, false);
        desktop.update_surfaces(&mut self.pet.brain, &self.view, 1.);
        // Positions reported by a window on the move are ambiguous.
        desktop.carried = desktop.pressed;
    }
    // Follow the hand that brought her to this window until it lets go.
    fn carry(&mut self) {
        let Some(desktop) = self.desktop.as_mut().filter(|d| d.carried) else {
            return;
        };
        let t = self.start.elapsed().as_secs_f32();
        let (hand, held) = desktop.hand();
        if !held {
            (desktop.pressed, desktop.carried) = (false, false);
        }
        if let Some(pos) = hand {
            self.move_pointer(pos, t);
        }
        if !held {
            self.pet.button(&self.rig, false, t);
            // A finger stays with the window it touched, so it ends here.
            if !self.touch.accepts_mouse(t) {
                self.touch.cancel(&mut self.pet, t);
            }
        }
    }
    fn sync_audio(&self) {
        if let Some(output) = &self.output {
            output.set(audio::Mix::for_output(
                &self.pet,
                !self.settings.sound,
                self.hidden || self.fullscreen(),
            ));
        }
    }
    fn move_pointer(&mut self, pos: Vec2, t: f32) {
        let gap = t - std::mem::replace(&mut self.seen, t);
        if gap > 0.025 {
            for (pos, age) in desktop::between(&self.pane.window, pos, gap) {
                let q = self.view.world(pos);
                self.pet.moved(&self.rig, q, t - age);
            }
        }
        let q = self.view.world(pos);
        if self.pet.brain.pointer != Some(q) {
            self.pet.moved(&self.rig, q, t);
        }
    }
    // Systems may report the mouse only to the focused window. The tutorial
    // has to notice the first wave even if it opened behind another app.
    fn watch_lesson(&mut self) {
        let window = &self.pane.window;
        let Some((_, desktop)) = self.waiting.as_ref().filter(|_| !window.has_focus()) else {
            return;
        };
        let t = self.start.elapsed().as_secs_f32();
        if !self.touch.accepts_mouse(t) {
            return;
        }
        let [w, h] = self.pane.size();
        match desktop.cursor_in(window) {
            Some(pos) if pos.cmpge(Vec2::ZERO).all() && pos.x < w as f32 && pos.y < h as f32 => {
                self.move_pointer(pos, t);
            }
            _ if self.pet.brain.pointer.is_some() => self.touch.cancel(&mut self.pet, t),
            _ => {}
        }
    }
    // Native mouse events stop as soon as the surface passes clicks through.
    // Sample position only, so a wave in empty space can still summon Migu.
    fn poll_desktop(&mut self) -> Result<()> {
        let waiting = self.waiting.as_ref().map(|(_, desktop)| desktop);
        if let Some(desktop) = self.desktop.as_ref().or(waiting) {
            desktop.watch();
        }
        #[cfg(target_os = "linux")]
        self.cross();
        self.carry();
        self.watch_lesson();
        let Some(desktop) = &mut self.desktop else {
            return Ok(());
        };
        let t = self.start.elapsed().as_secs_f32();
        if !self.touch.accepts_mouse(t) || desktop.pressed {
            return Ok(());
        }
        let cursor = desktop.cursor();
        let hit = cursor
            .is_some_and(|pos| desktop::on_pet(&self.pet.drawing, &self.rig, self.view.world(pos)));
        desktop.route(&self.pane.window, hit)?;
        if let Some(pos) = cursor {
            self.move_pointer(pos, t);
        } else {
            if self.pet.brain.pointer.is_some() {
                self.touch.cancel(&mut self.pet, t);
            }
        }
        Ok(())
    }
    fn update_windows(&mut self, now: Instant) -> Result<()> {
        let Some(desktop) = &mut self.desktop else {
            return Ok(());
        };
        desktop.refresh(&self.pane.window, now);
        let fullscreen = desktop.fullscreen;
        if desktop.scan(now, self.pet.brain.tracking_window()) {
            if !desktop.fullscreen {
                desktop.update_surfaces(&mut self.pet.brain, &self.view, 1.);
            }
            if fullscreen != desktop.fullscreen {
                (desktop.pressed, desktop.carried) = (false, false);
                desktop.route(&self.pane.window, false)?;
                self.touch
                    .cancel(&mut self.pet, self.start.elapsed().as_secs_f32());
                self.sync_audio();
                self.last = now;
                self.pane.window.request_redraw();
            }
        }
        Ok(())
    }

    // The rig can wake at 120 Hz. Only a new exposure invalidates the
    // window. An OS repaint always reuses the same drawing.
    fn update(&mut self, now: Instant) -> Result<()> {
        self.update_windows(now)?;
        if self.fullscreen() {
            self.next = now + Duration::from_millis(300);
            return Ok(());
        }
        let previous = self.pet.frame;
        let first = self.next == self.last;
        let elapsed = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.pet
            .advance(&self.rig, elapsed, self.start.elapsed().as_secs_f32());
        self.teach(elapsed.min(0.21));
        if self.output.as_ref().is_some_and(audio::Output::failed) {
            self.output = None;
        }
        if self.output.is_none() && now >= self.retry_audio {
            self.retry_audio = now + Duration::from_secs(5);
            self.output = audio::Output::open().ok();
            self.last = Instant::now();
        }
        self.sync_audio();
        self.poll_desktop()?;
        let interval = if self.desktop.is_some() || self.tutorial.is_some() {
            self.pet.until_next().min(1. / 60.)
        } else {
            self.pet.until_next()
        };
        self.next = now + Duration::from_secs_f32(interval);
        if first || previous != self.pet.frame {
            self.pane.window.request_redraw();
        }
        Ok(())
    }
    fn draw(&mut self) -> Result<()> {
        if self.hidden {
            return Ok(());
        }
        let frame = match self.pane.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                self.resize();
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let target = frame.texture.create_view(&Default::default());
        let mut enc = self.renderer.d.create_command_encoder(&Default::default());
        // Clear the overlay once and keep its event loop alive. Hiding the
        // native window can suppress the wake-up when fullscreen ends.
        if self.fullscreen() {
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Fullscreen pause"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.q.submit([enc.finish()]);
            frame.present();
            return Ok(());
        }
        if let Some(tutorial) = &mut self.tutorial {
            let (guide, scene) = tutorial.scene(&self.pet);
            self.renderer.paint_lesson(
                &mut enc,
                &target,
                &self.view,
                &self.pet.drawing,
                guide,
                &scene,
            );
        } else {
            self.renderer
                .paint(&mut enc, &target, &self.view, &self.pet.drawing);
        }
        self.renderer.q.submit([enc.finish()]);
        frame.present();
        // The old window is behind the new one by now. Skip a frame rather
        // than wait if the system has already put it away.
        if let Some(old) = self.leaving.as_mut().filter(|l| l.age < OVERLAP)
            && let Ok(frame) = old.pane.surface.get_current_texture()
        {
            let target = frame.texture.create_view(&Default::default());
            let mut enc = self.renderer.d.create_command_encoder(&Default::default());
            let (guide, scene) = old.tutorial.scene(&self.pet);
            self.renderer.paint_lesson(
                &mut enc,
                &target,
                &old.view,
                &self.pet.drawing,
                guide,
                &scene,
            );
            self.renderer.q.submit([enc.finish()]);
            frame.present();
        }
        Ok(())
    }
    fn handle(&mut self, event: WindowEvent) -> Result<()> {
        let now = self.start.elapsed().as_secs_f32();
        if self.fullscreen()
            && matches!(
                event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::Touch(_)
                    | WindowEvent::KeyboardInput { .. }
            )
        {
            return Ok(());
        }
        if !self.touch.accepts_mouse(now)
            && matches!(
                event,
                WindowEvent::CursorMoved { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::CursorLeft { .. }
            )
        {
            return Ok(());
        }
        if let Some(desktop) = &mut self.desktop {
            // The hand is followed directly until it lets go of her.
            if desktop.carried
                && matches!(
                    event,
                    WindowEvent::CursorMoved { .. }
                        | WindowEvent::MouseInput { .. }
                        | WindowEvent::Focused(_)
                        | WindowEvent::Touch(_)
                )
            {
                return Ok(());
            }
            match &event {
                WindowEvent::MouseInput {
                    state,
                    button: MouseButton::Left,
                    ..
                } => {
                    desktop.pressed = state.is_pressed();
                }
                WindowEvent::Focused(false) | WindowEvent::Occluded(true) => {
                    desktop.pressed = false
                }
                // Changing native click-through can itself deliver CursorLeft.
                WindowEvent::CursorLeft { .. } => return Ok(()),
                _ => {}
            }
        }
        match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.resize(),
            WindowEvent::Occluded(hide) => {
                self.hidden = hide;
                self.sync_audio();
                self.last = Instant::now();
                self.next = self.last;
                if hide {
                    self.touch.cancel(&mut self.pet, now);
                }
            }
            WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. } => {
                self.touch.cancel(&mut self.pet, now);
            }
            WindowEvent::Touch(finger) if !self.hidden => {
                self.touch.event(
                    finger,
                    now,
                    &self.view,
                    self.pane.window.scale_factor(),
                    &self.rig,
                    &mut self.pet,
                );
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.move_pointer(Vec2::new(position.x as f32, position.y as f32), now);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.pet
                    .button(&self.rig, state == ElementState::Pressed, now);
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && !event.repeat =>
            {
                match event.logical_key {
                    Key::Character(ref key) if key.eq_ignore_ascii_case("m") => {
                        self.toggle_sound();
                    }
                    Key::Named(NamedKey::Space)
                        if !self.pet.brain.act.direct() && self.pet.brain.tail_grip.is_none() =>
                    {
                        self.pet.voice.requested_hop = true;
                        self.pet.brain.enter(brain::Action::Hop)
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => self.draw()?,
            _ => {}
        }
        Ok(())
    }
}
/// Her view of a window and how far she can go in it. Beside a waiting
/// desktop, the window is the tutorial's and shows her at her desktop size.
fn stage(pane: &Pane, desktop: bool, waiting: Option<&(Pane, Desktop)>) -> (View, Vec2) {
    let ([w, h], dpi) = (pane.size(), pane.dpi());
    if let Some((home, _)) = waiting {
        let card = Card::new([w, h], dpi);
        let [w, h] = home.size();
        let view = card.view(&desktop::view(w, h, dpi, 1.));
        let limits = card.limits(&view);
        return (view, limits);
    }
    let view = if desktop {
        desktop::view(w, h, dpi, 1.)
    } else {
        View::new(w, h, 1.)
    };
    let limits = view.limits();
    (view, limits)
}
struct App {
    stage: Option<Stage>,
    tray: Option<Tray>,
    settings: Settings,
    proxy: Proxy,
    error: Option<anyhow::Error>,
}
impl App {
    // The menu shows the same choice as the M key.
    fn sync_tray(&mut self) {
        if let Some(stage) = &self.stage
            && stage.settings != self.settings
        {
            self.settings = stage.settings;
            if let Some(tray) = &self.tray {
                tray.set_sound(self.settings.sound);
            }
        }
    }
}
impl ApplicationHandler<Command> for App {
    fn user_event(&mut self, el: &ActiveEventLoop, command: Command) {
        match command {
            Command::ToggleSound => {
                if let Some(stage) = &mut self.stage {
                    stage.toggle_sound();
                }
                self.sync_tray();
            }
            Command::Quit => el.exit(),
        }
    }
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.stage.is_some() {
            return;
        }
        let result = (|| {
            let desktop = Desktop::new(el);
            let language = Language::system();
            let tutorial = !self.settings.tutorial_done;
            let attributes = Window::default_attributes().with_title(strings::PRODUCT);
            #[cfg(target_os = "linux")]
            let attributes = {
                use winit::platform::x11::WindowAttributesExtX11;
                // Wayland reads the same name as its application ID.
                attributes.with_name(strings::APP_ID, "migu")
            };
            #[cfg(windows)]
            let attributes = {
                use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
                use winit::window::Icon;
                attributes
                    .with_window_icon(Icon::from_resource(1, Some((32, 32).into())).ok())
                    .with_taskbar_icon(Icon::from_resource(1, Some((64, 64).into())).ok())
            };
            let (window, lesson) = if let Some(d) = &desktop {
                let dpi = el.primary_monitor().map_or(1., |m| m.scale_factor());
                let home = d.attributes(attributes.clone()).with_visible(!tutorial);
                let lesson = d.lesson(attributes, guide::SIZE, dpi);
                let home = el.create_window(home)?;
                #[cfg(windows)]
                desktop::brand(&home);
                let lesson = tutorial.then(|| el.create_window(lesson)).transpose()?;
                (home, lesson)
            } else {
                let attributes = attributes
                    .with_inner_size(LogicalSize::new(1024., 704.))
                    .with_min_inner_size(LogicalSize::new(512., 400.));
                (el.create_window(attributes)?, None)
            };
            // Use the same portrait for a running Dock tile and the bundle,
            // even for cargo run or when the Dock cached an earlier build.
            // The icon export test must also work before the first PNG exists.
            #[cfg(all(target_os = "macos", not(test)))]
            {
                use objc2::ClassType;
                use objc2_app_kit::{NSApplication, NSImage};
                use objc2_foundation::{MainThreadMarker, NSData};

                let data = NSData::with_bytes(include_bytes!("../assets/icons/icon.png"));
                if let Some(mtm) = MainThreadMarker::new()
                    && let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data)
                {
                    let app = NSApplication::sharedApplication(mtm);
                    // SAFETY: winit has initialized AppKit on this main thread.
                    // The application retains the decoded image.
                    unsafe { app.setApplicationIconImage(Some(&icon)) };
                }
            }
            let stage = pollster::block_on(Stage::new(
                Arc::new(window),
                desktop,
                lesson.map(Arc::new),
                self.settings,
                tutorial.then_some(language),
            ))?;
            // She can still play without a tray, such as on a bare X11 session.
            match Tray::new(language, self.settings.sound, self.proxy.clone()) {
                Ok(tray) => self.tray = Some(tray),
                Err(e) => eprintln!("No tray icon: {e}"),
            }
            anyhow::Ok(stage)
        })();
        match result {
            Ok(stage) => self.stage = Some(stage),
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // A desktop window still waiting, or a tutorial already over.
        if self
            .stage
            .as_ref()
            .is_some_and(|s| s.pane.window.id() != id)
        {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
            el.exit();
            return;
        }
        if let Some(s) = &mut self.stage {
            let result = s.handle(event);
            if let Err(e) = result {
                self.error = Some(e);
                el.exit();
            }
            self.sync_tray();
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if el.exiting() {
            return;
        }
        if let Some(s) = &mut self.stage {
            if s.hidden {
                el.set_control_flow(ControlFlow::Wait);
            } else {
                let now = Instant::now();
                if now >= s.next
                    && let Err(e) = s.update(now)
                {
                    self.error = Some(e);
                    el.exit();
                    return;
                }
                el.set_control_flow(ControlFlow::WaitUntil(s.next));
            }
        }
    }
}
fn main() -> Result<()> {
    #[cfg(windows)]
    desktop::identify();
    #[cfg(target_os = "linux")]
    let Some(_instance) = desktop::single::claim() else {
        eprintln!("{} is already running", strings::PRODUCT);
        return Ok(());
    };
    let mut settings = Settings::load();
    if std::env::args_os().any(|s| s == "--tutorial") {
        settings.tutorial_done = false;
    }
    let mut builder = EventLoop::<Command>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // The bundle starts as a menu bar app. Only a real window, or the
        // tutorial that looks like one, gets a Dock icon.
        let pet = desktop::requested() && settings.tutorial_done;
        builder
            .with_activate_ignoring_other_apps(!pet)
            .with_activation_policy(if pet {
                ActivationPolicy::Accessory
            } else {
                ActivationPolicy::Regular
            });
    }
    #[cfg(target_os = "linux")]
    if desktop::requested() {
        use winit::platform::x11::EventLoopBuilderExtX11;
        // Wayland has no way to place her or keep her on top. Xwayland does.
        builder.with_x11();
    }
    let event_loop = builder.build()?;
    let mut app = App {
        stage: None,
        tray: None,
        settings,
        proxy: event_loop.create_proxy(),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(error);
    }
    Ok(())
}
