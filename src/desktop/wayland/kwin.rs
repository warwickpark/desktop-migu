//! KDE Plasma support. KWin has no socket to ask about windows, but it runs
//! scripts. A small one, loaded only while Migu is open, pushes the pointer
//! and the window frames here over D-Bus whenever they change.
use super::compositor::{LogicalRect, Output, Snapshot, Window, number, string};
use anyhow::{Context, Result, ensure};
use glam::Vec2;
use serde_json::Value;
use std::{
    cell::RefCell,
    env, fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    process,
    rc::{Rc, Weak},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use zbus::{blocking::Connection, fdo::RequestNameFlags, message::Header, names::BusName};

const SCRIPT: &str = include_str!("kwin.js");
const PLUGIN: &str = "net.mercen.migu";
const PATH: &str = "/net/mercen/Migu/KWin";
const KWIN: &str = "org.kde.KWin";
const SCRIPTING: &str = "org.kde.kwin.Scripting";
/// How long KWin may take to run the script and answer for the first time.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Desk {
    cursor: Option<Vec2>,
    windows: Option<Value>,
    window_revision: u64,
}

impl Desk {
    fn update_windows(&mut self, windows: Value) {
        self.windows = Some(windows);
        self.window_revision = self.window_revision.wrapping_add(1);
    }

    /// Return a parsed snapshot only after KWin sent a newer window list.
    fn snapshot_since(&self, output: &str, seen: Option<u64>) -> Option<(u64, Snapshot)> {
        if seen == Some(self.window_revision) {
            return None;
        }
        let mut snapshot = parse_snapshot(self.windows.as_ref()?, output)?;
        snapshot.cursor = self.cursor;
        Some((self.window_revision, snapshot))
    }
}

#[derive(Default)]
struct Shared {
    desk: Mutex<Desk>,
    ready: Condvar,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The object KWin's script calls.
struct Receiver {
    shared: Arc<Shared>,
    kwin: String,
}

impl Receiver {
    fn trusts(&self, header: &Header<'_>) -> bool {
        header.sender().is_some_and(|s| s.as_str() == self.kwin)
    }
}

#[zbus::interface(name = "net.mercen.Migu.KWin")]
impl Receiver {
    fn cursor(&self, text: &str, #[zbus(header)] header: Header<'_>) {
        if self.trusts(&header)
            && let Some(cursor) = parse_cursor(text)
        {
            self.shared.desk().cursor = Some(cursor);
        }
    }

    fn windows(&self, text: &str, #[zbus(header)] header: Header<'_>) {
        if self.trusts(&header)
            && let Ok(value) = serde_json::from_str(text)
        {
            self.shared.desk().update_windows(value);
            self.shared.ready.notify_all();
        }
    }
}

pub struct Kwin {
    bus: Connection,
    shared: Arc<Shared>,
    plugin: String,
}

impl Kwin {
    // One script per process. Dropping any one overlay must not unload the
    // script while another is still using its cursor and window snapshots.
    pub fn shared() -> Option<Rc<Self>> {
        thread_local! {
            static ACTIVE: RefCell<Weak<Kwin>> = const { RefCell::new(Weak::new()) };
        }
        ACTIVE.with(|active| {
            if let Some(kwin) = active.borrow().upgrade() {
                return Some(kwin);
            }
            let kwin = Rc::new(Self::connect()?);
            *active.borrow_mut() = Rc::downgrade(&kwin);
            Some(kwin)
        })
    }

    /// `None` when this is not a KWin session.
    fn connect() -> Option<Self> {
        let bus = Connection::session().ok()?;
        let kwin = zbus::blocking::fdo::DBusProxy::new(&bus)
            .ok()?
            .get_name_owner(BusName::try_from(KWIN).ok()?)
            .ok()?;
        match Self::start(bus, kwin.as_str()) {
            Ok(kwin) => Some(kwin),
            Err(error) => {
                eprintln!("KWin does not share its windows: {error:#}");
                None
            }
        }
    }

