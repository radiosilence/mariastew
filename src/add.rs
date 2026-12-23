//! Adding a magnet: starting it in aria2, then following it to the download it
//! becomes and narrowing that to the files worth keeping.
//!
//! [`start`] is what a request waits for: one `addUri`, which aria2 answers at
//! once. Everything after it, resolving the metadata, choosing the files and
//! releasing the download, can take minutes and runs detached ([`finish`]),
//! so its outcome reaches a person through the live list and the download's
//! activity log, never through the response. `resume` calls [`finish`] too, for
//! an add a restart interrupted.

use std::collections::HashSet;
use std::time::Duration;

use crate::aria2::Status;
use crate::error::{AppError, AppResult};
use crate::filter;
use crate::state::AppState;

/// Whether `s` is a magnet link: the one kind of link this takes. A file
/// upload is a different interface for a case that does not come up on a
/// phone.
pub fn is_magnet(s: &str) -> bool {
    s.starts_with("magnet:?")
}

fn is_already_registered(message: &str) -> bool {
    message.contains("is already registered")
}

fn magnet_infohash(magnet: &str) -> Option<&str> {
    let after = magnet.split_once("btih:")?.1;
    Some(after.split('&').next().unwrap_or(after))
}

/// Why aria2 would not take a magnet that passed validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// aria2 already holds this infohash.
    AlreadyListed,
    /// aria2 did not answer, or answered with something else.
    Unreachable,
}

/// Starts `magnet` resolving into `dir` and hands the rest to [`finish`].
///
/// No `bt-metadata-only`: that option means "fetch the metadata and stop", so
/// aria2 never spawns the followed download and every add would run out the
/// clock. Plain `follow-torrent` (`mem`) splits into the parent-resolves,
/// child-downloads shape [`finish`] depends on.
pub async fn start(state: &AppState, sub: &str, magnet: &str, dir: &str) -> Result<(), Refused> {
    let metadata_gid = match state
        .aria2
        .add_uri(
            magnet,
            serde_json::json!({"dir": dir, "follow-torrent": "mem"}),
        )
        .await
    {
        Ok(gid) => gid,
        // Not a server fault: this infohash is already known to aria2, either
        // downloading already or a metadata pass an earlier attempt left
        // registered. aria2's error does not say which, and clearing it here
        // could cancel a real download, so the person is told and the list on
        // the page answers which it is.
        Err(AppError::Upstream(msg)) if is_already_registered(&msg) => {
            return Err(Refused::AlreadyListed);
        }
        Err(e) => {
            tracing::error!(error = %e, "add: aria2 refused the magnet");
            return Err(Refused::Unreachable);
        }
    };

    state
        .activity
        .record(&metadata_gid, format!("added — destination {dir}"));
    state
        .activity
        .record(&metadata_gid, "looking for peers who have the torrent file");

    let state = state.clone();
    let sub = sub.to_string();
    let magnet = magnet.to_string();
    let dir = dir.to_string();
    tokio::spawn(async move {
        if let Err(e) = finish(&state, &sub, &dir, &metadata_gid).await {
            tracing::error!(
                gid = %metadata_gid,
                infohash = magnet_infohash(&magnet).unwrap_or("unknown"),
                error = %e,
                "add: failed after the request was already accepted"
            );
            // Nobody reads a pod's log to find out why a row has said
            // "finding peers" for ten minutes; the row says now.
            state
                .activity
                .record(&metadata_gid, format!("failed — {e}"));
        }
    });
    Ok(())
}

/// How long to wait for a magnet to resolve before giving up. A well-seeded
/// torrent resolved in about 24 seconds against the real compose stack, and
/// nobody is waiting on this request, so a sparse swarm is given real time.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(600);

