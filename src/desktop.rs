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
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize, Position, Size},
    event_loop::ActiveEventLoop,
    monitor::MonitorHandle,
    window::{Window, WindowAttributes, WindowButtons, WindowLevel},
};

#[cfg(target_os = "linux")]
use std::{cell::RefCell, rc::Rc};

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
pub(crate) mod wayland;
#[cfg(target_os = "linux")]
use linux as platform;

/// Surface and input changes reported by a platform overlay.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug)]
pub enum Event {
    Resized,
    PointerMoved(Vec2),
    PointerLeft,
    Button(bool),
    Closed,
}

/// The system took her surface away, usually with the monitor it was on.
#[derive(Debug)]
pub struct Lost;

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The desktop surface was closed")
    }
}

impl std::error::Error for Lost {}

#[derive(Clone, Copy, PartialEq)]
struct WorkArea {
    origin: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    screen_origin: PhysicalPosition<i32>,
    screen_size: PhysicalSize<u32>,
    #[cfg(target_os = "macos")]
    top: f64,
    scale: f64,
}

// Windows and X11 share one physical pixel grid. AppKit shares points, and
// winit expresses each origin in the backing pixels of its own screen.
fn pixels_per_unit(scale: f64) -> f32 {
    if cfg!(target_os = "macos") {
        scale as f32
    } else {
        1.
    }
}

fn offset(origin: PhysicalPosition<i32>) -> Vec2 {
    Vec2::new(origin.x as f32, origin.y as f32)
}

impl WorkArea {
    fn convert(self, p: Vec2, from: PhysicalPosition<i32>, scale: f64) -> Vec2 {
        (p + offset(from)) * (pixels_per_unit(self.scale) / pixels_per_unit(scale))
            - offset(self.origin)
    }

    fn on_screen(self, p: Vec2) -> bool {
        let q = p + offset(self.origin) - offset(self.screen_origin);
        q.min_element() >= 0.
            && q.x < self.screen_size.width as f32
            && q.y < self.screen_size.height as f32
    }

    fn crossing(self, p: Vec2, target: Self) -> Option<Vec2> {
        let at = target.convert(p, self.origin, self.scale);
        (!self.on_screen(p) && target.on_screen(at)).then_some(at)
    }

    // On macOS a physical request is interpreted at the *old* window's DPI.
    fn geometry(self) -> (Position, Size) {
        if cfg!(target_os = "macos") {
            (
                self.origin.to_logical::<f64>(self.scale).into(),
                self.size.to_logical::<f64>(self.scale).into(),
            )
        } else {
            (self.origin.into(), self.size.into())
        }
    }
}

fn displays(
    monitors: impl Iterator<Item = MonitorHandle>,
    previous: Option<&MonitorHandle>,
    primary: Option<MonitorHandle>,
) -> Vec<(MonitorHandle, WorkArea)> {
    let mut screens: Vec<_> = monitors
        .filter_map(|m| {
            let area = platform::work_area(&m)?;
            (area.size.width > 0 && area.size.height > 0).then_some((m, area))
        })
        .collect();
    keep_active(&mut screens, previous, primary.as_ref());
    screens
}

// Keep the same physical monitor when the primary display or order changes.
fn keep_active<M: PartialEq>(
    screens: &mut [(M, WorkArea)],
    previous: Option<&M>,
    primary: Option<&M>,
) {
    let find = |m: &M| screens.iter().position(|(handle, _)| handle == m);
    if let Some(i) = previous.and_then(find).or_else(|| primary.and_then(find)) {
        screens.swap(0, i);
    }
}

// A lost monitor can stay listed for a moment after its windows have moved.
// Wait this long before treating a crossing as a choice worth remembering.
const SETTLE: Duration = Duration::from_secs(3);

#[derive(Clone)]
struct Crossing<M> {
    from: M,
    to: M,
    settled: Instant,
    dragged: bool,
}

#[derive(Clone, Copy)]
pub enum DisplayUse {
    Add,
    Save(Instant),
    Quit(Instant),
}

// Once an endpoint disappears, a reconnect must not revive the move.
fn cancel_disconnected<M: PartialEq>(pending: &mut Option<Crossing<M>>, screens: &[(M, WorkArea)]) {
    let connected = |m: &M| screens.iter().any(|(screen, _)| screen == m);
    pending.take_if(|c| !connected(&c.from) || !connected(&c.to));
}

