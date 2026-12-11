//! Spotify Connect through Soloist, Spotify's headless Connect client.
//!
//! Per source the server runs `soloist`, which plays into a `PipeWire` null
//! sink, and `pw-record`, which writes that sink to us as PCM. Soloist's
//! local WebSocket API supplies the events and takes the volume.

mod event;
mod pipewire;
mod process;
mod reducer;

use std::convert::Infallible;
use std::future::pending;
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, log_enabled, warn, Level};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStdout};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, sleep_until, timeout};
use tokio_tungstenite::tungstenite::Message;

use bounce_common::api::SourceKind;

use self::event::Event;
use self::reducer::{Effect, Input, Reducer};
use super::{Source, SourceControl, SourceEvent, SourceOutput};

const SAMPLE_RATE: u32 = 44_100;
const CHANNELS: u8 = 2;
const BYTES_PER_FRAME: usize = 2 * CHANNELS as usize;

/// Soloist exits with this once its build is more than 90 days old.
const EXIT_BUILD_EXPIRED: i32 = 10;
const PORT_WAIT: Duration = Duration::from_secs(10);
const STOP_PATIENCE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct SpotifyConfig {
    /// The name shown in the Spotify app's device picker, and Soloist's
    /// `-n`.
    pub device_name: String,
    /// `--soloist <path>`, default `soloist` on `PATH`.
    pub soloist: PathBuf,
    /// `<data-dir>/spotify/<name-slug>`. It is Soloist's `-D`, so it holds
    /// the API key and the paired session. It also holds Soloist's cache and
    /// the `PipeWire` config dir.
    pub dir: PathBuf,
    /// The `PipeWire` null sink Soloist plays into, `bounce-spotify-<slug>`.
    pub sink: String,
    /// `--pipewire-conf-dir <path>`, searched first for a `client.conf`.
    pub pipewire_conf_dir: Option<PathBuf>,
}

impl SpotifyConfig {
    /// Keyed by device name, not by the order of the `--source` flags, so
    /// reordering them keeps each device's pairing. `None` if the name has
    /// no letters or digits to build a path from.
    #[must_use]
    pub fn new(
        device_name: String,
        soloist: PathBuf,
        spotify_dir: &Path,
        pipewire_conf_dir: Option<PathBuf>,
    ) -> Option<Self> {
        let slug = slug(&device_name);
        (!slug.is_empty()).then(|| Self {
            dir: spotify_dir.join(&slug),
            sink: format!("bounce-spotify-{slug}"),
            device_name,
            soloist,
            pipewire_conf_dir,
        })
    }
}

/// Lowercase ASCII letters and digits, with `-` for each run of anything
/// else.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(slug.trim_end_matches('-').len());
    slug
}

pub struct SpotifySource {
    config: SpotifyConfig,
    running: Option<Running>,
}

struct Running {
    controls: UnboundedSender<SourceControl>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl SpotifySource {
    #[must_use]
    pub fn new(config: SpotifyConfig) -> Self {
        Self {
            config,
            running: None,
        }
    }
}

impl Source for SpotifySource {
    fn kind(&self) -> SourceKind {
        SourceKind::Spotify
    }

    fn name(&self) -> &str {
        &self.config.device_name
    }

    fn start(&mut self, out: SourceOutput) {
        let (controls, controls_rx) = mpsc::unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(run(self.config.clone(), out, controls_rx, stopped));
        self.running = Some(Running {
            controls,
            stop,
            task,
        });
    }

    fn control(&mut self, control: SourceControl) {
        if let Some(running) = &self.running {
            let _ = running.controls.send(control);
        }
    }

