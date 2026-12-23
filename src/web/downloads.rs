//! The downloads page: the header's add button and its sheet ([`add`], with
//! the [`destination`] picker), and the list, one panel per download.
//!
//! The page is live: it is drawn again at each of the poller's snapshots
//! (`poll`), and an open one is sent what differs. Each stream holds a
//! [`crate::poll::Viewer`], which is what keeps the poller at the page's rate.

use std::time::Duration;

use askama_datastar::Html;
use askamastar::{Changes, Page, get, view};
use axum::extract::State;
use futures_util::StreamExt as _;
use futures_util::stream::unfold;
use koan_kit_web as kit;

use crate::aria2;
use crate::auth::extract::CurrentSession;
use crate::error::AppError;
use crate::state::AppState;
use crate::web::Draw;
use crate::web::layout::Layout;

pub(super) mod actions;
pub(super) mod add;
pub(super) mod destination;
mod download;
#[cfg(test)]
mod tests;

use add::{Add, AddSheet};
use download::Download;

/// How old a snapshot may be for the page to be drawn from it. Several ticks at
/// the page's rate, so an open page never asks aria2 itself.
const FRESH: Duration = Duration::from_secs(1);

/// The page's address.
#[get("/")]
pub(super) struct Downloads {}

/// The page: every download, or what stands in for none.
#[view("downloads/page.html")]
pub(super) struct DownloadsView {
    layout: Layout,
    downloads: Vec<Html>,
    /// aria2 did not answer: the list is the warning, until it does.
    unreachable: bool,
}

impl DownloadsView {
    fn of(state: &AppState, downloads: Option<&[aria2::Download]>) -> Self {
        let drawn = |d: &aria2::Download| {
            // The log is keyed by gid, and a download with none (anything in
            // aria2 before this pod started) is drawn without the panel.
            let log = state.activity.entries(&d.gid);
            let clearing = state.clearing.contains(&d.gid);
            Download::new(d, log, clearing, state.config.poll_interval).draw()
        };
        Self {
            layout: Layout,
            downloads: downloads.unwrap_or_default().iter().map(drawn).collect(),
            unreachable: downloads.is_none(),
        }
    }

    /// The build serving this page: `Cargo.toml`'s version is what a release
    /// is here, so it is the same string the image tag and the GitHub release
    /// carry, neither of which is visible from a phone.
    fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }
}

impl Page for Downloads {
    type Cx = (State<AppState>, CurrentSession);
    type View = DownloadsView;

    /// The page as aria2 has it now.
    ///
    /// A restarted aria2 sidecar does not blank the page: the add sheet is
    /// still useful without a list, and the list fills in the moment aria2
    /// answers. Only the actions still fail, since a silent success there would
    /// be the wrong kind of tolerant.
    async fn load(
        &self,
        (State(state), CurrentSession(session)): &Self::Cx,
    ) -> axum::response::Result<DownloadsView> {
        // A session signed out elsewhere is checked by nothing else while a
        // page is open, which would leave it a live feed of the queue.
        if state.sessions.get(&session.id).await.is_none() {
            return Err(AppError::Unauthorized.into());
        }
        let known = match state.poll.latest(FRESH) {
            Some(latest) => latest,
            None => match state.aria2.downloads().await {
                Ok(downloads) => return Ok(DownloadsView::of(state, Some(&downloads))),
                // Whether that is an outage is the poller's to say.
                Err(e) => {
                    tracing::warn!(error = %e, "page: aria2 did not answer, drawing what was last known");
                    state.poll.last()
                }
            },
        };
        let downloads = known.downloads.as_deref().map(Vec::as_slice);
        Ok(DownloadsView::of(state, downloads))
    }

    fn changes(&self, (State(state), _): &Self::Cx) -> Option<Changes> {
        let snapshots = unfold(state.poll.viewer(), |mut viewer| async {
            viewer.next().await?;
            Some(((), viewer))
        });
        Some(snapshots.boxed())
    }
}
