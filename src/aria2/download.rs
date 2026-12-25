//! A download as aria2 reports it, and what is worked out from that: how far it has got, how it is faring, what to call it.

use std::str::FromStr;
use std::time::Duration;

#[cfg(test)]
mod tests;

/// What a download is doing, as aria2 reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Waiting,
    Paused,
    Error,
    Complete,
    Removed,
}

impl FromStr for Status {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        Ok(match s {
            "active" => Status::Active,
            "waiting" => Status::Waiting,
            "paused" => Status::Paused,
            "error" => Status::Error,
            "complete" => Status::Complete,
            "removed" => Status::Removed,
            _ => return Err(()),
        })
    }
}

/// How a download is faring, which is a different question from what it is
/// doing. These are not degrees of one thing — each names a different problem
/// with a different answer, which is why the row shows the state rather than
/// just a percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// Behind `maxConcurrentDownloads`. Nothing is wrong and nothing is
    /// happening, which "no seeders" would wrongly suggest.
    Queued,
    /// The magnet has not resolved: aria2 is looking for peers who will serve
    /// the torrent file, and asking whichever it finds.
    ///
    /// It is not split on `connections > 0`: DHT hands out peers that have
    /// never heard of the infohash, so on a dead magnet the count oscillates
    /// between zero and a handful every few seconds while nothing arrives,
    /// and a split would flap the badge and the activity log with it.
    /// Nothing in a single `tellStatus` separates a magnet
    /// nobody has from one that is merely slow; what separates them is how
    /// long it has been, which is what the timestamps in the log are for.
    Resolving,
    /// aria2 is hashing what is already on disk before downloading anything —
    /// a resumed download, or one whose files were already there. Reads as
    /// zero speed with peers connected, which is otherwise indistinguishable
    /// from stalled.
    Verifying,
    /// Bytes are arriving.
    Moving,
    /// Peers connected, nothing arriving. May recover on its own.
    Choked,
    /// Seeders exist and none is connected — a local problem, and the one worth
    /// acting on. Ordinary in a sparse swarm whenever the peer port is not
    /// forwarded, since an unreachable client can only ever dial out.
    Blocked,
    /// No seeders. Nothing to wait for; the fix is a different magnet.
    Dead,
    Paused,
    /// Every wanted byte has arrived. Seeding continues, and it is still
    /// "active" to aria2 — but it is watchable, which is what the row means.
    Complete,
    Errored,
}

impl Health {
    /// The word for it, in the terms of the thing being waited for rather than
    /// the swarm: the row shows it beside the bar and the activity log records
    /// a change in it, so the two never use different words for one fact.
    ///
    /// `Complete` says "downloaded" rather than "ready": "ready" names a state
    /// of the app, something prepared and waiting to be started, when what it
    /// reports is that the file has arrived. The three waits before the first
    /// byte (an unresolved magnet, one queued behind
    /// `maxConcurrentDownloads`, a resumed one being hash-checked) each say
    /// which they are, since each has a different answer to "should I wait or
    /// fix this".
    pub fn word(self) -> &'static str {
        match self {
            Health::Moving => "downloading",
            Health::Complete => "downloaded",
            Health::Choked => "stalled",
            Health::Blocked => "can't connect",
            Health::Errored => "failed",
            Health::Dead => "no seeders",
            Health::Queued => "queued",
            Health::Resolving => "finding peers",
            Health::Verifying => "checking files",
            Health::Paused => "paused",
        }
    }
}