/// Selects and starts the real download by following the metadata-resolving
/// gid to the download aria2 spawned from it, rather than issuing a second
/// `addUri` for the same magnet.
///
/// A magnet's own `files` describes the resolving gid itself: one entry,
/// whatever the torrent holds. `follow-torrent` spawns a second download from
/// the resolved metadata and links the two (`followedBy` on this one), and it
/// is that second gid's `files` that lists what the torrent contains, so the
/// selection is read there. Applying it through `changeOption` keeps one
/// download for the magnet from start to finish, under one gid, with no
/// infohash collision to resolve.
///
/// `--pause-metadata`, set on the aria2 process, creates the followed download
/// paused, so the selection is in place before a content byte arrives and this
/// only releases it at the end. Its absence is not assumed: the child's own
/// status decides whether there is anything to release.
pub async fn finish(state: &AppState, sub: &str, dir: &str, metadata_gid: &str) -> AppResult<()> {
    // Held for the whole sequence, so the reconciler in `resume`, which
    // recognises an unfinished add by exactly the state this is in the middle
    // of, leaves this one alone. Dropped on every exit.
    let _adding = state.adding.claim(metadata_gid);

    let child_gid = follow(state, metadata_gid).await?;

    // An adopted add is already the download it would have been followed to
    // (see `follow`), so there is no second gid to link a history to and no
    // second claim to take.
    let followed = child_gid != metadata_gid;

    // The history so far was written under the gid that resolved the magnet,
    // and that gid is about to leave every list the page reads. From here both
    // names reach one log. Claimed before the first await that could let the
    // reconciler see the child.
    let _adding_child = followed.then(|| {
        state.activity.link(metadata_gid, &child_gid);
        state.adding.claim(&child_gid)
    });
    state
        .activity
        .record(&child_gid, "torrent file arrived — choosing files");

    // The resolved magnet's own result stays in aria2's stopped list until
    // something discards it. Best effort: a leftover one is filtered out of
    // every list anyway.
    if followed && let Err(e) = state.aria2.remove_download_result(metadata_gid).await {
        tracing::debug!(gid = %metadata_gid, error = %e, "add: could not discard the resolved magnet");
    }

    // aria2 creates the child only once it has parsed a whole torrent, so a
    // paused child already answers with every file in it.
    let child = state.aria2.tell_status(&child_gid).await?;
    let paused = child.status == Status::Paused;
    let name = child.display_name().to_string();
    let files = child.files;

    // A download handed over running may have written its own files already,
    // so only a paused one is recorded; without a record, cancelling falls
    // back to the cautious rule.
    if paused {
        record_preexisting(state, &child_gid, &files).await;
    }
    if files.is_empty() {
        return Err(AppError::Upstream(
            "aria2 followed the metadata pass but the download it created has no files".to_string(),
        ));
    }

    let indices: Vec<String> = files
        .iter()
        .filter(|f| !filter::is_garbage(&f.path))
        .map(|f| f.index.to_string())
        .collect();
    if indices.is_empty() {
        // Left in place it would be paused with no selection, which `resume`
        // adopts as an interrupted add.
        if let Err(e) = state.aria2.remove(&child_gid).await {
            tracing::warn!(gid = %child_gid, error = %e, "add: could not remove an all-garbage torrent");
        }
        let _ = state.aria2.remove_download_result(&child_gid).await;
        // No row is left to carry the reason, so it is announced like any
        // other failed download.
        crate::notify::failed(
            state,
            &name,
            "every file is garbage, so it was not downloaded",
        )
        .await;
        return Err(AppError::BadRequest(
            "every file in this torrent is garbage, so it was removed".to_string(),
        ));
    }

    // What the filter kept out, and what that saved: the only record that a
    // skipped file never reached the disk, and the audit line for a write
    // onto the media library.
    let (skipped, skipped_bytes) = files
        .iter()
        .filter(|f| filter::is_garbage(&f.path))
        .fold((0u32, 0u64), |(n, b), f| (n + 1, b + f.length));
    tracing::info!(
        sub = %sub,
        magnet_files = files.len(),
        wanted = indices.len(),
        skipped,
        skipped_bytes,
        %dir,
        "starting download"
    );
    state.activity.record(
        &child_gid,
        format!(
            "keeping {} of {} files, skipping {skipped} ({})",
            indices.len(),
            files.len(),
            koan_kit_web::size(skipped_bytes)
        ),
    );

    state
        .aria2
        .change_option(
            &child_gid,
            serde_json::json!({"dir": dir, "select-file": indices.join(",")}),
        )
        .await?;

    if paused {
        unpause_settled(state, &child_gid).await?;
    }
    state.activity.record(&child_gid, "downloading");

    Ok(())
}

