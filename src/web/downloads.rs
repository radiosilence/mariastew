//! The downloads page: the header's add button and its sheet ([`add`], with
//! the [`destination`] picker), and the list, one panel per download.
//!
//! The page follows which downloads there are, and each [`Download`] is a part
//! of it that follows itself, so one that moves is all that is read, drawn and
//! sent. An open page is also what keeps the poller (`poll`) at its rate.

use std::time::Duration;

use askamastar::{Changes, Live, Page, Part as _, get, view};
use axum::extract::State;
use futures_util::stream::once;
use koan_kit_web as kit;

use crate::aria2;
use crate::auth::extract::CurrentSession;
use crate::error::AppError;
use crate::live::Topic;
use crate::state::AppState;
use crate::web::layout::Layout;

pub(super) mod actions;
pub(super) mod add;
pub(super) mod destination;
mod download;
#[cfg(test)]
mod tests;

use add::{Add, AddSheet};
use download::Download;

/// How old a snapshot may be for the page to be drawn from it, beyond the time
/// from one to the next.
const FRESH: Duration = Duration::from_secs(1);

/// The page's address.
#[get("/")]
pub(super) struct Downloads {}

/// The page: every download, or what stands in for none.
#[view("downloads/page.html")]
pub(super) struct DownloadsView {
    layout: Layout,
    downloads: Vec<Live<Download>>,
    /// aria2 did not answer: the list is the warning, until it does.
    unreachable: bool,
}

impl DownloadsView {
    fn of(state: &AppState, downloads: Option<&[aria2::Download]>) -> Self {
        let listed = downloads.unwrap_or_default().iter();
        Self {
            layout: Layout,
            downloads: listed
                .map(|d| Download::of(state, d).into_live(state))
                .collect(),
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
        // The page follows its session, so one that is signed out elsewhere or
        // lapses is refused here at once, and its stream ends with every part of
        // it.
        if state.sessions.get(&session.id).await.is_none() {
            return Err(AppError::Unauthorized.into());
        }
        let known = state.poll.latest(state.config.poll_interval + FRESH).await;
        let downloads = known.downloads.as_deref().map(Vec::as_slice);
        Ok(DownloadsView::of(state, downloads))
    }

    fn changes(&self, (State(state), CurrentSession(session)): &Self::Cx) -> Changes {
        let topics = [Topic::List, Topic::Session(session.id.clone())];
        let lapse = once(tokio::time::sleep_until(session.expires.into()));
        let changes = state.topics.follow(topics).or(lapse);
        changes.or(state.poll.watching())
    }
}
