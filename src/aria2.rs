//! The typed face of aria2's JSON-RPC.
//!
//! aria2 answers in strings throughout — progress is a decimal string, counts
//! are integer strings, and an absent field means "not a torrent" rather than
//! zero. Converting once, here, is what keeps that out of the rest of the
//! program: nothing above this module parses a number out of a response.
//!
//! There is no state on this side. aria2 holds the queue, so a restart re-reads
//! reality instead of reconciling with it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::error::{AppError, AppResult};

mod download;
mod reading;
mod wire;

pub use download::{Download, File, Health, Status, error_code_meaning};
use reading::{Reading, stamp};
use wire::{KEYS, MulticallResult, RawDownload, RpcResponse};

/// How long any one call gets before it is a failure rather than a wait.
///
/// Every mutation the page can ask for is held open until aria2 answers it, so
/// an unbounded call is a button that spins forever — and there is nothing here
/// that aria2 answers slowly. A `tellStatus` or a `forceRemove` is a hash
/// lookup over a loopback socket in the same pod; anything near this ceiling is
/// a sidecar that has stopped answering, which is worth saying rather than
/// waiting out.
pub const RPC_TIMEOUT: Duration = Duration::from_secs(10);

/// How many waiting downloads are listed: all of them in practice, since
/// `resume` has to see every paused add.
const WAITING_LIMIT: u32 = 1000;

/// How many stopped downloads are listed, newest first. Every row is rendered
/// on every tick, so this is the page's length rather than aria2's.
const STOPPED_LIMIT: u32 = 100;

#[derive(Clone)]
pub struct Aria2 {
    url: Arc<String>,
    http: reqwest::Client,
    /// Each listed download's last reading, so one that has not changed keeps
    /// the instant it was first seen (`stamp`).
    readings: Arc<Mutex<HashMap<String, Reading>>>,
}

impl Aria2 {
    pub fn new(url: String, http: reqwest::Client) -> Self {
        Self {
            url: Arc::new(url),
            http,
            readings: Arc::default(),
        }
    }

