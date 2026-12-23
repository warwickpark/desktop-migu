//! Linux desktop backends. A GNOME Shell extension answers on Xwayland.
use super::wayland;
use super::{Event, WindowRect, WorkArea};
use glam::Vec2;
use std::rc::Rc;
use std::{
    cell::RefCell,
    ffi::{CString, c_char, c_int, c_long, c_uchar, c_uint, c_ulong},
    ptr,
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    monitor::MonitorHandle,
    window::{Window, WindowAttributes},
};

pub mod shell;

type Xid = c_ulong;
type Atom = c_ulong;

#[repr(C)]
struct Display {
    _private: [u8; 0],
}

#[repr(C)]
struct XWindowAttributes {
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    border_width: c_int,
    depth: c_int,
    visual: *mut core::ffi::c_void,
    root: Xid,
    class: c_int,
    bit_gravity: c_int,
    win_gravity: c_int,
    backing_store: c_int,
    backing_planes: c_ulong,
    backing_pixel: c_ulong,
    save_under: c_int,
    colormap: Xid,
    map_installed: c_int,
    map_state: c_int,
    all_event_masks: c_long,
    your_event_mask: c_long,
    do_not_propagate_mask: c_long,
    override_redirect: c_int,
    screen: *mut core::ffi::c_void,
}

#[link(name = "X11")]
unsafe extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut Display;
    fn XCloseDisplay(display: *mut Display) -> c_int;
    fn XDefaultScreen(display: *mut Display) -> c_int;
    fn XRootWindow(display: *mut Display, screen: c_int) -> Xid;
    fn XGetSelectionOwner(display: *mut Display, selection: Atom) -> Xid;
    fn XInternAtom(display: *mut Display, name: *const c_char, only_if_exists: c_int) -> Atom;
    fn XGetWindowProperty(
        display: *mut Display,
        window: Xid,
        property: Atom,
        offset: c_long,
        length: c_long,
        delete: c_int,
        requested_type: Atom,
        actual_type: *mut Atom,
        actual_format: *mut c_int,
        item_count: *mut c_ulong,
        bytes_after: *mut c_ulong,
        property_return: *mut *mut c_uchar,
    ) -> c_int;
    fn XFree(data: *mut core::ffi::c_void) -> c_int;
    fn XGetWindowAttributes(
        display: *mut Display,
        window: Xid,
        attributes: *mut XWindowAttributes,
    ) -> c_int;
    fn XTranslateCoordinates(
        display: *mut Display,
        src: Xid,
        dst: Xid,
        src_x: c_int,
        src_y: c_int,
        dst_x: *mut c_int,
        dst_y: *mut c_int,
        child: *mut Xid,
    ) -> c_int;
    fn XQueryPointer(
        display: *mut Display,
        window: Xid,
        root_return: *mut Xid,
        child_return: *mut Xid,
        root_x_return: *mut c_int,
        root_y_return: *mut c_int,
        win_x_return: *mut c_int,
        win_y_return: *mut c_int,
        mask_return: *mut c_uint,
    ) -> c_int;
}

const SUCCESS: c_int = 0;
const IS_VIEWABLE: c_int = 2;
const BUTTON1_MASK: c_uint = 1 << 8;
const ANY_PROPERTY_TYPE: Atom = 0;
struct Connection(*mut Display);

thread_local! {
    // Desktop callbacks stay on winit's main thread. Keeping this display
    // avoids reconnecting to the X server for every pointer sample.
    static CONNECTION: RefCell<Option<Connection>> = const { RefCell::new(None) };
}

impl Connection {
    fn open() -> Option<Self> {
        // Xwayland also exports DISPLAY. A native Wayland session must remain
        // windowed because Xwayland cannot describe its native application tree,
        // unless the Shell extension does.
        if std::env::var_os("DISPLAY").is_none()
            || (std::env::var_os("WAYLAND_DISPLAY").is_some() && shell::get().is_none())
        {
            return None;
        }
        let display = unsafe { XOpenDisplay(ptr::null()) };
        if display.is_null() {
            return None;
        }
        // Windows can close between the stacking snapshot and a geometry
        // query. Handle errors only for this private, read-only connection.
        // Winit's event display and all other clients keep their own handlers.
        let address = display as usize;
        winit::platform::x11::register_xlib_error_hook(Box::new(move |d, _| d as usize == address));
        Some(Self(display))
    }

