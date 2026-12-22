//! The render loop asks for a refresh and reads the last completed sample.
//! Keep at most one extra request while a compositor socket is busy.
use std::{
    io,
    sync::{
        Arc, Mutex,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
};

pub struct Sampler<T> {
    request: SyncSender<()>,
    latest: Arc<Mutex<Option<T>>>,
}

impl<T: Clone + Send + 'static> Sampler<T> {
    pub fn new(mut read: impl FnMut() -> Option<T> + Send + 'static) -> io::Result<Self> {
        let (request, requests) = sync_channel(1);
        let latest = Arc::new(Mutex::new(None));
        let result = Arc::clone(&latest);
        thread::Builder::new()
            .name("migu-ipc".into())
            .spawn(move || {
                while requests.recv().is_ok() {
                    // Never hold the lock across socket I/O or JSON parsing.
                    let sample = read();
                    *result.lock().unwrap() = sample;
                }
            })?;
        Ok(Self { request, latest })
    }

    pub fn poll(&self) -> Option<T> {
        let _ = self.request.try_send(());
        self.latest.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn a_stalled_query_never_blocks_polling_or_builds_a_backlog() {
        let (started, calls) = mpsc::channel();
        let (release, values) = mpsc::channel();
        let sampler = Sampler::new(move || {
            started.send(()).unwrap();
            values.recv_timeout(Duration::from_secs(2)).ok().flatten()
        })
        .unwrap();

        assert_eq!(sampler.poll(), None);
        calls.recv_timeout(Duration::from_secs(2)).unwrap();
        for _ in 0..100 {
            assert_eq!(sampler.poll(), None);
        }
        assert!(calls.try_recv().is_err());
        release.send(Some(42)).unwrap();
        calls.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(sampler.poll(), Some(42));
        release.send(None).unwrap();
        calls.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(sampler.poll(), None);
        drop(sampler);
        release.send(None).unwrap();
        // At most one pending request can be left after the last poll.
        drop(release);
        calls.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            calls.recv_timeout(Duration::from_secs(2)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
