use std::sync::Arc;

use super::*;
use crate::config::{Config, Root};

fn state_with_root(root: PathBuf) -> AppState {
    AppState {
        config: Arc::new(Config {
            roots: vec![Root {
                name: "tv".to_string(),
                path: root,
            }],
            ..Config::fixture()
        }),
        ..AppState::fixture(String::new())
    }
}

fn file(index: u32, path: &str, selected: bool) -> File {
    File {
        index,
        path: path.to_string(),
        length: 100,
        completed_length: 100,
        selected,
    }
}

fn finished(dir: &Path, files: Vec<File>) -> Download {
    Download {
        status: crate::aria2::Status::Complete,
        total_length: 100,
        completed_length: 100,
        dir: dir.to_string_lossy().into_owned(),
        files,
        ..Download::fixture()
    }
}

/// A fresh root, named for its test so the suite's threads never share a
/// tree.
async fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mariastew-sweep-{name}"));
    let _ = tokio::fs::remove_dir_all(&root).await;
    tokio::fs::create_dir_all(&root).await.unwrap();
    root
}

async fn touch(path: &Path) {
    tokio::fs::create_dir_all(path.parent().unwrap())
        .await
        .unwrap();
    tokio::fs::write(path, b"bytes").await.unwrap();
}

/// Sweeps `d` for a download whose record says `existing` was there first.
async fn sweep_recorded(state: &AppState, d: &Download, existing: HashSet<PathBuf>) {
    state.preexisting.record(&d.gid, existing).await;
    sweep(state, d).await;
}