    fn screen(&self) -> c_int {
        unsafe { XDefaultScreen(self.0) }
    }

    fn root(&self) -> Xid {
        unsafe { XRootWindow(self.0, XDefaultScreen(self.0)) }
    }

    fn atom(&self, name: &str) -> Atom {
        let name = CString::new(name).expect("static atom name");
        unsafe { XInternAtom(self.0, name.as_ptr(), 1) }
    }

    fn cardinals(&self, window: Xid, property: Atom) -> Vec<c_ulong> {
        if property == 0 {
            return vec![];
        }
        let (mut kind, mut format, mut count, mut after, mut data) = (0, 0, 0, 0, ptr::null_mut());
        let status = unsafe {
            XGetWindowProperty(
                self.0,
                window,
                property,
                0,
                1024,
                0,
                ANY_PROPERTY_TYPE,
                &mut kind,
                &mut format,
                &mut count,
                &mut after,
                &mut data,
            )
        };
        if status != SUCCESS || format != 32 || data.is_null() {
            if !data.is_null() {
                unsafe { XFree(data.cast()) };
            }
            return vec![];
        }
        let values =
            unsafe { std::slice::from_raw_parts(data.cast::<c_ulong>(), count as usize) }.to_vec();
        unsafe { XFree(data.cast()) };
        values
    }

    fn state_has(&self, window: Xid, property: Atom, state: Atom) -> bool {
        self.cardinals(window, property).contains(&state)
    }

    fn attributes(&self, window: Xid) -> Option<XWindowAttributes> {
        let mut attributes = unsafe { core::mem::zeroed::<XWindowAttributes>() };
        let found = unsafe { XGetWindowAttributes(self.0, window, &mut attributes) };
        (found != 0).then_some(attributes)
    }

    fn visible_size(&self, window: Xid) -> Option<(i32, i32)> {
        let attributes = self.attributes(window)?;
        (attributes.map_state == IS_VIEWABLE && attributes.override_redirect == 0)
            .then_some((attributes.width, attributes.height))
    }

    fn rect(
        &self,
        window: Xid,
        area: &WorkArea,
        frame: Atom,
        (width, height): (i32, i32),
    ) -> Option<(f32, f32, f32, f32)> {
        let mut x = 0;
        let mut y = 0;
        let mut child = 0;
        if unsafe {
            XTranslateCoordinates(
                self.0,
                window,
                self.root(),
                0,
                0,
                &mut x,
                &mut y,
                &mut child,
            )
        } == 0
        {
            return None;
        }
        let extents = self.cardinals(window, frame);
        let (left, right, top, bottom) = match extents.as_slice() {
            [left, right, top, bottom, ..] => {
                (*left as i32, *right as i32, *top as i32, *bottom as i32)
            }
            _ => (0, 0, 0, 0),
        };
        let origin = area.origin;
        Some((
            (x - left - origin.x) as f32,
            (y - top - origin.y) as f32,
            (x + width + right - origin.x) as f32,
            (y + height + bottom - origin.y) as f32,
        ))
    }
}

fn with_connection<T>(f: impl FnOnce(&Connection) -> T) -> Option<T> {
    CONNECTION.with(|slot| {
        if slot.borrow().is_none() {
            *slot.borrow_mut() = Connection::open();
        }
        slot.borrow().as_ref().map(f)
    })
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe { XCloseDisplay(self.0) };
    }
}

