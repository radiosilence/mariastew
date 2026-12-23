//! One poll of aria2 for the whole process.
//!
//! aria2 has no notification for byte-level progress, so the only way to show
//! a moving bar is to ask. Asked per open page, every stream would run its own
//! RPC calls, so the cost of going faster would be multiplied by however many
//! tabs were open, and a phone left on a bedside table would cost the same as
//! one being watched.
//!
//! Here it is one task. The RPC happens once per tick however many pages are
//! open, at the page's rate (`POLL_MS`) while anyone is watching and at the
//! notifier's (`IDLE_POLL_MS`) while nobody is. Each snapshot is compared with
//! the one before, once, and the open pages are told of the downloads that
//! differ (`live`), so one that is paused or done costs a page nothing while
//! another moves.

use std::future::pending;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use askamastar::Topics;
use futures_util::Stream;
use futures_util::stream::once;
use tokio::sync::{Notify, watch};

use crate::aria2::{Download, RPC_TIMEOUT};
use crate::live::Topic;
use crate::state::AppState;

pub struct Snapshot {
    /// `None` when aria2 did not answer. Readers that act on transitions skip
    /// these: an outage is not every download disappearing.
    pub downloads: Option<Arc<Vec<Download>>>,
    /// `None` before the first poll, which says nothing about aria2.
    at: Option<Instant>,
}

impl Snapshot {
    pub fn new(downloads: Option<Vec<Download>>) -> Self {
        Self {
            downloads: downloads.map(Arc::new),
            at: Some(Instant::now()),
        }
    }

    /// What is not as it was `before`. Where the list is not, that is all: a
    /// page draws every download again with it.
    fn since(&self, before: &Self) -> Vec<Topic> {
        fn gid(d: &Download) -> &str {
            &d.gid
        }
        match (self.downloads.as_deref(), before.downloads.as_deref()) {
            (None, None) => Vec::new(),
            (Some(is), Some(was)) if is.iter().map(gid).eq(was.iter().map(gid)) => {
                let differ = is.iter().zip(was).filter(|(is, was)| is != was);
                differ
                    .map(|(d, _)| Topic::Download(d.gid.clone()))
                    .collect()
            }
            _ => vec![Topic::List],
        }
    }
}

#[derive(Clone)]
pub struct Poll {
    tx: Arc<watch::Sender<Arc<Snapshot>>>,
    viewers: Arc<AtomicUsize>,
    /// Wakes idle poller when a viewer connects.
    woken: Arc<Notify>,
    topics: Topics<Topic>,
}

/// How long a page waits for a newer snapshot before it is drawn from the last,
/// and told of the newer once there is one. aria2 is in the same pod and
/// answers in milliseconds.
const NEWER_WITHIN: Duration = Duration::from_secs(1);

impl Poll {
    pub fn new(topics: Topics<Topic>) -> Self {
        let (tx, _) = watch::channel(Arc::new(Snapshot {
            downloads: None,
            at: None,
        }));
        Self {
            tx: Arc::new(tx),
            viewers: Arc::new(AtomicUsize::new(0)),
            woken: Arc::new(Notify::new()),
            topics,
        }
    }

    /// Makes `snapshot` the last, and tells the open pages of what differs from
    /// the one before.
    pub(crate) fn publish(&self, snapshot: Snapshot) {
        let snapshot = Arc::new(snapshot);
        let before = self.tx.send_replace(Arc::clone(&snapshot));
        self.topics.changed(snapshot.since(&before));
    }

    /// Every snapshot from now on, for a reader that is not a page: the
    /// notifier and the reconciler.
    pub fn subscribe(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.tx.subscribe()
    }

    /// A snapshot no older than `age`, an outage included. While a page is open
    /// the last one is, so only a page's first drawing after a quiet spell
    /// waits, for the poller to be woken and take one. If none comes in time it
    /// is the last, however old, since only the poller calls an outage. Before
    /// the first there is nothing to draw, so that is waited for as long as aria2
    /// may take to answer.
    pub async fn latest(&self, age: Duration) -> Arc<Snapshot> {
        let is_recent =
            |snapshot: &Arc<Snapshot>| snapshot.at.is_some_and(|at| at.elapsed() <= age);
        let last = self.last();
        if is_recent(&last) {
            return last;
        }
        let _waiting = self.viewer();
        let mut snapshots = self.subscribe();
        let recent = snapshots.wait_for(is_recent);
        let within = match last.at {
            Some(_) => NEWER_WITHIN,
            None => RPC_TIMEOUT,
        };
        if tokio::time::timeout(within, recent).await.is_err() {
            tracing::warn!("page: no new answer of aria2's in time, drawing what was last known");
        }
        self.last()
    }

    /// The last snapshot, however old.
    pub fn last(&self) -> Arc<Snapshot> {
        self.tx.borrow().clone()
    }

    /// Whether anyone has a page open, which is the only input to how hard
    /// the poller works.
    pub fn watched(&self) -> bool {
        self.viewers.load(Ordering::Relaxed) > 0
    }

    /// Someone to sample for at the page's rate, until it drops.
    fn viewer(&self) -> Viewer {
        self.viewers.fetch_add(1, Ordering::Relaxed);
        self.woken.notify_one();
        Viewer {
            viewers: Arc::clone(&self.viewers),
        }
    }

