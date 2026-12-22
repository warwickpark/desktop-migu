//! Compositor IPC used for information Wayland does not expose to clients:
//! the visible application windows, the pointer position, and the focused
//! output. Hyprland and niri both publish these over their own sockets, and
//! KWin through a script.
use super::{kwin::Kwin, sampler::Sampler};
use crate::ledges::WindowRect;
use glam::Vec2;
use serde_json::Value;
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    process,
    rc::Rc,
    time::Duration,
};

/// A rectangle in the compositor's logical desktop coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogicalRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl LogicalRect {
    pub(super) fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    pub(super) fn overlaps(self, other: Self) -> bool {
        other.left < self.right
            && other.right > self.left
            && other.top < self.bottom
            && other.bottom > self.top
    }

    fn contains(self, other: Self, tolerance: f32) -> bool {
        other.left <= self.left + tolerance
            && other.top <= self.top + tolerance
            && other.right >= self.right - tolerance
            && other.bottom >= self.bottom - tolerance
    }
}

/// Geometry of one output in logical desktop coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub name: String,
    pub origin: Vec2,
    pub width: f32,
    pub height: f32,
    pub scale: f64,
}

impl Output {
    pub(super) fn rect(&self) -> LogicalRect {
        LogicalRect::new(self.origin.x, self.origin.y, self.width, self.height)
    }
}

/// A visible desktop window in the focused output's logical coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub id: u64,
    pub rect: LogicalRect,
    pub fullscreen: bool,
    pub platform: bool,
}

/// One compositor answer. Missing data is simply absent.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub output: Option<Output>,
    pub windows: Vec<Window>,
    /// This process's own top-level window (the tutorial), when open.
    pub own: Option<LogicalRect>,
    pub cursor: Option<Vec2>,
}

pub enum Compositor {
    Socket {
        output: Output,
        windows: Sampler<Snapshot>,
        cursor: Option<Sampler<Vec2>>,
    },
    Kwin(Rc<Kwin>),
    Other,
}

impl Compositor {
    pub fn detect() -> Self {
        // Pick the target output once at startup. After that, a stalled window
        // query must not delay either the next frame or a pointer update.
        if let Some((hyprland, output)) = Hyprland::connect() {
            let name = output.name.clone();
            let pointer = hyprland.clone();
            if let Ok(windows) = Sampler::new(move || hyprland.snapshot(&name)) {
                return Self::Socket {
                    output,
                    windows,
                    cursor: Sampler::new(move || pointer.cursor()).ok(),
                };
            }
        }
        if let Some(niri) = Niri::connect()
            && let Some(output) = niri.focused_output()
        {
            let name = output.name.clone();
            if let Ok(windows) = Sampler::new(move || niri.snapshot(&name)) {
                return Self::Socket {
                    output,
                    windows,
                    cursor: None,
                };
            }
        }
        if let Some(kwin) = Kwin::shared() {
            return Self::Kwin(kwin);
        }
        Self::Other
    }

    pub fn supports_surfaces(&self) -> bool {
        !matches!(self, Self::Other)
    }

    pub fn supplies_cursor(&self) -> bool {
        matches!(
            self,
            Self::Socket {
                cursor: Some(_),
                ..
            } | Self::Kwin(_)
        )
    }

    /// KWin reports the work area and the generic layer uses only local
    /// coordinates. Hyprland and niri need the full output for their IPC coordinates.
    pub fn respects_panels(&self) -> bool {
        matches!(self, Self::Kwin(_) | Self::Other)
    }

    /// The output that should host the pet when the session starts.
    pub fn focused_output(&self) -> Option<Output> {
        match self {
            Self::Socket { output, .. } => Some(output.clone()),
            Self::Kwin(kwin) => kwin.focused_output(),
            Self::Other => None,
        }
    }

