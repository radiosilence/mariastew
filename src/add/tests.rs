use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::routing::post;

use super::*;
use crate::config::{Config, Root};

/// What the mock answers for `aria2.tellStatus` on the metadata gid.
#[derive(Clone)]
pub(crate) enum MetadataOutcome {
    /// No `followedBy` ever appears.
    NeverResolves,
    /// The metadata resolves into `child_gid`, listing `child_files`.
    ResolvesWithChild {
        child_gid: String,
        child_files: serde_json::Value,
    },
}

#[derive(Clone)]
struct MockAria2 {
    calls: Arc<Mutex<Vec<String>>>,
    change_option_calls: Arc<Mutex<Vec<serde_json::Value>>>,
    metadata_add_result: Arc<serde_json::Value>,
    metadata_outcome: MetadataOutcome,
    /// How aria2 hands the followed download over: "paused" under
    /// `--pause-metadata`, "active" without it.
    child_status: &'static str,
    /// `unpause` calls refused before one is accepted.
    unpause_refusals: Arc<Mutex<u32>>,
    /// Every URI `addUri` has been given.
    added_uris: Arc<Mutex<Vec<String>>>,
}

fn download_result(gid: &str, status: &str, files: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"result": {
        "gid": gid,
        "status": status,
        "totalLength": "100",
        "completedLength": "0",
        "downloadSpeed": "0",
        "uploadSpeed": "0",
        "connections": "0",
        "dir": "/mnt/kontent/movies",
        "files": files,
    }})
}

async fn rpc(
    State(mock): State<MockAria2>,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let method = body["method"].as_str().unwrap_or_default().to_string();
    mock.calls.lock().unwrap().push(method.clone());
    let seen_before = method == "aria2.addUri" && {
        let uri = body["params"][0][0]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let mut added = mock.added_uris.lock().unwrap();
        let seen = added.contains(&uri);
        added.push(uri);
        seen
    };
    let response = match method.as_str() {
        // One `addUri` for a magnet's whole life: a second is the
        // duplicate-infohash bug back.
        "aria2.addUri" if seen_before => {
            panic!("a second addUri means the duplicate-infohash bug is back")
        }
        "aria2.addUri" => (*mock.metadata_add_result).clone(),
        "aria2.pause" => panic!("finish must not pause anything itself"),
        "aria2.unpause" => {
            let mut refusals = mock.unpause_refusals.lock().unwrap();
            if *refusals > 0 {
                *refusals -= 1;
                serde_json::json!({"error": {
                    "code": 1,
                    "message": "GID#child-gid cannot be unpaused now",
                }})
            } else {
                serde_json::json!({"result": "OK"})
            }
        }
        "aria2.tellStatus" => {
            let gid = body["params"][0].as_str().unwrap_or_default();
            match (&mock.metadata_outcome, gid) {
                (MetadataOutcome::NeverResolves, _) => {
                    download_result("metadata-gid", "active", serde_json::json!([]))
                }
                (
                    MetadataOutcome::ResolvesWithChild {
                        child_gid,
                        child_files,
                    },
                    g,
                ) if g == child_gid => {
                    download_result(child_gid, mock.child_status, child_files.clone())
                }
                (MetadataOutcome::ResolvesWithChild { child_gid, .. }, _) => {
                    let mut result =
                        download_result("metadata-gid", "complete", serde_json::json!([]));
                    result["result"]["followedBy"] = serde_json::json!([child_gid.clone()]);
                    result
                }
            }
        }
        "aria2.changeOption" => {
            mock.change_option_calls.lock().unwrap().push(body.clone());
            serde_json::json!({"result": "OK"})
        }
        "aria2.forceRemove" | "aria2.removeDownloadResult" => {
            serde_json::json!({"result": "OK"})
        }
        other => panic!("unexpected aria2 method in test: {other}"),
    };
    let mut envelope = serde_json::json!({"jsonrpc": "2.0", "id": "mariastew"});
    envelope
        .as_object_mut()
        .unwrap()
        .extend(response.as_object().unwrap().clone());
    Json(envelope)
}

pub(crate) struct Mock {
    pub(crate) url: String,
    pub(crate) calls: Arc<Mutex<Vec<String>>>,
    change_option_calls: Arc<Mutex<Vec<serde_json::Value>>>,
}

pub(crate) async fn mock_server(
    metadata_add_result: serde_json::Value,
    metadata_outcome: MetadataOutcome,
) -> Mock {
    mock_server_with(metadata_add_result, metadata_outcome, "paused", 0).await
}

