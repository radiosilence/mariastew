use super::download::tests::{finished, moving};
use super::*;

#[test]
fn an_empty_list_says_so_and_an_unreachable_service_is_not_an_empty_list() {
    let state = AppState::fixture(String::new());
    let empty = DownloadsView::of(&state, Some(&[])).draw();
    assert!(empty.as_str().contains("nothing downloading"), "{empty:?}");
    let down = DownloadsView::of(&state, None).draw();
    assert!(down.as_str().contains("service is unreachable"), "{down:?}");
    assert!(!down.as_str().contains("nothing downloading"));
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
    use tower::ServiceExt as _;
    let session = state
        .sessions
        .create("tester", Duration::from_secs(60))
        .await;
    let response = crate::web::router(state.clone())
        .oneshot(signed_in(&session))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    (session, response.into_body().into_data_stream())
}

async fn said(stream: &mut axum::body::BodyDataStream) -> Option<String> {
    let next = tokio::time::timeout(Duration::from_secs(2), stream.next()).await;
    let bytes = next.expect("the stream says something or ends")?.unwrap();
    Some(String::from_utf8(bytes.to_vec()).unwrap())
}

/// The saving: of two downloads, only what moved on one is sent.
#[tokio::test]
async fn an_open_page_is_sent_what_changed() {
    let state = AppState::fixture(String::new());
    let publish = |bytes| {
        let still = aria2::Download {
            gid: "still".to_string(),
            ..finished()
        };
        let moving = aria2::Download {
            completed_length: bytes,
            ..moving()
        };
        let snapshot = crate::poll::Snapshot::new(Some(vec![still, moving]));
        state.poll.publish(snapshot);
    };
    publish(1_000_000);
    let (_, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.unwrap().contains("</body>"));
    publish(2_000_000);
    let sent = said(&mut stream).await.unwrap();
    assert!(sent.contains("dl-abc"), "{sent}");
    assert!(!sent.contains("dl-still"), "{sent}");
}

/// An outage is the poller's to find, once for every page. A page that
/// asked for itself would be answered here, and draw the list.
#[tokio::test]
async fn a_page_open_in_an_outage_does_not_ask_aria2() {
    let url = crate::web::escaping::aria2("/srv".to_string()).await;
    let state = AppState::fixture(url);
    state.poll.publish(crate::poll::Snapshot::new(None));
    let (_, mut stream) = page_stream(&state).await;
    let sent = said(&mut stream).await.unwrap();
    assert!(sent.contains("service is unreachable"), "{sent}");
}

#[tokio::test]
async fn one_failed_answer_leaves_the_list_as_it_was_last_known() {
    let state = AppState::fixture(String::new());
    let known = crate::poll::Snapshot::new(Some(vec![moving()]));
    state.poll.publish(known);
    tokio::time::sleep(FRESH + Duration::from_millis(50)).await;
    let (_, mut stream) = page_stream(&state).await;
    let sent = said(&mut stream).await.unwrap();
    assert!(sent.contains("dl-abc"), "{sent}");
    assert!(!sent.contains("service is unreachable"), "{sent}");
}

/// Graceful shutdown waits for every response to finish, and a stream
/// never does by itself.
#[tokio::test]
async fn shutting_down_ends_the_stream() {
    let state = AppState::fixture(String::new());
    state
        .poll
        .publish(crate::poll::Snapshot::new(Some(Vec::new())));
    let (_, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.is_some());
    state.poll.close();
    assert!(said(&mut stream).await.is_none());
}

#[tokio::test]
async fn signing_out_elsewhere_ends_the_stream() {
    let state = AppState::fixture(String::new());
    state
        .poll
        .publish(crate::poll::Snapshot::new(Some(Vec::new())));
    let (session, mut stream) = page_stream(&state).await;
    assert!(said(&mut stream).await.is_some());
    state.sessions.delete(&session).await;
    state
        .poll
        .publish(crate::poll::Snapshot::new(Some(vec![moving()])));
    assert!(said(&mut stream).await.is_none());
}