    /// Visible windows and this process's own window on `output`.
    /// Return a snapshot and its KWin generation. Other compositors use
    /// pull-based samplers, so they do not have a generation to compare.
    pub fn snapshot(&self, output: &str, seen: Option<u64>) -> Option<(Option<u64>, Snapshot)> {
        match self {
            Self::Socket { windows, .. } => windows.poll().map(|snapshot| (None, snapshot)),
            Self::Kwin(kwin) => kwin
                .snapshot_since(output, seen)
                .map(|(revision, snapshot)| (Some(revision), snapshot)),
            Self::Other => None,
        }
    }

    /// Global logical pointer position when the compositor reports it.
    pub fn cursor(&self) -> Option<Vec2> {
        match self {
            Self::Socket { cursor, .. } => cursor.as_ref()?.poll(),
            Self::Kwin(kwin) => kwin.cursor(),
            Self::Other => None,
        }
    }
}

fn connect(path: &PathBuf) -> Option<UnixStream> {
    let stream = UnixStream::connect(path).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(350)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_millis(350)))
        .ok()?;
    Some(stream)
}

pub(super) fn number(value: &Value, key: &str) -> Option<f64> {
    value.get(key)?.as_f64()
}

fn integer(value: &Value, key: &str) -> Option<i64> {
    value.get(key)?.as_i64()
}

fn boolean(value: &Value, key: &str) -> Option<bool> {
    value.get(key)?.as_bool()
}

pub(super) fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn pair(value: &Value, key: &str) -> Option<(f64, f64)> {
    let [x, y] = value.get(key)?.as_array()?.as_slice() else {
        return None;
    };
    Some((x.as_f64()?, y.as_f64()?))
}

fn hex_id(value: &Value) -> Option<u64> {
    for key in ["stableId", "address"] {
        let Some(text) = string(value, key) else {
            continue;
        };
        if let Ok(id) = u64::from_str_radix(text.trim_start_matches("0x"), 16) {
            return Some(id);
        }
    }
    None
}

#[derive(Clone)]
struct Hyprland {
    socket: PathBuf,
}

impl Hyprland {
    fn connect() -> Option<(Self, Output)> {
        let signature = env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
        let mut candidates = Vec::new();
        if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") {
            let runtime = PathBuf::from(runtime);
            candidates.push(runtime.join("hypr").join(&signature).join(".socket.sock"));
        } else {
            // SAFETY: getuid has no preconditions.
            let uid = unsafe { libc::getuid() };
            candidates.push(
                PathBuf::from(format!("/run/user/{uid}/hypr"))
                    .join(&signature)
                    .join(".socket.sock"),
            );
        }
        candidates.push(
            PathBuf::from("/tmp/hypr")
                .join(&signature)
                .join(".socket.sock"),
        );
        // Some wrappers place the full directory in the signature instead.
        let signature_path = PathBuf::from(&signature);
        if signature_path.is_absolute() {
            candidates.insert(0, signature_path.join(".socket.sock"));
        }
        for socket in candidates {
            let candidate = Self { socket };
            if let Some(monitors) = candidate.request("monitors")
                && let Some(output) = monitors.as_array().and_then(|m| parse_hyprland_output(m))
            {
                return Some((candidate, output));
            }
        }
        None
    }

    fn request(&self, command: &str) -> Option<Value> {
        let mut stream = connect(&self.socket)?;
        stream.write_all(format!("j/{command}").as_bytes()).ok()?;
        // Hyprland processes a request when the write side closes.
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut body = String::new();
        stream.read_to_string(&mut body).ok()?;
        serde_json::from_str(&body).ok()
    }

    fn cursor(&self) -> Option<Vec2> {
        parse_hyprland_cursor(&self.request("cursorpos")?)
    }

    fn snapshot(&self, output_name: &str) -> Option<Snapshot> {
        let monitors = self.request("monitors")?;
        let clients = self.request("clients")?;
        parse_hyprland_snapshot(&monitors, &clients, output_name)
    }
}

