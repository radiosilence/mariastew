//! One download on the page.
//!
//! aria2's shapes do not reach a template. Everything a download shows is
//! worked out once in [`Download::new`] (the numbers formatted, the health
//! resolved to a tone and a word), so the markup makes no decisions.
//!
//! The bar, the bytes, the rate and the time left are one `kit::Transfer`,
//! which the page moves between the stream's readings, so the row advances
//! smoothly rather than in steps as each reading lands.

use std::time::Duration;

use askamastar::{Changes, Part, view};
use axum::http::StatusCode;
use koan_kit_web as kit;

use super::actions::{Pause, Remove, Resume};
use crate::activity::Entry;
use crate::aria2::{self, Health, Status};
use crate::live::Topic;
use crate::state::AppState;

#[cfg(test)]
pub(super) mod tests;

/// Files listed before the rest are folded into a count. A season pack is
/// twenty entries and reads fine; a discography is five hundred and would be
/// the largest thing on the page, sent again whenever its download changes.
const MAX_FILES_SHOWN: usize = 24;

/// One download: `#dl-<gid>`, a panel that says how it is going, with
/// disclosures that say what aria2 is doing.
#[view("downloads/download.html")]
pub(super) struct Download {
    gid: String,
    name: String,
    /// The bar's numbers (`aria2::Download::progress_totals`): a total of
    /// nought is one not yet known, which the meter draws as waiting.
    bytes: u64,
    total: u64,
    /// The rate the bar's bytes move at (`progress_rate`), or aria2's own
    /// while a magnet has no size. Nought whenever nothing is being
    /// downloaded: a hash check, a finished or paused row. The page moves the
    /// bytes only at a rate above nought.
    rate: u64,
    /// When the reading last changed (`aria2::stamp`).
    measured_at_ms: i64,
    /// How far apart readings arrive: the poll's sleep and the round trip
    /// that brought this one. The page moves a reading for two of these, so a
    /// row runs on until the next is due and stops if it does not come.
    every: Duration,
    /// The meter's and the status's tone: the fast way to read a row at arm's
    /// length. The word beside it says the same for anyone who cannot see it.
    tone: kit::Tone,
    state: &'static str,
    /// Absent when idle: 0 B/s reads as a measured standstill. `down` is
    /// aria2's own rate, the whole torrent's where the transfer's is scaled
    /// to the chosen files.
    down: Option<String>,
    up: Option<String>,
    uploaded: String,
    ratio: Option<String>,
    connections: u32,
    seeders: u32,
    /// How aria2 is cutting the torrent up, which explains both lumpy progress
    /// and a deselected file landing anyway.
    pieces: Option<String>,
    info_hash: Option<String>,
    error: Option<String>,
    /// aria2's error code in words, which is the reason as often as not, since
    /// aria2 often leaves the message empty.
    error_code: Option<String>,
    dir: String,
    files: Vec<File>,
    file_count: usize,
    selected_count: usize,
    /// "N skipped, X bytes", or none.
    skipped: Option<String>,
    log: Vec<Line>,
    finished: bool,
    paused: bool,
    /// Removal asked for and not yet confirmed (`state::Clearing`). It
    /// replaces the state rather than sitting beside it: a row on its way out
    /// is not "downloaded", whatever aria2 still says about the swarm.
    clearing: bool,
}

/// A file of the torrent. A deselected file is listed, not hidden: what the
/// filter refused was otherwise visible only in the log.
struct File {
    /// aria2's number for it, which no other file of the torrent has.
    index: u32,
    name: String,
    size: String,
    /// Selected files only: a deselected file's own bar would report only
    /// piece-boundary spillover, which is not progress towards anything.
    percent: Option<f64>,
    selected: bool,
}

/// A line of the download's history, at epoch milliseconds, which the kit's
/// `Time` shows in the reader's own zone.
struct Line {
    at_ms: i64,
    message: String,
}

impl Part for Download {
    type Key = String;
    type Cx = AppState;

    fn key(&self) -> String {
        self.gid.clone()
    }

    /// From the last snapshot, so aria2 is asked nothing. Who may see it is the
    /// page's to say, which ends once its session does.
    async fn load(gid: String, state: &AppState) -> axum::response::Result<Self> {
        let last = state.poll.last();
        let mut listed = last.downloads.iter().flat_map(|downloads| downloads.iter());
        let download = listed.find(|d| d.gid == gid).ok_or(StatusCode::NOT_FOUND)?;
        Ok(Self::of(state, download))
    }

    fn changes(gid: String, state: &AppState) -> Changes {
        state.topics.follow([Topic::Download(gid)])
    }
}

/// A health's tone. Colour is never the only reading: the word
/// (`Health::word`) goes beside it.
fn tone(health: Health) -> kit::Tone {
    match health {
        Health::Moving | Health::Complete => kit::Tone::Ok,
        Health::Choked => kit::Tone::Warn,
        Health::Blocked | Health::Errored | Health::Dead => kit::Tone::Bad,
        Health::Queued | Health::Resolving | Health::Verifying | Health::Paused => kit::Tone::Wait,
    }
}