    /// What an open page holds: the poller samples at the page's rate until it
    /// drops. It says nothing itself.
    pub fn watching(&self) -> impl Stream<Item = ()> + Send + 'static {
        let viewer = self.viewer();
        once(async move {
            let _viewer = viewer;
            pending().await
        })
    }
}

/// Someone waiting on the poller. Dropping it decrements the viewer count.
struct Viewer {
    viewers: Arc<AtomicUsize>,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.viewers.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Sample aria2 forever, at the page's rate while anyone is watching and at
/// the notifier's while nobody is.
pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut failures = 0u32;
        loop {
            let watched = state.poll.watched();
            if watched {
                tokio::time::sleep(state.config.poll_interval).await;
            } else {
                tokio::select! {
                    _ = tokio::time::sleep(state.config.idle_poll_interval) => {}
                    _ = state.poll.woken.notified() => {}
                }
            }

            let snapshot = match state.aria2.downloads().await {
                Ok(downloads) => {
                    if failures > 0 {
                        tracing::info!(failures, "poll: aria2 answering again");
                    }
                    failures = 0;
                    Snapshot::new(Some(downloads))
                }
                Err(e) => {
                    failures += 1;
                    if failures == 1 {
                        tracing::warn!(error = %e, "poll: aria2 poll failed, retrying");
                    } else {
                        tracing::debug!(error = %e, failures, "poll: aria2 poll failed");
                    }
                    // One slow answer is not an outage worth flipping every
                    // open page over for.
                    if failures < OUTAGE_AFTER {
                        continue;
                    }
                    Snapshot::new(None)
                }
            };
            state.poll.publish(snapshot);
        }
    });
}

/// Consecutive failed polls before aria2 is reported unreachable.
const OUTAGE_AFTER: u32 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    fn poll() -> Poll {
        Poll::new(Topics::default())
    }

    /// The whole cost model: an open page is what makes this sample fast, and
    /// the last one closing is what lets it stop. A guard that leaked would
    /// leave a process polling ten times a second at nobody, forever.
    #[test]
    fn a_page_opening_and_closing_is_what_moves_the_rate() {
        let poll = poll();
        assert!(!poll.watched());

        let one = poll.watching();
        let two = poll.watching();
        assert!(poll.watched());

        drop(one);
        assert!(poll.watched(), "one page closing is not every page closing");
        drop(two);
        assert!(!poll.watched());
    }

    fn listing(downloads: &[(&str, u64)]) -> Snapshot {
        let download = |(gid, bytes): &(&str, u64)| Download {
            gid: gid.to_string(),
            completed_length: *bytes,
            ..Download::fixture()
        };
        Snapshot::new(Some(downloads.iter().map(download).collect()))
    }

    #[test]
    fn a_snapshot_tells_of_what_differs_from_the_one_before() {
        let before = listing(&[("a", 1), ("b", 1), ("c", 1)]);
        let moved = listing(&[("a", 1), ("b", 2), ("c", 1)]);
        assert_eq!(moved.since(&before), [Topic::Download("b".to_string())]);
        assert_eq!(before.since(&before), []);
        for listed in [
            listing(&[("a", 1), ("b", 1)]),
            listing(&[("a", 1), ("b", 1), ("c", 1), ("d", 1)]),
            listing(&[("b", 1), ("a", 1), ("c", 1)]),
            Snapshot::new(None),
        ] {
            assert_eq!(listed.since(&before), [Topic::List]);
            assert_eq!(before.since(&listed), [Topic::List]);
        }
        assert_eq!(Snapshot::new(None).since(&Snapshot::new(None)), []);
    }

    /// A page that opens after a quiet spell is drawn from what the poller then
    /// reads, and has it read at once.
    #[tokio::test]
    async fn a_page_waits_for_the_poller_when_the_last_snapshot_is_old() {
        let poll = poll();
        let waiting = tokio::spawn({
            let poll = poll.clone();
            async move { poll.latest(Duration::from_secs(1)).await }
        });
        poll.woken.notified().await;
        assert!(poll.watched());
        poll.publish(listing(&[("a", 1)]));
        let latest = waiting.await.unwrap();
        assert_eq!(latest.downloads.as_ref().map(|d| d.len()), Some(1));
        assert!(!poll.watched(), "it no longer waits");
    }

    /// Before there is one, a page would say that aria2 is unreachable, which
    /// nobody has found.
    #[tokio::test(start_paused = true)]
    async fn the_first_snapshot_is_waited_for_longer_than_a_newer_one() {
        let poll = poll();
        let slow = async {
            tokio::time::sleep(NEWER_WITHIN * 3).await;
            poll.publish(listing(&[("a", 1)]));
        };
        let (latest, ()) = tokio::join!(poll.latest(Duration::from_secs(1)), slow);
        assert!(latest.downloads.is_some());

        let began = tokio::time::Instant::now();
        let latest = poll.latest(Duration::ZERO).await;
        assert_eq!(began.elapsed().as_secs(), NEWER_WITHIN.as_secs());
        assert!(latest.downloads.is_some());
    }
}