    /// Interrupts both children and waits for them.
    fn stop(&mut self) -> Option<JoinHandle<()>> {
        let running = self.running.take()?;
        let _ = running.stop.send(());
        Some(running.task)
    }
}

#[derive(Default)]
struct Children {
    soloist: Option<Child>,
    pw_record: Option<Child>,
}

impl Children {
    async fn interrupt(&mut self) {
        tokio::join!(
            process::interrupt(self.soloist.as_mut(), STOP_PATIENCE),
            process::interrupt(self.pw_record.as_mut(), STOP_PATIENCE),
        );
        *self = Self::default();
    }
}

/// Why a run of Soloist ended, other than the server stopping it.
enum Exit {
    BuildExpired,
    Failed(String),
}

async fn run(
    config: SpotifyConfig,
    out: SourceOutput,
    mut controls: UnboundedReceiver<SourceControl>,
    mut stop: oneshot::Receiver<()>,
) {
    let name = &config.device_name;
    let search = pipewire::search_dirs(
        config.pipewire_conf_dir.as_deref(),
        std::env::var_os("PIPEWIRE_CONFIG_DIR"),
    );
    if let Err(e) = pipewire::prepare_config_dir(&config.dir.join("pipewire"), &search) {
        return error!("spotify {name}: {e}");
    }

    let mut reducer = Reducer::default();
    let mut backoff = Backoff::default();
    loop {
        let begun = Instant::now();
        let mut children = Children::default();
        let exit = tokio::select! {
            _ = &mut stop => None,
            Err(exit) = session(&config, &out, &mut reducer, &mut controls, &mut children) => Some(exit),
        };
        apply(&out, reducer.step(Instant::now(), Input::Disconnected).0);
        children.interrupt().await;

        match exit {
            None => return,
            Some(Exit::BuildExpired) => {
                return error!("spotify {name}: Soloist build expired, run soloist-fetch");
            }
            Some(Exit::Failed(reason)) => {
                let wait = backoff.after(begun.elapsed());
                warn!("spotify {name}: {reason}; restarting in {wait:?}");
                tokio::select! {
                    _ = &mut stop => return,
                    () = sleep(wait) => {}
                }
            }
        }
    }
}

struct Launched<'a> {
    soloist: &'a mut Child,
    pw_record: &'a mut Child,
    recording: ChildStdout,
    port: u16,
}

/// Steps 1 to 4 of a start: the sink, a clean data dir, Soloist up with a
/// port, then `pw-record`.
async fn launch<'a>(
    config: &SpotifyConfig,
    children: &'a mut Children,
) -> Result<Launched<'a>, Exit> {
    pipewire::ensure_sink(
        &config.sink,
        &format!("bounce Spotify {}", config.device_name),
    )
    .await
    .map_err(|e| failed("creating the PipeWire sink", &e))?;
    for stale in ["ws.port", "ws.addr"] {
        match std::fs::remove_file(config.dir.join(stale)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(stale, &e)),
            _ => {}
        }
    }

    let mut command = process::command(&config.soloist);
    command
        .arg("-n")
        .arg(&config.device_name)
        .arg("-D")
        .arg(&config.dir)
        .arg("-C")
        .arg(config.dir.join("cache"))
        .arg("-d")
        .arg(&config.sink)
        .args(["-w", "127.0.0.1:0"])
        .env("PIPEWIRE_CONFIG_DIR", config.dir.join("pipewire"))
        .stdout(log_stream().map_err(|e| failed("duplicating stderr", &e))?);
    if log_enabled!(Level::Debug) {
        command.arg("-v");
    }
    let soloist = children.soloist.insert(
        command
            .spawn()
            .map_err(|e| failed(&format!("starting {}", config.soloist.display()), &e))?,
    );
    let port = tokio::select! {
        status = soloist.wait() => return Err(soloist_exit(status)),
        port = timeout(PORT_WAIT, read_port(config)) => {
            port.map_err(|_| Exit::Failed("Soloist wrote no ws.port in 10s".to_owned()))?
        }
    };

    let pw_record = children.pw_record.insert(
        process::command("pw-record")
            .args(["--target", &config.sink])
            .args(["-P", "{ stream.capture.sink=true }"])
            .args(["--format", "s16"])
            .args(["--rate", &SAMPLE_RATE.to_string()])
            .args(["--channels", &CHANNELS.to_string()])
            .args(["--raw", "-"])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| failed("starting pw-record", &e))?,
    );
    let recording = pw_record.stdout.take().expect("stdout is piped");
    Ok(Launched {
        soloist,
        pw_record,
        recording,
        port,
    })
}

