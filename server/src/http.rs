//! The server's HTTP listener. It serves the web UI, release artifacts to
//! updating clients, and the JSON API that the web UI and the verify
//! harness use:
//!
//! - `GET /api/state` returns the latest [`StateView`].
//! - `POST /api/admin` takes one [`AdminRequest`] as JSON and
//!   answers `202 Accepted` once the hub has it queued. The change shows in
//!   the next `/api/state`, not in the response.
//! - `GET /api/logs?client=<32 hex>&limit=<n>` returns that client's newest
//!   `n` stored log records (default 100) as [`LogView`] JSON, newest last.
//! - `GET /releases/<path>` serves a published release's artifact.
//! - Any other `GET` serves a file of the built web UI, with `/` as
//!   `index.html`.

use std::convert::Infallible;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{HeaderValue, CONTENT_TYPE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use log::debug;
use tokio::sync::{mpsc, watch};

use bounce_common::api::{AdminRequest, LogView, StateView};
use bounce_common::ids::ClientId;
use bounce_common::telemetry::Level;

use crate::hub::HubEvent;
use crate::telemetry::{LogQuery, StoredLog, Telemetry};

/// Far above any admin request. Caps what one request can make the server
/// buffer.
const MAX_ADMIN_BODY: usize = 64 * 1024;

const DEFAULT_LOG_LIMIT: usize = 100;

type Reply = Response<Full<Bytes>>;

impl From<StoredLog> for LogView {
    fn from(log: StoredLog) -> Self {
        let since_epoch = log.wall.duration_since(UNIX_EPOCH).unwrap_or_default();
        Self {
            boot: format!("{:016x}", log.boot.0),
            seq: log.record.seq.0,
            wall_us: u64::try_from(since_epoch.as_micros()).unwrap_or(u64::MAX),
            level: log.record.level,
            target: log.record.target,
            message: log.record.message,
            fields: log.record.fields,
        }
    }
}

/// One task per connection. A failed connection is logged and dropped.
///
/// # Errors
///
/// Only when accepting on `listener` fails.
pub async fn serve(
    listener: tokio::net::TcpListener,
    hub: mpsc::UnboundedSender<HubEvent>,
    state: watch::Receiver<StateView>,
    dirs: Dirs,
    telemetry: Telemetry,
) -> io::Result<Infallible> {
    let api = Api {
        hub,
        state,
        web_dir: Arc::from(dirs.web),
        release_dir: Arc::from(dirs.releases),
        telemetry,
    };
    loop {
        let (stream, peer) = listener.accept().await?;
        let api = api.clone();
        tokio::spawn(async move {
            let service = service_fn(move |request| api.clone().respond(request));
            let connection = http1::Builder::new().serve_connection(TokioIo::new(stream), service);
            if let Err(error) = connection.await {
                debug!("http connection from {peer}: {error}");
            }
        });
    }
}

/// What the HTTP listener serves files from.
pub struct Dirs {
    /// The built web UI.
    pub web: PathBuf,
    /// Published release artifacts.
    pub releases: PathBuf,
}

#[derive(Clone)]
struct Api {
    hub: mpsc::UnboundedSender<HubEvent>,
    state: watch::Receiver<StateView>,
    web_dir: Arc<Path>,
    release_dir: Arc<Path>,
    telemetry: Telemetry,
}

impl Api {
    async fn respond(self, request: Request<Incoming>) -> Result<Reply, Infallible> {
        let (method, path) = (request.method().clone(), request.uri().path().to_owned());
        Ok(match (method, path.as_str()) {
            (Method::GET, "/api/state") => self.state(),
            (Method::GET, "/api/logs") => self.logs(request.uri().query()).await,
            (Method::POST, "/api/admin") => self.admin(request.into_body()).await,
            (Method::GET, path) if path.starts_with("/api/") => {
                text(StatusCode::NOT_FOUND, "not found")
            }
            (Method::GET, path) => match path.strip_prefix("/releases") {
                Some(release) => file(&self.release_dir, release).await,
                None => file(&self.web_dir, path).await,
            },
            _ => text(StatusCode::METHOD_NOT_ALLOWED, "method not allowed"),
        })
    }

    fn state(&self) -> Reply {
        match serde_json::to_vec(&*self.state.borrow()) {
            Ok(body) => reply(StatusCode::OK, "application/json", body),
            Err(error) => text(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
        }
    }

    async fn logs(&self, query: Option<&str>) -> Reply {
        let (client, limit) = match logs_params(query.unwrap_or_default()) {
            Ok(params) => params,
            Err(error) => return text(StatusCode::BAD_REQUEST, error),
        };
        let query = LogQuery {
            clients: vec![client],
            min_level: Level::Trace,
            between: UNIX_EPOCH..=SystemTime::now(),
            text: None,
            limit,
        };
        let Some(logs) = self.telemetry.query_logs(query).await else {
            return text(StatusCode::SERVICE_UNAVAILABLE, "telemetry stopped");
        };
        let logs: Vec<LogView> = logs.into_iter().map(LogView::from).collect();
        match serde_json::to_vec(&logs) {
            Ok(body) => reply(StatusCode::OK, "application/json", body),
            Err(error) => text(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
        }
    }

    async fn admin(&self, body: Incoming) -> Reply {
        let body = match Limited::new(body, MAX_ADMIN_BODY).collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(error) if error.is::<LengthLimitError>() => {
                return text(StatusCode::PAYLOAD_TOO_LARGE, error.to_string());
            }
            Err(error) => return text(StatusCode::BAD_REQUEST, error.to_string()),
        };
        let request: AdminRequest = match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(error) => return text(StatusCode::BAD_REQUEST, error.to_string()),
        };
        if self.hub.send(HubEvent::Admin(request)).is_err() {
            return text(StatusCode::SERVICE_UNAVAILABLE, "hub stopped");
        }
        text(StatusCode::ACCEPTED, "accepted")
    }
}

async fn file(dir: &Path, path: &str) -> Reply {
    let path = if path == "/" { "/index.html" } else { path };
    let Some(relative) = relative_path(path) else {
        return text(StatusCode::NOT_FOUND, "not found");
    };
    match tokio::fs::read(dir.join(relative)).await {
        Ok(bytes) => reply(StatusCode::OK, content_type(relative), bytes),
        Err(_) => text(StatusCode::NOT_FOUND, "not found"),
    }
}

/// `application/wasm` matters: browsers only stream-compile wasm served
/// with it.
fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn logs_params(query: &str) -> Result<(ClientId, usize), String> {
    let mut client = None;
    let mut limit = DEFAULT_LOG_LIMIT;
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=') {
            Some(("client", raw)) => {
                client = Some(ClientId::parse(raw).ok_or("client must be 32 lowercase hex")?);
            }
            Some(("limit", raw)) => {
                limit = raw.parse().map_err(|_| "limit must be a whole number")?;
            }
            _ => return Err(format!("unknown query parameter {pair:?}")),
        }
    }
    Ok((client.ok_or("client=<32 hex> is required")?, limit))
}

