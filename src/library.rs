//! Taking a download out of aria2, and deleting from the media library what it
//! should not leave behind.
//!
//! Every deletion goes through [`remove_contained`], which unlinks only a
//! regular file inside a root reached through no symlink, and every deletion
//! of a download's files asks [`written`] which of them the download wrote.
//! Two things delete: [`remove`], when a person clears an unfinished download,
//! and [`sweep`], when a finished one turns out to have written files the
//! selection could not stop. The notifier's watcher calls the sweep; this is
//! the only module that deletes from the library.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::aria2::{Download, File};
use crate::state::AppState;

mod removal;
#[cfg(test)]
mod tests;

pub use removal::{Removed, remove};

/// Delete what a cancelled torrent wrote: its files, their `.aria2` control
/// files, the torrent's own control file, and the directories that leaves
/// empty. Never a file that was in the library before the download started
/// (see `state::Preexisting`), nor a deselected one aria2 holds no bytes for.
/// For a download with no such record, one added before this process started,
/// only selected files aria2 has not completed go, since a complete one may be
/// a pre-existing file aria2 verified. Failures are logged, not fatal: the
/// download is already out of the queue either way.
async fn delete_partial(state: &AppState, status: &Download) {
    let known = state.preexisting.known(&status.gid);
    let mut deleted = Vec::new();
    for f in written(known.as_ref(), status) {
        if remove_contained(state, &f.path).await {
            let _ = tokio::fs::remove_file(format!("{}.aria2", f.path)).await;
            deleted.push(PathBuf::from(&f.path));
        }
    }
    // A multi-file torrent's control file sits beside its tree, named for the
    // torrent, rather than beside any one file. An unresolved magnet has
    // written none.
    if !status.is_metadata() {
        let control = Path::new(&status.dir).join(format!("{}.aria2", status.name()));
        remove_contained(state, &control.to_string_lossy()).await;
    }
    remove_emptied_dirs(state, Path::new(&status.dir), &deleted).await;
}

/// The files of `download` it wrote, given `existing`, its record of what was
/// in the library before it started (`state::Preexisting`).
///
/// With a record, a listed file not in it that aria2 selected or wrote bytes
/// to; a deselected path aria2 holds no bytes for is not its own, since
/// something else may have put a file there since. Without one, only selected
/// files aria2 has not completed: aria2 runs with `--check-integrity`, so a
/// complete file may be one that was already there and that aria2 verified.
fn written<'a>(
    existing: Option<&'a HashSet<PathBuf>>,
    download: &'a Download,
) -> impl Iterator<Item = &'a File> {
    download.files.iter().filter(move |f| match existing {
        Some(existing) => {
            !existing.contains(Path::new(&f.path)) && (f.selected || f.completed_length > 0)
        }
        None => f.selected && f.completed_length < f.length,
    })
}

/// Delete the garbage a finished download brought with it.
///
/// aria2 downloads whole pieces regardless of `select-file`, so a small
/// deselected file sharing a piece with a selected one still reaches the
/// disk; and a download adopted after a restart may have had no selection
/// applied at all. Only paths the torrent listed are candidates, so a release
/// added into a folder that already held artwork of its own leaves it alone,
/// and of those only garbage ([`crate::filter::is_garbage`]) the download
/// wrote, inside its destination.
///
/// A download with no record of what was there first is not swept at all.
/// Its garbage is complete files, and a complete file may be one that was in
/// the library before the download and that aria2 verified; nothing it reports
/// tells the two apart, so leaving junk behind is the safe mistake.
pub async fn sweep(state: &AppState, d: &Download) {
    let Some(existing) = state.preexisting.known(&d.gid) else {
        tracing::info!(gid = %d.gid, "sweep: no record of what was in the library first, so nothing is deleted");
        return;
    };
    let dir = Path::new(&d.dir);
    let mut deleted = Vec::new();
    for f in written(Some(&existing), d) {
        let path = Path::new(&f.path);
        if !crate::filter::is_garbage(&f.path)
            || f.completed_length == 0
            || !path.starts_with(dir)
            || path == dir
            || !remove_contained(state, &f.path).await
        {
            continue;
        }
        let _ = tokio::fs::remove_file(format!("{}.aria2", f.path)).await;
        tracing::info!(gid = %d.gid, path = %f.path, "removed garbage from a finished download");
        // The only thing that deletes from the library without anyone asking,
        // so it says so where the download's history is read.
        state
            .activity
            .record(&d.gid, format!("deleted junk — {}", f.path));
        deleted.push(path.to_path_buf());
    }
    remove_emptied_dirs(state, dir, &deleted).await;
}

/// Unlink `path` if it is a regular file inside a root, reached through no
/// symlink: the one gate every deletion from the library goes through. A path
/// that is not there is skipped quietly (every deselected file that never
/// arrived is one), and one that resolves outside the roots, or through a
/// link, is refused out loud.
pub async fn remove_contained(state: &AppState, path: &str) -> bool {
    if !matches!(tokio::fs::symlink_metadata(path).await, Ok(m) if m.is_file()) {
        return false;
    }
    if state.config.resolve_unlinked(path).await.is_none() {
        tracing::warn!(%path, "refusing to delete a path outside the roots or through a link");
        return false;
    }
    match tokio::fs::remove_file(path).await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(%path, error = %e, "failed to delete a file");
            false
        }
    }
}

/// Remove the directories between each deleted file and `dir` that are now
/// empty, deepest first. `dir` is where the download was added and is never
/// removed; `remove_dir` refusing a non-empty directory keeps anything with
/// other contents. Nothing is removed for a `dir` that is not an absolute
/// path, since every path starts with an empty one.
pub async fn remove_emptied_dirs(state: &AppState, dir: &Path, deleted: &[PathBuf]) {
    if !dir.is_absolute() {
        return;
    }
    let mut dirs: Vec<_> = deleted
        .iter()
        .flat_map(|path| {
            path.ancestors()
                .skip(1)
                .take_while(|ancestor| *ancestor != dir && ancestor.starts_with(dir))
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in dirs {
        if state
            .config
            .resolve_unlinked(&d.to_string_lossy())
            .await
            .is_some()
        {
            let _ = tokio::fs::remove_dir(d).await;
        }
    }
}