async fn mock_server_with(
    metadata_add_result: serde_json::Value,
    metadata_outcome: MetadataOutcome,
    child_status: &'static str,
    unpause_refusals: u32,
) -> Mock {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let change_option_calls = Arc::new(Mutex::new(Vec::new()));
    let mock = MockAria2 {
        calls: calls.clone(),
        change_option_calls: change_option_calls.clone(),
        metadata_add_result: Arc::new(metadata_add_result),
        metadata_outcome,
        child_status,
        unpause_refusals: Arc::new(Mutex::new(unpause_refusals)),
        added_uris: Arc::new(Mutex::new(Vec::new())),
    };
    let app = axum::Router::new().route("/", post(rpc)).with_state(mock);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    Mock {
        url: format!("http://{addr}/"),
        calls,
        change_option_calls,
    }
}

/// The service against `url`, with one root at `/mnt/kontent/movies`.
pub(crate) fn state(url: String) -> AppState {
    let mut s = AppState::fixture(url);
    s.config = Arc::new(Config {
        aria2_rpc_url: s.config.aria2_rpc_url.clone(),
        roots: vec![Root {
            name: "movies".to_string(),
            path: std::path::PathBuf::from("/mnt/kontent/movies"),
        }],
        ..Config::fixture()
    });
    s
}

const MAGNET: &str = "magnet:?xt=urn:btih:abc";
const DIR: &str = "/mnt/kontent/movies";

async fn wait_for_calls(calls: &Mutex<Vec<String>>, expected: usize) {
    for _ in 0..200 {
        if calls.lock().unwrap().len() >= expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!(
        "timed out waiting for {expected} calls, saw {:?}",
        calls.lock().unwrap()
    );
}

fn resolves(child_files: serde_json::Value) -> MetadataOutcome {
    MetadataOutcome::ResolvesWithChild {
        child_gid: "child-gid".to_string(),
        child_files,
    }
}

/// The request waits for one `addUri` and nothing else: a browser does
/// not hold a POST open for a metadata poll (production saw
/// `NS_BINDING_ABORTED` around two seconds).
#[tokio::test]
async fn starting_returns_before_the_metadata_resolves() {
    let mock = mock_server(
        serde_json::json!({"result": "metadata-gid"}),
        MetadataOutcome::NeverResolves,
    )
    .await;
    let state = state(mock.url);
    tokio::time::timeout(
        Duration::from_millis(500),
        start(&state, "tester", MAGNET, DIR),
    )
    .await
    .expect("start must return promptly")
    .expect("aria2 took the magnet");
}

/// The selection is read from the download `follow-torrent` spawned, not
/// the metadata gid's own single-entry list. The video at index 2 and a
/// nested `Other/` entry are the case that went wrong before.
#[tokio::test]
async fn the_selection_is_read_from_the_followed_downloads_file_list() {
    let child_files = serde_json::json!([
        {"index": "1", "path": "/mnt/kontent/movies/Nightfall Harbour (1994) [1080p]/PACKGRP.nfo", "length": "473", "selected": "true"},
        {"index": "2", "path": "/mnt/kontent/movies/Nightfall Harbour (1994) [1080p]/Nightfall.Harbour.1994.1080p.BrRip.x264.QUARRY.mp4", "length": "1932735283", "selected": "true"},
        {"index": "3", "path": "/mnt/kontent/movies/Nightfall Harbour (1994) [1080p]/Other/COVERART.jpg", "length": "53226", "selected": "true"},
    ]);
    let mock = mock_server(
        serde_json::json!({"result": "metadata-gid"}),
        resolves(child_files),
    )
    .await;
    let state = state(mock.url);
    start(&state, "tester", MAGNET, DIR).await.unwrap();

    wait_for_calls(&mock.calls, 6).await;
    assert_eq!(
        mock.calls.lock().unwrap().as_slice(),
        [
            "aria2.addUri",
            "aria2.tellStatus",
            "aria2.removeDownloadResult",
            "aria2.tellStatus",
            "aria2.changeOption",
            "aria2.unpause",
        ]
    );
    let change_option_calls = mock.change_option_calls.lock().unwrap();
    assert_eq!(change_option_calls.len(), 1);
    let params = &change_option_calls[0]["params"];
    assert_eq!(params[0], "child-gid");
    assert_eq!(params[1]["select-file"], "2");
    assert_eq!(params[1]["dir"], DIR);
}

/// The account of an add is written under the gid that resolves the
/// magnet, which leaves every list the moment the real download exists.
#[tokio::test]
async fn the_history_of_an_add_follows_the_download_it_produced() {
    let child_files = serde_json::json!([
        {"index": "1", "path": "/mnt/kontent/movies/movie.mkv", "length": "100", "selected": "true"},
        {"index": "2", "path": "/mnt/kontent/movies/PACKGRP.nfo", "length": "473", "selected": "true"},
    ]);
    let mock = mock_server(
        serde_json::json!({"result": "metadata-gid"}),
        resolves(child_files),
    )
    .await;
    let state = state(mock.url);
    start(&state, "tester", MAGNET, DIR).await.unwrap();
    wait_for_calls(&mock.calls, 6).await;

    let messages: Vec<String> = state
        .activity
        .entries("child-gid")
        .into_iter()
        .map(|e| e.message)
        .collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("added — destination /mnt/kontent/movies")),
        "the child lost what was recorded before it existed: {messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("keeping 1 of 2 files, skipping 1")),
        "the filter's decision is not in the log: {messages:?}"
    );
}

