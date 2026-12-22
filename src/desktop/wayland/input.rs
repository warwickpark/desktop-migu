//! Global pointer motion from evdev for compositors that do not report the
//! cursor position over IPC (niri). Reads mice, pointing sticks and
//! touchpads; keyboard event data is never read.
use glam::Vec2;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read},
    os::fd::AsRawFd,
    os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_REL: u16 = 0x02;
const EV_ABS: u16 = 0x03;
const REL_X: u16 = 0x00;
const REL_Y: u16 = 0x01;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const BTN_TOOL_FINGER: u16 = 0x145;
const BTN_TOUCH: u16 = 0x14a;
const SYN_REPORT: u16 = 0x00;
const INPUT_PROP_POINTER: u32 = 0;
const INPUT_PROP_DIRECT: u32 = 1;
const EVENT_SIZE: usize = std::mem::size_of::<libc::timeval>() + 8;
const INPUT_DIR: &str = "/dev/input";
const RULE_PATH: &str = "/etc/udev/rules.d/70-migu-mouse.rules";
const RESCAN: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Relative,
    Touchpad,
}

#[derive(Default)]
struct Slot {
    active: bool,
    x: Option<f32>,
    y: Option<f32>,
}

#[derive(Default)]
struct Touchpad {
    slot: u16,
    slots: BTreeMap<u16, Slot>,
    single_x: Option<f32>,
    single_y: Option<f32>,
    single_active: bool,
    last_primary: Option<(u32, f32, f32)>,
}

impl Touchpad {
    fn process(&mut self, kind: u16, code: u16, value: i32) {
        match kind {
            EV_ABS => match code {
                ABS_MT_SLOT => self.slot = value.max(0) as u16,
                ABS_MT_TRACKING_ID => {
                    self.last_primary = None;
                    if value < 0 {
                        self.slots.remove(&self.slot);
                    } else {
                        self.slots.insert(self.slot, Slot::default());
                    }
                }
                ABS_MT_POSITION_X => {
                    let slot = self.slots.entry(self.slot).or_default();
                    slot.active = true;
                    slot.x = Some(value as f32);
                }
                ABS_MT_POSITION_Y => {
                    let slot = self.slots.entry(self.slot).or_default();
                    slot.active = true;
                    slot.y = Some(value as f32);
                }
                ABS_X => {
                    self.single_x = Some(value as f32);
                    self.single_active = true;
                }
                ABS_Y => {
                    self.single_y = Some(value as f32);
                    self.single_active = true;
                }
                _ => {}
            },
            EV_KEY if code == BTN_TOUCH && value == 0 => {
                self.slots.clear();
                self.single_x = None;
                self.single_y = None;
                self.single_active = false;
                self.last_primary = None;
            }
            _ => {}
        }
    }

    fn delta(&mut self) -> Vec2 {
        let primary = self
            .slots
            .iter()
            .filter(|(_, slot)| slot.active)
            .find_map(|(&id, slot)| Some((u32::from(id), slot.x?, slot.y?)));
        let current = primary.or_else(|| {
            if self.single_active {
                Some((u32::MAX, self.single_x?, self.single_y?))
            } else {
                None
            }
        });
        let Some((id, x, y)) = current else {
            self.last_primary = None;
            return Vec2::ZERO;
        };
        let delta = match self.last_primary {
            Some((last_id, last_x, last_y)) if last_id == id => Vec2::new(x - last_x, y - last_y),
            _ => Vec2::ZERO,
        };
        self.last_primary = Some((id, x, y));
        delta
    }
}

struct Device {
    file: File,
    identity: DeviceIdentity,
    pending: Vec<u8>,
    kind: Kind,
    touchpad: Touchpad,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DeviceIdentity {
    dev: u64,
    ino: u64,
    rdev: u64,
}

pub struct PointerInput {
    devices: BTreeMap<PathBuf, Device>,
    next_scan: Instant,
    blocked: bool,
}

impl PointerInput {
    pub fn new() -> Self {
        let now = Instant::now();
        let mut input = Self {
            devices: BTreeMap::new(),
            next_scan: now,
            blocked: false,
        };
        input.scan();
        input.next_scan = now + RESCAN;
        input.trace_state();
        input
    }

    pub fn active(&self) -> bool {
        !self.devices.is_empty()
    }

    /// True when at least one input event device exists but none could be read.
    pub fn blocked(&self) -> bool {
        self.blocked
    }

