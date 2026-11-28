//! The server's HTTP API, shared with the web UI so both parse one schema.
//! `server/src/http.rs` documents the routes.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ids::{ClientId, SourceId, StreamId, Version, ZoneId};
use crate::protocol::{Command, DesiredState, ReportedState};
use crate::telemetry::Level;
use crate::update::Release;
use crate::zone::{Volume, Zone};

/// `GET /api/state`. Clients, zones and sources, each sorted by id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateView {
    pub clients: Vec<ClientView>,
    pub zones: Vec<Zone>,
    pub sources: Vec<SourceView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientView {
    pub id: ClientId,
    pub hostname: String,
    pub version: Version,
    pub online: bool,
    pub zone: Option<ZoneId>,
    pub output_latency: OutputLatency,
    pub desired: DesiredState,
    pub reported: Option<ReportedState>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceView {
    pub id: SourceId,
    pub kind: SourceKind,
    pub name: String,
    pub volume: Volume,
    /// The last track the casting app announced. Kept while idle.
    pub track: Option<TrackMetadata>,
    /// `None` while idle.
    pub stream: Option<StreamId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackMetadata {
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub cover_url: Option<String>,
    pub duration: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    Spotify,
    TestTone,
}

/// `GET /api/logs`. One stored log record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogView {
    /// Hex, since a JSON number loses the low bits of a random `u64`.
    pub boot: String,
    pub seq: u64,
    /// Microseconds since the Unix epoch.
    pub wall_us: u64,
    pub level: Level,
    pub target: String,
    pub message: String,
    pub fields: Vec<(String, String)>,
}

/// `POST /api/admin`, as serde's externally tagged JSON, such as
/// `{"RouteZone":{"zone":1,"source":0}}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AdminRequest {
    UpsertZone {
        zone: ZoneId,
        name: String,
    },
    /// Its members are left in no zone, and stop playing.
    DeleteZone {
        zone: ZoneId,
    },
    MoveClient {
        client: ClientId,
        zone: Option<ZoneId>,
    },
    /// Which zones hear the Spotify device is chosen here, not in Spotify.
    RouteZone {
        zone: ZoneId,
        source: Option<SourceId>,
    },
    SetZoneVolume {
        zone: ZoneId,
        volume: Volume,
    },
    SetSourceVolume {
        source: SourceId,
        volume: Volume,
    },
    RenameClient {
        client: ClientId,
        name: String,
    },
    SetOutputLatency {
        client: ClientId,
        latency_us: OutputLatency,
    },
    /// Drops an offline client and its settings. Ignored while the client
    /// is online, since it would reappear on its next message anyway. A
    /// forgotten client that connects again starts with no zone.
    ForgetClient {
        client: ClientId,
    },
    PublishRelease(Release),
    /// `None` tracks the latest release for the client's target.
    PinRelease {
        client: ClientId,
        version: Option<Version>,
    },
    SendCommand {
        client: ClientId,
        command: Command,
    },
}

/// The delay between a client handing a frame to its sound card and the
/// speaker sounding it. The client starts each chunk this much earlier.
/// Whole microseconds in JSON, at most [`OutputLatency::MAX`], so the
/// server rejects a typo that would eat the whole playout delay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct OutputLatency(u32);

impl OutputLatency {
    pub const MAX: Self = Self(500_000);

    #[must_use]
    pub fn from_micros(micros: u32) -> Option<Self> {
        (micros <= Self::MAX.0).then_some(Self(micros))
    }

    #[must_use]
    pub fn micros(self) -> u32 {
        self.0
    }

    #[must_use]
    pub fn duration(self) -> Duration {
        Duration::from_micros(u64::from(self.0))
    }
}

impl TryFrom<u32> for OutputLatency {
    type Error = &'static str;

    fn try_from(micros: u32) -> Result<Self, Self::Error> {
        Self::from_micros(micros).ok_or("output latency must be at most 500000 µs")
    }
}

impl From<OutputLatency> for u32 {
    fn from(latency: OutputLatency) -> Self {
        latency.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_latency_is_whole_microseconds_up_to_half_a_second() {
        let request: AdminRequest = serde_json::from_str(
            r#"{"SetOutputLatency":{"client":"b0c00000000000000000000000000001","latency_us":15000}}"#,
        )
        .unwrap();
        let AdminRequest::SetOutputLatency { latency_us, .. } = request else {
            panic!("parsed as {request:?}");
        };
        assert_eq!(latency_us.duration(), Duration::from_millis(15));
        assert_eq!(serde_json::to_string(&latency_us).unwrap(), "15000");

        assert!(serde_json::from_str::<OutputLatency>("500000").is_ok());
        for bad in ["500001", "-1", "1.5", "\"15000\""] {
            assert!(
                serde_json::from_str::<OutputLatency>(bad).is_err(),
                "{bad} accepted"
            );
        }
    }
}
