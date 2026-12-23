//! aria2's answers as they are sent: text throughout, with a field left out where it does not apply.

use std::time::Duration;

use serde::Deserialize;

use super::{Download, File, Status};
use crate::error::{AppError, AppResult};

/// The fields `RawDownload` reads, passed as `keys` so aria2 leaves out the
/// rest — `bitfield` above all, a hex string as long as the torrent has
/// pieces, for every download on every tick.
pub(super) const KEYS: &[&str] = &[
    "gid",
    "status",
    "totalLength",
    "completedLength",
    "uploadLength",
    "downloadSpeed",
    "uploadSpeed",
    "connections",
    "numSeeders",
    "errorMessage",
    "errorCode",
    "dir",
    "files",
    "pieceLength",
    "numPieces",
    "verifiedLength",
    "verifyIntegrityPending",
    "infoHash",
    "bittorrent",
    "followedBy",
];

/// aria2's wire shape — everything is a string, some fields are optional.
#[derive(Deserialize, Default)]
pub(super) struct RawDownload {
    #[serde(default)]
    gid: String,
    #[serde(default)]
    status: String,
    #[serde(default, rename = "totalLength")]
    total_length: String,
    #[serde(default, rename = "completedLength")]
    completed_length: String,
    #[serde(default, rename = "uploadLength")]
    upload_length: String,
    #[serde(default, rename = "downloadSpeed")]
    download_speed: String,
    #[serde(default, rename = "uploadSpeed")]
    upload_speed: String,
    #[serde(default)]
    connections: String,
    #[serde(default, rename = "numSeeders")]
    num_seeders: Option<String>,
    #[serde(default, rename = "errorMessage")]
    error_message: Option<String>,
    #[serde(default, rename = "errorCode")]
    error_code: Option<String>,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    files: Vec<RawFile>,
    #[serde(default, rename = "pieceLength")]
    piece_length: String,
    #[serde(default, rename = "numPieces")]
    num_pieces: String,
    // Both absent unless a hash check is pending or running — which is the
    // whole signal, so neither may default to a value that looks like one.
    #[serde(default, rename = "verifiedLength")]
    verified_length: Option<String>,
    #[serde(default, rename = "verifyIntegrityPending")]
    verify_integrity_pending: Option<String>,
    #[serde(default, rename = "infoHash")]
    info_hash: Option<String>,
    #[serde(default)]
    bittorrent: Option<RawBittorrent>,
    #[serde(default, rename = "followedBy")]
    followed_by: Vec<String>,
}

#[derive(Deserialize, Default)]
struct RawFile {
    #[serde(default)]
    index: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    length: String,
    #[serde(default, rename = "completedLength")]
    completed_length: String,
    #[serde(default)]
    selected: String,
}

#[derive(Deserialize, Default)]
struct RawBittorrent {
    #[serde(default)]
    info: Option<RawBtInfo>,
}

#[derive(Deserialize, Default)]
struct RawBtInfo {
    #[serde(default)]
    name: Option<String>,
}

impl From<RawFile> for File {
    fn from(f: RawFile) -> Self {
        File {
            index: f.index.parse().unwrap_or(0),
            path: f.path,
            length: f.length.parse().unwrap_or(0),
            completed_length: f.completed_length.parse().unwrap_or(0),
            selected: f.selected == "true",
        }
    }
}