    fn trace_state(&self) {
        if !tracing() {
            return;
        }
        let names = self
            .devices
            .keys()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!(
            "[migu] pointer input: {} device(s) [{names}], blocked={}",
            self.devices.len(),
            self.blocked
        );
    }

    fn scan(&mut self) {
        self.refresh(event_paths(), |path| {
            let file = open_event(path)?;
            let Some(identity) = device_identity(&file) else {
                return Ok(None);
            };
            Ok(classify(&file).map(|kind| Device {
                file,
                identity,
                pending: Vec::new(),
                kind,
                touchpad: Touchpad::default(),
            }))
        });
        self.drop_companion_mouse();
    }

    fn refresh(
        &mut self,
        paths: Vec<PathBuf>,
        open: impl Fn(&Path) -> std::io::Result<Option<Device>>,
    ) {
        let mut denied = false;
        let mut devices = BTreeMap::new();
        // Re-open every node, including known ones. Revoking a uaccess ACL
        // does not invalidate a descriptor that was opened earlier.
        for path in paths {
            match open(&path) {
                Ok(Some(fresh)) => {
                    let keep = self
                        .devices
                        .remove(&path)
                        .filter(|d| d.kind == fresh.kind && d.identity == fresh.identity);
                    devices.insert(path, keep.unwrap_or(fresh));
                }
                Err(error) if error.kind() == ErrorKind::PermissionDenied => denied = true,
                _ => {}
            }
        }
        self.devices = devices;
        self.blocked = self.devices.is_empty() && denied;
    }

    // Names are often generic. Only deduplicate nodes with a shared physical
    // identity, and only if one of those nodes really is a touchpad.
    fn drop_companion_mouse(&mut self) {
        let pads: Vec<_> = self
            .devices
            .iter()
            .filter(|(_, d)| d.kind == Kind::Touchpad)
            .filter_map(|(path, _)| physical_id(path))
            .collect();
        if !pads.is_empty() {
            self.devices.retain(|path, d| {
                d.kind != Kind::Relative || physical_id(path).is_none_or(|id| !pads.contains(&id))
            });
        }
    }

    /// Returns accumulated pointer motion in device units since the last call.
    pub fn poll(&mut self, now: Instant) -> Vec2 {
        if now >= self.next_scan {
            self.scan();
            self.next_scan = now + RESCAN;
        }
        let mut delta = Vec2::ZERO;
        let mut remove = Vec::new();
        for (path, device) in &mut self.devices {
            let mut chunk = [0u8; 256];
            let mut closed = false;
            for _ in 0..32 {
                match device.file.read(&mut chunk) {
                    Ok(0) => {
                        closed = true;
                        break;
                    }
                    Ok(count) => device.pending.extend_from_slice(&chunk[..count]),
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::WouldBlock | ErrorKind::Interrupted
                        ) =>
                    {
                        break;
                    }
                    Err(_) => {
                        closed = true;
                        break;
                    }
                }
            }
            let motion = parse_events(&mut device.pending, device.kind, &mut device.touchpad);
            // Duplicate touchpad companions were removed during scanning.
            // Remaining devices describe independent physical motion and
            // therefore need to be accumulated just like the desktop cursor.
            delta += motion;
            if closed {
                remove.push(path.clone());
            }
        }
        for path in remove {
            self.devices.remove(&path);
        }
        delta
    }
}

fn event_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(entries) = fs::read_dir(INPUT_DIR) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("event") {
                paths.push(entry.path());
            }
        }
    }
    paths.sort();
    paths
}

fn open_event(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOFOLLOW)
        .open(path)
}

fn physical_id(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?;
    let dir = Path::new("/sys/class/input").join(name).join("device");
    let read = |file: &str| {
        fs::read_to_string(dir.join(file))
            .map(|value| value.trim().to_string())
            .unwrap_or_default()
    };
    let phys = read("phys");
    let uniq = read("uniq");
    (!phys.is_empty() || !uniq.is_empty()).then_some((phys, uniq))
}

