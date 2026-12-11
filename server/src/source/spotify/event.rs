//! Soloist's WebSocket API: events in, commands out.

use std::time::Duration;

use serde::Deserialize;

use bounce_common::api::TrackMetadata;
use bounce_common::zone::Volume;

/// Event types the source does not use fall into [`Event::Other`], so only
/// malformed JSON or a malformed known event fails to parse.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    PlaybackChanged {
        status: Status,
    },
    /// Soloist sends one on connect, and after most changes.
    PlaybackState {
        status: Status,
        item: Option<Entity>,
        volume: Option<u8>,
    },
    TrackChanged {
        item: Entity,
    },
    VolumeChanged {
        volume: u8,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Idle,
    Playing,
    Paused,
    Buffering,
    #[serde(other)]
    Unknown,
}

/// Any field may be missing. Soloist sometimes sends a track with only its
/// duration, and an empty item while idle.
#[derive(Debug, Default, Deserialize)]
pub struct Entity {
    uri: Option<String>,
    #[serde(default)]
    decorations: Decorations,
}

#[derive(Debug, Default, Deserialize)]
struct Decorations {
    identity: Option<Identity>,
    visual_identity: Option<VisualIdentity>,
    parent: Option<Related>,
    #[serde(default)]
    creators: Vec<Related>,
    playback: Option<Playback>,
}