fn parse_hyprland_output(monitors: &[Value]) -> Option<Output> {
    let monitor = monitors
        .iter()
        .find(|m| boolean(m, "focused") == Some(true))
        .or_else(|| monitors.first())?;
    let name = string(monitor, "name")?.to_string();
    let x = number(monitor, "x")? as f32;
    let y = number(monitor, "y")? as f32;
    let scale = number(monitor, "scale").filter(|s| *s > 0.).unwrap_or(1.);
    // Hyprland reports the physical size and the scale separately; its
    // layout coordinates are logical pixels.
    let width = number(monitor, "width")? as f32 / scale as f32;
    let height = number(monitor, "height")? as f32 / scale as f32;
    Some(Output {
        name,
        origin: Vec2::new(x, y),
        width,
        height,
        scale,
    })
}

fn parse_hyprland_cursor(value: &Value) -> Option<Vec2> {
    Some(Vec2::new(
        number(value, "x")? as f32,
        number(value, "y")? as f32,
    ))
}

fn parse_hyprland_snapshot(
    monitors: &Value,
    clients: &Value,
    output_name: &str,
) -> Option<Snapshot> {
    let monitors = monitors.as_array()?;
    let chosen = monitors
        .iter()
        .find(|m| string(m, "name") == Some(output_name))
        .or_else(|| {
            monitors
                .iter()
                .find(|m| boolean(m, "focused") == Some(true))
        })
        .or_else(|| monitors.first())?;
    let output = parse_hyprland_output(std::slice::from_ref(chosen))?;
    let monitor_id = integer(chosen, "id")?;
    let workspace_present = |workspace: &Value| {
        string(workspace, "name").is_some_and(|name| !name.is_empty())
            || string(workspace, "address").is_some_and(|address| !address.is_empty())
            || integer(workspace, "id").is_some_and(|id| id != 0)
    };
    let active = chosen
        .get("activeWorkspace")
        .filter(|w| workspace_present(w));
    let special = chosen
        .get("specialWorkspace")
        .filter(|w| workspace_present(w));
    let workspace_matches = |workspace: &Value, expected: &Value| {
        if let (Some(a), Some(b)) = (string(workspace, "address"), string(expected, "address"))
            && !a.is_empty()
            && !b.is_empty()
        {
            return a == b;
        }
        if let (Some(a), Some(b)) = (string(workspace, "name"), string(expected, "name"))
            && !a.is_empty()
            && !b.is_empty()
        {
            return a == b;
        }
        match (integer(workspace, "id"), integer(expected, "id")) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    };
    let on_visible_workspace = |workspace: Option<&Value>| -> bool {
        let Some(workspace) = workspace else {
            return false;
        };
        active.is_some_and(|active| workspace_matches(workspace, active))
            || special.is_some_and(|special| workspace_matches(workspace, special))
    };

    let own_pid = process::id() as i64;
    let mut own = None;
    let mut ranked = Vec::new();
    for (index, client) in clients.as_array()?.iter().enumerate() {
        if boolean(client, "mapped") == Some(false)
            || boolean(client, "hidden") == Some(true)
            || boolean(client, "suspended") == Some(true)
        {
            continue;
        }
        if integer(client, "monitor") != Some(monitor_id) {
            continue;
        }
        let Some((x, y)) = pair(client, "at") else {
            continue;
        };
        let Some((width, height)) = pair(client, "size") else {
            continue;
        };
        if width <= 0. || height <= 0. {
            continue;
        }
        let rect = LogicalRect::new(x as f32, y as f32, width as f32, height as f32);
        if integer(client, "pid") == Some(own_pid) {
            own = Some(rect);
            continue;
        }
        let pinned = boolean(client, "pinned") == Some(true);
        if !pinned && !on_visible_workspace(client.get("workspace")) {
            continue;
        }
        let fullscreen = match client.get("fullscreen") {
            Some(Value::Bool(value)) => *value,
            Some(value) => value.as_u64().unwrap_or(0) >= 2,
            None => false,
        } || client
            .get("fullscreenClient")
            .and_then(Value::as_u64)
            .is_some_and(|mode| mode >= 2);
        let floating = boolean(client, "floating") == Some(true);
        let id = hex_id(client).unwrap_or(index as u64 + 1);
        let order = integer(client, "focusHistoryID").unwrap_or(i64::MAX);
        ranked.push((
            !fullscreen,
            !(floating || pinned),
            order,
            index,
            Window {
                id,
                rect,
                fullscreen,
                platform: true,
            },
        ));
    }
    ranked.sort_by_key(|entry| (entry.0, entry.1, entry.2, entry.3));
    let windows = ranked.into_iter().map(|entry| entry.4).collect();
    Some(Snapshot {
        output: Some(output),
        windows,
        own,
        cursor: None,
    })
}