/// aria2's numeric reason for stopping, in words.
///
/// `errorMessage` is the obvious place to look and is routinely empty — aria2
/// fills it in for some failures and not others, and a row that failed with no
/// message at all was the common shape of "it broke and nothing says why".
/// The code is always there. Only the ones reachable from a magnet are named;
/// anything else keeps its number, which is still a thing to search for.
pub fn error_code_meaning(code: u32) -> Option<&'static str> {
    Some(match code {
        1 => "unknown error",
        2 => "timed out",
        3 => "the resource was not found",
        4 => "gave up after too many missing files",
        5 => "too slow, and aria2 gave up",
        6 => "network problem",
        7 => "stopped with downloads still unfinished",
        8 => "the server does not support resuming",
        9 => "not enough disk space",
        10 => "piece length differs from the control file",
        11 => "the same file is already downloading",
        12 => "this torrent is already downloading",
        13 => "the file already exists",
        14 => "renaming the file failed",
        15 => "could not open the file",
        16 => "could not create the file",
        17 => "reading or writing the file failed",
        18 => "could not create the directory",
        19 => "name resolution failed",
        25 => "could not parse the torrent",
        26 => "the torrent file is corrupt",
        27 => "the magnet link is bad",
        28 => "a bad or unrecognised option",
        29 => "the server is overloaded or down for maintenance",
        32 => "checksum mismatch",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// 1-based, as `select-file` wants it.
    pub index: u32,
    pub path: String,
    pub length: u64,
    pub completed_length: u64,
    /// `false` for a file `select-file` left out — aria2 still downloads
    /// whole pieces regardless, so a small deselected file sharing a piece
    /// boundary with a selected one can still land on disk. This is what
    /// tells the completion sweep (`library::sweep`) which files were
    /// never meant to be there in the first place, as opposed to one that
    /// simply happens to be small.
    pub selected: bool,
}

/// What aria2 calls a magnet it has not resolved yet: `[METADATA]<dn>`, or
/// `[METADATA]<infohash>` when the magnet carried no display name. The one
/// place this string is spelled out — it is both how a metadata pass is told
/// apart and what has to come off before anyone reads the name.
const METADATA_PREFIX: &str = "[METADATA]";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub gid: String,
    pub status: Status,
    pub total_length: u64,
    pub completed_length: u64,
    /// Bytes sent to the swarm over this download's life, which is what a
    /// share ratio is computed from — not `upload_speed`, an instantaneous
    /// reading that says nothing about what has been given back.
    pub upload_length: u64,
    pub download_speed: u64,
    pub upload_speed: u64,
    /// When this reading last changed, in milliseconds since the Unix epoch
    /// (`stamp`). It tells one reading from the next, so a page moving the
    /// bytes between readings knows when a new one has arrived. Nought on a
    /// download read on its own rather than listed.
    pub measured_at_ms: i64,
    /// How long the read that brought this reading took, which with the poll
    /// interval is how far apart readings arrive.
    pub read_in: Duration,
    pub connections: u32,
    pub num_seeders: u32,
    pub error_message: Option<String>,
    /// aria2's numeric reason for stopping, which it reports on stopped and
    /// completed downloads. `None` on a download that has not stopped, and on
    /// one that stopped successfully — aria2 reports `0` there, and a success
    /// code sitting in an error field is worse than no code at all.
    pub error_code: Option<u32>,
    pub dir: String,
    pub files: Vec<File>,
    pub piece_length: u64,
    pub num_pieces: u32,
    /// Bytes hashed so far, present only while aria2 is checking existing data
    /// — so its presence, not its value, is what says a check is running.
    pub verified_length: Option<u64>,
    /// Queued for a hash check that has not started.
    pub verify_integrity_pending: bool,
    pub info_hash: Option<String>,
    /// The torrent's own name, once metadata has arrived.
    pub bittorrent_name: Option<String>,
    /// Gids of downloads aria2 generated from this one. A `bt-metadata-only`
    /// pass has exactly one once its metadata resolves: the real download,
    /// spawned by `follow-torrent`, with the torrent's actual file list —
    /// which the metadata gid's own `files` (one entry: itself) is not.
    pub followed_by: Vec<String>,
}

impl Download {
    pub fn name(&self) -> &str {
        if let Some(name) = &self.bittorrent_name {
            return name;
        }
        if let Some(basename) = self.files.first().and_then(|f| f.path.rsplit('/').next())
            && !basename.is_empty()
        {
            return basename;
        }
        &self.gid
    }