/// Runs until Soloist, `pw-record` or the WebSocket ends. The children go
/// in `children`, so the caller can stop them however this ends.
async fn session(
    config: &SpotifyConfig,
    out: &SourceOutput,
    reducer: &mut Reducer,
    controls: &mut UnboundedReceiver<SourceControl>,
    children: &mut Children,
) -> Result<Infallible, Exit> {
    let name = &config.device_name;
    let Launched {
        soloist,
        pw_record,
        mut recording,
        port,
    } = launch(config, children).await?;
    let (mut socket, _) = timeout(
        PORT_WAIT,
        tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}")),
    )
    .await
    .map_err(|_| Exit::Failed("connecting to Soloist timed out".to_owned()))?
    .map_err(|e| failed("connecting to Soloist", &e))?;
    info!("spotify {name}: Soloist is up on port {port}");

    let mut frames = Frames::default();
    let mut chunk = vec![0; 16 * 1024];
    let mut deadline = None;
    loop {
        let tick = async {
            match deadline {
                Some(at) => sleep_until(tokio::time::Instant::from_std(at)).await,
                None => pending().await,
            }
        };
        let input = tokio::select! {
            status = soloist.wait() => return Err(soloist_exit(status)),
            status = pw_record.wait() => {
                return Err(Exit::Failed(format!("pw-record exited: {}", exit_text(&status))));
            }
            read = read_recording(&mut recording, &mut chunk) => {
                let samples = frames.push(&chunk[..read?]);
                if reducer.streaming() && !samples.is_empty() {
                    out.pcm(&samples);
                }
                continue;
            }
            frame = socket.next() => match frame {
                Some(Ok(Message::Text(text))) => match serde_json::from_str(text.as_str()) {
                    Ok(Event::Other) => {
                        debug!("spotify {name}: ignoring {:.160}", text.as_str());
                        continue;
                    }
                    Ok(event) => Input::Event(event),
                    Err(e) => {
                        warn!("spotify {name}: unparsed event ({e}): {:.160}", text.as_str());
                        continue;
                    }
                },
                Some(Ok(Message::Close(_)) | Err(_)) | None => {
                    return Err(match timeout(Duration::from_secs(1), soloist.wait()).await {
                        Ok(status) => soloist_exit(status),
                        Err(_) => Exit::Failed("Soloist closed the WebSocket".to_owned()),
                    });
                }
                Some(Ok(_)) => continue,
            },
            Some(SourceControl::SetVolume(volume)) = controls.recv() => {
                socket
                    .send(Message::text(event::set_volume(volume)))
                    .await
                    .map_err(|e| failed("sending to Soloist", &e))?;
                continue;
            }
            () = tick => Input::Tick,
        };
        let (effects, next) = reducer.step(Instant::now(), input);
        deadline = next;
        apply(out, effects);
    }
}

/// Soloist writes its log to stdout, which belongs to the server's ready
/// line, so it goes to the server's stderr instead.
fn log_stream() -> io::Result<Stdio> {
    Ok(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
}

async fn read_port(config: &SpotifyConfig) -> u16 {
    loop {
        if let Ok(text) = tokio::fs::read_to_string(config.dir.join("ws.port")).await {
            if let Ok(port) = text.trim().parse() {
                return port;
            }
        }
        sleep(Duration::from_millis(100)).await;
    }
}

async fn read_recording(recording: &mut ChildStdout, chunk: &mut [u8]) -> Result<usize, Exit> {
    match recording.read(chunk).await {
        Ok(0) => Err(Exit::Failed("pw-record closed its output".to_owned())),
        Ok(read) => Ok(read),
        Err(e) => Err(failed("reading pw-record", &e)),
    }
}

fn apply(out: &SourceOutput, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::StartStream => out.start_stream(SAMPLE_RATE, CHANNELS),
            Effect::StopStream => out.stop_stream(),
            Effect::Track(track) => out.event(SourceEvent::Track(track)),
            Effect::Volume(volume) => out.event(SourceEvent::VolumeChanged(volume)),
        }
    }
}

