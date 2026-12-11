use std::net::SocketAddr;
use std::path::PathBuf;

use crate::source::test_tone::TestToneConfig;
use crate::source::SourceConfig;

pub struct Config {
    /// `--listen <addr>` for client sessions, default `0.0.0.0:7700`. Port 0
    /// picks a free port.
    pub listen: SocketAddr,
    /// `--http <addr>` for the web UI, release artifacts and the API in
    /// [`crate::http`], default `0.0.0.0:7701`. Port 0 picks a free port.
    pub http: SocketAddr,
    /// `--data-dir <path>`, default `/var/lib/bounce`.
    pub data_dir: PathBuf,
    /// `--web-dir <path>`, default `/usr/share/bounce/web`. The built web
    /// UI (`trunk build --release` in `web/` writes it to `web/dist`),
    /// served at `/` on the HTTP address.
    pub web_dir: PathBuf,
    /// Off with `--no-mdns`.
    pub advertise: bool,
    /// `--source test-tone`, repeatable, default `test-tone`.
    /// [`bounce_common::ids::SourceId`]s follow flag order from 0.
    pub sources: Vec<SourceConfig>,
}

/// Printed to stdout once both listeners are bound, as
/// `bounce-server ready session=<addr> http=<addr>`. With port 0 this is the
/// only way to learn the ports, and scripts wait for it as the ready signal.
pub const READY_PREFIX: &str = "bounce-server ready";

#[derive(Debug)]
pub enum ConfigError {
    UnknownFlag(String),
    MissingValue(&'static str),
    Invalid {
        flag: &'static str,
        value: String,
    },
    Unavailable {
        flag: &'static str,
        value: String,
        reason: &'static str,
    },
}

impl Config {
    /// # Errors
    ///
    /// On an unknown flag or a malformed value.
    pub fn from_args(mut args: impl Iterator<Item = String>) -> Result<Self, ConfigError> {
        let mut listen = SocketAddr::from(([0, 0, 0, 0], 7700));
        let mut http = SocketAddr::from(([0, 0, 0, 0], 7701));
        let mut data_dir = PathBuf::from("/var/lib/bounce");
        let mut web_dir = PathBuf::from("/usr/share/bounce/web");
        let mut advertise = true;
        let mut sources = Vec::new();

        while let Some(arg) = args.next() {
            let mut value = |flag| args.next().ok_or(ConfigError::MissingValue(flag));
            match arg.as_str() {
                "--listen" => listen = parse_addr("--listen", value("--listen")?)?,
                "--http" => http = parse_addr("--http", value("--http")?)?,
                "--data-dir" => data_dir = value("--data-dir")?.into(),
                "--web-dir" => web_dir = value("--web-dir")?.into(),
                "--no-mdns" => advertise = false,
                "--source" => sources.push(value("--source")?),
                _ => return Err(ConfigError::UnknownFlag(arg)),
            }
        }
        if sources.is_empty() {
            sources.push("test-tone".to_owned());
        }
        let sources = sources
            .into_iter()
            .map(parse_source)
            .collect::<Result<_, _>>()?;

        Ok(Self {
            listen,
            http,
            data_dir,
            web_dir,
            advertise,
            sources,
        })
    }
}

fn parse_addr(flag: &'static str, value: String) -> Result<SocketAddr, ConfigError> {
    value
        .parse()
        .map_err(|_| ConfigError::Invalid { flag, value })
}

fn parse_source(spec: String) -> Result<SourceConfig, ConfigError> {
    match spec.split_once(':') {
        Some(("spotify", name)) if !name.is_empty() => Err(ConfigError::Unavailable {
            flag: "--source",
            value: spec,
            reason: "the Spotify source is being rebuilt on Soloist",
        }),
        None if spec == "test-tone" => Ok(SourceConfig::TestTone(TestToneConfig {
            name: "Test tone".to_owned(),
            frequency_hz: 440,
            sample_rate: 48_000,
        })),
        _ => Err(ConfigError::Invalid {
            flag: "--source",
            value: spec,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Config, ConfigError> {
        Config::from_args(args.iter().map(|&a| a.to_owned()))
    }

    #[test]
    fn defaults_to_one_test_tone_source() {
        let config = parse(&[]).unwrap();
        assert_eq!(config.sources.len(), 1);
        assert!(matches!(config.sources[0], SourceConfig::TestTone(_)));
    }

    #[test]
    fn sources_keep_flag_order() {
        let config = parse(&["--source", "test-tone", "--source", "test-tone"]).unwrap();
        assert_eq!(config.sources.len(), 2);
        assert!(config
            .sources
            .iter()
            .all(|s| matches!(s, SourceConfig::TestTone(_))));
    }

    #[test]
    fn spotify_source_is_unavailable() {
        let Err(ConfigError::Unavailable { value, reason, .. }) =
            parse(&["--source", "spotify:Den"])
        else {
            panic!("expected Unavailable");
        };
        assert_eq!(value, "spotify:Den");
        assert!(reason.contains("the Spotify source is being rebuilt on Soloist"));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(parse(&["--port"]), Err(ConfigError::UnknownFlag(f)) if f == "--port"));
        assert!(matches!(
            parse(&["--listen"]),
            Err(ConfigError::MissingValue("--listen"))
        ));
        assert!(matches!(
            parse(&["--source", "spotify:"]),
            Err(ConfigError::Invalid {
                flag: "--source",
                ..
            })
        ));
    }
}