fn classify(file: &File) -> Option<Kind> {
    // Only kernel evdev character devices may be read. This is intentionally
    // fail-closed: a FIFO, regular file, or a replaced event-node path never
    // becomes a source of input data.
    if !file.metadata().ok()?.file_type().is_char_device() {
        return None;
    }
    let mut types = [0u8; 8];
    if !query(file, eviocgbit(0, types.len()), &mut types) {
        return None;
    }
    let mut keys = [0u8; 48];
    if bit(&types, EV_KEY as u32)
        && (!query(file, eviocgbit(EV_KEY, keys.len()), &mut keys) || has_keyboard_keys(&keys))
    {
        return None;
    }
    if bit(&types, EV_REL as u32) {
        let mut rel = [0u8; 8];
        if query(file, eviocgbit(EV_REL, rel.len()), &mut rel)
            && bit(&rel, REL_X as u32)
            && bit(&rel, REL_Y as u32)
        {
            return Some(Kind::Relative);
        }
    }
    if bit(&types, EV_ABS as u32) {
        let mut props = [0u8; 4];
        if !query(file, eviocgprop(props.len()), &mut props) {
            return None;
        }
        if !bit(&props, INPUT_PROP_POINTER) || bit(&props, INPUT_PROP_DIRECT) {
            return None;
        }
        let mut abs = [0u8; 8];
        if !query(file, eviocgbit(EV_ABS, abs.len()), &mut abs) {
            return None;
        }
        let single = bit(&abs, ABS_X as u32) && bit(&abs, ABS_Y as u32);
        let multitouch = bit(&abs, ABS_MT_POSITION_X as u32) && bit(&abs, ABS_MT_POSITION_Y as u32);
        if !(single || multitouch) {
            return None;
        }
        if !bit(&types, EV_KEY as u32) {
            return None;
        }
        if !bit(&keys, BTN_TOOL_FINGER as u32) && !bit(&keys, BTN_TOUCH as u32) {
            return None;
        }
        return Some(Kind::Touchpad);
    }
    None
}

fn device_identity(file: &File) -> Option<DeviceIdentity> {
    let metadata = file.metadata().ok()?;
    metadata
        .file_type()
        .is_char_device()
        .then_some(DeviceIdentity {
            dev: metadata.dev(),
            ino: metadata.ino(),
            rdev: metadata.rdev(),
        })
}

const fn ioc_read(nr: u32, len: usize) -> libc::c_ulong {
    ((2u64 << 30) | ((len as u64) << 16) | ((b'E' as u64) << 8) | nr as u64) as libc::c_ulong
}

const fn eviocgbit(event: u16, len: usize) -> libc::c_ulong {
    ioc_read(0x20 + event as u32, len)
}

const fn eviocgprop(len: usize) -> libc::c_ulong {
    ioc_read(0x09, len)
}

fn query(file: &File, request: libc::c_ulong, buffer: &mut [u8]) -> bool {
    unsafe { libc::ioctl(file.as_raw_fd(), request, buffer.as_mut_ptr()) >= 0 }
}

fn bit(buffer: &[u8], index: u32) -> bool {
    buffer
        .get((index / 8) as usize)
        .is_some_and(|byte| byte & (1 << (index % 8)) != 0)
}

// Linux reserves codes below BTN_MISC (0x100) for keyboard and other
// non-pointer keys. A hybrid node can advertise both relative axes and these
// keys, so rejecting it before it enters `devices` keeps key events out of
// this process altogether.
fn has_keyboard_keys(keys: &[u8]) -> bool {
    (1..0x100).any(|key| bit(keys, key))
}

fn parse_events(pending: &mut Vec<u8>, kind: Kind, touchpad: &mut Touchpad) -> Vec2 {
    let mut delta = Vec2::ZERO;
    let mut offset = 0;
    let time = std::mem::size_of::<libc::timeval>();
    while pending.len() - offset >= EVENT_SIZE {
        let event = &pending[offset..offset + EVENT_SIZE];
        let event_type = u16::from_ne_bytes([event[time], event[time + 1]]);
        let code = u16::from_ne_bytes([event[time + 2], event[time + 3]]);
        let value = i32::from_ne_bytes([
            event[time + 4],
            event[time + 5],
            event[time + 6],
            event[time + 7],
        ]);
        match kind {
            Kind::Relative if event_type == EV_REL => match code {
                REL_X => delta.x += value as f32,
                REL_Y => delta.y += value as f32,
                _ => {}
            },
            Kind::Touchpad if event_type == EV_SYN && code == SYN_REPORT => {
                delta += touchpad.delta();
            }
            Kind::Touchpad => touchpad.process(event_type, code, value),
            _ => {}
        }
        offset += EVENT_SIZE;
    }
    pending.drain(..offset);
    delta
}