    /// Sum of `length` and `completed_length` across only the files aria2
    /// was actually asked for. `None` when there is no selection to sum —
    /// an unresolved magnet's empty file list, or (defensively) a download
    /// with nothing selected at all.
    ///
    /// This exists because `total_length`/`completed_length` on the download
    /// itself are not what they look like once `select-file` is in play:
    /// aria2 does not shrink `total_length` to match a selection — confirmed
    /// against a real daemon, it stays the whole torrent's size — so those
    /// two only ever agree once every byte has arrived, selected or not.
    /// Each file's own `length`/`completed_length` carry no such ambiguity.
    pub fn selected_totals(&self) -> Option<(u64, u64)> {
        let selected: Vec<&File> = self.files.iter().filter(|f| f.selected).collect();
        if selected.is_empty() {
            return None;
        }
        let total = selected.iter().map(|f| f.length).sum();
        let done = selected.iter().map(|f| f.completed_length).sum();
        Some((total, done))
    }

    /// What the row prints for size and progress, from one source.
    ///
    /// The bar was drawn from the selected files and the bytes beside it from
    /// aria2's download-level counters, which are not the same number: aria2
    /// never shrinks `total_length` to a selection, so a torrent with one file
    /// of four chosen showed the whole torrent's size next to a bar tracking
    /// only the chosen one. Falls back to the download-level counters, which
    /// is right until the file list arrives and nothing else can answer.
    ///
    /// Nothing at all for a metadata pass. Its counters are the torrent
    /// *file's* — a few kilobytes fetched from whoever has it — and every
    /// reading built on them was answering about the wrong download: a bar
    /// that filled and turned green, a size of "34 KB" beside the torrent's
    /// name, an ETA that read zero, and an `is_finished` that told the
    /// notifier to announce the torrent as downloaded before a single content
    /// byte existed. There is nothing to measure yet, so this measures
    /// nothing and everything downstream renders as the unknown it is.
    pub fn display_totals(&self) -> (u64, u64) {
        if self.is_metadata() {
            return (0, 0);
        }
        self.selected_totals()
            .unwrap_or((self.total_length, self.completed_length))
    }

    /// What the bar is drawn from, and the bytes printed beside it.
    ///
    /// A hash check has progress of its own, and it is not the download's.
    /// aria2 counts every piece in the control file as complete before it
    /// starts hashing, so through the whole check `display_totals` reads full
    /// for a restored seed and frozen for a restored partial, while
    /// `verifiedLength` climbs from zero to the total — measured at the
    /// poller's own rate on a real restore, 57MB to 762MB in 1.4s on an SSD,
    /// and the same read is minutes on the disks this actually runs on. So a
    /// bar tracking downloaded bytes is a bar that does not move for the one
    /// wait it was most wanted for.
    ///
    /// Capped at the total: aria2 hashes whole pieces, so a selective torrent
    /// can verify past the size of the files it chose, and a bar over 100% is
    /// worse than one that saturates.
    pub fn progress_totals(&self) -> (u64, u64) {
        let (total, done) = self.display_totals();
        match self.verified_length {
            Some(verified) => (total, verified.min(total)),
            None => (total, done),
        }
    }

    /// The rate `progress_totals`' bytes move at. aria2's rate is the whole
    /// torrent's, and a selective one also fetches the pieces its skipped
    /// files share with chosen ones, so the rate is scaled to the chosen
    /// share; unscaled, a bar of the chosen bytes runs ahead of each reading.
    pub fn progress_rate(&self) -> u64 {
        match self.selected_totals() {
            Some((selected, _)) if selected < self.total_length => {
                (u128::from(self.download_speed) * u128::from(selected)
                    / u128::from(self.total_length)) as u64
            }
            _ => self.download_speed,
        }
    }

    pub fn is_metadata(&self) -> bool {
        self.name().starts_with(METADATA_PREFIX)
    }

