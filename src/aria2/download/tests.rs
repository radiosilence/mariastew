use super::*;

fn download(status: Status) -> Download {
    Download {
        status,
        ..Download::fixture()
    }
}

#[test]
fn the_total_is_unknown_at_zero() {
    let mut d = download(Status::Active);
    d.total_length = 0;
    assert_eq!(d.progress_totals(), (0, 0));
}

#[test]
fn progress_is_the_completed_bytes_of_the_total() {
    let mut d = download(Status::Active);
    d.total_length = 200;
    d.completed_length = 50;
    assert_eq!(d.progress_totals(), (200, 50));
}

#[test]
fn health_errored() {
    let mut d = download(Status::Error);
    d.total_length = 100;
    assert_eq!(d.health(), Health::Errored);
}

#[test]
fn health_paused() {
    let mut d = download(Status::Paused);
    d.total_length = 100;
    assert_eq!(d.health(), Health::Paused);
}

#[test]
fn health_complete() {
    let mut d = download(Status::Complete);
    d.total_length = 100;
    d.completed_length = 100;
    assert_eq!(d.health(), Health::Complete);
}

/// An unresolved magnet is one state, whatever its connection count is
/// doing. Splitting on `connections` was tried against a real dead magnet
/// and the count oscillated 0↔4 every few seconds off DHT peers that had
/// never heard of the infohash — see the note on `Health::Resolving`. A
/// state that changes twice a minute while nothing happens is worse than
/// no state at all, because it also floods the activity log.
#[test]
fn health_resolving_does_not_flap_with_the_connection_count() {
    let mut d = download(Status::Active);
    assert_eq!(d.health(), Health::Resolving);
    d.connections = 4;
    assert_eq!(d.health(), Health::Resolving);
    d.connections = 0;
    assert_eq!(d.health(), Health::Resolving);
}

/// A download aria2 has parked behind `maxConcurrentDownloads` has no
/// traffic and no peers, which every branch below `Waiting` would read as
/// a dead swarm.
#[test]
fn health_queued_rather_than_diagnosed_as_a_dead_swarm() {
    let mut d = download(Status::Waiting);
    d.total_length = 100;
    assert_eq!(d.health(), Health::Queued);
}

/// A hash check also shows zero speed with peers connected — "stalled"
/// under the traffic branches, and the one state where nothing is wrong
/// and there is nothing to do but wait.
#[test]
fn health_verifying_outranks_the_traffic_reading_it_would_otherwise_get() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.connections = 2;
    d.verified_length = Some(0);
    assert_eq!(d.health(), Health::Verifying);

    d.verified_length = None;
    d.verify_integrity_pending = true;
    assert_eq!(d.health(), Health::Verifying);
}

/// The case the check matters most in. aria2 counts every piece in the
/// control file as complete before it starts hashing them, so a restored
/// seeding torrent reads as fully downloaded for the whole check, which is
/// the longest wait a deploy has.
#[test]
fn health_verifying_outranks_a_completion_aria2_has_not_rechecked_yet() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.completed_length = 100;
    d.verified_length = Some(30);
    assert_eq!(d.health(), Health::Verifying);

    d.verified_length = None;
    assert_eq!(d.health(), Health::Complete);
}

/// The bar has to follow the check, because nothing else about the
/// download moves while one runs: the byte counters are already at their
/// final value and `verifiedLength` is the only thing climbing.
#[test]
fn the_bar_follows_the_hash_check_while_one_is_running() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.completed_length = 100;

    d.verified_length = Some(30);
    assert_eq!(d.progress_totals(), (100, 30));

    // aria2 hashes whole pieces, so a selective torrent can verify past
    // the size of the files it chose. A saturated bar beats one at 140%.
    d.verified_length = Some(140);
    assert_eq!(d.progress_totals(), (100, 100));

    d.verified_length = None;
    assert_eq!(d.progress_totals(), (100, 100));
}