struct Niri {
    socket: PathBuf,
}

impl Niri {
    fn connect() -> Option<Self> {
        let socket = PathBuf::from(env::var_os("NIRI_SOCKET")?);
        let candidate = Self { socket };
        candidate.version()?;
        Some(candidate)
    }

    fn request_lines(&self, requests: &[&str]) -> Option<Vec<Value>> {
        let mut stream = connect(&self.socket)?;
        for request in requests {
            stream
                .write_all(serde_json::to_string(request).ok()?.as_bytes())
                .ok()?;
            stream.write_all(b"\n").ok()?;
        }
        stream.flush().ok()?;
        let mut reader = BufReader::new(stream);
        let mut replies = Vec::with_capacity(requests.len());
        for _ in requests {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            replies.push(serde_json::from_str(&line).ok()?);
        }
        Some(replies)
    }

    fn version(&self) -> Option<String> {
        let replies = self.request_lines(&["Version"])?;
        Self::ok(&replies[0], "Version")?
            .as_str()
            .map(str::to_owned)
    }

    /// niri wraps every response in `{"Ok": {"Variant": value}}`.
    fn ok(reply: &Value, variant: &str) -> Option<Value> {
        match reply.get("Ok")? {
            Value::String(name) if name == variant => Some(Value::Null),
            Value::Object(map) => map.get(variant).cloned(),
            _ => None,
        }
    }

    fn read_state(&self) -> Option<(Vec<Output>, Vec<Value>, Vec<Value>)> {
        let replies = self.request_lines(&["Outputs", "Workspaces", "Windows"])?;
        let outputs = parse_niri_outputs(&Self::ok(&replies[0], "Outputs")?)?;
        let workspaces = Self::ok(&replies[1], "Workspaces")?.as_array()?.clone();
        let windows = Self::ok(&replies[2], "Windows")?.as_array()?.clone();
        Some((outputs, workspaces, windows))
    }

    fn focused_output(&self) -> Option<Output> {
        let (outputs, workspaces, _) = self.read_state()?;
        parse_niri_output(&outputs, &workspaces)
    }

    fn snapshot(&self, output_name: &str) -> Option<Snapshot> {
        let (outputs, workspaces, windows) = self.read_state()?;
        parse_niri_snapshot(&outputs, &workspaces, &windows, output_name)
    }
}

fn parse_niri_outputs(value: &Value) -> Option<Vec<Output>> {
    let map = value.as_object()?;
    let mut outputs = Vec::new();
    for output in map.values() {
        let Some(name) = string(output, "name") else {
            continue;
        };
        let Some(logical) = output.get("logical").filter(|v| !v.is_null()) else {
            continue;
        };
        let (Some(x), Some(y), Some(width), Some(height)) = (
            number(logical, "x"),
            number(logical, "y"),
            number(logical, "width"),
            number(logical, "height"),
        ) else {
            continue;
        };
        let scale = number(logical, "scale").filter(|s| *s > 0.).unwrap_or(1.);
        outputs.push(Output {
            name: name.to_string(),
            origin: Vec2::new(x as f32, y as f32),
            width: width as f32,
            height: height as f32,
            scale,
        });
    }
    outputs.sort_by(|a, b| a.name.cmp(&b.name));
    Some(outputs)
}

