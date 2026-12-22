//! A transparent work-area surface. The desktop keeps native mouse input
//! except on the current silhouette and during a held drag.
use crate::{
    ledges::{self, WindowRect},
    render::{Drawing, View},
    rig::Rig,
};
use glam::Vec2;
use std::time::{Duration, Instant};
use winit::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize},
    event_loop::ActiveEventLoop,
    monitor::MonitorHandle,
    window::{Window, WindowAttributes, WindowButtons, WindowLevel},
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[derive(Clone, Copy, PartialEq)]
struct WorkArea {
    origin: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    #[cfg(target_os = "macos")]
    screen_size: PhysicalSize<u32>,
    #[cfg(target_os = "macos")]
    top: f64,
    #[cfg(target_os = "macos")]
    scale: f64,
}

pub struct Desktop {
    area: WorkArea,
    // The display she was carried to. She starts on the primary one.
    monitor: Option<MonitorHandle>,
    next_layout: Instant,
    next_windows: Instant,
    windows: Vec<WindowRect>,
    pub fullscreen: bool,
    interactive: bool,
    pub pressed: bool,
    // The button went down in the tutorial window. Its release may never
    // reach this one, so ask the system about it instead.
    pub carried: bool,
}

pub fn requested() -> bool {
    if std::env::args_os().any(|s| s == "--windowed") {
        return false;
    }
    #[cfg(target_os = "linux")]
    return linux::available();
    #[cfg(not(target_os = "linux"))]
    cfg!(any(target_os = "macos", windows))
}

#[cfg(target_os = "linux")]
pub use linux::{shell, single};
#[cfg(windows)]
pub use windows::{brand, give_way, identify};

pub fn instance(_desktop: bool) -> wgpu::Instance {
    #[cfg(windows)]
    if _desktop {
        return windows::instance();
    }
    wgpu::Instance::default()
}

/// Positions in `window` between two sightings of the mouse, oldest first, with
/// their age in seconds. A slow frame would otherwise swallow a quick wave.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn between(window: &Window, to: Vec2, gap: f32) -> Vec<(Vec2, f32)> {
    #[cfg(windows)]
    if let Ok(corner) = window.inner_position() {
        let to = PhysicalPosition::new(corner.x + to.x as i32, corner.y + to.y as i32);
        let mut next = gap;
        return windows::path(to)
            .into_iter()
            .filter(|&(_, age)| {
                let fresh = age > 0. && age < next;
                if fresh {
                    next = age - 0.007;
                }
                fresh
            })
            .map(|(p, age)| {
                (
                    Vec2::new((p.x - corner.x) as f32, (p.y - corner.y) as f32),
                    age,
                )
            })
            .collect();
    }
    vec![]
}

impl Desktop {
    pub fn new(el: &ActiveEventLoop) -> Option<Self> {
        if !requested() {
            return None;
        }
        let area = platform::work_area(&el.primary_monitor()?)?;
        Some(Self {
            area,
            monitor: None,
            next_layout: Instant::now() + Duration::from_secs(1),
            next_windows: Instant::now(),
            windows: Vec::new(),
            fullscreen: false,
            interactive: false,
            pressed: false,
            carried: false,
        })
    }

    pub fn attributes(&self, attrs: WindowAttributes) -> WindowAttributes {
        platform::attributes(attrs)
            .with_position(self.area.origin)
            .with_inner_size(self.area.size)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
    }