#[test]
fn ratio_is_uploaded_over_downloaded_and_absent_before_anything_downloaded() {
    let mut d = download(Status::Active);
    assert_eq!(d.ratio(), None);
    d.total_length = 1000;
    d.completed_length = 500;
    d.upload_length = 250;
    assert_eq!(d.ratio(), Some(0.5));
}

/// The reason the table exists: aria2 routinely leaves `errorMessage`
/// empty, and the code is the only thing left to explain the failure.
#[test]
fn the_error_codes_worth_explaining_have_words() {
    assert_eq!(error_code_meaning(9), Some("not enough disk space"));
    assert_eq!(error_code_meaning(27), Some("the magnet link is bad"));
    assert_eq!(error_code_meaning(9999), None);
}

#[test]
fn health_moving() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.download_speed = 10;
    assert_eq!(d.health(), Health::Moving);
}

#[test]
fn health_choked() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.connections = 2;
    assert_eq!(d.health(), Health::Choked);
}

#[test]
fn health_blocked() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.num_seeders = 3;
    assert_eq!(d.health(), Health::Blocked);
}

#[test]
fn health_dead() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    assert_eq!(d.health(), Health::Dead);
}

#[test]
fn is_finished_when_a_seeding_torrent_is_still_marked_active() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.completed_length = 100;
    assert!(d.is_finished());
}

fn file(index: u32, length: u64, completed_length: u64, selected: bool) -> File {
    File {
        index,
        path: format!("/downloads/file{index}"),
        length,
        completed_length,
        selected,
    }
}

/// The bug live evidence exposed: aria2 does not shrink `total_length` to
/// a `select-file` selection, so `total_length`/`completed_length` stay
/// the whole torrent's numbers even once every selected file has fully
/// arrived. A 4K release with a finished film and two never-downloaded
/// deselected bytes-worth of junk would otherwise sit at "not finished"
/// forever.
#[test]
fn is_finished_when_every_selected_file_is_even_though_deselected_ones_are_not() {
    let mut d = download(Status::Active);
    d.total_length = 1100; // whole torrent: the 1000-byte film + 100 bytes of junk
    d.completed_length = 1000; // only the film ever arrived
    d.files = vec![
        file(1, 1000, 1000, true), // selected, fully downloaded
        file(2, 100, 0, false),    // deselected, never downloaded
    ];
    assert!(d.is_finished());
}

#[test]
fn is_not_finished_while_a_selected_file_is_still_incomplete() {
    let mut d = download(Status::Active);
    d.total_length = 1000;
    d.completed_length = 500;
    d.files = vec![file(1, 1000, 500, true)];
    assert!(!d.is_finished());
}

/// A file `select-file` left out is irrelevant to "finished" no matter
/// how far along its own accidental piece-boundary spillover got —
/// see `library::sweep` for what happens to it instead.
#[test]
fn a_fully_spilled_over_deselected_file_does_not_make_an_incomplete_selection_finished() {
    let mut d = download(Status::Active);
    d.total_length = 1100;
    d.completed_length = 600;
    d.files = vec![
        file(1, 1000, 500, true), // selected, half done
        file(2, 100, 100, false), // deselected, fully spilled over anyway
    ];
    assert!(!d.is_finished());
}

#[test]
fn progress_is_computed_from_selected_files_only() {
    let mut d = download(Status::Active);
    d.total_length = 1100;
    d.completed_length = 500;
    d.files = vec![
        file(1, 1000, 500, true), // 50% of the only file that counts
        file(2, 100, 100, false), // fully arrived, but not selected
    ];
    assert_eq!(d.progress_totals(), (1000, 500));
}

#[test]
fn progress_falls_back_to_the_aggregate_when_nothing_is_selected_yet() {
    let mut d = download(Status::Active);
    d.total_length = 100;
    d.completed_length = 25;
    assert_eq!(d.progress_totals(), (100, 25));
}