fn latest_display<'a, M: Clone + PartialEq + 'a>(
    moves: impl Iterator<Item = &'a mut Option<Crossing<M>>>,
    usage: DisplayUse,
    monitors: impl FnOnce() -> Vec<M>,
) -> Option<M> {
    // Only enumerate on demand. The cached layout may be a second old at exit.
    let live = std::cell::LazyCell::new(monitors);
    moves
        .filter_map(|pending| {
            let c = pending.as_ref()?;
            let ready = match usage {
                DisplayUse::Add => true,
                DisplayUse::Save(now) => now >= c.settled,
                // A window or cursor can jump during an unplug. Only a direct
                // drag can be trusted before the layout settles.
                DisplayUse::Quit(now) => c.dragged || now >= c.settled,
            };
            if !ready {
                return None;
            }
            if !live.contains(&c.from) || !live.contains(&c.to) {
                *pending = None;
                return None;
            }
            // A new pet follows right away without consuming the pending move.
            match usage {
                DisplayUse::Add => pending.clone(),
                _ => pending.take(),
            }
        })
        .max_by_key(|c| c.settled)
        .map(|c| c.to)
}

pub fn carried_to<'a>(
    el: &ActiveEventLoop,
    desktops: impl Iterator<Item = &'a mut Desktop>,
    usage: DisplayUse,
) -> Option<String> {
    let monitor = latest_display(desktops.map(|d| &mut d.crossing), usage, || {
        el.available_monitors().collect()
    })?;
    platform::display_id(&monitor)
}

pub struct Desktop {
    state: platform::State,
    // Native overlays follow the first screen. Wayland owns its output.
    screens: Vec<(MonitorHandle, WorkArea)>,
    next_layout: Instant,
    next_windows: Instant,
    windows: Vec<WindowRect>,
    crossing: Option<Crossing<MonitorHandle>>,
    pub fullscreen: bool,
    interactive: bool,
    pub pressed: bool,
    // After changing windows or monitors, the original release may never
    // reach this surface. Ask the system about the button until it is up.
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
pub use linux::{launch_count, shell, start_over, x11_adapter, x11_gl_alpha};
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
    /// Starts on the monitor named `last`, or the primary one without it.
    pub fn new(el: &ActiveEventLoop, last: Option<&str>) -> Option<Self> {
        if !requested() {
            return None;
        }
        #[cfg(target_os = "linux")]
        let state = linux::start()?;
        #[cfg(not(target_os = "linux"))]
        let state = platform::State;
        let screens = if platform::uses_window(&state) {
            let last = last.and_then(|id| {
                el.available_monitors()
                    .find(|m| platform::display_id(m).as_deref() == Some(id))
            });
            let screens = displays(el.available_monitors(), last.as_ref(), el.primary_monitor());
            screens.first()?;
            screens
        } else {
            Vec::new()
        };
        Some(Self {
            state,
            screens,
            next_layout: Instant::now() + Duration::from_secs(1),
            next_windows: Instant::now(),
            windows: Vec::new(),
            crossing: None,
            fullscreen: false,
            interactive: false,
            pressed: false,
            carried: false,
        })
    }

    /// Whether the shared window loop owns a native window for this desktop.
    /// Wayland desktop mode uses a layer-shell surface instead.
    pub fn uses_window(&self) -> bool {
        platform::uses_window(&self.state)
    }

    #[cfg(target_os = "linux")]
    pub fn layer(&self) -> Option<Rc<RefCell<wayland::Layer>>> {
        platform::layer(&self.state)
    }

    pub fn same_screen(&self, other: &Self) -> bool {
        #[cfg(target_os = "linux")]
        if let (Some(a), Some(b)) = (self.layer(), other.layer()) {
            return a.borrow().same_output(&b.borrow());
        }
        self.screens.first().is_some_and(|(screen, _)| {
            other
                .screens
                .first()
                .is_some_and(|(peer, _)| screen == peer)
        })
    }

    fn area(&self) -> WorkArea {
        #[cfg(target_os = "linux")]
        if let Some((size, scale)) = linux::current(&self.state) {
            let origin = PhysicalPosition::new(0, 0);
            return WorkArea {
                origin,
                size,
                screen_origin: origin,
                screen_size: size,
                scale,
            };
        }
        self.screens[0].1
    }

    pub fn size(&self) -> PhysicalSize<u32> {
        self.area().size
    }

    pub fn pixels_per_unit(&self) -> f32 {
        pixels_per_unit(self.area().scale)
    }

    pub fn view(&self, zoom: f32) -> View {
        let area = self.area();
        view(area.size.width, area.size.height, area.scale as f32, zoom)
    }

