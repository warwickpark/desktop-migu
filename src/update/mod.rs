//! Updates are shared by the whole tray. Only a click on an offered release
//! can start a download, and only the event loop can commit a replacement.
mod install;
mod release;
mod signature;

use crate::tray::{Command, Proxy};
use anyhow::Result;
use install::Prepared;
use release::Release;
use std::{
    process::Command as Process,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

pub const VERSION: &str = env!("MIGU_VERSION");
const RELEASES: &str = "https://github.com/mercen-lee/desktop-migu/releases/latest";
const INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60 * 60);
pub(crate) const COUNT: &str = "MIGU_UPDATED_COUNT";

const ASSET: &str = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "Desktop-Migu-macOS-arm64.zip"
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    "Desktop-Migu-macOS-x86_64.zip"
} else if cfg!(all(windows, target_arch = "x86_64")) {
    "Desktop-Migu-Windows-x64.zip"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "Desktop-Migu-Linux-x64.tar.gz"
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    "Desktop-Migu-Linux-arm64.tar.gz"
} else {
    ""
};

pub fn launch_count() -> usize {
    #[cfg(target_os = "linux")]
    let default = crate::desktop::launch_count();
    #[cfg(not(target_os = "linux"))]
    let default = 1;
    std::env::var(COUNT)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
        .max(1)
}

// Never look for a downloader or verifier in the working directory.
#[cfg(windows)]
fn system(name: &str) -> Process {
    use std::{os::windows::process::CommandExt, path::PathBuf};
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut command = Process::new(root.join("System32").join(format!("{name}.exe")));
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

#[cfg(not(windows))]
fn system(name: &str) -> Process {
    Process::new(std::path::Path::new("/usr/bin").join(name))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Checking,
    Current,
    Available([u32; 3]),
    Manual([u32; 3]),
    Installing,
    CheckFailed,
    InstallFailed,
}

enum Completed {
    Checked(Option<Release>),
    Downloaded(Prepared),
}

#[derive(Default)]
pub struct Updates {
    status: Status,
    next: Option<Instant>,
    release: Option<Release>,
    pending: Option<Receiver<Result<Completed>>>,
    pub restart: Option<install::Restart>,
}

impl Updates {
    pub fn status(&self) -> Status {
        self.status
    }

    pub fn next_check(&self) -> Option<Instant> {
        self.next
    }

    pub fn due(&self, now: Instant) -> bool {
        self.next.is_some_and(|t| now >= t)
    }

    fn start(
        &mut self,
        proxy: &Proxy,
        status: Status,
        job: impl FnOnce() -> Result<Completed> + Send + 'static,
    ) {
        if self.pending.is_some() {
            return;
        }
        self.next = None;
        self.status = status;
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let proxy = proxy.clone();
        std::thread::spawn(move || {
            if tx.send(job()).is_ok() {
                let _ = proxy.send_event(Command::UpdateReady);
            }
        });
    }

    pub fn check(&mut self, proxy: &Proxy) {
        self.start(proxy, Status::Checking, || {
            let mut latest = release::check()?;
            if let Some(release) = &mut latest
                && release.package.is_some()
                && !(signature::supported() && install::supported())
            {
                release.package = None;
            }
            Ok(Completed::Checked(latest))
        });
    }

    pub fn click(&mut self, proxy: &Proxy) {
        match self.status {
            Status::Current | Status::CheckFailed => self.check(proxy),
            Status::Manual(_) => crate::tray::open_url(RELEASES),
            Status::Available(_) | Status::InstallFailed => {
                if let Some(release) = self.release.clone() {
                    self.start(proxy, Status::Installing, move || {
                        Prepared::download(&release).map(Completed::Downloaded)
                    });
                }
            }
            Status::Checking | Status::Installing => {}
        }
    }

    /// Called only after the worker has sent its result. A queued notification
    /// never blocks the event loop waiting for network or disk I/O.
    pub fn finish(&mut self, count: usize) -> bool {
        let Some(pending) = self.pending.take() else {
            return false;
        };
        let result = pending
            .try_recv()
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
        self.complete(result, count)
    }

    fn complete(&mut self, result: Result<Completed>, count: usize) -> bool {
        let result = result.and_then(|done| match done {
            Completed::Checked(release) => {
                self.status = match &release {
                    None => Status::Current,
                    Some(r) if r.package.is_none() => Status::Manual(r.version),
                    Some(r) => Status::Available(r.version),
                };
                self.release = release;
                self.next = Some(Instant::now() + INTERVAL);
                Ok(false)
            }
            Completed::Downloaded(prepared) => {
                self.restart = Some(prepared.activate(count)?);
                Ok(true)
            }
        });
        result.unwrap_or_else(|error| {
            eprintln!("Update failed: {error:#}");
            self.status = if self.status == Status::Installing {
                Status::InstallFailed
            } else {
                Status::CheckFailed
            };
            self.next = Some(Instant::now() + RETRY);
            false
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checking_only_schedules_another_check() {
        let now = Instant::now();
        let mut updates = Updates::default();
        assert!(!updates.complete(Ok(Completed::Checked(None)), 1));
        assert_eq!(updates.status(), Status::Current);
        assert!(!updates.due(now + Duration::from_secs(60)));
        assert!(updates.due(now + INTERVAL + Duration::from_secs(1)));
        assert!(updates.restart.is_none());
    }

    #[test]
    fn failures_are_retryable_and_do_not_exit() {
        for (busy, expected) in [
            (Status::Checking, Status::CheckFailed),
            (Status::Installing, Status::InstallFailed),
        ] {
            let mut updates = Updates {
                status: busy,
                ..Default::default()
            };
            assert!(!updates.complete(Err(anyhow::anyhow!("offline")), 2));
            assert_eq!(updates.status(), expected);
            assert!(updates.restart.is_none());
            assert!(updates.due(Instant::now() + RETRY));
        }
    }
}
