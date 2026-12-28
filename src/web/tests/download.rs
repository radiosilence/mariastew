use std::time::Duration;

use askamastar::View as _;

use crate::activity::Entry;
use crate::aria2::{self, File as Aria2File, Status};
use crate::web::routes::index::_download::*;

/// A torrent halfway through, which most of these draw and vary one field
/// of. Built through `Download::new` so a test cannot pin a combination
/// the conversion would never produce.
pub(super) fn moving() -> aria2::Download {
    aria2::Download {
        gid: "abc".to_string(),
        total_length: 1_073_741_824,
        completed_length: 536_870_912,
        download_speed: 1_048_576,
        connections: 1,
        num_seeders: 1,
        bittorrent_name: Some("Show.S01E01".to_string()),
        ..aria2::Download::fixture()
    }
}

pub(super) fn finished() -> aria2::Download {
    aria2::Download {
        completed_length: 1_073_741_824,
        download_speed: 0,
        ..moving()
    }
}

fn draw(d: &aria2::Download) -> String {
    draw_with(d, Vec::new(), false)
}

fn draw_with(d: &aria2::Download, log: Vec<Entry>, clearing: bool) -> String {
    Download::new(d, log, clearing, Duration::from_millis(100))
        .draw()
        .unwrap()
}

fn file(index: u32, path: &str, length: u64, completed_length: u64, selected: bool) -> Aria2File {
    Aria2File {
        index,
        path: path.to_string(),
        length,
        completed_length,
        selected,
    }
}

/// What a row shows without opening anything: all before its first disclosure.
fn in_the_open(html: &str) -> &str {
    &html[..html.find("<details").expect("a row has its details")]
}

/// A page is sent what differs from its last drawing, so a download drawn
/// twice from the same state must agree, or every tick would send it.
#[test]
fn a_download_drawn_twice_is_the_same_markup() {
    for d in [moving(), finished()] {
        assert_eq!(draw(&d), draw(&d));
    }
}

/// The marker comes off a resolving magnet's name, and nothing about the
/// row may claim the torrent arrived with its metadata: the
/// metadata pass reaches `Complete` when the torrent file arrives.
#[test]
fn a_resolved_metadata_pass_still_reads_as_a_torrent_that_has_not_started() {
    let html = draw(&aria2::Download {
        status: Status::Complete,
        bittorrent_name: Some("[METADATA]Show.S01E01".to_string()),
        total_length: 34_000,
        completed_length: 34_000,
        ..moving()
    });
    assert!(html.contains("Show.S01E01") && !html.contains("[METADATA]"));
    assert!(html.contains("finding peers"), "{html}");
    assert!(!html.contains("status ok"), "{html}");
    assert!(!html.contains("value=\""), "the bar claimed a percentage");
}

/// The two numbers that answer "will this be done tonight" sit in the
/// open, as a transfer the page moves between readings.
#[test]
fn a_row_shows_the_rate_and_the_time_left() {
    let html = draw(&moving());
    let open = in_the_open(&html);
    assert!(open.contains("data-kit-transfer"), "{open}");
    assert!(
        open.contains("512.0 MB") && open.contains("of 1.0 GB"),
        "{open}"
    );
    assert!(open.contains("1.0 MB/s"), "no rate: {open}");
    assert!(open.contains("9 min left"), "no time left: {open}");
}

/// Nothing is moving, so there is no rate to show and nothing to divide
/// the remaining bytes by, and the transfer stands still.
#[test]
fn an_idle_row_shows_neither_and_keeps_the_dash_in_the_readings() {
    let row = Download::new(&finished(), Vec::new(), false, Duration::from_millis(100));
    assert_eq!(row.rate, 0, "an idle row would move");
    let html = row.draw().unwrap();
    assert!(
        !in_the_open(&html).contains("B/s"),
        "an idle row still shows a rate: {html}"
    );
    assert!(html.contains("—"), "the readings lost their dash: {html}");
}

/// A hash check's bytes are hashed, not downloaded, so the bar follows
/// them without moving them at the download's rate.
#[test]
fn a_hash_check_stands_still_between_readings() {
    let d = aria2::Download {
        verified_length: Some(268_435_456),
        ..moving()
    };
    let row = Download::new(&d, Vec::new(), false, Duration::from_millis(100));
    assert_eq!((row.bytes, row.rate), (268_435_456, 0));
}

/// A row moves a reading for as long as the next takes to arrive: the
/// poll's sleep and the round trip that brought it.
#[test]
fn a_reading_moves_until_the_next_is_due() {
    let d = aria2::Download {
        read_in: Duration::from_millis(40),
        ..moving()
    };
    let row = Download::new(&d, Vec::new(), false, Duration::from_millis(100));
    assert_eq!(row.every, Duration::from_millis(140));
}

/// A resolving magnet has no size to move towards, but its rate still
/// tells a working one from a stuck one, and no bytes are drawn as
/// progress.
#[test]
fn a_resolving_magnet_waits_and_says_what_it_is_fetching() {
    let d = aria2::Download {
        total_length: 0,
        completed_length: 34_000,
        download_speed: 12_288,
        ..moving()
    };
    let row = Download::new(&d, Vec::new(), false, Duration::from_millis(100));
    assert_eq!((row.total, row.rate), (0, 12_288));
    let html = row.draw().unwrap();
    assert!(in_the_open(&html).contains("12.0 KB/s"), "{html}");
    assert!(
        !in_the_open(&html).contains("33.2 KB"),
        "bytes drawn as progress: {html}"
    );
}

