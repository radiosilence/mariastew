//! What can be done to a download on the page.
//!
//! None of them draws anything. Each leads back to the page, whose own parts
//! show what came of it, or answers with why aria2 did not do it, which the
//! page says in the question the action was asked by, or else as a flash.

use askamastar::{Address as _, post};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Redirect;

use super::Downloads;
use crate::auth::extract::CurrentSession;
use crate::error::AppError;
use crate::library::Removed;
use crate::state::AppState;

type Refused = (StatusCode, &'static str);

fn refused(gid: &str, error: &AppError, words: &'static str) -> Refused {
    tracing::warn!(%gid, %error, "{words}");
    (StatusCode::BAD_GATEWAY, words)
}

#[post("/downloads/{gid}/pause")]
pub(in crate::web) struct Pause {
    gid: String,
}

pub(in crate::web) async fn pause(
    State(state): State<AppState>,
    Pause { gid }: Pause,
) -> Result<Redirect, Refused> {
    let paused = state.aria2.pause(&gid).await;
    paused.map_err(|e| refused(&gid, &e, "aria2 would not pause it."))?;
    state.activity.record(&gid, "paused");
    Ok(Downloads::at().redirect())
}

#[post("/downloads/{gid}/resume")]
pub(in crate::web) struct Resume {
    gid: String,
}

pub(in crate::web) async fn resume(
    State(state): State<AppState>,
    Resume { gid }: Resume,
) -> Result<Redirect, Refused> {
    let resumed = state.aria2.unpause(&gid).await;
    resumed.map_err(|e| refused(&gid, &e, "aria2 would not resume it."))?;
    state.activity.record(&gid, "resumed");
    Ok(Downloads::at().redirect())
}

#[post("/downloads/{gid}/remove")]
pub(in crate::web) struct Remove {
    gid: String,
}

/// Clear a download: a finished one leaves the list with its files, an
/// unfinished one goes with what it wrote (`library::remove`). The answer
/// waits for aria2 to let go, so the button's own wait is the wait.
pub(in crate::web) async fn remove(
    State(state): State<AppState>,
    CurrentSession(session): CurrentSession,
    Remove { gid }: Remove,
) -> Result<Redirect, Refused> {
    let removed = crate::library::remove(&state, &session.sub, &gid).await;
    match removed.map_err(|e| refused(&gid, &e, "aria2 could not be asked to remove it."))? {
        Removed::Gone | Removed::AlreadyClearing => Ok(Downloads::at().redirect()),
        Removed::Held => Err((
            StatusCode::BAD_GATEWAY,
            "aria2 would not let go of it; try again.",
        )),
    }
}