fn tracing() -> bool {
    std::env::var_os("MIGU_TRACE").is_some()
}

/// Human-readable status for `migu --check-input`.
pub fn diagnose() -> String {
    let mut lines = vec!["Desktop Migu input check:".to_string()];
    let paths = event_paths();
    let mut readable_pointer = false;
    for path in &paths {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let label =
            fs::read_to_string(Path::new("/sys/class/input").join(name).join("device/name"))
                .map(|name| name.trim().to_string())
                .unwrap_or_else(|_| "unknown device".to_string());
        let status = match open_event(path) {
            Ok(file) => match classify(&file) {
                Some(Kind::Relative) => {
                    readable_pointer = true;
                    "readable mouse or pointing stick"
                }
                Some(Kind::Touchpad) => {
                    readable_pointer = true;
                    "readable touchpad"
                }
                None => continue,
            },
            Err(error) if error.kind() == ErrorKind::PermissionDenied => "no read access",
            Err(_) => continue,
        };
        lines.push(format!("  {}: {label} ({status})", path.display()));
    }
    if !readable_pointer {
        lines.push("  No readable mouse or touchpad found.".to_string());
    }
    lines.push(format!(
        "  udev rule {}: {}",
        RULE_PATH,
        if Path::new(RULE_PATH).exists() {
            "installed"
        } else {
            "missing"
        }
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; std::mem::size_of::<libc::timeval>()];
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(&code.to_ne_bytes());
        bytes.extend_from_slice(&value.to_ne_bytes());
        bytes
    }

    #[test]
    fn parses_relative_motion_and_keeps_partial_events() {
        let mut pending = Vec::new();
        let mut touchpad = Touchpad::default();
        pending.extend_from_slice(&event(EV_REL, REL_X, 12));
        pending.extend_from_slice(&event(EV_REL, REL_Y, -4));
        pending.extend_from_slice(&event(EV_REL, 0x08, 1)); // REL_WHEEL
        let motion = parse_events(&mut pending, Kind::Relative, &mut touchpad);
        assert_eq!(motion, Vec2::new(12., -4.));
        assert!(pending.is_empty());

        let whole = event(EV_REL, REL_X, 7);
        pending.extend_from_slice(&whole[..EVENT_SIZE - 3]);
        assert_eq!(
            parse_events(&mut pending, Kind::Relative, &mut touchpad),
            Vec2::ZERO
        );
        assert_eq!(pending.len(), EVENT_SIZE - 3);
        pending.extend_from_slice(&whole[EVENT_SIZE - 3..]);
        assert_eq!(
            parse_events(&mut pending, Kind::Relative, &mut touchpad),
            Vec2::new(7., 0.)
        );
        assert!(pending.is_empty());
    }

    #[test]
    fn ignores_non_relative_events() {
        let mut pending = Vec::new();
        let mut touchpad = Touchpad::default();
        pending.extend_from_slice(&event(EV_KEY, 0x110, 1)); // EV_KEY BTN_LEFT
        pending.extend_from_slice(&event(EV_SYN, SYN_REPORT, 0));
        assert_eq!(
            parse_events(&mut pending, Kind::Relative, &mut touchpad),
            Vec2::ZERO
        );
        assert!(pending.is_empty());
    }

    fn push(pending: &mut Vec<u8>, kind: u16, code: u16, value: i32) {
        pending.extend_from_slice(&event(kind, code, value));
    }

    #[test]
    fn touchpad_tracks_single_finger_and_ignores_new_contact_jumps() {
        let mut pending = Vec::new();
        let mut touchpad = Touchpad::default();
        push(&mut pending, EV_ABS, ABS_MT_SLOT, 0);
        push(&mut pending, EV_ABS, ABS_MT_TRACKING_ID, 1);
        push(&mut pending, EV_ABS, ABS_MT_POSITION_X, 1000);
        push(&mut pending, EV_ABS, ABS_MT_POSITION_Y, 500);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::ZERO
        );

        push(&mut pending, EV_ABS, ABS_MT_POSITION_X, 1120);
        push(&mut pending, EV_ABS, ABS_MT_POSITION_Y, 480);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::new(120., -20.)
        );

        // Lift and touch down at a different spot: no huge coordinate jump.
        push(&mut pending, EV_KEY, BTN_TOUCH, 0);
        push(&mut pending, EV_KEY, BTN_TOUCH, 1);
        push(&mut pending, EV_ABS, ABS_MT_TRACKING_ID, 2);
        push(&mut pending, EV_ABS, ABS_MT_POSITION_X, 2000);
        push(&mut pending, EV_ABS, ABS_MT_POSITION_Y, 800);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::ZERO
        );

        push(&mut pending, EV_ABS, ABS_MT_POSITION_X, 1950);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::new(-50., 0.)
        );
    }

    #[test]
    fn touchpad_falls_back_to_single_axis_events() {
        let mut pending = Vec::new();
        let mut touchpad = Touchpad::default();
        push(&mut pending, EV_KEY, BTN_TOUCH, 1);
        push(&mut pending, EV_ABS, ABS_X, 300);
        push(&mut pending, EV_ABS, ABS_Y, 400);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::ZERO
        );
        push(&mut pending, EV_ABS, ABS_X, 325);
        push(&mut pending, EV_ABS, ABS_Y, 390);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::new(25., -10.)
        );
    }

    #[test]
    fn final_touch_motion_survives_release_in_same_poll() {
        let mut pending = Vec::new();
        let mut touchpad = Touchpad::default();
        push(&mut pending, EV_KEY, BTN_TOUCH, 1);
        push(&mut pending, EV_ABS, ABS_X, 300);
        push(&mut pending, EV_ABS, ABS_Y, 400);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::ZERO
        );
        push(&mut pending, EV_ABS, ABS_X, 325);
        push(&mut pending, EV_ABS, ABS_Y, 390);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        push(&mut pending, EV_KEY, BTN_TOUCH, 0);
        push(&mut pending, EV_SYN, SYN_REPORT, 0);
        assert_eq!(
            parse_events(&mut pending, Kind::Touchpad, &mut touchpad),
            Vec2::new(25., -10.)
        );
    }

    #[test]
    fn keyboard_capability_rejects_hybrid_pointer_nodes() {
        let mut keys = [0u8; 48];
        keys[30 / 8] |= 1 << (30 % 8); // KEY_A
        assert!(has_keyboard_keys(&keys));

        let mut pointer_only = [0u8; 48];
        pointer_only[0x110 / 8] |= 1 << (0x110 % 8); // BTN_LEFT
        assert!(!has_keyboard_keys(&pointer_only));
    }

    #[test]
    fn refuses_non_evdev_files_before_reading_them() {
        let file = File::open(file!()).unwrap();
        assert_eq!(classify(&file), None);
        assert!(device_identity(&file).is_none());
    }

    fn device(ino: u64) -> Device {
        Device {
            file: File::open("/dev/null").unwrap(),
            identity: DeviceIdentity {
                dev: 1,
                ino,
                rdev: ino,
            },
            kind: Kind::Relative,
            touchpad: Touchpad::default(),
            pending: Vec::new(),
        }
    }

    #[test]
    fn rescans_preserve_motion_only_while_the_same_node_remains_readable() {
        let path = PathBuf::from("event0");
        let mut input = PointerInput {
            devices: BTreeMap::new(),
            next_scan: Instant::now() + RESCAN,
            blocked: false,
        };
        input.refresh(vec![path.clone()], |_| Ok(Some(device(1))));
        input.devices.get_mut(&path).unwrap().pending.push(42);
        input.refresh(vec![path.clone()], |_| Ok(Some(device(1))));
        assert_eq!(input.devices[&path].pending, [42]);
        input.refresh(vec![path.clone()], |_| Ok(Some(device(2))));
        assert!(input.devices[&path].pending.is_empty());
        input.refresh(vec![path], |_| Err(ErrorKind::PermissionDenied.into()));
        assert!(!input.active() && input.blocked());
    }

    #[test]
    fn independent_pointer_deltas_both_reach_the_cursor() {
        let mut a = device(1);
        let mut b = device(2);
        push(&mut a.pending, EV_REL, REL_X, 14);
        push(&mut b.pending, EV_REL, REL_Y, -8);
        let now = Instant::now();
        let mut input = PointerInput {
            devices: BTreeMap::from([("event0".into(), a), ("event1".into(), b)]),
            next_scan: now + RESCAN,
            blocked: false,
        };
        assert_eq!(input.poll(now), Vec2::new(14., -8.));
    }
}