fn parse_niri_output(outputs: &[Output], workspaces: &[Value]) -> Option<Output> {
    let workspace = workspaces
        .iter()
        .find(|w| boolean(w, "is_focused") == Some(true))
        .or_else(|| {
            workspaces
                .iter()
                .find(|w| boolean(w, "is_active") == Some(true))
        });
    let name = workspace.and_then(|w| string(w, "output"));
    name.and_then(|name| outputs.iter().find(|o| o.name == name).cloned())
        .or_else(|| outputs.first().cloned())
}

fn parse_niri_snapshot(
    outputs: &[Output],
    workspaces: &[Value],
    windows: &[Value],
    output_name: &str,
) -> Option<Snapshot> {
    let output = outputs
        .iter()
        .find(|o| o.name == output_name)
        .or_else(|| outputs.first())
        .cloned()?;
    let active: Vec<u64> = workspaces
        .iter()
        .filter(|w| {
            string(w, "output") == Some(output.name.as_str())
                && boolean(w, "is_active") == Some(true)
        })
        .filter_map(|w| integer(w, "id").map(|id| id as u64))
        .collect();
    let side = process::id() as i64;
    let mut own = None;
    let mut ranked = Vec::new();
    for (index, window) in windows.iter().enumerate() {
        let Some(layout) = window.get("layout") else {
            continue;
        };
        let workspace_id = integer(window, "workspace_id").map(|id| id as u64);
        let is_own = integer(window, "pid") == Some(side);
        if !is_own && !workspace_id.is_some_and(|id| active.contains(&id)) {
            continue;
        }
        let Some((tx, ty)) = pair(layout, "tile_pos_in_workspace_view") else {
            continue;
        };
        let Some((width, height)) = pair(layout, "tile_size") else {
            continue;
        };
        if width <= 0. || height <= 0. {
            continue;
        }
        let x = output.origin.x as f64 + tx;
        let y = output.origin.y as f64 + ty;
        if is_own {
            let (ox, oy) = pair(layout, "window_offset_in_tile").unwrap_or((0., 0.));
            let (ww, wh) = pair(layout, "window_size").unwrap_or((width, height));
            own = Some(LogicalRect::new(
                (x + ox) as f32,
                (y + oy) as f32,
                ww as f32,
                wh as f32,
            ));
            continue;
        }
        let rect = LogicalRect::new(x as f32, y as f32, width as f32, height as f32);
        let fullscreen = output.rect().contains(rect, 2.);
        let floating = boolean(window, "is_floating") == Some(true);
        let focused = boolean(window, "is_focused") == Some(true);
        let id = integer(window, "id")
            .map(|id| id as u64)
            .unwrap_or(index as u64 + 1);
        ranked.push((
            !fullscreen,
            !floating,
            !focused,
            id,
            Window {
                id,
                rect,
                fullscreen,
                platform: true,
            },
        ));
    }
    ranked.sort_by_key(|entry| (entry.0, entry.1, entry.2, entry.3));
    let windows = ranked.into_iter().map(|entry| entry.4).collect();
    Some(Snapshot {
        output: Some(output),
        windows,
        own,
        cursor: None,
    })
}