/// A cancelled torrent takes every directory it made with it, not just the
/// one its files sat in, and leaves the destination and anything that was
/// already there alone.
#[tokio::test]
async fn cancelling_removes_the_whole_tree_the_torrent_made_and_nothing_else() {
    let root = std::env::temp_dir().join("mariastew-delete-partial");
    let _ = tokio::fs::remove_dir_all(&root).await;
    let episode = root.join("Show/Season 1/ep01.mkv");
    let neighbour = root.join("Other/keep.mkv");
    let control = root.join("Show.aria2");
    let already_there = root.join("Show/Season 1/ep00.mkv");
    let dropped_in = root.join("Show/poster.jpg");
    for f in [&episode, &neighbour, &control, &already_there, &dropped_in] {
        tokio::fs::create_dir_all(f.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(f, b"bytes").await.unwrap();
    }
    let state = state_with_root(root.clone());
    let file = |path: &Path| crate::aria2::File {
        index: 1,
        path: path.to_string_lossy().into_owned(),
        length: 5,
        completed_length: 1,
        selected: true,
    };
    let download = Download {
        dir: root.to_string_lossy().into_owned(),
        files: vec![
            file(&episode),
            file(&root.join("Show/never-arrived.nfo")),
            crate::aria2::File {
                selected: false,
                completed_length: 0,
                ..file(&dropped_in)
            },
            file(&already_there),
        ],
        bittorrent_name: Some("Show".to_string()),
        ..Download::fixture()
    };

    state
        .preexisting
        .record(&download.gid, HashSet::from([already_there.clone()]))
        .await;
    delete_partial(&state, &download).await;

    assert!(
        dropped_in.exists(),
        "a file aria2 never wrote, created after the add, was deleted"
    );
    assert!(
        already_there.exists(),
        "a file already in the library before the add was deleted"
    );
    assert!(!episode.exists(), "the torrent's own file was left behind");
    assert!(
        !control.exists(),
        "the torrent's control file was left behind"
    );
    assert!(
        neighbour.exists(),
        "something the torrent did not make was removed"
    );
    assert!(root.exists(), "the destination itself was removed");
    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// Without a record of what was there first, a complete file may be one
/// aria2 verified rather than fetched, so only incomplete ones go.
#[tokio::test]
async fn cancelling_without_a_record_keeps_complete_files() {
    let root = std::env::temp_dir().join("mariastew-delete-unrecorded");
    let _ = tokio::fs::remove_dir_all(&root).await;
    let complete = root.join("Show/ep01.mkv");
    let partial = root.join("Show/ep02.mkv");
    for f in [&complete, &partial] {
        tokio::fs::create_dir_all(f.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(f, b"bytes").await.unwrap();
    }
    let state = state_with_root(root.clone());
    let file = |path: &Path, completed_length| crate::aria2::File {
        index: 1,
        path: path.to_string_lossy().into_owned(),
        length: 5,
        completed_length,
        selected: true,
    };
    let download = Download {
        dir: root.to_string_lossy().into_owned(),
        files: vec![file(&complete, 5), file(&partial, 2)],
        ..Download::fixture()
    };

    delete_partial(&state, &download).await;

    assert!(
        complete.exists(),
        "a complete file with no record was deleted"
    );
    assert!(!partial.exists(), "an incomplete file was left behind");
    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// The bug this exists to fix: a torrent completes with garbage files
/// aria2 wrote anyway (piece-boundary spillover, not a selection
/// mistake), and until this ran they just sat there. A file
/// `filter::is_garbage` does not flag must survive whether or not aria2
/// selected it — this is not "delete whatever is unselected".
#[tokio::test]
async fn sweep_removes_the_spillover_a_selection_could_not_stop() {
    let root = temp_root("spillover").await;
    let release = root.join("Some.Release");
    let movie = release.join("movie.mkv");
    let cover = release.join("cover.jpg");
    let cover_control = release.join("cover.jpg.aria2");
    let notes = release.join("notes.txt");
    for f in [&movie, &cover, &cover_control, &notes] {
        touch(f).await;
    }

    let d = finished(
        &root,
        vec![
            file(1, movie.to_str().unwrap(), true),
            file(2, cover.to_str().unwrap(), false),
            file(3, notes.to_str().unwrap(), false),
        ],
    );
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(movie.exists(), "a wanted file must never be removed");
    assert!(notes.exists(), "a file that is not garbage must survive");
    assert!(
        !cover.exists(),
        "garbage that landed anyway must be removed"
    );
    assert!(
        !cover_control.exists(),
        "the .aria2 control file must go with it"
    );

    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// A download adopted after a restart had no selection applied, so its
/// garbage is still `selected`; what the torrent listed is what counts.
/// A file it never listed is not its to judge, however it is named — a
/// release added into an existing folder must leave that folder's own
/// artwork alone.
#[tokio::test]
async fn sweep_judges_what_the_torrent_listed_and_nothing_else() {
    let root = temp_root("unselected-tree").await;
    let release = root.join("Some.Release");
    let movie = release.join("movie.mkv");
    let nfo = release.join("release.nfo");
    let ds_store = release.join(".DS_Store");
    for f in [&movie, &nfo, &ds_store] {
        touch(f).await;
    }

    // Every file selected, and `.DS_Store` never listed — the shape of a
    // download this process did not start.
    let d = finished(
        &root,
        vec![
            file(1, movie.to_str().unwrap(), true),
            file(2, nfo.to_str().unwrap(), true),
        ],
    );
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(movie.exists());
    assert!(!nfo.exists(), "selection is not what makes a file garbage");
    assert!(
        ds_store.exists(),
        "a file the torrent never listed is not the sweep's to delete"
    );

    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// A `Sample/` holding nothing but the sample is the case the script's
/// trailing `prune` covered. Directories the sweep did not empty are left
/// alone — `Subs/` is not this filter's business.
#[tokio::test]
async fn sweep_removes_the_directories_it_emptied() {
    let root = temp_root("empty-dirs").await;
    let release = root.join("Some.Release");
    let movie = release.join("movie.mkv");
    let sample = release.join("Sample/sample.mkv");
    let subs = release.join("Subs/english.srt");
    let art = release.join("Subs/poster.png");
    for f in [&movie, &sample, &subs, &art] {
        touch(f).await;
    }

    let d = finished(
        &root,
        vec![
            file(1, movie.to_str().unwrap(), true),
            file(2, sample.to_str().unwrap(), false),
            file(3, subs.to_str().unwrap(), true),
            file(4, art.to_str().unwrap(), false),
        ],
    );
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(!sample.exists());
    assert!(
        !release.join("Sample").exists(),
        "a directory the sweep emptied goes with its contents"
    );
    assert!(!art.exists());
    assert!(subs.exists(), "a directory with something left in it stays");
    assert!(release.exists());

    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// The scope is the download, not the library. `dir` is a root shared
/// with everything else that ever landed there, so a sweep that walked it
/// would put every neighbouring release behind this filter on every
/// completion.
#[tokio::test]
async fn sweep_never_leaves_the_downloads_own_entries() {
    let root = temp_root("scope").await;
    let mine = root.join("Some.Release/movie.mkv");
    let theirs = root.join("Another.Release/cover.jpg");
    let loose = root.join("cover.jpg");
    for f in [&mine, &theirs, &loose] {
        touch(f).await;
    }

    let d = finished(&root, vec![file(1, mine.to_str().unwrap(), true)]);
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(mine.exists());
    assert!(theirs.exists(), "another download's tree is not in scope");
    assert!(loose.exists(), "nor is the root the download landed in");

    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// A file that was in the library before the download started is not the
/// download's to sweep, whatever it is called.
#[tokio::test]
async fn sweep_leaves_a_file_that_was_there_first() {
    let root = temp_root("preexisting").await;
    let poster = root.join("Show/poster.jpg");
    touch(&poster).await;
    let state = state_with_root(root.clone());
    let d = finished(&root, vec![file(1, poster.to_str().unwrap(), true)]);
    sweep_recorded(&state, &d, HashSet::from([poster.clone()])).await;

    assert!(
        poster.exists(),
        "a file that predates the download was swept"
    );
    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// A directory link inside a root still reaches somewhere else in the
/// library, and the file there is not this download's.
#[tokio::test]
async fn sweep_does_not_delete_through_a_linked_directory() {
    let root = temp_root("dir-symlink").await;
    let elsewhere = root.join("Another.Release");
    let poster = elsewhere.join("poster.jpg");
    touch(&poster).await;
    std::os::unix::fs::symlink(&elsewhere, root.join("Some.Release")).unwrap();

    let through_link = root.join("Some.Release/poster.jpg");
    let d = finished(&root, vec![file(1, through_link.to_str().unwrap(), false)]);
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(
        poster.exists(),
        "a file reached through a linked directory was deleted"
    );
    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// A path the torrent lists but aria2 never wrote may hold something else
/// by now, such as artwork a media server put there.
#[tokio::test]
async fn sweep_leaves_a_listed_path_aria2_never_wrote() {
    let root = temp_root("unwritten").await;
    let poster = root.join("Some.Release/poster.jpg");
    touch(&poster).await;

    let d = finished(
        &root,
        vec![File {
            completed_length: 0,
            ..file(1, poster.to_str().unwrap(), false)
        }],
    );
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(poster.exists(), "a file aria2 never wrote to was deleted");
    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// Links are read, never followed. A link is not a file this download
/// wrote, and resolving one would let a name inside the tree decide what
/// gets unlinked outside it.
#[tokio::test]
async fn sweep_does_not_follow_a_symlink_out_of_the_tree() {
    let root = temp_root("symlink").await;
    let release = root.join("Some.Release");
    let movie = release.join("movie.mkv");
    let target = root.join("keep.jpg");
    touch(&movie).await;
    touch(&target).await;
    let link = release.join("cover.jpg");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    let d = finished(
        &root,
        vec![
            file(1, movie.to_str().unwrap(), true),
            file(2, link.to_str().unwrap(), false),
        ],
    );
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(target.exists(), "a symlink's target must never be unlinked");
    assert!(
        tokio::fs::symlink_metadata(&link).await.is_ok(),
        "nor the link itself"
    );

    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// The containment boundary applies here exactly as it does to every
/// other delete in the service: a path aria2 reports is still just a
/// report, re-checked against the canonicalised roots before anything is
/// unlinked. Garbage sitting outside every configured root — a download
/// aria2 was pointed somewhere the roots do not cover — must be left
/// alone even though every other condition for deletion is met.
#[tokio::test]
async fn sweep_refuses_a_path_outside_every_root() {
    let root = temp_root("root-only").await;
    let elsewhere = temp_root("outside").await;
    let cover = elsewhere.join("Some.Release/cover.jpg");
    touch(&cover).await;

    let d = finished(&elsewhere, vec![file(1, cover.to_str().unwrap(), true)]);
    sweep_recorded(&state_with_root(root.clone()), &d, HashSet::new()).await;

    assert!(
        cover.exists(),
        "a path outside every configured root must never be deleted"
    );

    let _ = tokio::fs::remove_dir_all(&root).await;
    let _ = tokio::fs::remove_dir_all(&elsewhere).await;
}

/// The record outlives the process: after a restart, a garbage-named file
/// that was in the library before the download is still left alone (#62).
#[tokio::test]
async fn after_a_restart_the_sweep_still_leaves_a_file_that_was_there_first() {
    let root = temp_root("restart").await;
    let kept = root.join("state");
    tokio::fs::create_dir_all(&kept).await.unwrap();
    let poster = root.join("Show/poster.jpg");
    let spill = root.join("Show/sample.mkv");
    touch(&poster).await;
    touch(&spill).await;
    let d = finished(
        &root,
        vec![
            file(1, poster.to_str().unwrap(), true),
            file(2, spill.to_str().unwrap(), false),
        ],
    );

    // Before the restart: the add records what was there first.
    crate::state::Preexisting::load(Some(&kept))
        .await
        .record(&d.gid, HashSet::from([poster.clone()]))
        .await;

    // After it: a new process, the record read back.
    let mut state = state_with_root(root.clone());
    state.preexisting = crate::state::Preexisting::load(Some(&kept)).await;
    sweep(&state, &d).await;

    assert!(
        poster.exists(),
        "a file that predates the download was swept"
    );
    assert!(!spill.exists(), "the download's own garbage was left");
    let _ = tokio::fs::remove_dir_all(&root).await;
}

/// A record file that cannot be read, cut short by a crash or garbled, is
/// no record: every download in it is unknown, and nothing is swept.
#[tokio::test]
async fn an_unreadable_record_sweeps_nothing() {
    for (name, contents) in [
        ("garbled", &b"not json at all"[..]),
        (
            "truncated",
            &br#"{"files":{"gid1":["/x/poster.jpg"]},"ord"#[..],
        ),
    ] {
        let root = temp_root(&format!("unreadable-{name}")).await;
        let kept = root.join("state");
        tokio::fs::create_dir_all(&kept).await.unwrap();
        tokio::fs::write(kept.join("preexisting.json"), contents)
            .await
            .unwrap();
        let poster = root.join("Show/poster.jpg");
        touch(&poster).await;
        let d = finished(&root, vec![file(1, poster.to_str().unwrap(), true)]);

        let mut state = state_with_root(root.clone());
        state.preexisting = crate::state::Preexisting::load(Some(&kept)).await;
        sweep(&state, &d).await;

        assert!(poster.exists(), "a {name} record swept a file");
        let _ = tokio::fs::remove_dir_all(&root).await;
    }
}

/// A download with no record at all, as one added before the record was
/// kept, is not swept: its complete garbage may be files that were there.
#[tokio::test]
async fn a_download_with_no_record_is_not_swept() {
    let root = temp_root("unrecorded").await;
    let poster = root.join("Show/poster.jpg");
    touch(&poster).await;
    let d = finished(&root, vec![file(1, poster.to_str().unwrap(), true)]);
    sweep(&state_with_root(root.clone()), &d).await;
    assert!(poster.exists(), "a download with no record was swept");
    let _ = tokio::fs::remove_dir_all(&root).await;
}