// Before Mesa 24.0.2, lavapipe always sent 24-bit XPutImage requests.
// X11 rejects those with BadMatch on our 32-bit transparent window.
fn needs_x11_gl(info: &wgpu::AdapterInfo) -> bool {
    if info.backend != wgpu::Backend::Vulkan
        || info.device_type != wgpu::DeviceType::Cpu
        || info.driver != "llvmpipe"
    {
        return false;
    }
    let Some(version) = info.driver_info.strip_prefix("Mesa ") else {
        return false;
    };
    let mut numbers = version.split(['.', '-', ' ']).map(str::parse::<u32>);
    match (numbers.next(), numbers.next(), numbers.next()) {
        (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch))) => (major, minor, patch) < (24, 0, 2),
        _ => false,
    }
}

pub fn x11_adapter(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
    adapter: wgpu::Adapter,
) -> anyhow::Result<wgpu::Adapter> {
    if !needs_x11_gl(&adapter.get_info()) {
        return Ok(adapter);
    }
    instance
        .enumerate_adapters(wgpu::Backends::GL)
        .into_iter()
        .find(|gl| gl.is_surface_supported(surface))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "X11 transparency needs Mesa EGL/OpenGL or Mesa 24.0.2+. Try --windowed"
            )
        })
}

// wgpu's GL backend only advertises Opaque, but Mesa EGL preserves the
// alpha channel on an ARGB X11 visual. Never accept a 24-bit window here.
pub fn x11_gl_alpha(window: &Window, adapter: &wgpu::Adapter) -> Option<wgpu::CompositeAlphaMode> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let info = adapter.get_info();
    if info.backend != wgpu::Backend::Gl || !info.driver_info.contains("Mesa ") {
        return None;
    }
    let RawWindowHandle::Xlib(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let attributes = with_connection(|c| c.attributes(handle.window))??;
    (attributes.depth == 32).then_some(wgpu::CompositeAlphaMode::Opaque)
}

fn x11_available() -> bool {
    with_connection(|connection| {
        // A Wayland compositor always blends.
        if shell::get().is_some() {
            return true;
        }
        let atom = connection.atom(&format!("_NET_WM_CM_S{}", connection.screen()));
        atom != 0 && unsafe { XGetSelectionOwner(connection.0, atom) } != 0
    })
    .unwrap_or(false)
}

fn x11_work_area(monitor: &MonitorHandle) -> Option<WorkArea> {
    let monitor_origin = monitor.position();
    let monitor_size = monitor.size();
    let fallback = WorkArea {
        origin: monitor_origin,
        size: monitor_size,
        scale: monitor.scale_factor(),
        screen_origin: monitor_origin,
        screen_size: monitor_size,
    };
    (monitor_size.width > 0 && monitor_size.height > 0).then(|| {
        with_connection(|connection| {
            let current = connection
                .cardinals(connection.root(), connection.atom("_NET_CURRENT_DESKTOP"))
                .first()
                .copied()
                .unwrap_or(0) as usize;
            // The standard property has one area for all displays together. GNOME
            // also lists one for each of them.
            let each = connection.cardinals(
                connection.root(),
                connection.atom(&format!("_GTK_WORKAREAS_D{current}")),
            );
            let inside = |v: &&[c_ulong]| {
                let (x, y) = (
                    v[0] as i32 - monitor_origin.x,
                    v[1] as i32 - monitor_origin.y,
                );
                (0..monitor_size.width as i32).contains(&x)
                    && (0..monitor_size.height as i32).contains(&y)
            };
            let work = connection.cardinals(connection.root(), connection.atom("_NET_WORKAREA"));
            let Some(values) = each
                .chunks_exact(4)
                .find(inside)
                .or_else(|| work.get(current * 4..current * 4 + 4))
            else {
                return fallback;
            };
            let left = monitor_origin.x.max(values[0] as i32);
            let top = monitor_origin.y.max(values[1] as i32);
            let right = (monitor_origin.x + monitor_size.width as i32)
                .min(values[0].saturating_add(values[2]) as i32);
            let bottom = (monitor_origin.y + monitor_size.height as i32)
                .min(values[1].saturating_add(values[3]) as i32);
            let width = u32::try_from(right - left).ok();
            let height = u32::try_from(bottom - top).ok();
            match (width, height) {
                (Some(width), Some(height)) if width > 0 && height > 0 => WorkArea {
                    origin: PhysicalPosition::new(left, top),
                    size: PhysicalSize::new(width, height),
                    ..fallback
                },
                _ => fallback,
            }
        })
        .unwrap_or(fallback)
    })
}

