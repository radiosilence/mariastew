//! The add sheet: one or more magnet rows and the destination they land in.
//!
//! The sheet (`kit::Sheet::loads`, drawn by the page) reads its body from
//! [`AddSheet`] each time it opens, so every attempt starts fresh however the
//! last one was abandoned. A batch that went in whole leads back to the page,
//! which closes the sheet, and the new rows behind it are the confirmation. One
//! that is refused answers with why, which the sheet says beneath its head, and
//! what was typed stays. One partly taken says so as well, and leaves in
//! `#magnets` only what did not go in, so pressing add again sends only that.

use askama_datastar::Html;
use askamastar::{Address as _, get, post, view};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse as _, Response};
use koan_kit_web as kit;

use super::Downloads;
use super::destination::{Destination, Mkdir};
use crate::add::{self, Refused};
use crate::auth::extract::CurrentSession;
use crate::error::AppResult;
use crate::state::AppState;

/// The sheet's body, which `#add` reads as it opens.
#[view("downloads/add.html")]
struct Body {
    magnets: Magnets,
    destination: Destination,
}

/// The magnet rows, `#magnets`, a `kit::RepeatField`: one row per magnet, or
/// one blank row for none.
#[view("downloads/add/magnets.html")]
#[derive(Default)]
struct Magnets {
    magnets: Vec<String>,
}

/// Where the sheet reads its body.
#[get("/add")]
pub(in crate::web) struct AddSheet {}

/// The sheet's body as a fresh sheet has it: one blank row, the destinations at
/// the top.
pub(in crate::web) async fn fresh(
    State(state): State<AppState>,
    AddSheet {}: AddSheet,
) -> AppResult<Response> {
    let body = Body {
        magnets: Magnets::default(),
        destination: Destination::roots(&state),
    };
    let body = kit::Markup::render(&body).map_err(anyhow::Error::from)?;
    Ok(askama_datastar::events([
        kit::Sheet::fill("add", body).into()
    ]))
}

/// One `magnet` per row.
#[post("/add")]
pub(in crate::web) struct Add {
    #[default(Vec::new())]
    magnet: Vec<String>,
    #[default(String::new())]
    dir: String,
}

/// What to say when some of a batch did not go in. A batch of one says what a
/// single add always has.
fn refused_message(total: usize, refused: &[Refused]) -> String {
    if let [only] = refused
        && total == 1
    {
        return match only {
            Refused::AlreadyListed => "That is already in the list.",
            Refused::Unreachable => "The download service could not be reached.",
        }
        .to_string();
    }
    let count = |r| refused.iter().filter(|&&x| x == r).count();
    let mut reasons = Vec::new();
    match count(Refused::AlreadyListed) {
        0 => {}
        1 => reasons.push("1 is already in the list".to_string()),
        n => reasons.push(format!("{n} are already in the list")),
    }
    match count(Refused::Unreachable) {
        0 => {}
        n => reasons.push(format!("{n} could not reach the download service")),
    }
    format!(
        "Added {} of {total}; {}.",
        total - refused.len(),
        reasons.join(", ")
    )
}