    /// One JSON-RPC round trip. Every method below is this plus a shape.
    async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> AppResult<T> {
        tracing::debug!(method, "aria2 rpc call");
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": "mariastew",
            "method": method,
            "params": params,
        });
        let bytes = self
            .http
            .post(self.url.as_str())
            .timeout(RPC_TIMEOUT)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Upstream(e.to_string()))?
            .bytes()
            .await
            .map_err(|e| AppError::Upstream(e.to_string()))?;
        // Decoded here rather than by reqwest, whose error drops serde's,
        // which is the part that names the field aria2 sent wrong.
        let response: RpcResponse<T> = serde_json::from_slice(&bytes)
            .map_err(|e| AppError::Upstream(format!("{method}: {e}")))?;
        if let Some(error) = response.error {
            // aria2's own wording, unprefixed: callers recognise refusals
            // by it ("is already registered", "No such download").
            return Err(AppError::Upstream(error.message));
        }
        response.result.ok_or_else(|| {
            AppError::Upstream("aria2: response carried neither result nor error".to_string())
        })
    }

    /// Returns the gid. `options` is passed through as aria2's option object,
    /// which is how the caller names the destination and the wanted file
    /// indices.
    pub async fn add_uri(&self, uri: &str, options: serde_json::Value) -> AppResult<String> {
        self.call("aria2.addUri", serde_json::json!([[uri], options]))
            .await
    }

    pub async fn tell_status(&self, gid: &str) -> AppResult<Download> {
        self.call::<RawDownload>("aria2.tellStatus", serde_json::json!([gid, KEYS]))
            .await?
            .into_download()
    }

    /// Every download aria2 holds — active, then waiting, then stopped — in
    /// one round trip.
    pub async fn tell_all(&self) -> AppResult<[Vec<Download>; 3]> {
        let [active, waiting, stopped]: [MulticallResult; 3] = self
            .call(
                "system.multicall",
                serde_json::json!([[
                    {"methodName": "aria2.tellActive", "params": [KEYS]},
                    {"methodName": "aria2.tellWaiting", "params": [0, WAITING_LIMIT, KEYS]},
                    {"methodName": "aria2.tellStopped", "params": [-1, STOPPED_LIMIT, KEYS]},
                ]]),
            )
            .await?;
        // A negative offset reads from the newest end, so a full list drops
        // the oldest results rather than the ones just finished. Reversed back
        // to aria2's own oldest-first order.
        let mut stopped = stopped.into_downloads("aria2.tellStopped")?;
        stopped.reverse();
        Ok([
            active.into_downloads("aria2.tellActive")?,
            waiting.into_downloads("aria2.tellWaiting")?,
            stopped,
        ])
    }

    /// Every download worth showing, running before queued before finished or
    /// errored: the order the page draws them in and the poller publishes.
    ///
    /// Only the stopped list is swept for metadata passes. Every magnet
    /// resolves under a gid of its own before `follow-torrent` spawns the real
    /// download (see `add::finish`), and aria2 names that gid
    /// `[METADATA]<name>`. While it is active or waiting it is the only
    /// evidence the add exists, so it is exactly the row that should be on
    /// screen; once the real download exists it moves to the stopped list and
    /// is replaced rather than duplicated.
    pub async fn downloads(&self) -> AppResult<Vec<Download>> {
        let started = std::time::Instant::now();
        let [mut downloads, waiting, stopped] = self.tell_all().await?;
        let read_in = started.elapsed();
        downloads.extend(waiting);
        downloads.extend(stopped.into_iter().filter(|d| !d.is_metadata()));
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as i64);
        stamp(
            &mut self.readings.lock().unwrap_or_else(|e| e.into_inner()),
            &mut downloads,
            now_ms,
            read_in,
        );
        Ok(downloads)
    }

    pub async fn pause(&self, gid: &str) -> AppResult<()> {
        self.call::<String>("aria2.pause", serde_json::json!([gid]))
            .await?;
        Ok(())
    }

    pub async fn unpause(&self, gid: &str) -> AppResult<()> {
        self.call::<String>("aria2.unpause", serde_json::json!([gid]))
            .await?;
        Ok(())
    }

    /// Stop it now. `forceRemove`, not `remove`: the graceful one announces the
    /// stop to every tracker and waits for the peers to go before the download
    /// leaves the active list, and the press that reaches here is someone who
    /// has already decided — held open while it happens. Trying `remove` first
    /// and falling back bought the polite version at the cost of that wait plus
    /// a failed call on every download aria2 had already stopped.
    ///
    /// aria2 refuses this for a download that is already stopped, which is what
    /// `remove_download_result` is for.
    pub async fn remove(&self, gid: &str) -> AppResult<()> {
        self.call::<String>("aria2.forceRemove", serde_json::json!([gid]))
            .await?;
        Ok(())
    }

    /// Clears the corpse out of the stopped list. Without this a removed
    /// download stays in `tellStopped` and the list fills up with them.
    pub async fn remove_download_result(&self, gid: &str) -> AppResult<()> {
        self.call::<String>("aria2.removeDownloadResult", serde_json::json!([gid]))
            .await?;
        Ok(())
    }

    /// Changes options on a download already added — `dir` and `select-file`
    /// among them, which is how a torrent's real destination and file
    /// selection get set on the download `follow-torrent` spawned from a
    /// resolved magnet, rather than on a second `addUri` racing its infohash.
    /// aria2 restarts the download internally to apply it; no second gid, no
    /// caller-visible interruption.
    pub async fn change_option(&self, gid: &str, options: serde_json::Value) -> AppResult<()> {
        self.call::<String>("aria2.changeOption", serde_json::json!([gid, options]))
            .await?;
        Ok(())
    }

    /// Whether `select-file` has been set on this download.
    ///
    /// The one durable mark that an add finished. aria2 holds it — nothing on
    /// this side does — and it is written exactly once, by
    /// `routes::finish_add_inner`, at the end of the sequence that narrows a
    /// download to the files worth keeping. So its absence says the add did
    /// not get that far, and `resume` reads it to tell a download waiting to
    /// be finished from one somebody deliberately paused.
    ///
    /// Absent rather than empty when unset: aria2 omits the key from
    /// `getOption` entirely, which is why this answers a bool rather than
    /// handing back a string nobody would know how to read.
    pub async fn has_selection(&self, gid: &str) -> AppResult<bool> {
        let options: HashMap<String, String> = self
            .call("aria2.getOption", serde_json::json!([gid]))
            .await?;
        Ok(options.get("select-file").is_some_and(|v| !v.is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stopped list is read from its newest end, so what just finished is
    /// always in it, and handed on in aria2's own oldest-first order.
    #[tokio::test]
    async fn the_stopped_list_is_read_newest_first_and_shown_oldest_first() {
        async fn rpc(
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> axum::Json<serde_json::Value> {
            let stopped = |gid: &str| serde_json::json!({"gid": gid, "status": "complete", "dir": "/d", "files": []});
            let results: Vec<_> = body["params"][0]
                .as_array()
                .unwrap()
                .iter()
                .map(|call| match call["methodName"].as_str().unwrap() {
                    "aria2.tellStopped" => {
                        assert_eq!(call["params"][0], -1, "read from the oldest end");
                        serde_json::json!([[stopped("newest"), stopped("older")]])
                    }
                    _ => serde_json::json!([[]]),
                })
                .collect();
            axum::Json(serde_json::json!({"jsonrpc": "2.0", "id": "mariastew", "result": results}))
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(
                listener,
                axum::Router::new().route("/", axum::routing::post(rpc)),
            )
            .await
            .unwrap()
        });

        let downloads = Aria2::new(url, reqwest::Client::new())
            .downloads()
            .await
            .unwrap();
        assert_eq!(
            downloads.iter().map(|d| d.gid.as_str()).collect::<Vec<_>>(),
            ["older", "newest"]
        );
    }
}
