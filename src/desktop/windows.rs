use super::{Event, WindowRect, WorkArea};
use glam::Vec2;
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    monitor::MonitorHandle,
    platform::windows::{MonitorHandleExtWindows, WindowAttributesExtWindows},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowAttributes},
};

pub(super) struct State;

pub(super) fn poll(_: &mut State) -> Vec<Event> {
    Vec::new()
}

pub(super) fn set_pointer_region(_: &mut State, _: Option<&[(f32, f32, f32, f32)]>) {}

pub(super) fn watches_lesson(_: &State) -> bool {
    true
}

pub(super) fn has_global_cursor(_: &State) -> bool {
    true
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

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MovePoint {
    x: i32,
    y: i32,
    time: u32,
    extra: usize,
}

type Hwnd = *mut core::ffi::c_void;

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}

const SM_SWAPBUTTON: i32 = 23;
const VK_LBUTTON: i32 = 1;
const VK_RBUTTON: i32 = 2;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_CHILD: usize = 0x4000_0000;
const WS_EX_TOOLWINDOW: usize = 0x0000_0080;
const WS_EX_TRANSPARENT: usize = 0x0000_0020;
const WS_EX_NOACTIVATE: usize = 0x0800_0000;
const GMMP_USE_DISPLAY_POINTS: u32 = 1;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
const GCLP_HICON: i32 = -14;
const IMAGE_ICON: u32 = 1;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_CLOAKED: u32 = 14;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn GetMouseMovePointsEx(
        size: u32,
        from: *const MovePoint,
        points: *mut MovePoint,
        count: i32,
        resolution: u32,
    ) -> i32;
    fn GetMonitorInfoW(monitor: *mut core::ffi::c_void, info: *mut MonitorInfo) -> i32;
    fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    fn GetWindowRect(window: Hwnd, rect: *mut Rect) -> i32;
    fn GetClassNameW(window: Hwnd, class: *mut u16, max_count: i32) -> i32;
    fn GetWindowThreadProcessId(window: Hwnd, process: *mut u32) -> u32;
    fn SetClassLongPtrW(window: Hwnd, index: i32, value: isize) -> usize;
    fn LoadImageW(
        module: *mut core::ffi::c_void,
        name: *const u16,
        kind: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> *mut core::ffi::c_void;
    fn IsWindowVisible(window: Hwnd) -> i32;
    fn IsIconic(window: Hwnd) -> i32;
    fn IsZoomed(window: Hwnd) -> i32;
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(Hwnd, isize) -> i32>,
        data: isize,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentProcess() -> *mut core::ffi::c_void;
    fn SetPriorityClass(process: *mut core::ffi::c_void, class: u32) -> i32;
    fn GetModuleHandleW(name: *const u16) -> *mut core::ffi::c_void;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
}

/// Name the process for the taskbar before it opens any window.
pub fn identify() {
    let id: Vec<u16> = crate::strings::APP_ID.encode_utf16().chain([0]).collect();
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(
        window: Hwnd,
        attribute: u32,
        value: *mut core::ffi::c_void,
        value_size: u32,
    ) -> i32;
}

pub(super) fn work_area(monitor: &MonitorHandle) -> Option<WorkArea> {
    let mut info = MonitorInfo {
        size: size_of::<MonitorInfo>() as u32,
        ..Default::default()
    };
    // `hmonitor` is the native HMONITOR exposed by winit. The work rectangle
    // keeps the doll out of taskbars and other reserved desktop space.
    if unsafe { GetMonitorInfoW(monitor.hmonitor() as *mut _, &mut info) } == 0 {
        return None;
    }
    let width = u32::try_from(info.work.right - info.work.left).ok()?;
    let height = u32::try_from(info.work.bottom - info.work.top).ok()?;
    (width > 0 && height > 0).then_some(WorkArea {
        origin: PhysicalPosition::new(info.work.left, info.work.top),
        size: PhysicalSize::new(width, height),
        scale: monitor.scale_factor(),
        screen_origin: monitor.position(),
        screen_size: monitor.size(),
    })
}

pub(super) fn display_id(monitor: &MonitorHandle) -> Option<String> {
    // winit panics when asked for the name of a disconnected monitor.
    work_area(monitor)?;
    monitor.name()
}

pub(super) fn cursor(_: &State, area: &WorkArea) -> Option<Vec2> {
    let mut point = Point { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut point) } != 0).then_some(Vec2::new(
        (point.x - area.origin.x) as f32,
        (point.y - area.origin.y) as f32,
    ))
}

/// Where the mouse went on its way to `to` on the screen, oldest first, and how
/// many seconds earlier it was there. Windows only reports the latest position
/// to a window that is busy drawing.
pub(super) fn path(to: PhysicalPosition<i32>) -> Vec<(PhysicalPosition<i32>, f32)> {
    // Positions left of or above the main monitor come back as 16 bits.
    let signed = |v: i32| i32::from(v as u16 as i16);
    let from = MovePoint {
        x: to.x & 0xffff,
        y: to.y & 0xffff,
        ..Default::default()
    };
    let mut points = [MovePoint::default(); 64];
    let found = unsafe {
        GetMouseMovePointsEx(
            size_of::<MovePoint>() as u32,
            &from,
            points.as_mut_ptr(),
            points.len() as i32,
            GMMP_USE_DISPLAY_POINTS,
        )
    };
    let points = &points[..usize::try_from(found).unwrap_or(0)];
    let Some((last, earlier)) = points.split_first() else {
        return vec![];
    };
    earlier
        .iter()
        .rev()
        .map(|p| {
            let age = last.time.wrapping_sub(p.time) as f32 * 1e-3;
            (PhysicalPosition::new(signed(p.x), signed(p.y)), age)
        })
        .collect()
}

