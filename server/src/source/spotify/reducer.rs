//! Turns Soloist's events into what the hub and broadcaster should hear.
//! No I/O and no clock of its own, so the caller supplies the time and
//! wakes it at the deadline it returns.

use std::time::{Duration, Instant};

use bounce_common::api::TrackMetadata;
use bounce_common::zone::Volume;

use super::event::{Event, Status, Track};

/// The prototype saw Soloist report `idle` for a few tens of milliseconds
/// in the middle of a device transfer.
const IDLE_GRACE: Duration = Duration::from_millis(250);

pub enum Input {
    Event(Event),
    /// The deadline from the last [`Reducer::step`] passed.
    Tick,
    /// Soloist or the connection to it is gone.
    Disconnected,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    StartStream,
    StopStream,
    Track(TrackMetadata),
    Volume(Volume),
}

#[derive(Default)]
pub struct Reducer {
    streaming: bool,
    idle_deadline: Option<Instant>,
    track_uri: Option<String>,
    volume: Option<Volume>,
}

impl Reducer {
    /// Whether PCM belongs to a stream that [`Effect::StartStream`] opened.
    #[must_use]
    pub fn streaming(&self) -> bool {
        self.streaming
    }

    /// The effects to apply in order, and when to step with
    /// [`Input::Tick`] if nothing else arrives first.
    pub fn step(&mut self, now: Instant, input: Input) -> (Vec<Effect>, Option<Instant>) {
        let mut effects = Vec::new();
        match input {
            Input::Event(event) => self.event(now, event, &mut effects),
            Input::Tick => {
                if self.idle_deadline.is_some_and(|deadline| now >= deadline) {
                    self.stop(&mut effects);
                }
            }
            Input::Disconnected => {
                self.stop(&mut effects);
                *self = Self::default();
            }
        }
        (effects, self.idle_deadline)
    }

    fn event(&mut self, now: Instant, event: Event, effects: &mut Vec<Effect>) {
        match event {
            Event::PlaybackChanged { status } => self.status(now, status, effects),
            Event::PlaybackState {
                status,
                item,
                volume,
            } => {
                if let Some(track) = item.and_then(|item| item.track()) {
                    self.track(track, effects);
                }
                if let Some(volume) = volume {
                    self.volume(volume, effects);
                }
                self.status(now, status, effects);
            }
            Event::TrackChanged { item } => {
                if let Some(track) = item.track() {
                    self.track(track, effects);
                }
            }
            Event::VolumeChanged { volume } => self.volume(volume, effects),
            Event::Other => {}
        }
    }

    fn status(&mut self, now: Instant, status: Status, effects: &mut Vec<Effect>) {
        match status {
            Status::Playing => {
                self.idle_deadline = None;
                if !self.streaming {
                    self.streaming = true;
                    effects.push(Effect::StartStream);
                }
            }
            Status::Paused => self.stop(effects),
            Status::Idle => {
                if self.streaming && self.idle_deadline.is_none() {
                    self.idle_deadline = Some(now + IDLE_GRACE);
                }
            }
            Status::Buffering | Status::Unknown => {}
        }
    }

    fn stop(&mut self, effects: &mut Vec<Effect>) {
        self.idle_deadline = None;
        if self.streaming {
            self.streaming = false;
            effects.push(Effect::StopStream);
        }
    }

    fn track(&mut self, track: Track, effects: &mut Vec<Effect>) {
        if self.track_uri.as_ref() != Some(&track.uri) {
            self.track_uri = Some(track.uri);
            effects.push(Effect::Track(track.metadata));
        }
    }

