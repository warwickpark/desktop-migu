//! Wayland keeps the pointer and other windows to the compositor. On GNOME, a
//! small Shell extension reports them, while she herself runs on Xwayland.
use crate::tray::{Command, Proxy};
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock},
    thread,
    time::{Duration, Instant},
};
use zbus::blocking::{Connection, connection};

const NAME: &str = "net.mercen.migu.Shell";
const PATH: &str = "/net/mercen/migu/Shell";
// The Shell is busy for a moment when it starts or opens the overview.
const PATIENCE: Duration = Duration::from_secs(1);
/// Opens the id of a size in the panel menu, before its percentage.
pub const SIZE: &str = "size:";
const WINDOWS: Duration = Duration::from_millis(40);

/// Position in root pixels, and the X11 mask of the primary button.
pub type Pointer = (i32, i32, u32);
/// Id, x, y, width, height, fullscreen, and whether she can sit on it.
pub type Frame = (u64, i32, i32, i32, i32, bool, bool);
/// What the panel menu sends back, its label, the submenu it belongs to if any,
/// and whether it is checked: 0 or 1, -1 for a plain item, or -2 for one that
/// cannot be chosen now. A line has no id.
pub type Entry = (String, String, String, i32);

#[derive(Default)]
struct State {
    wanted: bool,
    pointer: Option<Pointer>,
    windows: Option<Vec<Frame>>,
    menu: Option<Vec<Entry>>,
    // The extension does not know the current menu yet.
    stale: bool,
}

/// The latest answers. A thread asks for the next ones, so a busy Shell never
/// holds up a frame.
pub struct Shell {
    connection: Connection,
    state: Mutex<State>,
    wake: Condvar,
}

// On X11 she needs no help. On Wayland she can only follow it with Xwayland.
fn useful() -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    set("WAYLAND_DISPLAY") && set("DISPLAY")
}

/// Connects once. `None` without the extension or outside a Wayland session.
pub fn get() -> Option<&'static Arc<Shell>> {
    static SHELL: OnceLock<Option<Arc<Shell>>> = OnceLock::new();
    SHELL
        .get_or_init(|| {
            if !useful() {
                return None;
            }
            let shell = match Shell::connect() {
                Ok(shell) => Arc::new(shell),
                Err(error) => {
                    // A build that is not the installed one gets no answers.
                    if let zbus::Error::MethodError(name, Some(reason), _) = &error
                        && name.as_str().ends_with(".AccessDenied")
                    {
                        eprintln!("{reason}");
                    }
                    return None;
                }
            };
            let worker = shell.clone();
            thread::spawn(move || worker.run());
            Some(shell)
        })
        .as_ref()
}

/// She opened in a window because there was no extension. Tell her once there is
/// one that answers.
pub fn wait_for_extension(proxy: Proxy) {
    if !useful() || get().is_some() {
        return;
    }
    thread::spawn(move || {
        let wait = || -> zbus::Result<()> {
            let connection = Connection::session()?;
            let bus = zbus::blocking::fdo::DBusProxy::new(&connection)?;
            let changes = bus.receive_name_owner_changed_with_args(&[(0, NAME)])?;
            // It may have come before anyone was listening.
            if Shell::connect().is_ok() {
                return Ok(());
            }
            for change in changes {
                if change.args()?.new_owner().is_some() && Shell::connect().is_ok() {
                    return Ok(());
                }
            }
            Err(zbus::Error::InputOutput(Arc::new(
                std::io::ErrorKind::ConnectionAborted.into(),
            )))
        };
        if wait().is_ok() {
            let _ = proxy.send_event(Command::ToDesktop);
        }
    });
}

impl Shell {
    fn connect() -> zbus::Result<Self> {
        Self::on(connection::Builder::session()?)
    }