/// The last path segment, the only part of a file worth a row of its own:
/// every file in a torrent shares the rest with its siblings.
fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Download {
    /// `d` with what this service knows of it. The log is by gid, and one with
    /// none (anything in aria2 before this pod started) is drawn without its
    /// panel.
    pub(super) fn of(state: &AppState, d: &aria2::Download) -> Self {
        let log = state.activity.entries(&d.gid);
        let clearing = state.clearing.contains(&d.gid);
        Self::new(d, log, clearing, state.config.poll_interval)
    }

    fn new(d: &aria2::Download, log: Vec<Entry>, clearing: bool, poll: Duration) -> Self {
        let health = d.health();
        // Not a health: nothing has been asked of the swarm, so this is a fact
        // about a request in flight. It still outranks the reading:
        // "downloaded" beside a spinner is the confusion the mark removes.
        let (tone, state) = if clearing {
            (kit::Tone::Wait, "clearing")
        } else {
            (tone(health), health.word())
        };
        // The bar's own numbers, so "230 MB of 754 MB" beside a bar at 30% is
        // the hash check's progress and not two readings of different things.
        let (total, bytes) = d.progress_totals();
        let fetching = d.verified_length.is_none() && !d.is_finished();
        let (skipped_count, skipped_bytes) = d
            .files
            .iter()
            .filter(|f| !f.selected)
            .fold((0usize, 0u64), |(n, b), f| (n + 1, b + f.length));

        Download {
            gid: d.gid.clone(),
            name: d.display_name().to_string(),
            bytes,
            total,
            // A magnet without a size has no bytes to move, so its transfer
            // is a waiting meter and aria2's rate while there is one.
            rate: match (fetching, total) {
                (false, _) => 0,
                (true, 0) => d.download_speed,
                (true, _) => d.progress_rate(),
            },
            measured_at_ms: d.measured_at_ms,
            every: poll + d.read_in,
            tone,
            state,
            down: (d.download_speed > 0).then(|| kit::rate(d.download_speed)),
            up: (d.upload_speed > 0).then(|| kit::rate(d.upload_speed)),
            uploaded: kit::size(d.upload_length),
            ratio: d.ratio().map(|r| format!("{r:.2}")),
            connections: d.connections,
            seeders: d.num_seeders,
            pieces: (d.num_pieces > 0)
                .then(|| format!("{} × {}", d.num_pieces, kit::size(d.piece_length))),
            info_hash: d.info_hash.clone(),
            error: d.error_message.clone().filter(|m| !m.is_empty()),
            error_code: d
                .error_code
                .map(|code| match aria2::error_code_meaning(code) {
                    Some(meaning) => format!("aria2 code {code} — {meaning}"),
                    None => format!("aria2 code {code}"),
                }),
            dir: d.dir.clone(),
            files: d
                .files
                .iter()
                .take(MAX_FILES_SHOWN)
                .map(|f| File {
                    index: f.index,
                    name: basename(&f.path).to_string(),
                    size: kit::size(f.length),
                    percent: (f.selected && f.length > 0)
                        .then(|| (f.completed_length as f64 / f.length as f64 * 100.0).round()),
                    selected: f.selected,
                })
                .collect(),
            file_count: d.files.len(),
            selected_count: d.files.len() - skipped_count,
            skipped: (skipped_count > 0)
                .then(|| format!("{skipped_count} skipped, {}", kit::size(skipped_bytes))),
            log: log
                .into_iter()
                .map(|e| Line {
                    at_ms: e
                        .at
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as i64,
                    message: e.message,
                })
                .collect(),
            finished: d.is_finished(),
            paused: d.status == Status::Paused,
            clearing,
        }
    }

    /// The panel's id, by which it is sent when it changes.
    fn id(&self) -> String {
        format!("dl-{}", self.gid)
    }

    /// The bar's id. It and [`file_id`](Self::file_id) are what moves, so they
    /// are sent without the panel and the list of files around them.
    fn moved_id(&self) -> String {
        format!("moved-{}", self.gid)
    }

    fn file_id(&self, file: &File) -> String {
        format!("file-{}-{}", self.gid, file.index)
    }

    /// The readings' id, which keeps them open across a morph.
    fn details_id(&self) -> String {
        format!("details-{}", self.gid)
    }

    /// The files panel's id, which keeps it open across a morph.
    fn files_id(&self) -> String {
        format!("files-{}", self.gid)
    }

    /// The log panel's id, which keeps it open across a morph.
    fn log_id(&self) -> String {
        format!("log-{}", self.gid)
    }

    fn status(&self) -> kit::Status<'_> {
        kit::Status::new(self.tone, self.state)
            .busy(self.clearing)
            .busy_with(&self.gid)
            .class("shrink-0")
    }

    fn transfer(&self) -> kit::Transfer<'static> {
        kit::Transfer::new(self.bytes, self.total)
            .id(self.moved_id())
            .rate(self.rate, self.measured_at_ms)
            .every(self.every)
            .tone(self.tone)
            .label("download")
            .class("mt-2")
    }

    fn file_meter(&self, file: &File, percent: impl Into<kit::Amount>) -> kit::Meter<'static> {
        kit::Meter::new(percent, 100.0)
            .id(self.file_id(file))
            .tone(self.tone)
            .label("file")
            .class("mt-1")
    }

    /// The readings the transfer line does not give: the whole torrent's
    /// rate, whether it is giving anything back, who it is talking to, how
    /// aria2 has cut it up.
    fn readings(&self) -> kit::Pairs<'_> {
        let dash = |v: &Option<String>| v.clone().unwrap_or_else(|| "—".to_string());
        kit::Pairs::new()
            .pair("down", dash(&self.down))
            .pair("up", dash(&self.up))
            .pair(
                "peers",
                format!("{} of {} seeding", self.connections, self.seeders),
            )
            // Total uploaded rather than the rate: the question a seeding row
            // raises is whether it has given anything back.
            .pair(
                "shared",
                match &self.ratio {
                    Some(ratio) => format!("{} · {ratio}×", self.uploaded),
                    None => self.uploaded.clone(),
                },
            )
            .optional("pieces", self.pieces.as_deref())
            .optional("hash", self.info_hash.as_deref())
            .class("text-fine")
    }
}
