//! Everything else the server needs to debug a device nobody can SSH
//! into comfortably: the Pi's vitals and the previous boot's crash.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bounce_client_core::clock::ClockSync;
use bounce_client_core::player::PlaybackCounters;
use bounce_client_core::telemetry::LogBuffer;
use bounce_common::protocol::Diagnostics;
use bounce_common::telemetry::{FaultKind, MetricsSample};
use bounce_common::time::SinceBoot;

/// Reads the Pi's vitals: `/proc/loadavg`, `/proc/meminfo`,
/// `/sys/class/thermal/thermal_zone0/temp`, `/proc/net/wireless`, and
/// `vcgencmd get_throttled` for undervoltage, the most common Pi Zero fault.
pub struct MetricsCollector {}

impl MetricsCollector {
    pub fn sample(
        &mut self,
        now: SinceBoot,
        playback: &PlaybackCounters,
        clock: &ClockSync,
    ) -> MetricsSample {
        todo!()
    }

    /// For [`bounce_common::protocol::Command::CollectDiagnostics`]. Includes
    /// `journalctl -b -1`, which covers what the panic hook can't catch: OOM
    /// kills, segfaults, power loss.
    pub fn diagnostics(&mut self, request: u64) -> Diagnostics {
        todo!()
    }
}

/// Persists a panic to disk from the panic hook, so the next boot can
/// report it. The only disk write telemetry does.
pub struct CrashRecorder {
    path: PathBuf,
}

impl CrashRecorder {
    pub fn install(path: PathBuf, logs: Arc<Mutex<LogBuffer>>) -> Self {
        todo!()
    }

    /// Reads and deletes the previous boot's crash file.
    #[must_use]
    pub fn take_previous(&self) -> Option<FaultKind> {
        todo!()
    }
}
