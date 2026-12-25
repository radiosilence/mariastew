mod download;
mod downloads;

use super::*;
use axum::http::header;

#[tokio::test]
async fn every_response_carries_the_security_headers() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    let response = router(AppState::fixture(String::new()))
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let headers = response.headers();
    let csp = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("frame-ancestors 'none'"));
    assert!(
        csp.contains("'unsafe-eval'"),
        "Datastar needs the eval hatch"
    );
    // `unsafe-inline` is what someone reaches for to make a stray inline
    // handler work, which is exactly the change this should refuse.
    assert!(
        !csp.contains("unsafe-inline"),
        "csp has an inline escape hatch"
    );
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
    assert_eq!(headers[header::REFERRER_POLICY], "same-origin");
}

/// Another site's form cannot drive the queue, whatever the cookie's
/// `SameSite` allows.
#[tokio::test]
async fn a_post_from_another_site_is_refused() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let state = AppState::fixture(String::new());
    let session = state
        .sessions
        .create("tester", std::time::Duration::from_secs(60))
        .await;
    let response = router(state)
        .oneshot(
            Request::post("/downloads/abc/pause")
                .header("sec-fetch-site", "cross-site")
                .header(
                    header::COOKIE,
                    format!("{}={session}", crate::auth::cookie::SESSION_COOKIE),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}