fn failed(what: &str, error: &dyn std::fmt::Display) -> Exit {
    Exit::Failed(format!("{what}: {error}"))
}

fn soloist_exit(status: io::Result<ExitStatus>) -> Exit {
    if status
        .as_ref()
        .is_ok_and(|s| s.code() == Some(EXIT_BUILD_EXPIRED))
    {
        Exit::BuildExpired
    } else {
        Exit::Failed(format!("Soloist exited: {}", exit_text(&status)))
    }
}

fn exit_text(status: &io::Result<ExitStatus>) -> String {
    match status {
        Ok(status) => status.to_string(),
        Err(e) => e.to_string(),
    }
}

/// `s16le` bytes from `pw-record`, in reads that can end mid-frame.
#[derive(Default)]
struct Frames {
    partial: Vec<u8>,
}

impl Frames {
    /// The samples of every whole frame so far. Splitting a frame would swap
    /// the channels from then on.
    fn push(&mut self, bytes: &[u8]) -> Vec<i16> {
        self.partial.extend_from_slice(bytes);
        let whole = self.partial.len() / BYTES_PER_FRAME * BYTES_PER_FRAME;
        let samples = self.partial[..whole]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| i16::from_le_bytes(pair))
            .collect();
        self.partial.drain(..whole);
        samples
    }
}

/// Doubles up to 30 s. A run that lasted that long was healthy, so the next
/// failure starts over.
struct Backoff(Duration);

impl Backoff {
    const FIRST: Duration = Duration::from_secs(1);
    const LAST: Duration = Duration::from_secs(30);

    fn after(&mut self, ran_for: Duration) -> Duration {
        if ran_for >= Self::LAST {
            self.0 = Self::FIRST;
        }
        let wait = self.0;
        self.0 = (self.0 * 2).min(Self::LAST);
        wait
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self(Self::FIRST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(name: &str, root: &str) -> SpotifyConfig {
        SpotifyConfig::new(name.to_owned(), "soloist".into(), Path::new(root), None).unwrap()
    }

    #[test]
    fn a_device_is_keyed_by_its_name() {
        let den = config("Den", "/var/lib/bounce/spotify");
        assert_eq!(den.dir, Path::new("/var/lib/bounce/spotify/den"));
        assert_eq!(den.sink, "bounce-spotify-den");
        let test = config("Bounce  Test!", "/x");
        assert_eq!(test.dir, Path::new("/x/bounce-test"));
        assert_eq!(test.sink, "bounce-spotify-bounce-test");
        assert_eq!(test.device_name, "Bounce  Test!");
    }

    #[test]
    fn a_name_with_nothing_to_key_by_is_refused() {
        for name in ["", "!!", "日本"] {
            assert!(
                SpotifyConfig::new(name.to_owned(), "soloist".into(), Path::new("/x"), None)
                    .is_none(),
                "{name:?}"
            );
        }
    }

    #[test]
    fn frames_hold_back_a_split_frame_until_it_is_whole() {
        let mut frames = Frames::default();
        assert_eq!(frames.push(&[1, 0, 2]), Vec::<i16>::new());
        assert_eq!(frames.push(&[0, 0xff, 0xff, 3]), [1, 2]);
        assert_eq!(frames.push(&[0, 4, 0, 0, 0]), [-1, 3, 4, 0]);
    }

    #[test]
    fn backoff_doubles_to_30s_and_starts_over_after_a_long_run() {
        let mut backoff = Backoff::default();
        let short = Duration::from_secs(2);
        let waits: Vec<_> = (0..7).map(|_| backoff.after(short).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30]);
        assert_eq!(backoff.after(Duration::from_secs(40)).as_secs(), 1);
        assert_eq!(backoff.after(short).as_secs(), 2);
    }
}
