//! X11 window ledges, kept deliberately separate from the Wayland backend.
//! Wayland does not permit clients to enumerate arbitrary application windows,
//! so a GNOME Shell extension answers in place of the X server there.
use super::{WindowRect, WorkArea};
use glam::Vec2;
use std::{
    cell::RefCell,
    ffi::{CString, c_char, c_int, c_long, c_uchar, c_uint, c_ulong},
    ptr,
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    monitor::MonitorHandle,
    window::WindowAttributes,
};

pub mod shell;
pub mod single;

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

    fn visible_size(&self, window: Xid) -> Option<(i32, i32)> {
        let mut attributes = unsafe { core::mem::zeroed::<XWindowAttributes>() };
        let found = unsafe { XGetWindowAttributes(self.0, window, &mut attributes) };
        (found != 0 && attributes.map_state == IS_VIEWABLE && attributes.override_redirect == 0)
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

pub(super) fn available() -> bool {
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

pub(super) fn work_area(monitor: &MonitorHandle) -> Option<WorkArea> {
    let monitor_origin = monitor.position();
    let monitor_size = monitor.size();
    let fallback = WorkArea {
        origin: monitor_origin,
        size: monitor_size,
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

pub(super) fn cursor(area: &WorkArea) -> Option<Vec2> {
    let (x, y, _) = pointer()?;
    Some(Vec2::new(
        (x - area.origin.x) as f32,
        (y - area.origin.y) as f32,
    ))
}

/// Whether the primary button is down, whichever window it went down in.
pub(super) fn button() -> bool {
    pointer().is_some_and(|(_, _, mask)| mask & BUTTON1_MASK != 0)
}

pub(super) fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    if shell::get().is_some() {
        // Keeps her out of the overview and the window switcher.
        return attributes.with_x11_window_type(vec![WindowType::Utility]);
    }
    attributes
}

/// Return mapped EWMH clients from front to back. Panels and dialogs remain in
/// the list to mask hidden ledges, while only normal application windows host one.
pub(super) fn windows(area: &WorkArea) -> Option<Vec<WindowRect>> {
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
            if right <= 0.
                || bottom <= 0.
                || left >= area.size.width as f32
                || top >= area.size.height as f32
            {
                continue;
            }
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
    let (w, h) = (area.size.width as f32, area.size.height as f32);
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
        .filter(|r| r.right > 0. && r.bottom > 0. && r.left < w && r.top < h)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_windows_move_to_the_work_area_and_keep_their_order() {
        let area = WorkArea {
            origin: PhysicalPosition::new(0, 32),
            size: PhysicalSize::new(1920, 1048),
        };
        let rects = on_area(
            &area,
            vec![
                (7, 100, 232, 800, 600, false, true),
                (8, 1920, 32, 800, 600, false, true),
                (9, 0, 0, 1920, 1080, true, true),
            ],
        );
        assert_eq!(rects.iter().map(|r| r.id).collect::<Vec<_>>(), [7, 9]);
        let r = rects[0];
        assert_eq!((r.left, r.top, r.right, r.bottom), (100., 200., 900., 800.));
        assert!(rects[1].fullscreen && rects[1].top == -32.);
    }
}