/// An aria2 started without `--pause-metadata` hands the child over
/// running, and unpausing that is refused, so the child's own status
/// decides.
#[tokio::test]
async fn a_child_aria2_handed_over_running_is_not_unpaused() {
    let child_files = serde_json::json!([
        {"index": "1", "path": "/mnt/kontent/movies/movie.mkv", "length": "100", "selected": "true"},
    ]);
    let mock = mock_server_with(
        serde_json::json!({"result": "metadata-gid"}),
        resolves(child_files),
        "active",
        0,
    )
    .await;
    let state = state(mock.url);
    start(&state, "tester", MAGNET, DIR).await.unwrap();

    wait_for_calls(&mock.calls, 5).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        mock.calls.lock().unwrap().as_slice(),
        [
            "aria2.addUri",
            "aria2.tellStatus",
            "aria2.removeDownloadResult",
            "aria2.tellStatus",
            "aria2.changeOption",
        ],
        "a child that was never paused must not be unpaused"
    );
}

/// aria2 refuses to unpause a group until it has finished stopping, so a
/// single attempt loses a race and leaves the download stopped for good.
#[tokio::test]
async fn an_unpause_aria2_is_not_ready_for_is_asked_again() {
    let child_files = serde_json::json!([
        {"index": "1", "path": "/mnt/kontent/movies/movie.mkv", "length": "100", "selected": "true"},
    ]);
    let mock = mock_server_with(
        serde_json::json!({"result": "metadata-gid"}),
        resolves(child_files),
        "paused",
        2,
    )
    .await;
    let state = state(mock.url);
    start(&state, "tester", MAGNET, DIR).await.unwrap();

    wait_for_calls(&mock.calls, 8).await;
    assert_eq!(
        mock.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|m| *m == "aria2.unpause")
            .count(),
        3,
        "the add gave up on its own pause"
    );
}

/// An all-garbage torrent cannot be narrowed to anything. Left paused with
/// no selection, `resume` would adopt it, so it is removed instead.
#[tokio::test]
async fn an_all_garbage_torrent_is_removed_rather_than_left_to_be_adopted() {
    let child_files = serde_json::json!([
        {"index": "1", "path": "/mnt/kontent/movies/PACKGRP.nfo", "length": "473", "selected": "true"},
        {"index": "2", "path": "/mnt/kontent/movies/cover.jpg", "length": "900", "selected": "true"},
    ]);
    let mock = mock_server(
        serde_json::json!({"result": "metadata-gid"}),
        resolves(child_files),
    )
    .await;
    let state = state(mock.url);
    start(&state, "tester", MAGNET, DIR).await.unwrap();

    wait_for_calls(&mock.calls, 6).await;
    let calls = mock.calls.lock().unwrap();
    assert!(
        calls.iter().any(|m| m == "aria2.forceRemove"),
        "the torrent was left for resume to adopt: {calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|m| m == "aria2.changeOption" || m == "aria2.unpause"),
        "an all-garbage torrent was narrowed or released: {calls:?}"
    );
}

#[tokio::test]
async fn an_infohash_aria2_already_holds_is_refused_as_listed() {
    let mock = mock_server(
        serde_json::json!({"error": {"code": 1, "message": "InfoHash abc is already registered."}}),
        MetadataOutcome::NeverResolves,
    )
    .await;
    let state = state(mock.url);
    assert_eq!(
        start(&state, "tester", MAGNET, DIR).await,
        Err(Refused::AlreadyListed)
    );
}

#[test]
fn a_magnet_link_is_accepted_and_anything_else_is_not() {
    assert!(is_magnet("magnet:?xt=urn:btih:abc123"));
    assert!(!is_magnet("http://example.com/foo.torrent"));
    assert!(!is_magnet("foo.torrent"));
    assert!(!is_magnet(""));
}

#[test]
fn already_registered_is_recognised_by_aria2s_own_wording() {
    assert!(is_already_registered(
        "InfoHash abcd1234 is already registered."
    ));
    assert!(!is_already_registered("connection refused"));
}

#[test]
fn magnet_infohash_reads_the_btih_parameter_and_stops_at_the_next_one() {
    assert_eq!(
        magnet_infohash("magnet:?xt=urn:btih:ABCD1234&dn=Some.Show"),
        Some("ABCD1234")
    );
    assert_eq!(magnet_infohash("magnet:?dn=no-hash-here"), None);
}
