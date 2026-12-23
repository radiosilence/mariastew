use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::routing::post;

use super::*;

#[test]
fn not_found_is_recognised_by_aria2s_own_wording() {
    assert!(is_not_found("GID 2089b05ecca3d829 is not found"));
    assert!(is_not_found("No such download for GID#2089b05ecca3d829"));
    assert!(!is_not_found("connection refused"));
}

/// An aria2 that refuses the removal calls the way the real one does:
/// `remove` only for a download it is still running, and
/// `removeDownloadResult` only for one it has already stopped, and it does
/// not move between those the instant it is asked. The mock in
/// `scripts/mock-aria2.ts` deletes on any of them and so could never show
/// this.
#[derive(Clone)]
struct MockAria2 {
    /// `None` once aria2 has forgotten it.
    status: Arc<Mutex<Option<&'static str>>>,
    /// `removeDownloadResult` calls to refuse before it takes.
    discard_refusals: Arc<Mutex<u32>>,
    calls: Arc<Mutex<Vec<String>>>,
}

fn error(message: &str) -> serde_json::Value {
    serde_json::json!({"error": {"code": 1, "message": message}})
}

fn download(gid: &str, status: &str) -> serde_json::Value {
    serde_json::json!({
        "gid": gid,
        "status": status,
        "totalLength": "100",
        "completedLength": "100",
        "downloadSpeed": "0",
        "uploadSpeed": "0",
        "connections": "0",
        "dir": "/mnt/kontent/movies",
        "files": [],
    })
}

async fn rpc(
    State(mock): State<MockAria2>,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let method = body["method"].as_str().unwrap_or_default();
    let response = if method == "system.multicall" {
        let results: Vec<_> = body["params"][0]
            .as_array()
            .unwrap()
            .iter()
            .map(|call| {
                let answer = answer(&mock, call["methodName"].as_str().unwrap());
                match answer.get("result") {
                    Some(result) => serde_json::json!([result]),
                    None => serde_json::json!({"faultCode": 1, "faultString": answer["error"]["message"]}),
                }
            })
            .collect();
        serde_json::json!({ "result": results })
    } else {
        answer(&mock, method)
    };
    let mut envelope = serde_json::json!({"jsonrpc": "2.0", "id": "mariastew"});
    envelope
        .as_object_mut()
        .unwrap()
        .extend(response.as_object().unwrap().clone());
    Json(envelope)
}

fn answer(mock: &MockAria2, method: &str) -> serde_json::Value {
    mock.calls.lock().unwrap().push(method.to_string());
    let mut status = mock.status.lock().unwrap();
    let stopped = |s: &str| matches!(s, "complete" | "error" | "removed");
    match method {
        "aria2.tellStatus" => match *status {
            Some(s) => serde_json::json!({"result": download("g1", s)}),
            None => error("GID g1 is not found"),
        },
        "aria2.tellActive" => match *status {
            Some("active") => serde_json::json!({"result": [download("g1", "active")]}),
            _ => serde_json::json!({"result": []}),
        },
        "aria2.tellWaiting" => serde_json::json!({"result": []}),
        "aria2.tellStopped" => match *status {
            Some(s) if stopped(s) => serde_json::json!({"result": [download("g1", s)]}),
            _ => serde_json::json!({"result": []}),
        },
        "aria2.remove" | "aria2.forceRemove" => match *status {
            Some(s) if !stopped(s) => {
                *status = Some("removed");
                serde_json::json!({"result": "g1"})
            }
            _ => error("GID#g1 cannot be removed now"),
        },
        "aria2.removeDownloadResult" => {
            let mut refusals = mock.discard_refusals.lock().unwrap();
            match *status {
                Some(s) if stopped(s) && *refusals == 0 => {
                    *status = None;
                    serde_json::json!({"result": "OK"})
                }
                _ => {
                    *refusals = refusals.saturating_sub(1);
                    error("GID#g1 is not found")
                }
            }
        }
        other => panic!("unexpected aria2 method in test: {other}"),
    }
}

struct Mock {
    url: String,
    status: Arc<Mutex<Option<&'static str>>>,
    calls: Arc<Mutex<Vec<String>>>,
}