    /// The tutorial opens in an ordinary window, with the system's own frame.
    pub fn lesson(&self, attrs: WindowAttributes, size: Vec2, dpi: f64) -> WindowAttributes {
        let area: LogicalSize<f64> = self.area.size.to_logical(dpi);
        let corner: LogicalPosition<f64> = self.area.origin.to_logical(dpi);
        // Leave room for the title bar on a small screen.
        let w = f64::from(size.x).min(area.width - 16.);
        let h = f64::from(size.y).min(area.height - 48.);
        let attrs = attrs
            .with_inner_size(LogicalSize::new(w, h))
            .with_position(LogicalPosition::new(
                corner.x + ((area.width - w) * 0.5).floor(),
                corner.y + ((area.height - h) * 0.4).floor(),
            ))
            .with_resizable(false)
            // Windows can otherwise still blow it up to the whole screen.
            .with_enabled_buttons(WindowButtons::CLOSE | WindowButtons::MINIMIZE);
        #[cfg(target_os = "macos")]
        let attrs = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs.with_accepts_first_mouse(true)
        };
        attrs
    }

    /// A point of another window, in the pixels of this one.
    pub fn locate(&self, window: &Window, p: Vec2, dpi: f64) -> Option<Vec2> {
        if window.scale_factor() != dpi {
            // Pixels of two displays don't compare. She is in the hand.
            return platform::cursor(&self.area);
        }
        let corner = window.inner_position().ok()?;
        let area = self.area.origin;
        Some(p + Vec2::new((corner.x - area.x) as f32, (corner.y - area.y) as f32))
    }

    /// The cursor in the pixels of another window on this display.
    pub fn cursor_in(&self, window: &Window) -> Option<Vec2> {
        let cursor = platform::cursor(&self.area)?;
        let corner = window.inner_position().ok()?;
        let area = self.area.origin;
        Some(cursor - Vec2::new((corner.x - area.x) as f32, (corner.y - area.y) as f32))
    }

    /// Keep the next answer about the mouse and windows fresh.
    pub fn watch(&self) {
        #[cfg(target_os = "linux")]
        if let Some(shell) = shell::get() {
            shell.watch();
        }
    }

    /// Where the hand carrying her is, and whether it still holds on.
    pub fn hand(&self) -> (Option<Vec2>, bool) {
        (platform::cursor(&self.area), platform::button())
    }

    /// Leave the Dock once the menu bar icon is the only way back.
    pub fn become_pet(&self) {
        #[cfg(target_os = "macos")]
        macos::leave_dock();
    }

    /// Take the window to the display under the cursor, if that is another one.
    /// Returns its size and the cursor in its pixels.
    #[cfg(target_os = "linux")]
    pub fn cross(&mut self, window: &Window, now: Instant) -> Option<([u32; 2], Vec2)> {
        let cursor = platform::cursor(&self.area)?;
        let origin = self.area.origin;
        let (x, y) = (cursor.x as i32 + origin.x, cursor.y as i32 + origin.y);
        let monitor = window.available_monitors().find(|m| {
            let (at, size) = (m.position(), m.size());
            (at.x..at.x + size.width as i32).contains(&x)
                && (at.y..at.y + size.height as i32).contains(&y)
        })?;
        if Some(&monitor) == self.monitor.as_ref().or(window.primary_monitor().as_ref()) {
            return None;
        }
        self.area = platform::work_area(&monitor)?;
        self.monitor = Some(monitor);
        self.next_windows = now;
        // The window manager may push back a window that does not fit yet.
        let _ = window.request_inner_size(self.area.size);
        window.set_outer_position(self.area.origin);
        let origin = self.area.origin;
        Some((
            self.area.size.into(),
            Vec2::new((x - origin.x) as f32, (y - origin.y) as f32),
        ))
    }

    // Follow changes to the menu bar, Dock, taskbar or display. She returns to
    // the primary one if hers is gone.
    pub fn refresh(&mut self, window: &Window, now: Instant) {
        if now < self.next_layout || self.pressed {
            return;
        }
        self.next_layout = now + Duration::from_secs(1);
        self.monitor = self
            .monitor
            .take()
            .and_then(|old| window.available_monitors().find(|m| *m == old));
        if let Some(area) = self
            .monitor
            .clone()
            .or_else(|| window.primary_monitor())
            .as_ref()
            .and_then(platform::work_area)
            && area != self.area
        {
            self.area = area;
            self.next_windows = now;
            window.set_outer_position(area.origin);
            let _ = window.request_inner_size(area.size);
        }
    }

    // Track a supporting window at the drawing rate. Poll less often while
    // playing on the desktop floor, and keep polling while fullscreen.
    pub fn scan(&mut self, now: Instant, tracking: bool) -> bool {
        let interval = Duration::from_millis(if self.fullscreen {
            300
        } else if tracking {
            50
        } else {
            200
        });
        if self.next_windows > now + interval {
            self.next_windows = now;
        }
        if now < self.next_windows {
            return false;
        }
        self.next_windows = now + interval;
        let Some(windows) = platform::windows(&self.area) else {
            return false;
        };
        let fullscreen =
            ledges::fullscreen(&windows, [self.area.size.width, self.area.size.height]);
        let changed = self.windows != windows || fullscreen != self.fullscreen;
        self.windows = windows;
        self.fullscreen = fullscreen;
        changed
    }

    pub fn update_surfaces(&self, brain: &mut crate::brain::Brain, view: &View, ratio: f32) {
        brain.walls = ledges::walls(&self.windows, view);
        brain.set_ledges(ledges::visible(&self.windows, view), ratio);
    }

    pub fn cursor(&self) -> Option<Vec2> {
        let p = platform::cursor(&self.area)?;
        let size = self.area.size;
        (p.x >= 0. && p.y >= 0. && p.x < size.width as f32 && p.y < size.height as f32).then_some(p)
    }

    pub fn route(&mut self, window: &Window, hit: bool) -> anyhow::Result<()> {
        if hit != self.interactive {
            window.set_cursor_hittest(hit)?;
            self.interactive = hit;
        }
        Ok(())
    }
}

pub fn view(w: u32, h: u32, dpi: f32, zoom: f32) -> View {
    // Keep her size in logical pixels as the available desktop grows.
    let scale = (104. * dpi * zoom)
        .min(w as f32 / 2.75)
        .min(h as f32 * 0.38);
    View {
        size: [w, h],
        scale,
        origin: Vec2::new(w as f32 * 0.5, h as f32 - 3. * dpi),
        paper: wgpu::Color::TRANSPARENT,
    }
}

/// Carry her from one window to another without moving her on screen. `at` is
/// the hand in pixels of the new one. Returns the shift of her world, and the
/// view that still shows her at the same place in the old window.
pub fn hand_over(old: &View, new: &View, hand: Vec2, at: Vec2) -> (Vec2, View) {
    let by = new.world(at) - hand;
    let old = View {
        origin: old.origin - by * Vec2::new(1., -1.) * old.scale,
        ..*old
    };
    (by, old)
}

pub fn on_pet(drawing: &Drawing, rig: &Rig, q: Vec2) -> bool {
    let (lo, hi) = drawing.bounds();
    q.cmpge(lo).all() && q.cmple(hi).all() && drawing.pick(rig, q).is_some()
}

// Other targets continue to use the original windowed stage.
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod platform {
    use super::*;
    pub(super) fn work_area(_: &winit::monitor::MonitorHandle) -> Option<WorkArea> {
        None
    }
    pub(super) fn cursor(_: &WorkArea) -> Option<Vec2> {
        None
    }
    pub(super) fn windows(_: &WorkArea) -> Option<Vec<WindowRect>> {
        None
    }
    pub(super) fn button() -> bool {
        false
    }
    pub(super) fn attributes(attrs: WindowAttributes) -> WindowAttributes {
        attrs
    }
}