// The pointer in root coordinates, with the buttons held down.
fn pointer() -> Option<(c_int, c_int, c_uint)> {
    // Xwayland loses sight of the pointer over native windows.
    if let Some(shell) = shell::get() {
        return shell.pointer();
    }
    with_connection(|connection| {
        let (mut root, mut child, mut root_x, mut root_y, mut win_x, mut win_y, mut mask) =
            (0, 0, 0, 0, 0, 0, 0);
        (unsafe {
            XQueryPointer(
                connection.0,
                connection.root(),
                &mut root,
                &mut child,
                &mut root_x,
                &mut root_y,
                &mut win_x,
                &mut win_y,
                &mut mask,
            )
        } != 0)
            .then_some((root_x, root_y, mask))
    })
    .flatten()
}

fn x11_cursor(area: &WorkArea) -> Option<Vec2> {
    let (x, y, _) = pointer()?;
    Some(Vec2::new(
        (x - area.origin.x) as f32,
        (y - area.origin.y) as f32,
    ))
}

/// Whether the primary button is down, whichever window it went down in.
fn x11_button() -> bool {
    pointer().is_some_and(|(_, _, mask)| mask & BUTTON1_MASK != 0)
}

fn x11_attributes(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    if shell::get().is_some() {
        // Keeps her out of the overview and the window switcher.
        return attributes.with_x11_window_type(vec![WindowType::Utility]);
    }
    attributes
}

/// Return mapped EWMH clients from front to back. Panels and dialogs remain in
/// the list to mask hidden ledges, while only normal application windows host one.
fn x11_windows(area: &WorkArea) -> Option<Vec<WindowRect>> {
    if let Some(shell) = shell::get() {
        return Some(on_area(area, shell.windows()?));
    }
    with_connection(|connection| {
        let clients = connection.cardinals(
            connection.root(),
            connection.atom("_NET_CLIENT_LIST_STACKING"),
        );
        let current_desktop = connection
            .cardinals(connection.root(), connection.atom("_NET_CURRENT_DESKTOP"))
            .first()
            .copied();
        let normal = connection.atom("_NET_WM_WINDOW_TYPE_NORMAL");
        let fullscreen_state = connection.atom("_NET_WM_STATE_FULLSCREEN");
        let desktop = connection.atom("_NET_WM_DESKTOP");
        let window_type = connection.atom("_NET_WM_WINDOW_TYPE");
        let states = connection.atom("_NET_WM_STATE");
        let frame = connection.atom("_NET_FRAME_EXTENTS");
        let own_pid = connection.atom("_NET_WM_PID");
        let pid = std::process::id() as c_ulong;
        let mut out = vec![];
        for window in clients.into_iter().rev() {
            let Some(size) = connection.visible_size(window) else {
                continue;
            };
            if connection
                .cardinals(window, own_pid)
                .first()
                .is_some_and(|&value| value == pid)
            {
                continue;
            }
            let window_desktop = connection.cardinals(window, desktop).first().copied();
            if window_desktop.is_some_and(|index| {
                index != u32::MAX as c_ulong && current_desktop.is_some_and(|d| index != d)
            }) {
                continue;
            }
            let Some((left, top, right, bottom)) = connection.rect(window, area, frame, size)
            else {
                continue;
            };
            // Keep off-screen frames so a supporting window can cross displays.
            let fullscreen = connection.state_has(window, states, fullscreen_state);
            let types = connection.cardinals(window, window_type);
            let platform = fullscreen || types.is_empty() || types.contains(&normal);
            out.push(WindowRect {
                id: u64::from(window as u32),
                left,
                top,
                right,
                bottom,
                fullscreen,
                platform,
            });
        }
        out
    })
}