#[derive(Debug, Default, Deserialize)]
struct Identity {
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct VisualIdentity {
    #[serde(default)]
    cover: Vec<Cover>,
}

#[derive(Debug, Deserialize)]
struct Cover {
    url: String,
    #[serde(default)]
    size: CoverSize,
}

/// Ordered by resolution, so a size Soloist adds later ranks lowest.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
enum CoverSize {
    #[serde(rename = "small")]
    Small = 1,
    #[serde(rename = "default")]
    Medium = 2,
    #[serde(rename = "large")]
    Large = 3,
    #[serde(rename = "xlarge")]
    ExtraLarge = 4,
    #[default]
    #[serde(other)]
    Unknown = 0,
}

#[derive(Debug, Default, Deserialize)]
struct Related {
    #[serde(default)]
    entity: Named,
}

#[derive(Debug, Default, Deserialize)]
struct Named {
    #[serde(default)]
    decorations: NamedDecorations,
}

#[derive(Debug, Default, Deserialize)]
struct NamedDecorations {
    identity: Option<Identity>,
}

#[derive(Debug, Default, Deserialize)]
struct Playback {
    #[serde(default)]
    duration_ms: u64,
}

impl Related {
    fn name(&self) -> Option<&str> {
        self.entity.decorations.identity.as_ref()?.name.as_deref()
    }
}

/// A track Soloist named. The uri tells it apart from the next one: Soloist
/// repeats the same track's duration a millisecond off between events.
#[derive(Debug, PartialEq)]
pub struct Track {
    pub uri: String,
    pub metadata: TrackMetadata,
}

impl Entity {
    /// `None` without a uri and a title, so a half-filled entity never
    /// replaces a known track.
    #[must_use]
    pub fn track(&self) -> Option<Track> {
        let uri = self.uri.clone().filter(|uri| !uri.is_empty())?;
        let decorations = &self.decorations;
        let title = decorations.identity.as_ref()?.name.clone()?;
        let cover_url = decorations
            .visual_identity
            .iter()
            .flat_map(|visual| &visual.cover)
            .max_by_key(|cover| cover.size)
            .map(|cover| cover.url.clone());
        let metadata = TrackMetadata {
            title,
            artists: decorations
                .creators
                .iter()
                .filter_map(|creator| creator.name().map(str::to_owned))
                .collect(),
            album: decorations
                .parent
                .as_ref()
                .and_then(Related::name)
                .unwrap_or_default()
                .to_owned(),
            cover_url,
            duration: Duration::from_millis(
                decorations.playback.as_ref().map_or(0, |p| p.duration_ms),
            ),
        };
        Some(Track { uri, metadata })
    }
}

/// The text frame that sets Soloist's volume, which Soloist echoes back as
/// [`Event::VolumeChanged`].
#[must_use]
pub fn set_volume(volume: Volume) -> String {
    serde_json::json!({
        "type": "command",
        "command": "set_volume",
        "volume": volume.percent(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Event {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_full_track_maps_to_metadata_with_the_largest_cover() {
        let Event::TrackChanged { item } = parse(
            r#"{"type":"track_changed","item":{"uri":"spotify:track:2G8PweZBBwTpyP8vpNQJK2",
            "entity_type":"track","decorations":{
              "identity":{"name":"Caraphernelia"},
              "visual_identity":{"cover":[
                {"url":"https://i.scdn.co/small","size":"small"},
                {"url":"https://i.scdn.co/xlarge","size":"xlarge"},
                {"url":"https://i.scdn.co/default","size":"default"}]},
              "parent":{"entity":{"decorations":{"identity":{"name":"Selfish Machines"}}}},
              "creators":[
                {"entity":{"decorations":{"identity":{"name":"Pierce The Veil"}}}},
                {"entity":{"decorations":{"identity":{"name":"Kellin Quinn"}}}}],
              "playback":{"duration_ms":268480}}}}"#,
        ) else {
            panic!("expected TrackChanged");
        };
        assert_eq!(
            item.track(),
            Some(Track {
                uri: "spotify:track:2G8PweZBBwTpyP8vpNQJK2".to_owned(),
                metadata: TrackMetadata {
                    title: "Caraphernelia".to_owned(),
                    artists: vec!["Pierce The Veil".to_owned(), "Kellin Quinn".to_owned()],
                    album: "Selfish Machines".to_owned(),
                    cover_url: Some("https://i.scdn.co/xlarge".to_owned()),
                    duration: Duration::from_millis(268_480),
                },
            })
        );
    }

    #[test]
    fn an_entity_without_a_title_or_uri_is_no_track() {
        for json in [
            r#"{"type":"track_changed","item":{"uri":"spotify:track:6R","decorations":{"playback":{"duration_ms":229120}}}}"#,
            r#"{"type":"track_changed","item":{"uri":"","entity_type":"","decorations":{}}}"#,
            r#"{"type":"track_changed","item":{}}"#,
            r#"{"type":"track_changed","item":{"decorations":{"identity":{"name":"No uri"}}}}"#,
        ] {
            let Event::TrackChanged { item } = parse(json) else {
                panic!("expected TrackChanged");
            };
            assert_eq!(item.track(), None, "{json}");
        }
    }

    #[test]
    fn a_title_alone_is_enough() {
        let Event::TrackChanged { item } = parse(
            r#"{"type":"track_changed","item":{"uri":"spotify:track:1","decorations":{"identity":{"name":"Intro"}}}}"#,
        ) else {
            panic!("expected TrackChanged");
        };
        let track = item.track().unwrap().metadata;
        assert_eq!(track.title, "Intro");
        assert_eq!(track.artists, Vec::<String>::new());
        assert_eq!(track.album, "");
        assert_eq!(track.cover_url, None);
        assert_eq!(track.duration, Duration::ZERO);
    }

    #[test]
    fn unused_event_types_parse_as_other() {
        assert!(matches!(
            parse(r#"{"type":"queue_changed","previous":[],"upcoming":[]}"#),
            Event::Other
        ));
        assert!(matches!(
            parse(r#"{"type":"playback_changed","status":"stalled"}"#),
            Event::PlaybackChanged {
                status: Status::Unknown
            }
        ));
    }

    #[test]
    fn a_volume_command_round_trips_into_the_echo() {
        for percent in 0..=100 {
            let command: serde_json::Value =
                serde_json::from_str(&set_volume(Volume::new(percent))).unwrap();
            assert_eq!(command["type"], "command");
            assert_eq!(command["command"], "set_volume");
            let echo = format!(
                r#"{{"type":"volume_changed","volume":{}}}"#,
                command["volume"]
            );
            assert!(matches!(
                parse(&echo),
                Event::VolumeChanged { volume } if Volume::new(volume) == Volume::new(percent)
            ));
        }
    }
}