    fn volume(&mut self, volume: u8, effects: &mut Vec<Effect>) {
        let volume = Volume::new(volume);
        if self.volume != Some(volume) {
            self.volume = Some(volume);
            effects.push(Effect::Volume(volume));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A Soloist session replayed on a fake clock from a captured
    /// `<ms> <json>` log, with a tick whenever a deadline passes.
    struct Replay {
        reducer: Reducer,
        start: Instant,
        deadline: Option<Instant>,
        log: Vec<(u64, String)>,
    }

    impl Replay {
        fn new() -> Self {
            Self {
                reducer: Reducer::default(),
                start: Instant::now(),
                deadline: None,
                log: Vec::new(),
            }
        }

        fn at(&self, ms: u64) -> Instant {
            self.start + Duration::from_millis(ms)
        }

        fn step(&mut self, ms: u64, input: Input) {
            let (effects, deadline) = self.reducer.step(self.at(ms), input);
            self.deadline = deadline;
            for effect in effects {
                self.log.push((ms, label(&effect)));
            }
        }

        fn advance_to(&mut self, ms: u64) {
            while let Some(deadline) = self.deadline.filter(|&d| d <= self.at(ms)) {
                let due = u64::try_from(deadline.duration_since(self.start).as_millis()).unwrap();
                self.step(due, Input::Tick);
            }
        }

        fn event(&mut self, ms: u64, json: &str) {
            self.advance_to(ms);
            self.step(ms, Input::Event(serde_json::from_str(json).unwrap()));
        }

        fn replay(&mut self, fixture: &str) {
            for line in fixture.lines() {
                let (ms, json) = line.split_once(' ').unwrap();
                self.event(ms.parse().unwrap(), json);
            }
        }

        fn effects(&self) -> Vec<String> {
            self.log.iter().map(|(ms, e)| format!("{ms} {e}")).collect()
        }
    }

    fn label(effect: &Effect) -> String {
        match effect {
            Effect::StartStream => "start".to_owned(),
            Effect::StopStream => "stop".to_owned(),
            Effect::Track(track) => format!("track {}", track.title),
            Effect::Volume(volume) => format!("volume {}", volume.percent()),
        }
    }

    fn status(status: &str) -> String {
        format!(r#"{{"type":"playback_changed","status":"{status}"}}"#)
    }

    #[test]
    fn plays_pauses_skips_and_follows_the_volume_slider() {
        let mut replay = Replay::new();
        replay.replay(include_str!("fixtures/app-session.jsonl"));
        assert_eq!(
            replay.effects(),
            [
                "0 track Koka Kola",
                "0 volume 40",
                "5202 volume 20",
                "5206 start",
                "20154 volume 100",
                "28226 volume 20",
                "36299 track Caraphernelia",
                "46620 stop",
                "50258 start",
                "53907 stop",
                "73100 start",
                "89453 stop",
                "98267 start",
                "106403 volume 100",
                "114616 stop",
            ]
        );
    }

    #[test]
    fn a_track_without_a_title_neither_replaces_nor_blanks_the_known_one() {
        let mut replay = Replay::new();
        replay.replay(include_str!("fixtures/device-transfer.jsonl"));
        let tracks: Vec<_> = replay
            .effects()
            .into_iter()
            .filter(|e| e.contains("track"))
            .collect();
        assert_eq!(tracks, ["44369 track Second & Sebring"]);
    }

    #[test]
    fn an_idle_that_a_playing_follows_within_250ms_keeps_the_stream() {
        let mut replay = Replay::new();
        replay.event(0, &status("playing"));
        replay.event(1_000, &status("idle"));
        replay.event(1_080, &status("playing"));
        replay.advance_to(5_000);
        assert_eq!(replay.effects(), ["0 start"]);
    }

    #[test]
    fn an_idle_with_no_playing_for_250ms_stops_the_stream() {
        let mut replay = Replay::new();
        replay.event(0, &status("playing"));
        replay.event(1_000, &status("idle"));
        replay.advance_to(1_249);
        assert_eq!(replay.effects(), ["0 start"]);
        replay.advance_to(1_300);
        assert_eq!(replay.effects(), ["0 start", "1250 stop"]);
        assert!(!replay.reducer.streaming());
    }

    #[test]
    fn buffering_between_two_playings_keeps_the_stream() {
        let mut replay = Replay::new();
        replay.event(0, &status("playing"));
        replay.event(10_000, &status("buffering"));
        replay.event(10_400, &status("playing"));
        assert_eq!(replay.effects(), ["0 start"]);
    }

    #[test]
    fn pause_stops_at_once_and_idle_or_buffering_without_a_stream_do_nothing() {
        let mut replay = Replay::new();
        replay.event(0, &status("idle"));
        replay.event(10, &status("buffering"));
        replay.advance_to(1_000);
        assert_eq!(replay.effects(), Vec::<String>::new());
        assert_eq!(replay.deadline, None);

        replay.event(2_000, &status("playing"));
        replay.event(2_100, &status("paused"));
        assert_eq!(replay.effects(), ["2000 start", "2100 stop"]);
        assert_eq!(replay.deadline, None);
    }

    #[test]
    fn a_snapshot_carries_status_track_and_volume() {
        let mut replay = Replay::new();
        replay.event(
            0,
            r#"{"type":"playback_state","status":"playing","volume":40,
            "item":{"uri":"spotify:track:1","decorations":{"identity":{"name":"Intro"}}}}"#,
        );
        assert_eq!(
            replay.effects(),
            ["0 track Intro", "0 volume 40", "0 start"]
        );
    }

    #[test]
    fn repeats_are_not_reported_twice() {
        let mut replay = Replay::new();
        replay.event(0, r#"{"type":"volume_changed","volume":30}"#);
        replay.event(1, r#"{"type":"volume_changed","volume":30}"#);
        replay.event(2, &status("playing"));
        replay.event(3, &status("playing"));
        assert_eq!(replay.effects(), ["0 volume 30", "2 start"]);
    }

    #[test]
    fn disconnecting_stops_the_stream_and_a_reconnect_reports_afresh() {
        let mut replay = Replay::new();
        replay.event(0, r#"{"type":"volume_changed","volume":30}"#);
        replay.event(1, &status("playing"));
        replay.step(5, Input::Disconnected);
        replay.event(9_000, r#"{"type":"volume_changed","volume":30}"#);
        replay.event(9_001, &status("playing"));
        assert_eq!(
            replay.effects(),
            [
                "0 volume 30",
                "1 start",
                "5 stop",
                "9000 volume 30",
                "9001 start"
            ]
        );
    }

    #[test]
    fn events_the_source_does_not_use_change_nothing() {
        let mut replay = Replay::new();
        replay.event(0, &status("playing"));
        replay.event(1, r#"{"type":"queue_changed","upcoming":[]}"#);
        replay.event(
            2,
            r#"{"type":"position_sync","position":{"position_ms":0}}"#,
        );
        assert_eq!(replay.effects(), ["0 start"]);
    }
}