/// Windows reported by the Shell, in the pixels of the work area.
fn on_area(area: &WorkArea, frames: Vec<shell::Frame>) -> Vec<WindowRect> {
    frames
        .into_iter()
        .map(|(id, x, y, width, height, fullscreen, platform)| {
            let (x, y) = (x - area.origin.x, y - area.origin.y);
            WindowRect {
                id,
                left: x as f32,
                top: y as f32,
                right: (x + width) as f32,
                bottom: (y + height) as f32,
                fullscreen,
                platform,
            }
        })
        .collect()
}

/// The active Linux desktop backend.
pub(super) enum State {
    X11,
    Wayland(Rc<RefCell<wayland::Layer>>),
}

/// Desktop mode is attempted on any native Wayland session (the layer shell
/// or compositor connection decides whether it can start) and on X11 sessions
/// with a compositing manager.
pub(super) fn available() -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("WAYLAND_SOCKET").is_some()
    {
        return true;
    }
    x11_available()
}

/// A compositor-driven restart keeps the group for this session only.
const RETURNING: &str = "MIGU_RETURNING";

pub fn launch_count() -> usize {
    std::env::var(RETURNING)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
        .max(1)
}

/// Replace this process with a fresh one that waits for a monitor. Only
/// returns when that fails.
pub fn start_over(count: usize) -> anyhow::Error {
    use std::os::unix::process::CommandExt;
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => return error.into(),
    };
    std::process::Command::new(program)
        .args(std::env::args_os().skip(1).filter(|a| a != "--tutorial"))
        .env_remove(crate::update::COUNT)
        .env(RETURNING, count.to_string())
        .exec()
        .into()
}

fn open_layer() -> anyhow::Result<wayland::Layer> {
    if std::env::var_os(RETURNING).is_none() {
        return wayland::Layer::new();
    }
    // Wait once for the remaining monitors to settle, not once per pet.
    // With the lid closed there may be no monitors for hours.
    static SETTLE: std::sync::Once = std::sync::Once::new();
    let wait = || std::thread::sleep(std::time::Duration::from_secs(1));
    SETTLE.call_once(wait);
    loop {
        match wayland::Layer::new() {
            Err(error) if error.is::<wayland::NoOutput>() => wait(),
            result => return result,
        }
    }
}

pub(super) fn start() -> Option<State> {
    // GNOME has no layer shell. She runs on Xwayland beside its extension.
    if shell::get().is_some() {
        return x11_available().then_some(State::X11);
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("WAYLAND_SOCKET").is_some()
    {
        let layer = match open_layer() {
            Ok(layer) => layer,
            Err(error) => {
                eprintln!("Wayland desktop unavailable: {error}");
                return None;
            }
        };
        return Some(State::Wayland(Rc::new(RefCell::new(layer))));
    }
    Some(State::X11)
}

pub(super) fn work_area(monitor: &MonitorHandle) -> Option<WorkArea> {
    x11_work_area(monitor)
}

pub(super) fn display_id(monitor: &MonitorHandle) -> Option<String> {
    monitor.name()
}

pub(super) fn cursor(state: &State, area: &WorkArea) -> Option<Vec2> {
    match state {
        State::X11 => x11_cursor(area),
        State::Wayland(layer) => layer.borrow().cursor(),
    }
}

pub(super) fn button(state: &State) -> bool {
    match state {
        State::X11 => x11_button(),
        State::Wayland(layer) => layer.borrow().button(),
    }
}

pub(super) fn windows(state: &State, area: &WorkArea) -> Option<Vec<WindowRect>> {
    match state {
        State::X11 => x11_windows(area),
        State::Wayland(layer) => layer.borrow_mut().windows(),
    }
}

pub(super) fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    x11_attributes(attributes)
}

pub(super) fn poll(state: &mut State) -> Vec<Event> {
    match state {
        State::X11 => Vec::new(),
        State::Wayland(layer) => layer.borrow_mut().poll(),
    }
}