    fn on(bus: connection::Builder) -> zbus::Result<Self> {
        let shell = Self {
            connection: bus.method_timeout(PATIENCE).build()?,
            state: Default::default(),
            wake: Condvar::new(),
        };
        let (pointer, windows) = (shell.ask_pointer()?, shell.ask_windows()?);
        *shell.state() = State {
            pointer: Some(pointer),
            windows: Some(windows),
            ..Default::default()
        };
        Ok(shell)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ask_pointer(&self) -> zbus::Result<Pointer> {
        self.connection
            .call_method(Some(NAME), PATH, Some(NAME), "Pointer", &())?
            .body()
            .deserialize()
    }

    fn ask_windows(&self) -> zbus::Result<Vec<Frame>> {
        self.connection
            .call_method(Some(NAME), PATH, Some(NAME), "Windows", &())?
            .body()
            .deserialize()
    }

    fn run(&self) {
        let mut next = Instant::now();
        loop {
            let mut state = self.state();
            while !state.wanted && !state.stale {
                state = self.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            state.wanted = false;
            let stale = std::mem::take(&mut state.stale);
            let menu = state.menu.as_ref().filter(|_| stale).cloned();
            drop(state);

            let pointer = self.ask_pointer();
            // A locked screen stops the extension. Look for it now and then.
            if pointer.is_err() {
                let mut state = self.state();
                (state.pointer, state.windows) = (None, None);
                state.stale = state.menu.is_some();
                drop(state);
                thread::sleep(PATIENCE);
                continue;
            }
            self.state().pointer = pointer.ok();
            if Instant::now() >= next {
                next = Instant::now() + WINDOWS;
                if let Ok(windows) = self.ask_windows() {
                    self.state().windows = Some(windows);
                }
            }
            if let Some(menu) = menu
                && let Err(e) =
                    self.connection
                        .call_method(Some(NAME), PATH, Some(NAME), "ShowMenu", &(menu,))
            {
                eprintln!("No panel menu: {e}");
            }
        }
    }

    fn want(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        state.wanted = true;
        self.wake.notify_one();
        state
    }

    /// Every question gets the previous answer. Ask on each frame, even while
    /// nobody needs one, so that the next answer is never an old one.
    pub fn watch(&self) {
        drop(self.want());
    }

    pub fn pointer(&self) -> Option<Pointer> {
        self.want().pointer
    }

    pub fn windows(&self) -> Option<Vec<Frame>> {
        self.want().windows.clone()
    }

    pub fn show_menu(&self, menu: Vec<Entry>) {
        let mut state = self.state();
        state.menu = Some(menu);
        state.stale = true;
        self.wake.notify_one();
    }

    /// The menu goes away with the extension. One that comes back between two
    /// questions leaves no other trace, so watch for its name.
    fn restore_menu(self: &Arc<Self>) -> zbus::Result<()> {
        let bus = zbus::blocking::fdo::DBusProxy::new(&self.connection)?;
        let changes = bus.receive_name_owner_changed_with_args(&[(0, NAME)])?;
        let shell = self.clone();
        thread::spawn(move || {
            for change in changes {
                if change.args().is_ok_and(|args| args.new_owner().is_some()) {
                    let mut state = shell.state();
                    state.stale = state.menu.is_some();
                    shell.wake.notify_one();
                }
            }
        });
        Ok(())
    }

    /// Pass on what is chosen from the panel menu, and leave with the extension.
    pub fn listen(self: &Arc<Self>, proxy: Proxy) -> zbus::Result<()> {
        self.restore_menu()?;
        let source = zbus::blocking::Proxy::new(&self.connection, NAME, PATH, NAME)?;
        let chosen = source.receive_signal("Chosen")?;
        let shell = self.clone();
        thread::spawn(move || {
            for message in chosen {
                let command = match message.body().deserialize::<&str>() {
                    Ok("sound") => Command::ToggleSound,
                    Ok("santa") => Command::ToggleSanta,
                    Ok("startup") => Command::ToggleStartup,
                    Ok("update") => Command::Update,
                    Ok("remove") => Command::Remove,
                    Ok("quit") => Command::Quit,
                    // The Shell also restarts an extension when another one is
                    // turned off. Only go if it does not come back.
                    Ok("leave") => {
                        thread::sleep(PATIENCE);
                        if shell.ask_pointer().is_ok() {
                            continue;
                        }
                        Command::Quit
                    }
                    Ok("website") => {
                        crate::tray::open_url(crate::tray::WEBSITE);
                        continue;
                    }
                    Ok(id) => match id.strip_prefix(SIZE).and_then(|size| size.parse().ok()) {
                        Some(size) => Command::SetSize(size),
                        None => continue,
                    },
                    Err(_) => continue,
                };
                if proxy.send_event(command).is_err() {
                    break;
                }
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command as Process, Stdio},
        sync::mpsc,
    };

    struct Bus(Child, String);

    impl Bus {
        fn start() -> Self {
            let mut child = Process::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut address = String::new();
            let mut out = BufReader::new(child.stdout.take().unwrap());
            out.read_line(&mut address).unwrap();
            Self(child, address.trim().into())
        }

        fn connect(&self) -> connection::Builder<'_> {
            connection::Builder::address(self.1.as_str()).unwrap()
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct Extension(mpsc::Sender<Vec<Entry>>);

    #[zbus::interface(name = "net.mercen.migu.Shell")]
    impl Extension {
        fn pointer(&self) -> Pointer {
            (1, 2, 0)
        }
        fn windows(&self) -> Vec<Frame> {
            vec![]
        }
        fn show_menu(&self, menu: Vec<Entry>) {
            self.0.send(menu).unwrap();
        }
    }

    #[test]
    #[ignore = "requires dbus-daemon"]
    fn a_quick_extension_restart_brings_the_menu_back() {
        let bus = Bus::start();
        let (sender, menus) = mpsc::channel();
        let extension = bus.connect().serve_at(PATH, Extension(sender)).unwrap();
        let extension = extension.name(NAME).unwrap().build().unwrap();
        let shell = Arc::new(Shell::on(bus.connect()).unwrap());
        shell.restore_menu().unwrap();
        let worker = shell.clone();
        thread::spawn(move || worker.run());

        let next = || menus.recv_timeout(Duration::from_secs(5));
        let menu = vec![("quit".into(), "Quit".into(), String::new(), -1)];
        shell.show_menu(menu.clone());
        assert_eq!(next().unwrap(), menu);
        for _ in 0..3 {
            // No question falls in between, so none of them fails.
            extension.release_name(NAME).unwrap();
            extension.request_name(NAME).unwrap();
            assert_eq!(next().unwrap(), menu);
            assert!(shell.ask_pointer().is_ok());
        }
        // Once each time is enough.
        assert!(menus.recv_timeout(Duration::from_millis(300)).is_err());
    }
}