/// Plain names only, so no request reaches outside the served dir.
fn relative_path(path: &str) -> Option<&Path> {
    let relative = Path::new(path.strip_prefix('/')?);
    relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then_some(relative)
}

fn text(status: StatusCode, body: impl Into<Bytes>) -> Reply {
    reply(status, "text/plain; charset=utf-8", body)
}

fn reply(status: StatusCode, content_type: &'static str, body: impl Into<Bytes>) -> Reply {
    let mut reply = Response::new(Full::new(body.into()));
    *reply.status_mut() = status;
    reply
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn served_paths_stay_inside_the_served_dir() {
        assert_eq!(
            relative_path("/x86_64/bounce-client-0.2.0"),
            Some(Path::new("x86_64/bounce-client-0.2.0"))
        );
        for escape in [
            "/../etc/passwd",
            "/a/../../etc/passwd",
            "//etc/passwd",
            "/./a",
        ] {
            assert_eq!(relative_path(escape), None, "{escape}");
        }
    }

    #[test]
    fn logs_params_need_a_client_and_take_an_optional_limit() {
        let id = "b0c00000000000000000000000000001";
        let client = ClientId::parse(id).unwrap();
        assert_eq!(
            logs_params(&format!("client={id}")),
            Ok((client.clone(), DEFAULT_LOG_LIMIT))
        );
        assert_eq!(
            logs_params(&format!("limit=5&client={id}")),
            Ok((client, 5))
        );
        for bad in [
            String::new(),
            "limit=5".into(),
            "client=B0C00000000000000000000000000001".into(),
            format!("client={id}&limit=-1"),
            format!("client={id}&level=Info"),
            format!("client={id}&limit"),
        ] {
            assert!(logs_params(&bad).is_err(), "{bad:?} accepted");
        }
    }
}