pub(super) fn current(state: &State) -> Option<(PhysicalSize<u32>, f64)> {
    match state {
        State::X11 => None,
        State::Wayland(layer) => {
            let layer = layer.borrow();
            let (width, height) = layer.physical_size();
            Some((PhysicalSize::new(width, height), layer.dpi()))
        }
    }
}

pub(super) fn set_pointer_region(state: &mut State, rects: Option<&[(f32, f32, f32, f32)]>) {
    if let State::Wayland(layer) = state {
        layer.borrow_mut().set_pointer_region(rects);
    }
}

pub(super) fn watches_lesson(state: &State) -> bool {
    matches!(state, State::X11)
}

pub(super) fn uses_window(state: &State) -> bool {
    matches!(state, State::X11)
}

pub(super) fn layer(state: &State) -> Option<Rc<RefCell<wayland::Layer>>> {
    match state {
        State::X11 => None,
        State::Wayland(layer) => Some(Rc::clone(layer)),
    }
}

pub(super) fn begin_handover(state: &State) {
    if let State::Wayland(layer) = state {
        layer.borrow_mut().begin_handover();
    }
}

pub(super) fn end_handover(state: &State) {
    if let State::Wayland(layer) = state {
        layer.borrow_mut().end_handover();
    }
}

pub(super) fn set_cursor_override(state: &State, pos: Vec2) {
    if let State::Wayland(layer) = state {
        layer.borrow_mut().set_cursor_override(Some(pos));
    }
}

/// Whether reading the windows only looks at what the compositor last sent.
pub(super) fn reports_windows(state: &State) -> bool {
    match state {
        State::X11 => false,
        State::Wayland(layer) => layer.borrow().reports_windows(),
    }
}

pub(super) fn has_global_cursor(state: &State) -> bool {
    match state {
        State::X11 => true,
        State::Wayland(layer) => layer.borrow().has_global_cursor(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_windows_move_to_the_work_area_and_keep_their_order() {
        let area = WorkArea {
            origin: PhysicalPosition::new(0, 32),
            size: PhysicalSize::new(1920, 1048),
            scale: 1.,
            screen_origin: PhysicalPosition::new(0, 0),
            screen_size: PhysicalSize::new(1920, 1080),
        };
        let rects = on_area(
            &area,
            vec![
                (7, 100, 232, 800, 600, false, true),
                (8, 1920, 32, 800, 600, false, true),
                (9, 0, 0, 1920, 1080, true, true),
            ],
        );
        assert_eq!(rects.iter().map(|r| r.id).collect::<Vec<_>>(), [7, 8, 9]);
        let r = rects[0];
        assert_eq!((r.left, r.top, r.right, r.bottom), (100., 200., 900., 800.));
        assert!(rects[2].fullscreen && rects[2].top == -32.);
    }

    #[test]
    fn only_old_lavapipe_needs_the_x11_workaround() {
        let mut info = wgpu::AdapterInfo {
            name: "llvmpipe (LLVM 15.0.7, 256 bits)".into(),
            vendor: 0x10005,
            device: 0,
            device_type: wgpu::DeviceType::Cpu,
            driver: "llvmpipe".into(),
            driver_info: "Mesa 23.2.1-1ubuntu3.1~22.04.4 (LLVM 15.0.7)".into(),
            backend: wgpu::Backend::Vulkan,
        };
        assert!(needs_x11_gl(&info));
        for version in ["Mesa 24.0.1", "Mesa 22.3.6"] {
            info.driver_info = version.into();
            assert!(needs_x11_gl(&info));
        }
        for version in ["Mesa 24.0.2", "Mesa 25.2.8", "Mesa unknown", ""] {
            info.driver_info = version.into();
            assert!(!needs_x11_gl(&info));
        }
        info.driver_info = "Mesa 23.2.1".into();
        info.backend = wgpu::Backend::Gl;
        assert!(!needs_x11_gl(&info));
        info.backend = wgpu::Backend::Vulkan;
        info.device_type = wgpu::DeviceType::IntegratedGpu;
        info.driver = "Intel open-source Mesa driver".into();
        assert!(!needs_x11_gl(&info));
    }
}
