use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use crate::source::spotify::SpotifyConfig;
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
    /// `--source spotify:<device name>` or `--source test-tone`, repeatable,
    /// default `test-tone`. [`bounce_common::ids::SourceId`]s follow flag
    /// order from 0. A Spotify source runs `--soloist <path>`, default
    /// `soloist` on `PATH`, and looks for `PipeWire`'s `client.conf` in
    /// `--pipewire-conf-dir <path>` first. Its files live in
    /// `<data-dir>/spotify/<device name slug>`.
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
    Invalid { flag: &'static str, value: String },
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
        let mut soloist = PathBuf::from("soloist");
        let mut pipewire_conf_dir: Option<PathBuf> = None;
        let mut sources = Vec::new();

        while let Some(arg) = args.next() {
            let mut value = |flag| args.next().ok_or(ConfigError::MissingValue(flag));
            match arg.as_str() {
                "--listen" => listen = parse_addr("--listen", value("--listen")?)?,
                "--http" => http = parse_addr("--http", value("--http")?)?,
                "--data-dir" => data_dir = value("--data-dir")?.into(),
                "--web-dir" => web_dir = value("--web-dir")?.into(),
                "--soloist" => soloist = value("--soloist")?.into(),
                "--pipewire-conf-dir" => {
                    pipewire_conf_dir = Some(value("--pipewire-conf-dir")?.into());
                }
                "--no-mdns" => advertise = false,
                "--source" => sources.push(value("--source")?),
                _ => return Err(ConfigError::UnknownFlag(arg)),
            }
        }
        if sources.is_empty() {
            sources.push("test-tone".to_owned());
        }
        let spotify_dir = data_dir.join("spotify");
        let mut dirs = HashSet::new();
        let sources = sources
            .into_iter()
            .map(|spec| {
                let source = parse_source(
                    spec.clone(),
                    &spotify_dir,
                    &soloist,
                    pipewire_conf_dir.as_deref(),
                )?;
                match &source {
                    SourceConfig::Spotify(s) if !dirs.insert(s.dir.clone()) => {
                        Err(ConfigError::Invalid {
                            flag: "--source",
                            value: spec,
                        })
                    }
                    _ => Ok(source),
                }
            })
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

/// Runs after every flag is read, so `--data-dir` may follow `--source`.
fn parse_source(
    spec: String,
    spotify_dir: &Path,
    soloist: &Path,
    pipewire_conf_dir: Option<&Path>,
) -> Result<SourceConfig, ConfigError> {
    match spec.split_once(':') {
        Some(("spotify", name)) => SpotifyConfig::new(
            name.to_owned(),
            soloist.to_owned(),
            spotify_dir,
            pipewire_conf_dir.map(Path::to_owned),
        )
        .map(SourceConfig::Spotify)
        .ok_or(ConfigError::Invalid {
            flag: "--source",
            value: spec,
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

    fn spotify(source: &SourceConfig) -> &SpotifyConfig {
        match source {
            SourceConfig::Spotify(config) => config,
            SourceConfig::TestTone(_) => panic!("expected a Spotify source"),
        }
    }

    #[test]
    fn sources_keep_flag_order() {
        let config = parse(&["--source", "test-tone", "--source", "spotify:Den"]).unwrap();
        assert!(matches!(config.sources[0], SourceConfig::TestTone(_)));
        assert_eq!(spotify(&config.sources[1]).device_name, "Den");
    }

    #[test]
    fn spotify_data_follows_data_dir_given_after_source() {
        let config = parse(&["--source", "spotify:Den", "--data-dir", "/tmp/b"]).unwrap();
        let source = spotify(&config.sources[0]);
        assert_eq!(source.dir, Path::new("/tmp/b/spotify/den"));
        assert_eq!(source.sink, "bounce-spotify-den");
    }

    #[test]
    fn swapping_spotify_sources_keeps_each_devices_data_dir() {
        let dir_of = |args: &[&str]| -> Vec<(String, PathBuf)> {
            let config = parse(args).unwrap();
            config
                .sources
                .iter()
                .map(|s| (spotify(s).device_name.clone(), spotify(s).dir.clone()))
                .collect()
        };
        let mut forward = dir_of(&["--source", "spotify:Den", "--source", "spotify:Kitchen"]);
        let mut swapped = dir_of(&["--source", "spotify:Kitchen", "--source", "spotify:Den"]);
        assert_eq!(forward[0].0, "Den");
        assert_eq!(swapped[0].0, "Kitchen");
        forward.sort();
        swapped.sort();
        assert_eq!(forward, swapped);
    }

    #[test]
    fn spotify_flags_reach_every_spotify_source() {
        let config = parse(&[
            "--source",
            "spotify:Den",
            "--soloist",
            "/opt/soloist",
            "--pipewire-conf-dir",
            "/nix/pw",
        ])
        .unwrap();
        let source = spotify(&config.sources[0]);
        assert_eq!(source.soloist, Path::new("/opt/soloist"));
        assert_eq!(
            source.pipewire_conf_dir.as_deref(),
            Some(Path::new("/nix/pw"))
        );
        let config = parse(&["--source", "spotify:Den"]).unwrap();
        assert_eq!(spotify(&config.sources[0]).soloist, Path::new("soloist"));
        assert_eq!(spotify(&config.sources[0]).pipewire_conf_dir, None);
    }

    #[test]
    fn rejects_spotify_sources_whose_names_share_a_slug() {
        assert!(matches!(
            parse(&[
                "--source",
                "spotify:Living Room",
                "--source",
                "spotify:living-room"
            ]),
            Err(ConfigError::Invalid { flag: "--source", value }) if value == "spotify:living-room"
        ));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(parse(&["--port"]), Err(ConfigError::UnknownFlag(f)) if f == "--port"));
        assert!(matches!(
            parse(&["--listen"]),
            Err(ConfigError::MissingValue("--listen"))
        ));
        assert!(matches!(
            parse(&["--soloist"]),
            Err(ConfigError::MissingValue("--soloist"))
        ));
        for spec in ["spotify:", "spotify:!!", "spotify", "radio"] {
            assert!(
                matches!(
                    parse(&["--source", spec]),
                    Err(ConfigError::Invalid {
                        flag: "--source",
                        ..
                    })
                ),
                "{spec}"
            );
        }
    }
}