/// Convert compositor windows into the overlay's physical pixel space.
/// `origin` is the output's logical top-left corner in desktop coordinates.
pub fn physical_windows(snapshot: &Snapshot, origin: Vec2, dpi: f64) -> Vec<WindowRect> {
    snapshot
        .windows
        .iter()
        .map(|window| WindowRect {
            id: window.id,
            left: (window.rect.left - origin.x) * dpi as f32,
            top: (window.rect.top - origin.y) * dpi as f32,
            right: (window.rect.right - origin.x) * dpi as f32,
            bottom: (window.rect.bottom - origin.y) * dpi as f32,
            fullscreen: window.fullscreen,
            platform: window.platform,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_local_overlay_leaves_panels_uncovered() {
        let compositor = Compositor::Other;
        assert!(!compositor.supports_surfaces());
        assert!(!compositor.supplies_cursor());
        assert!(compositor.respects_panels());
    }

    #[test]
    fn hyprland_windows_keep_only_the_active_workspace_and_own_window() {
        let monitors = serde_json::json!([{
            "id": 1, "name": "DP-2", "x": 1920, "y": 0,
            "width": 5120, "height": 2880, "scale": 2.0, "focused": true,
            "activeWorkspace": { "id": 4, "name": "4" },
            "specialWorkspace": { "id": 0, "name": "" }
        }]);
        let clients = serde_json::json!([
            {
                "address": "0xa", "mapped": true, "hidden": false, "suspended": false,
                "at": [1920, 0], "size": [2560, 1440],
                "workspace": { "id": 4, "name": "4" }, "floating": false,
                "monitor": 1, "pid": 42, "pinned": false,
                "fullscreen": 0, "focusHistoryID": 3
            },
            {
                "address": "0xb", "mapped": true, "hidden": false,
                "at": [2000, 100], "size": [800, 600],
                "workspace": { "id": 4, "name": "4" }, "floating": true,
                "monitor": 1, "pid": 77, "pinned": false,
                "fullscreen": 0, "focusHistoryID": 0
            },
            {
                "address": "0xc", "mapped": true, "hidden": false,
                "at": [2000, 100], "size": [800, 600],
                "workspace": { "id": 9, "name": "9" }, "floating": false,
                "monitor": 1, "pid": 78, "pinned": false,
                "fullscreen": 0, "focusHistoryID": 1
            },
            {
                "address": "0xd", "mapped": true, "hidden": false,
                "at": [2100, 200], "size": [500, 400],
                "workspace": { "id": 4, "name": "4" }, "floating": false,
                "monitor": 1, "pid": process::id(), "pinned": false,
                "fullscreen": 0, "focusHistoryID": 1
            },
            {
                "address": "0xe", "mapped": true, "hidden": false,
                "at": [0, 0], "size": [800, 600],
                "workspace": { "id": 4, "name": "4" }, "floating": false,
                "monitor": 0, "pid": 88, "pinned": false,
                "fullscreen": 0, "focusHistoryID": 1
            }
        ]);
        let snapshot = parse_hyprland_snapshot(&monitors, &clients, "DP-2").unwrap();
        let output = snapshot.output.unwrap();
        assert_eq!(
            (output.origin, output.width, output.height, output.scale),
            (Vec2::new(1920., 0.), 2560., 1440., 2.)
        );
        assert_eq!(snapshot.windows.len(), 2);
        // Floating windows stay in front of tiled ones.
        assert_eq!(snapshot.windows[0].id, 0xb);
        assert_eq!(snapshot.windows[1].id, 0xa);
        assert_eq!(snapshot.own.unwrap().left, 2100.);
        assert_eq!(snapshot.cursor, None);
        assert_eq!(
            parse_hyprland_cursor(&serde_json::json!({"x": 2000, "y": 300})),
            Some(Vec2::new(2000., 300.))
        );

        let fullscreen = serde_json::json!([{
            "id": 1, "name": "DP-2", "x": 1920, "y": 0,
            "width": 2560, "height": 1440, "scale": 1.0, "focused": true,
            "activeWorkspace": { "id": 4, "name": "4" }
        }]);
        let clients = serde_json::json!([{
            "address": "0xf", "mapped": true, "at": [1920, 0],
            "size": [2560, 1440], "workspace": { "id": 4, "name": "4" },
            "monitor": 1, "pid": 9, "fullscreen": 2
        }]);
        let snapshot = parse_hyprland_snapshot(&fullscreen, &clients, "DP-2").unwrap();
        assert!(snapshot.windows[0].fullscreen);
    }

    #[test]
    fn niri_windows_use_output_origin_and_detect_fullscreen() {
        let outputs = parse_niri_outputs(&serde_json::json!({
            "DP-1": {
                "name": "DP-1",
                "logical": { "x": 100, "y": 50, "width": 1920, "height": 1080, "scale": 1.5 }
            },
            "HDMI-A-1": { "name": "HDMI-A-1", "logical": null }
        }))
        .unwrap();
        assert_eq!(outputs.len(), 1);
        assert_eq!(
            (
                outputs[0].origin,
                outputs[0].width,
                outputs[0].height,
                outputs[0].scale
            ),
            (Vec2::new(100., 50.), 1920., 1080., 1.5)
        );
        let workspaces = serde_json::json!([
            { "id": 7, "output": "DP-1", "is_active": true, "is_focused": true },
            { "id": 8, "output": "DP-1", "is_active": false, "is_focused": false }
        ]);
        let workspaces = workspaces.as_array().unwrap();
        let windows = serde_json::json!([
            {
                "id": 11, "pid": 99, "workspace_id": 7, "is_floating": false,
                "is_focused": true,
                "layout": {
                    "tile_size": [1920.0, 1080.0],
                    "window_size": [1918, 1078],
                    "tile_pos_in_workspace_view": [0.0, 0.0],
                    "window_offset_in_tile": [1.0, 1.0]
                }
            },
            {
                "id": 12, "pid": 100, "workspace_id": 8, "is_floating": false,
                "is_focused": false,
                "layout": {
                    "tile_size": [900.0, 1080.0],
                    "window_size": [898, 1078],
                    "tile_pos_in_workspace_view": [0.0, 0.0],
                    "window_offset_in_tile": [1.0, 1.0]
                }
            },
            {
                "id": 13, "pid": process::id(), "workspace_id": 7, "is_floating": false,
                "is_focused": false,
                "layout": {
                    "tile_size": [760.0, 704.0],
                    "window_size": [758, 702],
                    "tile_pos_in_workspace_view": [580.0, 188.0],
                    "window_offset_in_tile": [1.0, 1.0]
                }
            }
        ]);
        let snapshot =
            parse_niri_snapshot(&outputs, workspaces, windows.as_array().unwrap(), "DP-1").unwrap();
        assert_eq!(snapshot.windows.len(), 1);
        assert_eq!(snapshot.windows[0].id, 11);
        assert!(snapshot.windows[0].fullscreen);
        assert_eq!(snapshot.windows[0].rect.left, 100.);
        assert_eq!(snapshot.windows[0].rect.top, 50.);
        let own = snapshot.own.unwrap();
        assert_eq!(own.left, 100. + 580. + 1.);
        assert_eq!(own.top, 50. + 188. + 1.);
        assert_eq!((own.right - own.left, own.bottom - own.top), (758., 702.));
    }

    #[test]
    fn physical_conversion_matches_overlay_pixels_at_fractional_scale() {
        let snapshot = Snapshot {
            output: None,
            windows: vec![Window {
                id: 1,
                rect: LogicalRect::new(1100., 150., 500., 400.),
                fullscreen: false,
                platform: true,
            }],
            own: None,
            cursor: Some(Vec2::new(1200., 300.)),
        };
        let windows = physical_windows(&snapshot, Vec2::new(1000., 50.), 1.5);
        let window = windows[0];
        assert_eq!(window.left, 150.);
        assert_eq!(window.top, 150.);
        assert_eq!(window.right, 900.);
        assert_eq!(window.bottom, 750.);
    }
}