/// A magnet whose metadata has fully arrived, as aria2 reports it just
/// before `follow-torrent` spawns the real download: `Complete`, with one
/// file — itself — every byte of which is in.
fn resolved_metadata_pass() -> Download {
    let mut d = download(Status::Complete);
    d.bittorrent_name = Some("[METADATA]Some.Show.S01".to_string());
    d.total_length = 34_000;
    d.completed_length = 34_000;
    d.files = vec![file(1, 34_000, 34_000, true)];
    d.download_speed = 34_000;
    d.upload_length = 1_000;
    d
}

/// A metadata pass reaches `Complete` when the torrent *file* arrives,
/// and none of the readings below may answer as though the torrent had:
/// the badge would go green and say "downloaded", and `notify`'s watcher,
/// whose terminal test is this same `is_finished`, would announce a
/// finished download and sweep a directory nothing had been written to.
#[test]
fn a_resolved_metadata_pass_is_not_a_finished_torrent() {
    let d = resolved_metadata_pass();
    assert!(!d.is_finished());
    assert_eq!(d.health(), Health::Resolving);
}

/// Its 34 KB are the torrent file's, so there is nothing yet to measure
/// and nothing is what these say — which the row renders as a waiting
/// bar with nothing counting down.
#[test]
fn a_metadata_passes_own_bytes_are_not_the_torrents_progress() {
    let d = resolved_metadata_pass();
    assert_eq!(d.progress_totals(), (0, 0));
    assert_eq!(d.ratio(), None);
}

/// The magnet's own title, which is the only part of `[METADATA]<dn>`
/// worth showing — see `display_name`.
#[test]
fn a_metadata_pass_is_named_after_the_torrent_it_will_become() {
    assert_eq!(resolved_metadata_pass().display_name(), "Some.Show.S01");
    let mut d = download(Status::Active);
    d.bittorrent_name = Some("Some.Show.S01".to_string());
    assert_eq!(d.display_name(), "Some.Show.S01");
}

#[test]
fn name_falls_back_to_the_first_files_basename_then_the_gid() {
    let mut d = download(Status::Active);
    assert_eq!(d.name(), "gid1");

    d.files.push(File {
        index: 1,
        path: "/downloads/Show/S01E01.mkv".to_string(),
        length: 0,
        completed_length: 0,
        selected: true,
    });
    assert_eq!(d.name(), "S01E01.mkv");

    d.bittorrent_name = Some("Show S01".to_string());
    assert_eq!(d.name(), "Show S01");
}

#[test]
fn a_selective_torrents_rate_is_scaled_to_its_chosen_share() {
    let mut d = download(Status::Active);
    d.total_length = 1000;
    d.download_speed = 100;
    d.files = vec![file(1, 250, 0, true), file(2, 750, 0, false)];
    assert_eq!(d.progress_rate(), 25);
    d.files[1].selected = true;
    assert_eq!(d.progress_rate(), 100);
}

/// aria2 marks the metadata-only pass with this literal prefix for as
/// long as it exists.
#[test]
fn metadata_only_rows_are_recognised_by_name_and_real_ones_are_not() {
    let metadata = Download {
        status: Status::Complete,
        bittorrent_name: Some("[METADATA]Some.Show.S01".to_string()),
        ..Download::fixture()
    };
    assert!(metadata.is_metadata());

    let real = Download {
        bittorrent_name: Some("Some.Show.S01".to_string()),
        ..metadata
    };
    assert!(!real.is_metadata());
}

/// Each wait before the first byte has a different answer to "should I
/// wait or fix this", so each says which it is.
#[test]
fn each_wait_before_the_first_byte_says_which_it_is() {
    assert_eq!(Health::Resolving.word(), "finding peers");
    assert_eq!(Health::Queued.word(), "queued");
    assert_eq!(Health::Verifying.word(), "checking files");
}
