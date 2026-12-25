use std::time::Duration;

use askamastar::View as _;
use futures_util::StreamExt as _;

use super::download::moving;
use crate::activity::Activity;
use crate::aria2;
use crate::poll::Snapshot;
use crate::state::AppState;
use crate::web::routes::index::*;

#[test]
fn an_empty_list_says_so_and_an_unreachable_service_is_not_an_empty_list() {
    let state = AppState::fixture(String::new());
    let empty = DownloadsView::of(&state, Some(&[])).draw().unwrap();
    assert!(empty.contains("nothing downloading"), "{empty}");
    let down = DownloadsView::of(&state, None).draw().unwrap();
    assert!(down.contains("service is unreachable"), "{down}");
    assert!(!down.contains("nothing downloading"));
}

fn signed_in(session: &str) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::get(Downloads::at().to_string())
        .header("datastar-request", "true")
        .header("last-event-id", "")
        .header(
            axum::http::header::COOKIE,
            format!("{}={session}", crate::auth::cookie::SESSION_COOKIE),
        )
        .body(axum::body::Body::empty())
        .unwrap()
}

async fn page_stream(state: &AppState) -> (String, axum::body::BodyDataStream) {
    page_stream_for(state, Duration::from_secs(60)).await
}

/// The same, signed in for `ttl`.
async fn page_stream_for(state: &AppState, ttl: Duration) -> (String, axum::body::BodyDataStream) {
    use tower::ServiceExt as _;
    let session = state.sessions.create("tester", ttl).await;
    let response = crate::web::router(state.clone())
        .oneshot(signed_in(&session))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    (session, response.into_body().into_data_stream())
}

/// All that is sent for one change, the last event of which has the page's
/// version, or `None` once the stream has ended.
async fn said(stream: &mut axum::body::BodyDataStream) -> Option<String> {
    let mut said = String::new();
    while !said.contains("\nid: ") {
        let next = tokio::time::timeout(Duration::from_secs(2), stream.next()).await;
        let bytes = next.expect("the stream says something or ends")?.unwrap();
        said.push_str(std::str::from_utf8(&bytes).unwrap());
    }
    Some(said)
}

/// 20 downloads of 24 files each, of which one has fetched `bytes` of a file.
fn twenty(bytes: u64) -> Snapshot {
    let file = |index: u32| aria2::File {
        index,
        path: format!("/mnt/kontent/tv/Show/Show.S01E{index:02}.mkv"),
        length: 44_739_242,
        completed_length: 22_369_621,
        selected: true,
    };
    let download = |n: u32| aria2::Download {
        gid: format!("gid{n}"),
        files: (1..=24).map(file).collect(),
        ..moving()
    };
    let mut downloads: Vec<_> = (0..20).map(download).collect();
    downloads[7].completed_length += bytes;
    downloads[7].files[0].completed_length = bytes;
    Snapshot::new(Some(downloads))
}

/// The `id`s of what is `said`, those inside another included.
fn ids(said: &str) -> Vec<&str> {
    let after = said.split(" id=\"").skip(1);
    after
        .filter_map(|rest| Some(rest.split_once('"')?.0))
        .collect()
}

/// What it costs that one download of 20 moves: that one is read and drawn, and
/// its bar and the bar of its file are sent. Something is noted of each
/// beforehand that no page is told of, so whatever else was read would be sent
/// for that.
#[tokio::test]
async fn a_download_that_moves_is_all_that_is_read_and_its_bars_are_all_that_is_sent() {
    let state = AppState {
        activity: Activity::default(),
        ..AppState::fixture(String::new())
    };
    state.poll.publish(twenty(0));
    let (_, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.unwrap().contains("</body>"));

    state.poll.publish(twenty(20_000_000));
    let sent = said(&mut stream).await.unwrap();
    assert_eq!(ids(&sent), ["moved-gid7", "file-gid7-1"], "{sent}");

    for n in 0..20 {
        state.activity.record(&format!("gid{n}"), "told to nobody");
    }
    state.poll.publish(twenty(30_000_000));
    let sent = said(&mut stream).await.unwrap();
    assert_eq!(sent.matches("told to nobody").count(), 1, "{sent}");
    assert!(ids(&sent).iter().all(|id| id.contains("gid7")), "{sent}");
}

