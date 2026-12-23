//! What an open page is told of.
//!
//! A page, or a part of one, follows the topics of what it shows
//! (`AppState::topics`), and is drawn again once one of them has changed. Each
//! is told of where it is written: a download's history by `activity`, its
//! being cleared by `state::Clearing`, a session by `auth::session`. aria2 says
//! nothing of what changes in it, so `poll` compares each snapshot with the one
//! before.

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Topic {
    /// Which downloads there are and in what order, and whether aria2 answers.
    List,
    /// One download, by its gid: what aria2 says of it, what has happened to
    /// it, and whether it is being cleared.
    Download(String),
    /// Whether a session is still signed in, by its id.
    Session(String),
}