#[test]
fn every_row_shows_its_destination() {
    let html = draw(&aria2::Download {
        dir: "/mnt/kontent/tv/Show/S01".to_string(),
        ..moving()
    });
    assert!(in_the_open(&html).contains("/mnt/kontent/tv/Show/S01"));
}

#[test]
fn the_details_carry_the_readings_a_percentage_cannot() {
    let html = draw(&aria2::Download {
        upload_length: 268_435_456,
        piece_length: 4_194_304,
        num_pieces: 256,
        info_hash: Some("d1e2f3a4b5c6".to_string()),
        ..moving()
    });
    for reading in ["256.0 MB", "0.50", "256 × 4.0 MB", "d1e2f3a4b5c6"] {
        assert!(html.contains(reading), "no {reading}: {html}");
    }
}

/// aria2 often leaves `errorMessage` empty; the code is always there.
#[test]
fn a_failure_with_no_message_still_explains_itself_from_the_code() {
    let html = draw(&aria2::Download {
        status: Status::Error,
        error_message: Some(String::new()),
        error_code: Some(9),
        ..moving()
    });
    assert!(html.contains("notice bad"), "no error notice: {html}");
    assert!(html.contains("aria2 code 9 — not enough disk space"));
    assert!(html.contains("gid abc"), "{html}");
}

#[test]
fn a_healthy_row_has_no_error_notice() {
    assert!(!draw(&moving()).contains("notice bad"));
}

#[test]
fn the_file_list_shows_what_was_kept_and_what_the_filter_refused() {
    let html = draw(&aria2::Download {
        files: vec![
            file(1, "/m/Nightfall/PACKGRP.nfo", 473, 0, false),
            file(2, "/m/Nightfall/Nightfall.Harbour.mp4", 1000, 500, true),
            file(3, "/m/Nightfall/Other/COVERART.jpg", 53_226, 0, false),
        ],
        ..moving()
    });
    assert!(html.contains("keeping 1 of 3"), "{html}");
    assert!(html.contains("2 skipped"), "{html}");
    assert!(html.contains("PACKGRP.nfo") && html.contains("COVERART.jpg"));
    assert!(html.contains("Nightfall.Harbour.mp4"));
}

#[test]
fn a_very_long_file_list_is_capped_and_says_how_many_it_left_out() {
    let files = (1..=40)
        .map(|i| file(i, &format!("/m/track{i}.flac"), 100, 0, true))
        .collect();
    let html = draw(&aria2::Download { files, ..moving() });
    assert!(html.contains("track24.flac"));
    assert!(!html.contains("track25.flac"));
    assert!(html.contains("and 16 more"), "{html}");
}

/// A log says when, in the reader's zone: the kit's `Time` carries UTC as
/// its text and the instant in `data-at` for the browser to rewrite.
#[test]
fn a_log_line_is_stamped_with_a_clock_time_the_browser_localises() {
    let html = draw_with(
        &moving(),
        vec![
            Entry {
                at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_754_646_731),
                message: "added".to_string(),
            },
            Entry {
                at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_754_646_853),
                message: "keeping 1 of 3 files".to_string(),
            },
        ],
        false,
    );
    assert!(html.contains(">09:52:11<"), "no UTC fallback: {html}");
    assert!(html.contains(r#"data-at="1754646731000""#), "{html}");
    assert!(html.find("added").unwrap() < html.find("keeping 1 of 3").unwrap());
}

/// A download already in aria2 when this pod started has no history here,
/// and an empty panel would read as the history having been lost.
#[test]
fn a_download_with_no_history_shows_no_log_panel() {
    assert!(!draw(&moving()).contains("log-abc"));
}

/// Both ask first. A finished download keeps every file, so its button says
/// "clear" and its question says the files stay; an unfinished one deletes
/// what it wrote, and says so.
#[test]
fn clearing_asks_first_and_says_what_becomes_of_the_files() {
    let done = draw(&finished());
    assert!(
        done.contains(">clear<") || done.contains("clear</"),
        "{done}"
    );
    assert!(done.contains("data-ask"), "{done}");
    assert!(done.contains("the files stay"), "{done}");

    let unfinished = draw(&moving());
    assert!(unfinished.contains("cancel &#38; delete"), "{unfinished}");
    assert!(unfinished.contains("data-ask"), "{unfinished}");
}

/// A row offers each control once, which only counting sees: a block
/// nested inside its own branch would ship two Pause buttons.
#[test]
fn a_row_offers_each_control_once() {
    for d in [
        finished(),
        moving(),
        aria2::Download {
            status: Status::Paused,
            ..moving()
        },
    ] {
        let html = draw(&d);
        for control in ["/pause\"", "/resume\"", "/remove\""] {
            assert!(
                html.matches(control).count() <= 1,
                "a row repeats {control}: {html}"
            );
        }
        assert_eq!(html.matches("/remove\"").count(), 1, "{html}");
    }
}

/// While aria2 is asked to let go, the row says so and offers nothing to
/// press.
#[test]
fn a_row_being_cleared_says_so_and_offers_nothing_to_press() {
    let html = draw_with(&finished(), Vec::new(), true);
    assert!(html.contains("clearing"), "{html}");
    assert!(!html.contains("data-url"), "{html}");
    assert!(!html.contains("status ok"), "{html}");
}