/// Its place, its bar and its buttons are the page's to draw once it is listed.
#[tokio::test]
async fn a_download_that_comes_or_goes_changes_the_list() {
    let state = AppState::fixture(String::new());
    let other = || aria2::Download {
        gid: "other".to_string(),
        ..moving()
    };
    state.poll.publish(Snapshot::new(Some(vec![moving()])));
    let (_, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.unwrap().contains("dl-abc"));
    let both = Snapshot::new(Some(vec![moving(), other()]));
    state.poll.publish(both);
    let sent = said(&mut stream).await.unwrap();
    assert!(ids(&sent).contains(&"dl-other"), "{sent}");
    assert!(!ids(&sent).contains(&"dl-abc"), "{sent}");
    state.poll.publish(Snapshot::new(Some(vec![other()])));
    let sent = said(&mut stream).await.unwrap();
    assert!(
        sent.contains("mode remove") && sent.contains("dl-abc"),
        "{sent}"
    );
}

/// What aria2 has not been heard to do yet shows at once.
#[tokio::test]
async fn a_download_being_cleared_says_so() {
    let state = AppState::fixture(String::new());
    state.poll.publish(Snapshot::new(Some(vec![moving()])));
    let (_, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.is_some());
    state.clearing.begin("abc");
    let sent = said(&mut stream).await.unwrap();
    assert!(
        sent.contains("clearing") && sent.contains("dl-abc"),
        "{sent}"
    );
}

/// An outage is the poller's to find, once for every page. A page that
/// asked for itself would be answered here, and draw the list.
#[tokio::test]
async fn a_page_open_in_an_outage_does_not_ask_aria2() {
    let url = crate::web::escaping::aria2("/srv".to_string()).await;
    let state = AppState::fixture(url);
    state.poll.publish(Snapshot::new(None));
    let (_, mut stream) = page_stream(&state).await;
    let sent = said(&mut stream).await.unwrap();
    assert!(sent.contains("service is unreachable"), "{sent}");
}

#[tokio::test]
async fn one_failed_answer_leaves_the_list_as_it_was_last_known() {
    let state = AppState::fixture(String::new());
    let known = Snapshot::new(Some(vec![moving()]));
    state.poll.publish(known);
    let stale = state.config.poll_interval + FRESH;
    tokio::time::sleep(stale + Duration::from_millis(50)).await;
    let (_, mut stream) = page_stream(&state).await;
    let sent = said(&mut stream).await.unwrap();
    assert!(sent.contains("dl-abc"), "{sent}");
    assert!(!sent.contains("service is unreachable"), "{sent}");
}

#[tokio::test]
async fn signing_out_elsewhere_ends_the_stream() {
    let state = AppState::fixture(String::new());
    state.poll.publish(Snapshot::new(Some(Vec::new())));
    let (session, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.is_some());
    state.sessions.delete(&session).await;
    state.poll.publish(Snapshot::new(Some(vec![moving()])));
    assert!(said(&mut stream).await.is_none());
}

/// Nobody tells of a session that lapses, and the page is not to be sent
/// anything after it.
#[tokio::test]
async fn a_session_that_lapses_ends_the_stream() {
    let state = AppState::fixture(String::new());
    state.poll.publish(Snapshot::new(Some(Vec::new())));
    let (_, mut stream) = page_stream_for(&state, Duration::from_millis(700)).await;
    assert!(said(&mut stream).await.is_some());
    assert!(said(&mut stream).await.is_none());
}

/// How long that takes and how much is sent:
/// `cargo test --release costs -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "a measurement, which asserts nothing"]
async fn what_a_moving_download_costs() {
    let state = AppState::fixture(String::new());
    state.poll.publish(twenty(0));
    let (_, mut stream) = page_stream(&state).await;
    let page = said(&mut stream).await.unwrap();
    let (mut took, mut sent) = (Vec::new(), 0);
    for n in 1..=40 {
        // Longer than changes are held together for, so each is sent as it comes.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let began = std::time::Instant::now();
        state.poll.publish(twenty(n * 500_000));
        sent = said(&mut stream).await.unwrap().len();
        took.push(began.elapsed());
    }
    took.sort_unstable();
    println!("page {} B, change {sent} B in {:?}", page.len(), took[20]);
}
