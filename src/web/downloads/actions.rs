//! What can be done to a download on the page.

use askamastar::post;
use axum::extract::State;
use axum::response::Response;
use koan_kit_web as kit;

use crate::auth::extract::CurrentSession;
use crate::library::Removed;
use crate::state::AppState;
use crate::web::failed;

#[post("/downloads/{gid}/pause")]
pub(in crate::web) struct Pause {
    gid: String,
}

/// Pause a download. The page's stream shows the change, so the answer is
/// empty.
pub(in crate::web) async fn pause(State(state): State<AppState>, Pause { gid }: Pause) -> Response {
    match state.aria2.pause(&gid).await {
        Ok(()) => {
            state.activity.record(&gid, "paused");
            askama_datastar::events([])
        }
        Err(e) => {
            tracing::warn!(%gid, error = %e, "pause refused");
            failed("aria2 would not pause it.")
        }
    }
}

#[post("/downloads/{gid}/resume")]
pub(in crate::web) struct Resume {
    gid: String,
}

/// Resume a download. The page's stream shows the change, so the answer is
/// empty.
pub(in crate::web) async fn resume(
    State(state): State<AppState>,
    Resume { gid }: Resume,
) -> Response {
    match state.aria2.unpause(&gid).await {
        Ok(()) => {
            state.activity.record(&gid, "resumed");
            askama_datastar::events([])
        }
        Err(e) => {
            tracing::warn!(%gid, error = %e, "resume refused");
            failed("aria2 would not resume it.")
        }
    }
}

#[post("/downloads/{gid}/remove")]
pub(in crate::web) struct Remove {
    gid: String,
}

/// Clear a download: a finished one leaves the list with its files, an
/// unfinished one goes with what it wrote (`library::remove`). The answer
/// waits for aria2 to let go, so the button's own wait is the wait. The stream
/// draws the row going; the answer closes the question, if one was asked, or
/// says why it is still there.
pub(in crate::web) async fn remove(
    State(state): State<AppState>,
    CurrentSession(session): CurrentSession,
    Remove { gid }: Remove,
) -> Response {
    match crate::library::remove(&state, &session.sub, &gid).await {
        Ok(Removed::Gone | Removed::AlreadyClearing) => {
            askama_datastar::events([kit::Confirm::close().into()])
        }
        Ok(Removed::Held) => askama_datastar::events([
            kit::Confirm::close().into(),
            kit::Flash::bad("aria2 would not let go of it; try again.")
                .patch()
                .into(),
        ]),
        Err(e) => {
            tracing::warn!(%gid, error = %e, "remove refused");
            askama_datastar::events([
                kit::Confirm::close().into(),
                kit::Flash::bad("aria2 could not be asked to remove it.")
                    .patch()
                    .into(),
            ])
        }
    }
}
