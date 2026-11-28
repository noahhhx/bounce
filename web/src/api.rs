use std::time::Duration;

use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;

use bounce_common::api::{AdminRequest, LogView, StateView};
use bounce_common::ids::ClientId;

const POLL: Duration = Duration::from_secs(1);

/// `None` until the first poll answers.
pub type State = Option<StateView>;

/// The last `/api/state` the server answered, and why the latest poll
/// failed if it did. Every view reads from here, so a change made in
/// another tab or with `curl` shows up within one poll.
#[derive(Clone, Copy)]
pub struct Server {
    pub state: RwSignal<State>,
    pub error: RwSignal<Option<String>>,
}

impl Server {
    pub fn start() -> Self {
        let server = Self {
            state: RwSignal::new(None),
            error: RwSignal::new(None),
        };
        server.refresh();
        set_interval(move || server.refresh(), POLL);
        server
    }

    pub fn refresh(self) {
        spawn_local(async move {
            match get_json::<StateView>("/api/state").await {
                Ok(state) => {
                    self.state.set(Some(state));
                    self.error.set(None);
                }
                Err(error) => self.error.set(Some(error)),
            }
        });
    }

    /// The hub applies a request after answering it, so the refresh
    /// usually, not always, sees the change. The next poll catches up.
    pub fn send(self, request: AdminRequest) {
        spawn_local(async move {
            if let Err(error) = post_admin(&request).await {
                self.error.set(Some(error));
            }
            self.refresh();
        });
    }
}

pub async fn logs(client: &ClientId, limit: usize) -> Result<Vec<LogView>, String> {
    let id = client.as_str();
    get_json(&format!("/api/logs?client={id}&limit={limit}")).await
}

async fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    let response = Request::get(url).send().await.map_err(|e| e.to_string())?;
    if !response.ok() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!("{url}: {} {body}", response.status()));
    }
    response.json().await.map_err(|e| e.to_string())
}

async fn post_admin(request: &AdminRequest) -> Result<(), String> {
    let response = Request::post("/api/admin")
        .json(request)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        let body = response.text().await.unwrap_or_default();
        Err(format!("{} {body}", response.status()))
    }
}