    fn start(bus: Connection, owner: &str) -> Result<Self> {
        let shared = Arc::<Shared>::default();
        let receiver = Receiver {
            shared: Arc::clone(&shared),
            kwin: owner.to_owned(),
        };
        bus.object_server().at(PATH, receiver)?;
        let service = bus.unique_name().context("no D-Bus name")?.to_string();
        // The first Migu keeps the plain name, so it also replaces a script
        // left behind by a crash. Another one running beside it gets its own.
        let first = bus
            .request_name_with_flags(PLUGIN, RequestNameFlags::DoNotQueue.into())
            .is_ok();
        let pid = process::id();
        let kwin = Self {
            bus,
            shared,
            plugin: if first {
                PLUGIN.to_owned()
            } else {
                format!("{PLUGIN}.{pid}")
            },
        };
        kwin.unload();
        let file = ScriptFile::new(
            &SCRIPT
                .replace("@SERVICE@", &service)
                .replace("@PID@", &pid.to_string()),
        )?;
        let path = file.0.to_str().context("the script path is not UTF-8")?;
        let id: i32 = kwin
            .bus
            .call_method(
                Some(KWIN),
                "/Scripting",
                Some(SCRIPTING),
                "loadScript",
                &(path, kwin.plugin.as_str()),
            )
            .context("load the KWin script")?
            .body()
            .deserialize()?;
        ensure!(id >= 0, "KWin refused the script");
        kwin.bus
            .call_method(
                Some(KWIN),
                format!("/Scripting/Script{id}").as_str(),
                Some("org.kde.kwin.Script"),
                "run",
                &(),
            )
            .context("run the KWin script")?;
        let (desk, _) = kwin
            .shared
            .ready
            .wait_timeout_while(kwin.shared.desk(), PATIENCE, |desk| desk.windows.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        ensure!(desk.windows.is_some(), "the KWin script did not answer");
        drop(desk);
        Ok(kwin)
    }

    fn unload(&self) {
        let _ = self.bus.call_method(
            Some(KWIN),
            "/Scripting",
            Some(SCRIPTING),
            "unloadScript",
            &(self.plugin.as_str(),),
        );
    }

    pub fn focused_output(&self) -> Option<Output> {
        parse_output(self.shared.desk().windows.as_ref()?, None)
    }

    pub fn cursor(&self) -> Option<Vec2> {
        self.shared.desk().cursor
    }

    pub fn snapshot_since(&self, output: &str, seen: Option<u64>) -> Option<(u64, Snapshot)> {
        let desk = self.shared.desk();
        desk.snapshot_since(output, seen)
    }
}

impl Drop for Kwin {
    fn drop(&mut self) {
        self.unload();
    }
}

/// KWin only loads scripts from a file, and only needs it while loading.
struct ScriptFile(PathBuf);

impl ScriptFile {
    fn new(text: &str) -> Result<Self> {
        let folder = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .context("XDG_RUNTIME_DIR is not set")?;
        let path = folder.join(format!("{PLUGIN}.{}.js", process::id()));
        let _ = fs::remove_file(&path);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .context("write the KWin script")?;
        let script = Self(path);
        file.write_all(text.as_bytes())?;
        Ok(script)
    }
}

impl Drop for ScriptFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn parse_cursor(text: &str) -> Option<Vec2> {
    let (x, y) = text.split_once(' ')?;
    let cursor = Vec2::new(x.parse().ok()?, y.parse().ok()?);
    cursor.is_finite().then_some(cursor)
}

fn parse_rect(value: &Value, key: &str) -> Option<LogicalRect> {
    let [x, y, width, height] = value.get(key)?.as_array()?.as_slice() else {
        return None;
    };
    let rect = LogicalRect::new(
        x.as_f64()? as f32,
        y.as_f64()? as f32,
        width.as_f64()? as f32,
        height.as_f64()? as f32,
    );
    (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
}

/// The named output, or the active one. Its origin and size are those of the
/// area left free by the panels, because the overlay fills exactly that.
fn parse_output(value: &Value, name: Option<&str>) -> Option<Output> {
    let outputs = value.get("outputs")?.as_array()?;
    let output = match name {
        Some(name) => outputs.iter().find(|o| string(o, "name") == Some(name))?,
        None => outputs
            .iter()
            .find(|o| o.get("active").and_then(Value::as_bool) == Some(true))
            .or_else(|| outputs.first())?,
    };
    let area = parse_rect(output, "area")?;
    Some(Output {
        name: string(output, "name")?.to_owned(),
        origin: Vec2::new(area.left, area.top),
        width: area.right - area.left,
        height: area.bottom - area.top,
        scale: number(output, "scale").filter(|s| *s > 0.).unwrap_or(1.),
    })
}

/// KWin names windows by UUID. Half of its random bits tell them apart.
fn parse_id(text: &str) -> Option<u64> {
    let digits: String = text
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(16)
        .collect();
    u64::from_str_radix(&digits, 16).ok()
}

fn parse_snapshot(value: &Value, output_name: &str) -> Option<Snapshot> {
    let mut output = parse_output(value, Some(output_name))?;
    let screen = output.rect();
    let mut windows = Vec::new();
    let mut own = None;
    for window in value.get("windows")?.as_array()? {
        let Some(rect) = parse_rect(window, "rect") else {
            continue;
        };
        if !screen.overlaps(rect) {
            continue;
        }
        match string(window, "kind") {
            // Where the overlay really is beats where it should be.
            Some("overlay") => {
                output.origin = Vec2::new(rect.left, rect.top);
                continue;
            }
            Some("tutorial") => {
                own = Some(rect);
                continue;
            }
            _ => {}
        }
        let Some(id) = string(window, "id").and_then(parse_id) else {
            continue;
        };
        windows.push(Window {
            id,
            rect,
            fullscreen: window.get("fullscreen").and_then(Value::as_bool) == Some(true),
            platform: string(window, "kind") == Some("window"),
        });
    }
    Some(Snapshot {
        output: Some(output),
        windows,
        own,
        cursor: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{desktop::wayland::compositor::physical_windows, ledges};
    use serde_json::json;

    fn desk() -> Value {
        json!({
            "outputs": [
                { "name": "DP-1", "active": false, "scale": 1, "area": [1366, 0, 1920, 1080] },
                { "name": "eDP-1", "active": true, "scale": 1.5, "area": [0, 30, 1366, 694] },
            ],
            "windows": [
                { "id": "{00000000-0000-0001-0000-000000000000}", "kind": "overlay",
                  "rect": [0, 30, 1366, 694], "fullscreen": false },
                { "id": "{00000000-0000-0002-0000-000000000000}", "kind": "cover",
                  "rect": [10, 40, 100, 100], "fullscreen": false },
                { "id": "{00000000-0000-0003-0000-000000000000}", "kind": "tutorial",
                  "rect": [200, 100, 520, 560], "fullscreen": false },
                { "id": "{00000000-0000-0004-0000-000000000000}", "kind": "window",
                  "rect": [300.5, 330, 400, 300], "fullscreen": false },
                { "id": "{00000000-0000-0005-0000-000000000000}", "kind": "window",
                  "rect": [1500, 200, 800, 600], "fullscreen": false },
                { "id": "{00000000-0000-0006-0000-000000000000}", "kind": "window",
                  "rect": [0, 0, 0, 0], "fullscreen": false },
            ],
        })
    }

    #[test]
    fn kwin_starts_on_the_active_output_above_the_panel() {
        let output = parse_output(&desk(), None).unwrap();
        assert_eq!(output.name, "eDP-1");
        assert_eq!(output.origin, Vec2::new(0., 30.));
        assert_eq!((output.width, output.height), (1366., 694.));
        assert_eq!(output.scale, 1.5);
    }

    #[test]
    fn kwin_windows_keep_their_order_and_leave_migu_out() {
        let snapshot = parse_snapshot(&desk(), "eDP-1").unwrap();
        let ids: Vec<_> = snapshot.windows.iter().map(|w| w.id).collect();
        assert_eq!(ids, [2, 4]);
        assert!(!snapshot.windows[0].platform && snapshot.windows[1].platform);
        assert_eq!(snapshot.own.unwrap().left, 200.);
        assert!(parse_snapshot(&desk(), "HDMI-A-1").is_none());
    }

    #[test]
    fn kwin_reuses_a_window_list_until_the_script_reports_a_change() {
        let mut state = Desk::default();
        state.update_windows(desk());
        let (revision, snapshot) = state.snapshot_since("eDP-1", None).unwrap();
        assert_eq!(snapshot.windows[1].rect.left, 300.5);
        state.cursor = Some(Vec2::new(12., 40.));
        assert!(state.snapshot_since("eDP-1", Some(revision)).is_none());

        let mut moved = desk();
        moved["windows"][3]["rect"][0] = json!(360);
        state.update_windows(moved);
        let (next, snapshot) = state.snapshot_since("eDP-1", Some(revision)).unwrap();
        assert_eq!(snapshot.windows[1].rect.left, 360.);
        assert_eq!(snapshot.cursor, state.cursor);
        assert!(state.snapshot_since("eDP-1", Some(next)).is_none());
    }

    #[test]
    fn kwin_windows_reach_overlay_pixels_below_a_top_panel() {
        let snapshot = parse_snapshot(&desk(), "eDP-1").unwrap();
        let origin = snapshot.output.as_ref().unwrap().origin;
        let windows = physical_windows(&snapshot, origin, 1.5);
        assert_eq!((windows[1].left, windows[1].top), (450.75, 450.));
    }

    #[test]
    fn kwin_fullscreen_covers_the_panel_and_hides_her() {
        let mut desk = desk();
        desk["windows"][3]["rect"] = json!([0, 0, 1366, 768]);
        desk["windows"][3]["fullscreen"] = json!(true);
        let snapshot = parse_snapshot(&desk, "eDP-1").unwrap();
        let origin = snapshot.output.as_ref().unwrap().origin;
        let windows = physical_windows(&snapshot, origin, 1.5);
        assert!(ledges::fullscreen(&windows, [2049, 1041]));
    }

    #[test]
    fn kwin_cursor_rejects_damaged_text() {
        assert_eq!(parse_cursor("12 -7.5"), Some(Vec2::new(12., -7.5)));
        for text in ["", "12", "a b", "NaN 1", "inf 0"] {
            assert_eq!(parse_cursor(text), None);
        }
    }

    #[test]
    fn kwin_ids_come_from_the_uuid() {
        assert_eq!(
            parse_id("{fedcba98-7654-3210-1111-222222222222}"),
            Some(0xfedc_ba98_7654_3210)
        );
        assert_eq!(parse_id("{}"), None);
    }
}