    pub fn attributes(&self, attrs: WindowAttributes) -> WindowAttributes {
        let (position, size) = self.area().geometry();
        platform::attributes(attrs)
            .with_position(position)
            .with_inner_size(size)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
    }

    /// The tutorial opens in an ordinary window, with the system's own frame.
    pub fn lesson(&self, attrs: WindowAttributes, size: Vec2) -> WindowAttributes {
        let dpi = self.area().scale;
        let area: LogicalSize<f64> = self.area().size.to_logical(dpi);
        let corner: LogicalPosition<f64> = self.area().origin.to_logical(dpi);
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
    pub fn locate(&self, window: &Window, p: Vec2) -> Option<Vec2> {
        #[cfg(target_os = "linux")]
        if let linux::State::Wayland(layer) = &self.state {
            return layer
                .borrow_mut()
                .locate_window_point(p, window.scale_factor());
        }
        Some(
            self.area()
                .convert(p, window.inner_position().ok()?, window.scale_factor()),
        )
    }

    /// The cursor in the tutorial window, even when it moved to another screen.
    pub fn cursor_in(&self, window: &Window) -> Option<Vec2> {
        let area = self.area();
        let global = self.cursor_position()? + offset(area.origin);
        Some(
            global * (pixels_per_unit(window.scale_factor()) / self.pixels_per_unit())
                - offset(window.inner_position().ok()?),
        )
    }

    /// Whether the platform can report the pointer outside our own windows.
    pub fn watches_lesson(&self) -> bool {
        platform::watches_lesson(&self.state)
    }

    /// Whether the platform knows the pointer position everywhere on screen.
    pub fn has_global_cursor(&self) -> bool {
        platform::has_global_cursor(&self.state)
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
        (self.cursor_position(), platform::button(&self.state))
    }

    /// Leave the Dock once the menu bar icon is the only way back.
    pub fn become_pet(&self) {
        #[cfg(target_os = "macos")]
        macos::leave_dock();
    }

    fn align(&self, window: &Window) {
        let (position, size) = self.area().geometry();
        window.set_outer_position(position);
        let _ = window.request_inner_size(size);
    }

    fn place(&mut self, window: &Window, now: Instant) {
        self.align(window);
        self.next_windows = now;
        self.windows.clear();
        self.fullscreen = false;
    }

    // Re-enumerate even during a drag, including unplugging the active display.
    pub fn refresh(&mut self, window: Option<&Window>, now: Instant) -> bool {
        let Some(window) = window else { return false };
        if now < self.next_layout {
            return false;
        }
        self.next_layout = now + Duration::from_secs(1);
        let screens = displays(
            window.available_monitors(),
            Some(&self.screens[0].0),
            window.primary_monitor(),
        );
        cancel_disconnected(&mut self.crossing, &screens);
        if screens.is_empty() {
            return false;
        }
        let changed = screens[0] != self.screens[0];
        self.screens = screens;
        if changed {
            self.place(window, now);
        } else if window.inner_size() != self.size()
            || window
                .inner_position()
                .is_ok_and(|p| p != self.area().origin)
        {
            // The window manager can apply its own suggested rectangle after
            // our move, especially on a change of DPI.
            self.align(window);
        }
        changed
    }

    // A point in this overlay can be outside it. During a drag use the entire
    // display, so crossing a menu bar or a taskbar doesn't break the grip.
    pub fn follow(
        &mut self,
        window: Option<&Window>,
        now: Instant,
        p: Vec2,
        dragged: bool,
    ) -> Option<Vec2> {
        let window = window?;
        let from = self.area();
        let (i, at) = self
            .screens
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(i, (_, area))| Some((i, from.crossing(p, *area)?)))?;
        self.crossing = Some(Crossing {
            from: self.screens[0].0.clone(),
            to: self.screens[i].0.clone(),
            settled: now + SETTLE,
            dragged,
        });
        self.screens.swap(0, i);
        self.place(window, now);
        Some(at)
    }

    pub fn cursor_position(&self) -> Option<Vec2> {
        platform::cursor(&self.state, &self.area())
    }

    pub fn contact(&self, brain: &crate::brain::Brain, view: &View) -> Option<Vec2> {
        let (id, distance) = brain.window_contact()?;
        let frame = self.windows.iter().find(|w| w.id == id && w.platform)?;
        Some(Vec2::new(frame.left + distance * view.scale, frame.top))
    }

    pub fn poll(&mut self) -> Vec<Event> {
        platform::poll(&mut self.state)
    }

