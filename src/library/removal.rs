//! Taking a download out of aria2, with what it wrote if it had not finished.

use std::time::Duration;

use super::delete_partial;
use crate::aria2::Download;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[cfg(test)]
mod tests;

/// How a removal ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Removed {
    /// aria2 no longer lists it.
    Gone,
    /// aria2 still lists it after being told to drop it.
    Held,
    /// Another request is already removing it.
    AlreadyClearing,
}

/// Two behaviours behind one button, decided by whether the download
/// completed. In progress, the partial data goes with it: a half-downloaded
/// episode sitting in the library is the mess this exists to avoid. Finished
/// and seeding, the files stay: that is stopping an upload, not undoing a
/// download.
///
/// The download is marked clearing for every open page (`state::Clearing`)
/// while aria2 is asked to let go, and the call returns once it has, so the
/// caller's answer is the outcome rather than a guess at it. The work runs in
/// a task that is then awaited: a browser that gives up on the response drops
/// this future, and the removal has to outlive that, since aria2 has already
/// been told to stop by then.
pub async fn remove(state: &AppState, who: &str, gid: &str) -> AppResult<Removed> {
    let status = state.aria2.tell_status(gid).await?;
    // The only request that destroys anything, so it says who asked and which
    // of the two meanings applied before it does.
    tracing::info!(
        sub = %who,
        gid = %gid,
        name = %status.name(),
        finished = status.is_finished(),
        "removing download"
    );
    if !state.clearing.begin(gid) {
        return Ok(Removed::AlreadyClearing);
    }
    state.activity.record(gid, "clearing");
    let task = tokio::spawn({
        let state = state.clone();
        let gid = gid.to_string();
        async move { clear(&state, &gid, &status).await }
    });
    match task.await {
        Ok(true) => Ok(Removed::Gone),
        Ok(false) => Ok(Removed::Held),
        // Only a panic reaches here, and `clear` lifts the mark on every path
        // it returns from, so this is the one place left that could strand a
        // row as permanently clearing.
        Err(e) => {
            state.clearing.give_up(gid);
            Err(AppError::Internal(anyhow::anyhow!(
                "clearing {gid} panicked: {e}"
            )))
        }
    }
}

/// How long to keep asking aria2 whether it has let go, and how often.
/// `forceRemove` stops the download outright, but it reaches the stopped list
/// a moment after the call returns and `removeDownloadResult` refuses it until
/// it does, so one attempt is not enough and a second usually is.
const CLEAR_ATTEMPTS: u32 = 10;
const CLEAR_POLL: Duration = Duration::from_millis(100);

/// aria2's answer for a gid it holds in no list at all, in either of its two
/// wordings: one once the gid itself has been freed, one while it lingers.
fn is_not_found(message: &str) -> bool {
    message.ends_with("is not found") || message.starts_with("No such download")
}

/// Make aria2 forget a download, then delete whatever it should not have left
/// behind.
///
/// The two removal calls apply to different downloads and each refuses the
/// other's: `forceRemove` stops one that is still running,
/// `removeDownloadResult` discards one that has already stopped, which every
/// errored row and every torrent aria2 is no longer seeding is. So the outcome
/// is decided by whether aria2 still answers `tellStatus` for the gid at all,
/// asked after each discard attempt.
async fn clear(state: &AppState, gid: &str, status: &Download) -> bool {
    if !status.is_stopped()
        && let Err(e) = state.aria2.remove(gid).await
    {
        tracing::warn!(gid = %gid, error = %e, "could not stop download, discarding it anyway");
    }

    let mut gone = false;
    for attempt in 0..CLEAR_ATTEMPTS {
        if attempt > 0 {
            tokio::time::sleep(CLEAR_POLL).await;
        }
        let _ = state.aria2.remove_download_result(gid).await;
        match state.aria2.tell_status(gid).await {
            Ok(_) => {}
            Err(AppError::Upstream(msg)) if is_not_found(&msg) => gone = true,
            Err(e) => tracing::warn!(gid = %gid, error = %e, "clear: aria2 status failed"),
        }
        if gone {
            break;
        }
    }

    if gone {
        if !status.is_finished() {
            delete_partial(state, status).await;
        }
        // Nothing will draw this row again, so its history has nothing left
        // to explain: the one place a log goes before the cap takes it.
        state.activity.forget(gid);
        state.preexisting.forget(gid).await;
        state.clearing.gone(gid);
    } else {
        tracing::warn!(gid = %gid, "aria2 still lists the download after removal");
        state.activity.record(gid, "aria2 would not let go of it");
        state.clearing.give_up(gid);
    }
    gone
}
