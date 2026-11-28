#![expect(
    unused_variables,
    dead_code,
    clippy::needless_pass_by_value,
    reason = "sketch: bodies are todo!()"
)]

#[cfg(target_os = "linux")]
pub mod alsa_output;
pub mod config;
pub mod discovery;
pub mod metrics;
pub mod updater;