async fn mock_server(status: &'static str, discard_refusals: u32) -> Mock {
    let mock = MockAria2 {
        status: Arc::new(Mutex::new(Some(status))),
        discard_refusals: Arc::new(Mutex::new(discard_refusals)),
        calls: Arc::new(Mutex::new(Vec::new())),
    };
    let app = axum::Router::new()
        .route("/", post(rpc))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    Mock {
        url: format!("http://{addr}/"),
        status: mock.status,
        calls: mock.calls,
    }
}

/// aria2 refuses `remove` for a download it has already stopped (every
/// errored row, and any finished torrent it is no longer seeding), so a
/// removal that started there never reached `removeDownloadResult`, which
/// would have worked.
#[tokio::test]
async fn a_download_aria2_has_already_stopped_is_still_discarded() {
    for status in ["complete", "error"] {
        let mock = mock_server(status, 0).await;
        let state = AppState::fixture(mock.url.clone());
        assert_eq!(remove(&state, "tester", "g1").await.unwrap(), Removed::Gone);
        assert!(
            mock.status.lock().unwrap().is_none(),
            "a {status} download was left in aria2's list"
        );
    }
}

/// aria2 is not done when `remove` returns: the download has to reach the
/// stopped list before `removeDownloadResult` will take it. One attempt
/// left the corpse behind, where it was drawn as a live row.
#[tokio::test]
async fn a_removal_keeps_asking_until_aria2_has_actually_let_go() {
    let mock = mock_server("active", 3).await;
    let state = AppState::fixture(mock.url.clone());
    state.activity.record("g1", "added");

    assert_eq!(remove(&state, "tester", "g1").await.unwrap(), Removed::Gone);

    assert!(!state.clearing.contains("g1"), "the mark was never lifted");
    assert!(
        state.activity.entries("g1").is_empty(),
        "a download nothing will draw again keeps no history"
    );
    let calls = mock.calls.lock().unwrap();
    assert!(
        calls
            .iter()
            .filter(|m| *m == "aria2.removeDownloadResult")
            .count()
            > 1,
        "one attempt is what left the corpse behind: {calls:?}"
    );
}

/// Stopping is `forceRemove`: the graceful `remove` announces to every
/// tracker and waits for the peers to go, which is the wait the held
/// response cannot afford and the press has already decided against.
#[tokio::test]
async fn stopping_a_running_download_does_not_wait_for_the_swarm() {
    let mock = mock_server("active", 0).await;
    let state = AppState::fixture(mock.url.clone());
    remove(&state, "tester", "g1").await.unwrap();

    let calls = mock.calls.lock().unwrap();
    assert!(
        calls.iter().any(|m| m == "aria2.forceRemove"),
        "nothing forced the stop: {calls:?}"
    );
    assert!(
        !calls.iter().any(|m| m == "aria2.remove"),
        "the graceful call is the wait this avoids: {calls:?}"
    );
}

/// A removal that does not take is a row that is still there. The mark
/// comes off either way: the controls it hid have to come back.
#[tokio::test]
async fn a_removal_aria2_refuses_says_so_and_hands_the_row_back() {
    let mock = mock_server("active", u32::MAX).await;
    let state = AppState::fixture(mock.url.clone());
    assert_eq!(remove(&state, "tester", "g1").await.unwrap(), Removed::Held);
    assert!(!state.clearing.contains("g1"), "the mark was never lifted");
}

/// Every page open on the download reads the mark, not this request's
/// answer, so it is set for the whole time the removal is in flight.
#[tokio::test]
async fn the_download_is_marked_clearing_while_the_removal_is_in_flight() {
    let mock = mock_server("active", u32::MAX).await;
    let state = AppState::fixture(mock.url.clone());
    let in_flight = tokio::spawn({
        let state = state.clone();
        async move { remove(&state, "tester", "g1").await }
    });

    let mut marked = false;
    for _ in 0..200 {
        if state.clearing.contains("g1") {
            marked = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(marked, "the press was invisible until the removal finished");
    assert_eq!(
        remove(&state, "tester", "g1").await.unwrap(),
        Removed::AlreadyClearing,
        "a second press started a second removal"
    );
    in_flight.await.unwrap().unwrap();
}