    /// The name for anything a person reads — a row, a Telegram message.
    ///
    /// aria2 names an unresolved magnet `[METADATA]<dn>`, and the marker is
    /// how the download is classified rather than something worth showing:
    /// the state already says what it is doing, and the title after the
    /// marker is the one the torrent will keep.
    pub fn display_name(&self) -> &str {
        self.name().trim_start_matches(METADATA_PREFIX)
    }

    /// Share ratio. With no ratio limit (`--seed-ratio=0.0`), this is just
    /// the only way to tell if a torrent is actually seeding.
    pub fn ratio(&self) -> Option<f64> {
        let (_, done) = self.display_totals();
        (done > 0).then_some(self.upload_length as f64 / done as f64)
    }

    pub fn health(&self) -> Health {
        // Status first: paused and errored are decisions made about the
        // download, not observations of its traffic, so they outrank
        // whatever the speed and seeder counts happen to say. Only after all
        // of that does the question become "why is nothing moving", which is
        // what the rest of the branches diagnose in order from most to least
        // fixable locally.
        if self.status == Status::Error {
            Health::Errored
        } else if self.status == Status::Paused {
            Health::Paused
        } else if self.verify_integrity_pending || self.verified_length.is_some() {
            // Ahead of every traffic reading below, because a hash check runs
            // at zero download speed with peers still connected, which those
            // would diagnose as stalled — and ahead of `is_finished`, which
            // otherwise answers for the case the check matters most in.
            // aria2 counts every piece in the control file as complete before
            // it starts hashing them, so a restored *seeding* torrent reads
            // as fully downloaded for the entire check and said "downloaded"
            // through the longest wait a deploy has: re-reading gigabytes off
            // a mechanical disk.
            Health::Verifying
        } else if self.is_finished() {
            Health::Complete
        } else if self.status == Status::Waiting {
            Health::Queued
        } else if self.is_metadata() || self.total_length == 0 {
            Health::Resolving
        } else if self.download_speed > 0 {
            Health::Moving
        } else if self.connections > 0 {
            Health::Choked
        } else if self.num_seeders > 0 {
            Health::Blocked
        } else {
            Health::Dead
        }
    }

    /// Finished *for display*. With `--seed-ratio=0.0`, status never reaches
    /// Complete on its own, and aggregate byte counts lie with selections. A
    /// torrent is finished when all *selected* files are done.
    ///
    /// A metadata pass never is. It reaches `Complete` the moment the torrent
    /// file arrives, which is the beginning of the download rather than the
    /// end of one — and every consumer here reads this as the torrent's:
    /// the badge went green and said "downloaded", the notifier sent Telegram
    /// a finished message, the garbage sweep walked a directory nothing had
    /// been written to, and the remove button offered to keep files that did
    /// not exist. All of it about a torrent that then started downloading.
    pub fn is_finished(&self) -> bool {
        if self.is_metadata() {
            return false;
        }
        if self.status == Status::Complete {
            return true;
        }
        let (total, done) = self.display_totals();
        total > 0 && done >= total
    }

    /// aria2 has stopped it (error, complete, or removed). Decides which of
    /// the two removal calls applies: `remove` for active, `removeDownloadResult`
    /// for stopped.
    pub fn is_stopped(&self) -> bool {
        matches!(
            self.status,
            Status::Complete | Status::Error | Status::Removed
        )
    }
}

#[cfg(test)]
impl Download {
    pub(crate) fn fixture() -> Self {
        Download {
            gid: "gid1".to_string(),
            status: Status::Active,
            total_length: 0,
            completed_length: 0,
            upload_length: 0,
            download_speed: 0,
            upload_speed: 0,
            measured_at_ms: 0,
            read_in: Duration::ZERO,
            connections: 0,
            num_seeders: 0,
            error_message: None,
            error_code: None,
            dir: "/mnt/kontent/movies".to_string(),
            files: Vec::new(),
            piece_length: 0,
            num_pieces: 0,
            verified_length: None,
            verify_integrity_pending: false,
            info_hash: None,
            bittorrent_name: None,
            followed_by: Vec::new(),
        }
    }
}
