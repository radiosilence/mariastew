//! The web UI: one page, the downloads, server-rendered and patched over SSE by
//! Datastar.
//!
//! What answers at an address is in the file of [`routes`] named for it, and
//! `sdo` writes the router from those files. askamastar serves the page and
//! keeps an open one up to date, sending the elements with an id that differ
//! from what the page last had. Markup comes from templates and the kōan web
//! kit's components alone, so every value in it is escaped exactly once, where
//! a template writes it. `ARCHITECTURE.md` describes the layout.
//!
//! Everything but sign-in, the probe and the static assets sits behind the
//! session layer, which wraps the protected router whole so a route added
//! later is protected by construction: aria2's RPC has no auth of its own, so
//! a route reaching it from outside the layer would be full control of the
//! queue and write access to the media tree.

use askama_datastar::{Csp, SecurityHeaders};
use askamastar::RouterExt as _;
use axum::Router;
use axum::routing::get;

use crate::state::AppState;

mod assets;
#[cfg(test)]
mod escaping;
mod routes;
#[cfg(test)]
mod tests;

/// Every route the service answers, in one place: the page and the actions it
/// posts to, behind the session layer; sign-in, the probe and the assets
/// outside it. A route's path is on its struct, beside its handler. askamastar
/// refuses a POST that another site's page sent.
pub fn router(state: AppState) -> Router {
    let protected = routes::router().layer(axum::middleware::from_fn_with_state(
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