impl RawDownload {
    /// Numeric fields default to 0; only an unrecognized status fails the download.
    pub(super) fn into_download(self) -> AppResult<Download> {
        let status = self.status.parse::<Status>().map_err(|_| {
            AppError::Upstream(format!("aria2: unrecognised status {:?}", self.status))
        })?;
        let bittorrent_name = self.bittorrent.and_then(|b| b.info).and_then(|i| i.name);
        Ok(Download {
            gid: self.gid,
            status,
            total_length: self.total_length.parse().unwrap_or(0),
            completed_length: self.completed_length.parse().unwrap_or(0),
            upload_length: self.upload_length.parse().unwrap_or(0),
            download_speed: self.download_speed.parse().unwrap_or(0),
            upload_speed: self.upload_speed.parse().unwrap_or(0),
            measured_at_ms: 0,
            read_in: Duration::ZERO,
            connections: self.connections.parse().unwrap_or(0),
            num_seeders: self.num_seeders.and_then(|s| s.parse().ok()).unwrap_or(0),
            error_message: self.error_message,
            // aria2 reports `0` for a download that stopped successfully, and
            // a success code carried in a field named for errors is how a
            // finished torrent ends up explaining itself as a failure.
            error_code: self
                .error_code
                .and_then(|c| c.parse::<u32>().ok())
                .filter(|c| *c != 0),
            dir: self.dir,
            files: self.files.into_iter().map(File::from).collect(),
            piece_length: self.piece_length.parse().unwrap_or(0),
            num_pieces: self.num_pieces.parse().unwrap_or(0),
            verified_length: self.verified_length.and_then(|v| v.parse().ok()),
            verify_integrity_pending: self.verify_integrity_pending.as_deref() == Some("true"),
            info_hash: self.info_hash,
            bittorrent_name,
            followed_by: self.followed_by,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct RpcError {
    pub(super) message: String,
}

#[derive(Deserialize)]
pub(super) struct RpcResponse<T> {
    pub(super) result: Option<T>,
    pub(super) error: Option<RpcError>,
}

/// One call's answer inside a `system.multicall`: a one-element array holding
/// the result, or a fault object in its place.
pub(super) enum MulticallResult {
    Ok(Vec<RawDownload>),
    Fault(String),
}

/// By hand rather than `#[serde(untagged)]`, which buffers its whole input
/// before trying each variant — every download, every tick.
impl<'de> Deserialize<'de> for MulticallResult {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = MulticallResult;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a one-element result array or a fault object")
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let downloads = seq
                    .next_element()?
                    .ok_or_else(|| serde::de::Error::invalid_length(0, &self))?;
                Ok(MulticallResult::Ok(downloads))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut fault = None;
                while let Some(key) = map.next_key::<String>()? {
                    if key == "faultString" {
                        fault = Some(map.next_value()?);
                    } else {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
                Ok(MulticallResult::Fault(
                    fault.unwrap_or_else(|| "fault with no message".to_string()),
                ))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

impl MulticallResult {
    pub(super) fn into_downloads(self, method: &str) -> AppResult<Vec<Download>> {
        match self {
            MulticallResult::Ok(raws) => raws.into_iter().map(RawDownload::into_download).collect(),
            MulticallResult::Fault(fault) => Err(AppError::Upstream(format!("{method}: {fault}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_download(value: serde_json::Value) -> AppResult<Download> {
        let raw: RawDownload =
            serde_json::from_value(value).map_err(|e| AppError::Upstream(format!("aria2: {e}")))?;
        raw.into_download()
    }

    #[test]
    fn a_torrent_response_parses() {
        let value = serde_json::json!({
            "gid": "abc123",
            "status": "active",
            "totalLength": "1048576",
            "completedLength": "524288",
            "downloadSpeed": "1024",
            "uploadSpeed": "0",
            "connections": "3",
            "numSeeders": "5",
            "dir": "/downloads",
            "files": [
                {"index": "1", "path": "/downloads/Movie.mkv", "length": "1048576", "selected": "true"},
                {"index": "2", "path": "/downloads/Movie.nfo", "length": "0", "selected": "false"},
            ],
            "bittorrent": {"info": {"name": "Movie"}},
        });
        let d = parse_download(value).unwrap();
        assert_eq!(d.gid, "abc123");
        assert_eq!(d.status, Status::Active);
        assert_eq!(d.total_length, 1_048_576);
        assert_eq!(d.completed_length, 524_288);
        assert_eq!(d.download_speed, 1024);
        assert_eq!(d.connections, 3);
        assert_eq!(d.num_seeders, 5);
        assert_eq!(d.bittorrent_name.as_deref(), Some("Movie"));
        assert_eq!(d.files.len(), 2);
        assert_eq!(d.files[0].index, 1);
        assert!(d.files[0].selected);
        assert_eq!(d.files[1].index, 2);
        assert!(!d.files[1].selected);
    }

    /// Every field `RawDownload` reads has to be asked for by name, or the poll
    /// silently reads its default. The field list is the one serde's derive
    /// generates, so a field added without a key fails here.
    #[test]
    fn keys_are_exactly_the_fields_a_download_is_read_from() {
        struct Capture<'a>(&'a mut &'static [&'static str]);
        impl<'de> serde::Deserializer<'de> for Capture<'_> {
            type Error = serde::de::value::Error;
            fn deserialize_any<V: serde::de::Visitor<'de>>(
                self,
                _: V,
            ) -> Result<V::Value, Self::Error> {
                Err(serde::de::Error::custom("not a struct"))
            }
            fn deserialize_struct<V: serde::de::Visitor<'de>>(
                self,
                _: &'static str,
                fields: &'static [&'static str],
                _: V,
            ) -> Result<V::Value, Self::Error> {
                *self.0 = fields;
                Err(serde::de::Error::custom("captured"))
            }
            serde::forward_to_deserialize_any! {
                bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
                byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct map
                enum identifier ignored_any
            }
        }

        let mut fields: &'static [&'static str] = &[];
        let _ = RawDownload::deserialize(Capture(&mut fields));
        let mut fields = fields.to_vec();
        let mut keys = KEYS.to_vec();
        fields.sort_unstable();
        keys.sort_unstable();
        assert_eq!(fields, keys);
    }

    /// A malformed download reports the field at fault rather than a generic
    /// "did not match".
    #[test]
    fn a_multicall_entry_is_a_result_or_a_fault() {
        let parsed: Vec<MulticallResult> = serde_json::from_value(serde_json::json!([
            [[{"gid": "a", "status": "active"}]],
            {"faultCode": 1, "faultString": "nope"},
        ]))
        .unwrap();
        assert!(matches!(&parsed[0], MulticallResult::Ok(d) if d.len() == 1));
        assert!(matches!(&parsed[1], MulticallResult::Fault(f) if f == "nope"));

        let err = serde_json::from_value::<MulticallResult>(serde_json::json!([[{"files": 3}]]))
            .err()
            .unwrap();
        assert!(err.to_string().contains("sequence"), "{err}");
    }

    #[test]
    fn a_non_torrent_response_has_no_bittorrent_and_zero_seeders() {
        let value = serde_json::json!({
            "gid": "abc123",
            "status": "active",
            "totalLength": "100",
            "completedLength": "50",
            "downloadSpeed": "0",
            "uploadSpeed": "0",
            "connections": "1",
            "dir": "/downloads",
            "files": [],
        });
        let d = parse_download(value).unwrap();
        assert_eq!(d.num_seeders, 0);
        assert!(d.bittorrent_name.is_none());
    }

    /// aria2 reports `errorCode` on completed downloads too, where it is `0`.
    /// Carried through as an error it would explain every finished torrent as
    /// a failure.
    #[test]
    fn a_success_code_is_not_an_error_code() {
        let value = serde_json::json!({
            "gid": "abc123", "status": "complete", "errorCode": "0",
            "totalLength": "100", "completedLength": "100", "downloadSpeed": "0",
            "uploadSpeed": "0", "connections": "0", "dir": "/downloads", "files": [],
        });
        assert_eq!(parse_download(value).unwrap().error_code, None);

        let value = serde_json::json!({
            "gid": "abc123", "status": "error", "errorCode": "9",
            "totalLength": "100", "completedLength": "0", "downloadSpeed": "0",
            "uploadSpeed": "0", "connections": "0", "dir": "/downloads", "files": [],
        });
        assert_eq!(parse_download(value).unwrap().error_code, Some(9));
    }
}
