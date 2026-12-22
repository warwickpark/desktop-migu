//! A local launch mailbox. It keeps the menu-bar control shared while a
//! second copy of the executable asks the running copy for one more pet.
use crate::{settings, tray::Proxy};
use anyhow::Result;
use std::{
    fs::{self, File, TryLockError},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const OWNER: &str = "instance.lock";
const REQUESTS: &str = "instance-requests";
/// Set by the Shell extension, which only makes sure that she is here.
const CALLED: &str = "MIGU_CALLED";

/// The primary process owns the lock for its full lifetime. A secondary
/// process appends one byte to the mailbox and returns `None`.
#[derive(Default)]
pub struct Instance {
    _owner: Option<File>,
    requests: Option<File>,
    stop: Arc<AtomicBool>,
    watcher: Option<JoinHandle<()>>,
}

impl Instance {
    /// Starts listening only after the event loop has a usable proxy. Calls
    /// that arrived while the application was creating its first window stay
    /// in the mailbox and are delivered here.
    pub fn listen(&mut self, proxy: Proxy) {
        let Some(requests) = self.requests.take() else {
            return;
        };
        let stop = Arc::clone(&self.stop);
        self.watcher = Some(thread::spawn(move || {
            watch_requests(requests, stop, || {
                let _ = proxy.send_event(crate::tray::Command::Add);
            });
        }));
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
    }
}

fn watch_requests(mut requests: File, stop: Arc<AtomicBool>, mut deliver: impl FnMut()) {
    let mut buffer = [0; 64];
    while !stop.load(Ordering::Relaxed) {
        match requests.read(&mut buffer) {
            Ok(0) | Err(_) => thread::sleep(Duration::from_millis(120)),
            Ok(count) => {
                for byte in &buffer[..count] {
                    if *byte == 1 {
                        deliver();
                    }
                }
            }
        }
    }
}

/// Acquires the one per-user application instance. If application data has no
/// usable home directory, keep the historic independent-process behaviour.
pub fn acquire() -> Result<Option<Instance>> {
    let Some(directory) = settings::directory() else {
        return Ok(Some(Instance::default()));
    };
    acquire_in(&directory)
}

fn acquire_in(directory: &Path) -> Result<Option<Instance>> {
    fs::create_dir_all(directory)?;
    let open = |name: &str| {
        File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(directory.join(name))
    };
    // Serialize arrivals so nobody can append between the election of a
    // new owner and the clearing of requests left by the previous owner.
    let mut requests = open(REQUESTS)?;
    requests.lock()?;
    let owner = open(OWNER)?;
    match owner.try_lock() {
        Ok(()) => {
            requests.set_len(0)?;
            requests.unlock()?;
            Ok(Some(Instance {
                _owner: Some(owner),
                requests: Some(requests),
                stop: Arc::default(),
                watcher: None,
            }))
        }
        Err(TryLockError::WouldBlock) => {
            if std::env::var_os(CALLED).is_none() {
                requests.seek(SeekFrom::End(0))?;
                requests.write_all(&[1])?;
            }
            Ok(None)
        }
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::{Arc, Barrier, mpsc},
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temporary_directory(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("migu-instance-{name}-{nonce}"))
    }

    #[test]
    fn second_launch_becomes_one_mailbox_request() {
        let directory = temporary_directory("second-launch");
        let primary = acquire_in(&directory).unwrap().unwrap();
        assert!(acquire_in(&directory).unwrap().is_none());
        assert_eq!(fs::read(directory.join(REQUESTS)).unwrap(), [1]);
        drop(primary);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_new_owner_starts_with_a_clean_mailbox() {
        let directory = temporary_directory("restart");
        let primary = acquire_in(&directory).unwrap().unwrap();
        assert!(acquire_in(&directory).unwrap().is_none());
        drop(primary);
        let replacement = acquire_in(&directory).unwrap().unwrap();
        assert!(fs::read(directory.join(REQUESTS)).unwrap().is_empty());
        drop(replacement);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn concurrent_launches_leave_one_request_each() {
        let directory = temporary_directory("concurrent");
        let primary = acquire_in(&directory).unwrap().unwrap();
        let barrier = Arc::new(Barrier::new(5));
        let joins = (0..4)
            .map(|_| {
                let directory = directory.clone();
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    barrier.wait();
                    assert!(acquire_in(&directory).unwrap().is_none());
                })
            })
            .collect::<Vec<_>>();
        barrier.wait();
        for join in joins {
            join.join().unwrap();
        }
        assert_eq!(fs::read(directory.join(REQUESTS)).unwrap(), [1, 1, 1, 1]);
        drop(primary);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn requests_arriving_before_listening_are_delivered_once() {
        let directory = temporary_directory("before-listening");
        let primary = acquire_in(&directory).unwrap().unwrap();
        assert!(acquire_in(&directory).unwrap().is_none());
        assert!(acquire_in(&directory).unwrap().is_none());
        let (sent, received) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let watcher_stop = Arc::clone(&stop);
        let requests = primary.requests.as_ref().unwrap().try_clone().unwrap();
        let watcher = thread::spawn(move || {
            watch_requests(requests, watcher_stop, || {
                sent.send(()).unwrap();
            })
        });
        received.recv_timeout(Duration::from_secs(1)).unwrap();
        received.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(acquire_in(&directory).unwrap().is_none());
        received.recv_timeout(Duration::from_secs(1)).unwrap();
        stop.store(true, Ordering::Relaxed);
        watcher.join().unwrap();
        assert!(received.try_recv().is_err());
        drop(primary);
        fs::remove_dir_all(&directory).unwrap();
    }
}
