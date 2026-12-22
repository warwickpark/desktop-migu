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

/// Position in root pixels, and the X11 button mask.
pub type Pointer = (i32, i32, u32);
/// Id, x, y, width, height, fullscreen, and whether she can sit on it.
pub type Frame = (u64, i32, i32, i32, i32, bool, bool);
/// What the panel menu sends back, its label, the submenu it belongs to if any,
/// and whether it is checked: 0 or 1, or -1 for a plain item. A line has no id.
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

/// Connects once. `None` without the extension or outside a Wayland session.
pub fn get() -> Option<&'static Arc<Shell>> {
    static SHELL: OnceLock<Option<Arc<Shell>>> = OnceLock::new();
    SHELL
        .get_or_init(|| {
            let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
            if !set("WAYLAND_DISPLAY") || !set("DISPLAY") {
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

impl Shell {
    fn connect() -> zbus::Result<Self> {
        let shell = Self {
            connection: connection::Builder::session()?
                .method_timeout(PATIENCE)
                .build()?,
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
            let menu = state.menu.clone().filter(|_| stale);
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

    /// Pass on what is chosen from the panel menu, and leave with the extension.
    pub fn listen(self: &Arc<Self>, proxy: Proxy) -> zbus::Result<()> {
        let source = zbus::blocking::Proxy::new(&self.connection, NAME, PATH, NAME)?;
        let chosen = source.receive_signal("Chosen")?;
        let shell = self.clone();
        thread::spawn(move || {
            for message in chosen {
                let command = match message.body().deserialize::<&str>() {
                    Ok("sound") => Command::ToggleSound,
                    Ok("add") => Command::Add,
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
