//! The web UI: one page, the downloads, server-rendered and patched over SSE by
//! Datastar.
//!
//! The page is a module, [`downloads`], drawn by its templates under
//! `templates/downloads/` inside the shared document ([`layout`]). askamastar
//! serves it and keeps an open one up to date, sending the elements with an id
//! that differ from what the page last had. Addresses and actions are its typed
//! routes. Markup comes from templates and the kōan web kit's components alone,
//! so every value in it is escaped exactly once, where a template writes it.
//! `ARCHITECTURE.md` describes the layout.
//!
//! Everything but sign-in, the probe and the static assets sits behind the
//! session layer, which wraps the protected router whole so a route added
//! later is protected by construction: aria2's RPC has no auth of its own, so
//! a route reaching it from outside the layer would be full control of the
//! queue and write access to the media tree.

use askama::Template;
use askama_datastar::{Csp, Html, SecurityHeaders};
use askamastar::RouterExt as _;
use axum::Router;
use axum::response::Response;
use axum::routing::get;
use koan_kit_web as kit;

use crate::state::AppState;

mod assets;
mod downloads;
#[cfg(test)]
mod escaping;
mod layout;

/// Every route the service answers, in one place: the page and the actions it
/// posts to, behind the session layer; sign-in, the probe and the assets
/// outside it. A route's path is on its struct, beside its handler. askamastar
/// refuses a POST that another site's page sent.
pub fn router(state: AppState) -> Router {
    use downloads::{actions, add, destination};

    let protected = Router::new()
        .page::<downloads::Downloads>()
        // The add sheet
        .handle(add::fresh)
        .handle(add::add)
        .handle(destination::browse)
        .handle(destination::mkdir)
        // A download
        .handle(actions::pause)
        .handle(actions::resume)
        .handle(actions::remove)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::auth::extract::require_session,
        ));
    Router::new()
        .merge(protected)
        .merge(crate::auth::routes::router())
        .merge(assets::router())
        .datastar()
        .route("/healthz", get(|| async { "ok" }))
        .layer(SecurityHeaders::new(&csp()))
        // The default predicate leaves `text/event-stream` alone: an encoder
        // buffers, and the live stream must reach the browser as it is written.
        .layer(tower_http::compression::CompressionLayer::new())
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

/// Everything the page needs comes from this origin. `unsafe-eval` is the one
/// concession, and Datastar cannot work without it: it compiles each `data-*`
/// expression with `Function()`. That makes escaping the only thing between a
/// string reaching the DOM and code that runs, which is why every expression
/// is a constant and the escaping guard (`web::escaping`) checks every answer.
fn csp() -> Csp {
    Csp::new().datastar()
}

/// A view rendered as markup, which another template embeds as it is:
/// everything in it was escaped as the view was rendered. A view that fails to
/// render is logged and drawn as nothing.
trait Draw: Template + Sized {
    fn draw(&self) -> Html {
        Html::render(self).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not render a view");
            Html::new()
        })
    }
}

impl<T: Template> Draw for T {}

/// An error, as the flash over the page.
fn failed(message: impl std::fmt::Display) -> Response {
    let flash = kit::Flash::bad(message.to_string());
    askama_datastar::events([flash.patch().into()])
}

#[cfg(test)]
mod tests {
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
}
