//! When a download's reading last changed, which is what a page moves its bytes from.

use std::collections::HashMap;
use std::time::Duration;

use super::Download;

/// What a download's reading is told apart by, and when it last changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reading {
    completed_length: u64,
    verified_length: Option<u64>,
    download_speed: u64,
    at_ms: i64,
    read_in: Duration,
}

/// Give each download the instant its reading last changed.
///
/// A page moves a download's bytes from its rate between readings, and takes
/// a new instant as a new reading to move from. Stamped with the time of
/// every read, an unchanged reading would restart from the same bytes each
/// poll, drawing a sawtooth, a download that stalled with its last rate
/// still reported would never stop, and a row that had not changed would be
/// sent again on every pass. The instant, and how long the read that
/// brought it took, change only when the bytes or the rate do.
pub(super) fn stamp(
    readings: &mut HashMap<String, Reading>,
    downloads: &mut [Download],
    now_ms: i64,
    read_in: Duration,
) {
    let mut seen = HashMap::with_capacity(downloads.len());
    for d in downloads {
        let reading = match readings.get(&d.gid) {
            Some(last)
                if (
                    last.completed_length,
                    last.verified_length,
                    last.download_speed,
                ) == (d.completed_length, d.verified_length, d.download_speed) =>
            {
                *last
            }
            _ => Reading {
                completed_length: d.completed_length,
                verified_length: d.verified_length,
                download_speed: d.download_speed,
                at_ms: now_ms,
                read_in,
            },
        };
        d.measured_at_ms = reading.at_ms;
        d.read_in = reading.read_in;
        seen.insert(d.gid.clone(), reading);
    }
    *readings = seen;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aria2::Status;

    #[test]
    fn a_reading_keeps_its_instant_until_its_bytes_or_rate_change() {
        let mut readings = HashMap::new();
        let mut d = active();
        d.completed_length = 10;
        d.download_speed = 5;
        let read = |readings: &mut HashMap<String, Reading>, d: &Download, now_ms, ms| {
            let mut list = [d.clone()];
            stamp(readings, &mut list, now_ms, Duration::from_millis(ms));
            let [d] = list;
            (d.measured_at_ms, d.read_in.as_millis())
        };
        assert_eq!(read(&mut readings, &d, 1_000, 20), (1_000, 20));
        assert_eq!(read(&mut readings, &d, 1_100, 30), (1_000, 20));
        d.completed_length = 11;
        assert_eq!(read(&mut readings, &d, 1_200, 40), (1_200, 40));
        d.download_speed = 0;
        assert_eq!(read(&mut readings, &d, 1_300, 50), (1_300, 50));
        let other = Download {
            gid: "other".to_string(),
            ..active()
        };
        read(&mut readings, &other, 1_400, 10);
        assert_eq!(readings.keys().collect::<Vec<_>>(), ["other"]);
    }

    fn active() -> Download {
        Download {
            status: Status::Active,
            ..Download::fixture()
        }
    }
}