struct WindowEnumeration<'a> {
    area: &'a WorkArea,
    items: Vec<WindowRect>,
}

fn class_is(name: &[u16], expected: &str) -> bool {
    name.iter()
        .copied()
        .take_while(|c| *c != 0)
        .eq(expected.encode_utf16())
}

fn frame_bounds(window: Hwnd) -> Option<Rect> {
    let mut rect = Rect::default();
    // Extended frame bounds omit DWM's invisible resize border. When DWM
    // declines the query, a normal window rectangle remains good enough.
    let result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut Rect).cast(),
            size_of::<Rect>() as u32,
        )
    };
    if result < 0 && unsafe { GetWindowRect(window, &mut rect) } == 0 {
        return None;
    }
    (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

fn is_cloaked(window: Hwnd) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        ) >= 0
            && cloaked != 0
    }
}

unsafe extern "system" fn enumerate_window(window: Hwnd, data: isize) -> i32 {
    // SAFETY: windows supplies a pointer to stack-owned enumeration state and
    // EnumWindows invokes this callback before it returns.
    let state = unsafe { &mut *(data as *mut WindowEnumeration<'_>) };
    if unsafe { IsWindowVisible(window) } == 0
        || unsafe { IsIconic(window) } != 0
        || is_cloaked(window)
    {
        return 1;
    }

    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    if process == unsafe { GetCurrentProcessId() } {
        return 1;
    }

    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as usize;
    let extended = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as usize;
    let mut class = [0; 64];
    unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    if style & WS_CHILD != 0
        || extended & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) != 0
        || [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ]
        .iter()
        .any(|name| class_is(&class, name))
    {
        return 1;
    }

    // A straddling window can support her on either screen. Keep the
    // complete frame, including its original left edge, on both.
    let Some(rect) = frame_bounds(window) else {
        return 1;
    };

    // A maximized window usually ends at the work area. A real fullscreen
    // window covers the monitor, and IsZoomed keeps ordinary maximized apps
    // from being mistaken for fullscreen when the taskbar autohides.
    let origin = state.area.screen_origin;
    let size = state.area.screen_size;
    let fullscreen = unsafe { IsZoomed(window) } == 0
        && rect.left <= origin.x
        && rect.top <= origin.y
        && rect.right >= origin.x + size.width as i32
        && rect.bottom >= origin.y + size.height as i32;
    // Frameless apps commonly use WS_POPUP. Keep them landable and reject the
    // stock dialog class, whose transient top edge is only an occluder.
    let platform = fullscreen || !class_is(&class, "#32770");
    state.items.push(WindowRect {
        id: window as usize as u64,
        left: (rect.left - state.area.origin.x) as f32,
        top: (rect.top - state.area.origin.y) as f32,
        right: (rect.right - state.area.origin.x) as f32,
        bottom: (rect.bottom - state.area.origin.y) as f32,
        fullscreen,
        platform,
    });
    1
}

/// Enumerate visible top-level windows in front-to-back order.
/// Coordinates are physical pixels in the transparent overlay's space.
pub(super) fn windows(_: &State, area: &WorkArea) -> Option<Vec<WindowRect>> {
    let mut state = WindowEnumeration {
        area,
        items: vec![],
    };
    (unsafe {
        EnumWindows(
            Some(enumerate_window),
            (&mut state as *mut WindowEnumeration<'_>) as isize,
        )
    } != 0)
        .then_some(state.items)
}

/// Whether the primary button is down, whichever window it went down in.
pub(super) fn button(_: &State) -> bool {
    // The key state is physical, so follow a left-handed mouse setting.
    let key = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    (unsafe { GetAsyncKeyState(key) }) < 0
}

pub(super) fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    // DirectComposition is used by wgpu's DX12 visual swapchain. This keeps
    // alpha compositing available in a transparent, borderless window.
    attributes
        .with_no_redirection_bitmap(true)
        .with_skip_taskbar(true)
}

/// Give every window of this process her face, through their shared class.
///
/// The taskbar asks a window for its icon once, as it appears. One that is
/// still busy starting can't answer, and keeps a blank icon for good. The
/// taskbar reads the class by itself, but winit leaves no icon there.
pub fn brand(window: &Window) {
    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return;
    };
    // The class keeps the icon as long as the process lives.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let icon = LoadImageW(
            module,
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            64,
            64,
            0,
        );
        if !icon.is_null() {
            SetClassLongPtrW(handle.hwnd.get() as Hwnd, GCLP_HICON, icon as isize);
        }
    }
}

/// Let every other program go first, where the processor does all the drawing.
pub fn give_way() {
    unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) };
}

pub(super) fn instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..Default::default()
    };
    descriptor.backend_options.dx12.presentation_system =
        wgpu::wgt::Dx12SwapchainKind::DxgiFromVisual;
    wgpu::Instance::new(&descriptor)
}