    // Track a supporting window at the drawing rate, or as often as we are
    // called if the system reports changes by itself. Poll less often while
    // playing on the desktop floor, and keep polling while fullscreen.
    pub fn scan(&mut self, now: Instant, tracking: bool) -> bool {
        let interval = Duration::from_millis(if self.fullscreen {
            300
        } else if tracking && platform::reports_windows(&self.state) {
            0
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
        let Some(windows) = platform::windows(&self.state, &self.area()) else {
            return false;
        };
        let fullscreen = ledges::fullscreen(&windows, [self.size().width, self.size().height]);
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
        let p = self.cursor_position()?;
        let size = self.size();
        (p.x >= 0. && p.y >= 0. && p.x < size.width as f32 && p.y < size.height as f32).then_some(p)
    }

    pub fn route(&mut self, window: Option<&Window>, hit: bool) -> anyhow::Result<()> {
        if let Some(window) = window
            && hit != self.interactive
        {
            window.set_cursor_hittest(hit)?;
            self.interactive = hit;
        }
        Ok(())
    }

    /// An approximate chase target and an independent, unclipped device delta.
    /// Keep both out of picking, handover, and native pointer routing.
    pub fn remote_motion(&self) -> Option<(Vec2, Vec2)> {
        #[cfg(target_os = "linux")]
        if let linux::State::Wayland(layer) = &self.state {
            return layer.borrow().remote_motion();
        }
        None
    }

    /// Restrict pointer input to the pet's current bounding box. Platforms
    /// with native per-window hit testing ignore this.
    pub fn set_pointer_region(&mut self, rects: Option<&[(f32, f32, f32, f32)]>) {
        platform::set_pointer_region(&mut self.state, rects);
    }

    /// Remember that the current press began in the tutorial window and will
    /// end there rather than in the desktop window.
    pub fn begin_handover(&mut self) {
        platform::begin_handover(&self.state);
    }

    pub fn end_handover(&mut self) {
        platform::end_handover(&self.state);
    }

    pub fn set_cursor_override(&mut self, pos: Vec2) {
        platform::set_cursor_override(&self.state, pos);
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
    pub(super) struct State;
    pub(super) fn work_area(_: &winit::monitor::MonitorHandle) -> Option<WorkArea> {
        None
    }
    pub(super) fn display_id(_: &winit::monitor::MonitorHandle) -> Option<String> {
        None
    }
    pub(super) fn cursor(_: &State, _: &WorkArea) -> Option<Vec2> {
        None
    }
    pub(super) fn windows(_: &State, _: &WorkArea) -> Option<Vec<WindowRect>> {
        None
    }
    pub(super) fn button(_: &State) -> bool {
        false
    }
    pub(super) fn attributes(attrs: WindowAttributes) -> WindowAttributes {
        attrs
    }
    pub(super) fn poll(_: &mut State) -> Vec<Event> {
        Vec::new()
    }
    pub(super) fn set_pointer_region(_: &mut State, _: Option<&[(f32, f32, f32, f32)]>) {}
    pub(super) fn watches_lesson(_: &State) -> bool {
        false
    }
    pub(super) fn has_global_cursor(_: &State) -> bool {
        false
    }
    pub(super) fn reports_windows(_: &State) -> bool {
        false
    }
    pub(super) fn uses_window(_: &State) -> bool {
        true
    }
    pub(super) fn begin_handover(_: &State) {}
    pub(super) fn end_handover(_: &State) {}
    pub(super) fn set_cursor_override(_: &State, _: Vec2) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: i32, y: i32, width: u32, height: u32, scale: f64) -> WorkArea {
        let origin = PhysicalPosition::new(x, y);
        let size = PhysicalSize::new(width, height);
        WorkArea {
            origin,
            size,
            screen_origin: origin,
            screen_size: size,
            scale,
            #[cfg(target_os = "macos")]
            top: 0.,
        }
    }

    #[test]
    fn crossing_uses_each_displays_pixels_and_ignores_gaps() {
        let main = screen(0, 0, 2880, 1800, 2.);
        let mut left = screen(-1920, -400, 1920, 1080, 1.);
        left.origin.y += 24;
        left.size.height -= 24;
        let factor = pixels_per_unit(main.scale);
        let p = Vec2::new(-100., 270.) * factor;
        let q = main.crossing(p, left).unwrap();
        assert_eq!(q, Vec2::new(1820., 646.));
        assert_eq!(main.convert(q, left.origin, left.scale), p);
        assert!(
            main.crossing(Vec2::new(-10., 690.) * factor, left)
                .is_none()
        );
        // A panel is outside the work area, but still belongs to the display.
        let bar = Vec2::new(-20., -390.) * factor;
        assert_eq!(main.crossing(bar, left), Some(Vec2::new(1900., -14.)));
        assert_eq!(
            left.crossing(Vec2::new(1920., 376.), main),
            Some(Vec2::ZERO)
        );
        let above = screen(0, -900, 1600, 900, 1.);
        assert_eq!(
            main.crossing(Vec2::new(5., -1.) * factor, above),
            Some(Vec2::new(5., 899.))
        );
        assert!(main.crossing(Vec2::ZERO, above).is_none());
        let right = screen((2880. / factor) as i32, 100, 1200, 900, 1.);
        let below = screen(100, (1800. / factor) as i32, 1200, 900, 1.);
        let at = Vec2::new(160., 115.) * factor;
        assert_eq!(
            main.crossing(at + Vec2::X * 2880., right),
            Some(Vec2::new(160., 15.))
        );
        assert_eq!(
            main.crossing(at + Vec2::Y * 1800., below),
            Some(Vec2::new(60., 115.))
        );
    }

    fn crossing(to: u8, at: Instant, dragged: bool) -> Option<Crossing<u8>> {
        Some(Crossing {
            from: 1,
            to,
            settled: at + SETTLE,
            dragged,
        })
    }

    #[test]
    fn adding_uses_the_latest_move_without_saving_it_early() {
        let start = Instant::now();
        let next = start + Duration::from_millis(100);
        // The first pet moved last. Both are still waiting for the layout to settle.
        let mut moves = [crossing(3, next, false), crossing(2, start, true)];
        let all = || vec![1, 2, 3];
        assert_eq!(
            latest_display(moves.iter_mut(), DisplayUse::Add, all),
            Some(3)
        );
        assert_eq!(
            latest_display(moves.iter_mut(), DisplayUse::Save(next), || panic!()),
            None
        );
        let later = DisplayUse::Save(next + SETTLE);
        assert_eq!(latest_display(moves.iter_mut(), later, all), Some(3));
        assert_eq!(latest_display(moves.iter_mut(), later, || panic!()), None);
    }

    #[test]
    fn quitting_early_keeps_a_drag_but_not_a_window_moved_by_an_unplug() {
        let now = Instant::now();
        let next = now + Duration::from_secs(1);
        let quit = DisplayUse::Quit(next);
        let all = || vec![1, 2, 3];
        let mut automatic = [crossing(2, now, false)];
        assert_eq!(latest_display(automatic.iter_mut(), quit, all), None);
        let mut drags = [crossing(3, next, true), crossing(2, now, true)];
        assert_eq!(latest_display(drags.iter_mut(), quit, all), Some(3));
        for remaining in [vec![1, 3], vec![2, 3]] {
            let mut drag = [crossing(2, now, true)];
            assert_eq!(latest_display(drag.iter_mut(), quit, || remaining), None);
        }
    }

    #[test]
    fn losing_either_monitor_cancels_the_move_even_if_it_comes_back() {
        let now = Instant::now();
        let area = screen(0, 0, 1200, 800, 1.);
        let all = || vec![1, 2, 3];
        let later = DisplayUse::Save(now + SETTLE);
        for left in [[(1, area), (3, area)], [(2, area), (3, area)]] {
            let mut moves = [crossing(2, now, true)];
            cancel_disconnected(&mut moves[0], &left);
            assert_eq!(latest_display(moves.iter_mut(), later, all), None);
        }

        // Adding a pet can see the disconnect before the next layout refresh.
        let mut moves = [crossing(2, now, true), crossing(3, now + SETTLE, false)];
        let remaining = || vec![1, 2];
        assert_eq!(
            latest_display(moves.iter_mut(), DisplayUse::Add, remaining),
            Some(2)
        );
        assert_eq!(latest_display(moves.iter_mut(), later, all), Some(2));
        assert_eq!(latest_display(moves.iter_mut(), DisplayUse::Add, all), None);
    }

    #[test]
    fn reordering_and_unplugging_prefer_the_current_then_primary_screen() {
        let area = screen(0, 0, 1200, 800, 1.);
        let mut screens = [(1, area), (2, area), (3, area)];
        keep_active(&mut screens, Some(&3), Some(&2));
        assert_eq!(screens[0].0, 3);
        keep_active(&mut screens, Some(&4), Some(&2));
        assert_eq!(screens[0].0, 2);
        keep_active(&mut screens, None, None);
        assert_eq!(screens[0].0, 2);
        keep_active(&mut [], Some(&4), None);
    }
}