/// Validates the batch whole, then starts each magnet (`add::start`).
/// Validation is all or nothing, because nothing has been added when it fails
/// and the row at fault is the one to fix; starting is per magnet, since one
/// already in the list is no reason to refuse the others.
pub(in crate::web) async fn add(
    State(state): State<AppState>,
    CurrentSession(session): CurrentSession,
    form: Add,
) -> AppResult<Response> {
    let refuse = |words: &str| {
        let words = words.to_string();
        Ok((StatusCode::UNPROCESSABLE_ENTITY, words).into_response())
    };
    // Blank rows are rows someone added and never filled, not mistakes.
    let rows: Vec<(usize, &str)> = form
        .magnet
        .iter()
        .map(|m| m.trim())
        .enumerate()
        .filter(|(_, m)| !m.is_empty())
        .collect();
    if rows.is_empty() {
        return refuse("Paste a magnet link.");
    }
    if let Some((row, _)) = rows.iter().find(|(_, m)| !add::is_magnet(m)) {
        return if form.magnet.len() == 1 {
            refuse("That is not a magnet link.")
        } else {
            refuse(&format!("Link {} is not a magnet link.", row + 1))
        };
    }
    let Some(dir) = state.config.resolve(&form.dir) else {
        return refuse("Choose a destination inside the library.");
    };
    let dir = dir.to_string_lossy();

    let mut left = Vec::new();
    let mut refused = Vec::new();
    for &(_, magnet) in &rows {
        if let Err(r) = add::start(&state, &session.sub, magnet, &dir).await {
            left.push(magnet.to_string());
            refused.push(r);
        }
    }

    if refused.is_empty() {
        return Ok(Downloads::at().redirect().into_response());
    }
    let left = Html::render(&Magnets { magnets: left }).map_err(anyhow::Error::from)?;
    Ok(askama_datastar::events([
        kit::Sheet::error("add", refused_message(rows.len(), &refused)).into(),
        left.patch().into(),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::add::tests::{MetadataOutcome, mock_server, state};
    use crate::auth::session::Session;

    fn session() -> Session {
        Session {
            id: "s".to_string(),
            sub: "tester".to_string(),
            expires: std::time::Instant::now() + std::time::Duration::from_secs(60),
        }
    }

    async fn answer(state: AppState, magnets: &[&str]) -> (StatusCode, String) {
        let form = Add {
            magnet: magnets.iter().map(|m| m.to_string()).collect(),
            dir: "/mnt/kontent/movies".to_string(),
        };
        let response = add(State(state), CurrentSession(session()), form).await;
        let response = response.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    /// A batch is checked whole before anything is added: a row that is not a
    /// magnet refuses the lot, by its row number, and aria2 never hears about
    /// the rows around it.
    #[tokio::test]
    async fn a_batch_with_one_bad_row_adds_nothing_and_names_the_row() {
        let mock = mock_server(
            serde_json::json!({"result": "metadata-gid"}),
            MetadataOutcome::NeverResolves,
        )
        .await;
        let calls = mock.calls.clone();
        let (status, answer) = answer(
            state(mock.url),
            &[
                "magnet:?xt=urn:btih:abc",
                "",
                "https://example.com/x.torrent",
            ],
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer, "Link 3 is not a magnet link.");
        assert!(calls.lock().unwrap().is_empty(), "aria2 was asked anyway");
    }

    /// The magnets aria2 would not take stay in the sheet, and nothing else
    /// does, so pressing add again sends only those.
    #[tokio::test]
    async fn a_partly_refused_batch_leaves_only_the_refused_magnets() {
        let mock = mock_server(
            serde_json::json!({"error": {"code": 1, "message": "InfoHash abc is already registered."}}),
            MetadataOutcome::NeverResolves,
        )
        .await;
        let (_, answer) = answer(
            state(mock.url),
            &["magnet:?xt=urn:btih:abc", "magnet:?xt=urn:btih:def"],
        )
        .await;
        assert!(answer.contains("id=\"add-error\""), "{answer}");
        assert!(
            answer.contains("Added 0 of 2; 2 are already in the list."),
            "{answer}"
        );
        assert!(answer.contains("id=\"magnets\""), "{answer}");
        assert!(answer.contains("btih:def"), "{answer}");
    }

    /// Which is what closes the sheet. The page draws the new rows by itself.
    #[tokio::test]
    async fn a_batch_that_went_in_whole_leads_back_to_the_page() {
        let mock = mock_server(
            serde_json::json!({"result": "metadata-gid"}),
            MetadataOutcome::NeverResolves,
        )
        .await;
        let (status, answer) = answer(state(mock.url), &["magnet:?xt=urn:btih:abc"]).await;
        assert_eq!((status, &answer[..]), (StatusCode::SEE_OTHER, ""));
    }

    #[test]
    fn a_partly_refused_batch_says_how_much_went_in_and_why_the_rest_did_not() {
        assert_eq!(
            refused_message(1, &[Refused::AlreadyListed]),
            "That is already in the list."
        );
        assert_eq!(
            refused_message(4, &[Refused::AlreadyListed, Refused::Unreachable]),
            "Added 2 of 4; 1 is already in the list, 1 could not reach the download service."
        );
    }
}