/// Record which of a paused download's listed files are already on disk.
/// Called before aria2 has opened any of them, so whatever exists was in the
/// library first: see `state::Preexisting`. A path that cannot be looked at
/// for any reason but its absence (a permission, an unreachable mount) is
/// recorded as there: being wrong that way keeps a file, the other way
/// deletes one.
async fn record_preexisting(state: &AppState, gid: &str, files: &[crate::aria2::File]) {
    let mut existing = HashSet::new();
    for f in files {
        match tokio::fs::symlink_metadata(&f.path).await {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => {
                existing.insert(std::path::PathBuf::from(&f.path));
            }
            Err(e) => {
                tracing::warn!(path = %f.path, error = %e, "add: could not tell whether a file was already there; keeping it as if it were");
                existing.insert(std::path::PathBuf::from(&f.path));
            }
        }
    }
    state.preexisting.record(gid, existing).await;
}

/// The download a selection has to be applied to, given the gid an add is
/// known by.
///
/// Normally another gid: a magnet resolves under its own, and
/// `follow-torrent` spawns the real download beside it. But `resume` adopts an
/// add by whatever aria2 holds, and after a restart that is often the spawned
/// download itself (`--bt-load-saved-metadata` reads the torrent off the disk
/// at start-up), so there is no `followedBy` that will ever appear. The two are
/// told apart by `is_metadata`: aria2 gives an unresolved magnet no torrent
/// name and a single file called `[METADATA]<dn>`.
async fn follow(state: &AppState, gid: &str) -> AppResult<String> {
    let deadline = tokio::time::Instant::now() + RESOLVE_TIMEOUT;
    loop {
        let status = state.aria2.tell_status(gid).await?;
        if status.status == Status::Error {
            return Err(AppError::Upstream(
                status
                    .error_message
                    .unwrap_or_else(|| "metadata fetch failed".to_string()),
            ));
        }
        if let Some(child) = status.followed_by.first() {
            return Ok(child.clone());
        }
        if !status.is_metadata() && !status.files.is_empty() {
            return Ok(gid.to_string());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(AppError::Upstream(format!(
                "the magnet did not resolve within {}s",
                RESOLVE_TIMEOUT.as_secs()
            )));
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// How long to keep offering aria2 the chance to accept the unpause. Generous,
/// because the only thing waiting on it is a download that is already stopped.
const UNPAUSE_TIMEOUT: Duration = Duration::from_secs(15);

/// Releases a paused download, allowing for aria2 not being ready to.
///
/// A pause is a request rather than an act: the group keeps running until it
/// has closed what it had open, and until then aria2 answers `GID#… cannot be
/// unpaused now`. Giving up on the first refusal leaves a paused download with
/// nothing to start it.
async fn unpause_settled(state: &AppState, gid: &str) -> AppResult<()> {
    let deadline = tokio::time::Instant::now() + UNPAUSE_TIMEOUT;
    loop {
        match state.aria2.unpause(gid).await {
            Ok(()) => return Ok(()),
            Err(e) if tokio::time::Instant::now() >= deadline => return Err(e),
            Err(e) => {
                tracing::debug!(%gid, error = %e, "add: aria2 will not unpause yet, retrying");
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
