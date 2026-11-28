//! The control UI. It polls `/api/state` and sends every change as one
//! `POST /api/admin`, so it holds no state the server does not.

mod api;

use std::fmt::Write;

use leptos::prelude::*;
use leptos::task::spawn_local;

use bounce_common::api::{AdminRequest, ClientView, LogView, OutputLatency, SourceView, StateView};
use bounce_common::ids::{ClientId, SourceId, ZoneId};
use bounce_common::protocol::PlayerState;
use bounce_common::zone::Volume;

use crate::api::Server;

const LOG_LINES: usize = 50;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

fn server() -> Server {
    expect_context::<Server>()
}

/// One field of the latest state, recomputed on every poll but only
/// notifying when it changes. Keeps an input the user is typing in from
/// being reset by a poll that changed something else.
fn select<T>(pick: impl Fn(&api::State) -> T + Send + Sync + 'static) -> Memo<T>
where
    T: PartialEq + Send + Sync + 'static,
{
    let state = server().state;
    Memo::new(move |_| state.with(|state| pick(state)))
}

#[component]
fn App() -> impl IntoView {
    provide_context(Server::start());
    let loaded = select(Option::is_some);
    view! {
        <header>
            <h1>"Bounce"</h1>
            <Status />
        </header>
        <Show when=move || loaded.get() fallback=|| view! { <p class="empty">"Connecting…"</p> }>
            <main>
                <Zones />
                <Unassigned />
                <NewZone />
                <Sources />
            </main>
        </Show>
    }
}

#[component]
fn Status() -> impl IntoView {
    let error = server().error;
    let online = select(|state| {
        state.as_ref().map(|s| {
            let online = s.clients.iter().filter(|c| c.online).count();
            (online, s.clients.len())
        })
    });
    move || match (error.get(), online.get()) {
        (Some(error), _) => {
            view! { <p class="status error">"Can't reach the server: " {error}</p> }.into_any()
        }
        (None, Some((online, all))) => {
            view! { <p class="status">{format!("{online} of {all} speakers online")}</p> }
                .into_any()
        }
        (None, None) => ().into_any(),
    }
}

#[component]
fn Zones() -> impl IntoView {
    let ids = select(|state| list(state, |s| s.zones.iter().map(|z| z.id).collect()));
    view! {
        <For each=move || ids.get() key=|id| *id children=move |id| view! { <ZoneCard id /> } />
    }
}

fn list<T>(state: &api::State, pick: impl Fn(&StateView) -> Vec<T>) -> Vec<T> {
    state.as_ref().map(pick).unwrap_or_default()
}

#[component]
fn ZoneCard(id: ZoneId) -> impl IntoView {
    let server = server();
    let zone = select(move |state| {
        state
            .as_ref()
            .and_then(|s| s.zones.iter().find(|z| z.id == id).cloned())
    });
    let name =
        Memo::new(move |_| zone.with(|z| z.as_ref().map(|z| z.name.clone()).unwrap_or_default()));
    let volume = Memo::new(move |_| zone.with(|z| z.as_ref().map_or(0, |z| z.volume.percent())));
    let source = Memo::new(move |_| zone.with(|z| z.as_ref().and_then(|z| z.source)));
    let members = Memo::new(move |_| {
        zone.with(|z| {
            z.as_ref()
                .map(|z| z.members.iter().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });

    view! {
        <article class="card zone">
            <div class="card-head">
                <input
                    class="title"
                    aria-label="Zone name"
                    prop:value=move || name.get()
                    on:change=move |ev| {
                        let name = event_target_value(&ev).trim().to_owned();
                        if !name.is_empty() {
                            server.send(AdminRequest::UpsertZone { zone: id, name });
                        }
                    }
                />
                <ConfirmButton
                    label="Delete"
                    confirm="Delete zone?"
                    on_confirm=move || server.send(AdminRequest::DeleteZone { zone: id })
                />
            </div>
            <NowPlaying source />
            <div class="controls">
                <label class="field">
                    <span>"Plays"</span>
                    <SourcePicker
                        current=source
                        on_pick=move |source| server.send(AdminRequest::RouteZone { zone: id, source })
                    />
                </label>
                <Slider
                    label="Volume"
                    value=volume
                    on_input=move |v| server.send(AdminRequest::SetZoneVolume { zone: id, volume: Volume::new(v) })
                />
            </div>
            <Show
                when=move || !members.with(Vec::is_empty)
                fallback=|| view! { <p class="empty">"No speakers. Move one here from its settings."</p> }
            >
                <ul class="speakers">
                    <For each=move || members.get() key=Clone::clone children=move |id| view! { <Speaker id /> } />
                </ul>
            </Show>
        </article>
    }
}

#[component]
fn Unassigned() -> impl IntoView {
    let ids = select(|state| {
        list(state, |s| {
            s.clients
                .iter()
                .filter(|c| c.zone.is_none())
                .map(|c| c.id.clone())
                .collect()
        })
    });
    view! {
        <Show when=move || !ids.with(Vec::is_empty)>
            <article class="card unassigned">
                <h2>"Not in a zone"</h2>
                <p class="hint">"These speakers play nothing until you move them into a zone."</p>
                <ul class="speakers">
                    <For each=move || ids.get() key=Clone::clone children=move |id| view! { <Speaker id /> } />
                </ul>
            </article>
        </Show>
    }
}

#[component]
fn NewZone() -> impl IntoView {
    let server = server();
    let next = select(|state| {
        let highest = state
            .as_ref()
            .and_then(|s| s.zones.iter().map(|z| z.id.0).max());
        ZoneId(highest.map_or(1, |id| id + 1))
    });
    let name = RwSignal::new(String::new());
    view! {
        <form
            class="card new-zone"
            on:submit=move |ev| {
                ev.prevent_default();
                let typed = name.get_untracked().trim().to_owned();
                if !typed.is_empty() {
                    server.send(AdminRequest::UpsertZone { zone: next.get_untracked(), name: typed });
                }
                name.set(String::new());
            }
        >
            <input
                placeholder="New zone, such as Kitchen"
                aria-label="New zone name"
                prop:value=move || name.get()
                on:input=move |ev| name.set(event_target_value(&ev))
            />
            <button type="submit">"Add zone"</button>
        </form>
    }
}

#[component]
fn Speaker(id: ClientId) -> impl IntoView {
    let server = server();
    let client = {
        let id = id.clone();
        select(move |state| {
            state
                .as_ref()
                .and_then(|s| s.clients.iter().find(|c| c.id == id).cloned())
        })
    };
    let name = Memo::new(move |_| {
        client.with(|c| {
            c.as_ref()
                .map(|c| c.desired.name.clone())
                .unwrap_or_default()
        })
    });
    let online = Memo::new(move |_| client.with(|c| c.as_ref().is_some_and(|c| c.online)));
    let meta = Memo::new(move |_| client.with(|c| c.as_ref().map(meta).unwrap_or_default()));
    let zone = Memo::new(move |_| client.with(|c| c.as_ref().and_then(|c| c.zone)));
    let latency = Memo::new(move |_| {
        client.with(|c| c.as_ref().map(|c| c.output_latency).unwrap_or_default())
    });
    let zones = select(|state| {
        list(state, |s| {
            s.zones.iter().map(|z| (z.id, z.name.clone())).collect()
        })
    });

    let rename = {
        let id = id.clone();
        move |ev| {
            let name = event_target_value(&ev).trim().to_owned();
            if !name.is_empty() {
                server.send(AdminRequest::RenameClient {
                    client: id.clone(),
                    name,
                });
            }
        }
    };
    let move_to = {
        let id = id.clone();
        move |ev| {
            let zone = event_target_value(&ev).parse().ok().map(ZoneId);
            server.send(AdminRequest::MoveClient {
                client: id.clone(),
                zone,
            });
        }
    };
    let set_latency = {
        let id = id.clone();
        move |ev| {
            let Ok(ms) = event_target_value(&ev).parse::<f64>() else {
                return;
            };
            let micros = (ms * 1000.0).round();
            if (0.0..=f64::from(u32::MAX)).contains(&micros) {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "range checked above"
                )]
                if let Some(latency_us) = OutputLatency::from_micros(micros as u32) {
                    server.send(AdminRequest::SetOutputLatency {
                        client: id.clone(),
                        latency_us,
                    });
                }
            }
        }
    };
    let forget = {
        let id = id.clone();
        move || server.send(AdminRequest::ForgetClient { client: id.clone() })
    };
    let max_ms = f64::from(OutputLatency::MAX.micros()) / 1000.0;

    view! {
        <li class="speaker" class:offline=move || !online.get()>
            <span class="dot" title=move || if online.get() { "Online" } else { "Offline" }></span>
            <div class="speaker-main">
                <input class="name" aria-label="Speaker name" prop:value=move || name.get() on:change=rename />
                <span class="meta">{move || meta.get()}</span>
            </div>
            <details class="settings">
                <summary>"Settings"</summary>
                <label class="field">
                    <span>"Zone"</span>
                    <select on:change=move_to>
                        <option value="" prop:selected=move || zone.get().is_none()>"No zone"</option>
                        <For
                            each=move || zones.get()
                            key=Clone::clone
                            children=move |(id, name)| view! {
                                <option value=id.0.to_string() prop:selected=move || zone.get() == Some(id)>{name}</option>
                            }
                        />
                    </select>
                </label>
                <label class="field">
                    <span>"Output latency (ms)"</span>
                    <input
                        type="number"
                        min="0"
                        max=max_ms.to_string()
                        step="0.1"
                        prop:value=move || format!("{:.1}", f64::from(latency.get().micros()) / 1000.0)
                        on:change=set_latency
                    />
                </label>
                <p class="hint">"The delay of this speaker's sound card and amp. Raise it on a speaker that sounds late."</p>
                <Logs id=id.clone() />
                <Show when=move || !online.get()>
                    <ConfirmButton label="Forget speaker" confirm="Forget it and its settings?" on_confirm=forget.clone() />
                </Show>
            </details>
        </li>
    }
}

fn meta(client: &ClientView) -> String {
    let v = client.version;
    let status = match (client.online, client.reported.as_ref().map(|r| &r.player)) {
        (false, _) => "Offline".to_owned(),
        (true, None) => "Connecting".to_owned(),
        (true, Some(PlayerState::Idle)) => "Idle".to_owned(),
        (true, Some(PlayerState::Buffering { .. })) => "Buffering".to_owned(),
        (true, Some(PlayerState::Playing { .. })) => "Playing".to_owned(),
        (true, Some(PlayerState::OutputUnavailable { device })) => {
            format!("No sound card ({device})")
        }
    };
    format!(
        "{} · v{}.{}.{} · {status}",
        client.hostname, v.major, v.minor, v.patch
    )
}

#[component]
fn Logs(id: ClientId) -> impl IntoView {
    let open = RwSignal::new(false);
    let logs = RwSignal::new(None::<Result<Vec<LogView>, String>>);
    let load = move |id: ClientId| {
        spawn_local(async move { logs.set(Some(api::logs(&id, LOG_LINES).await)) });
    };
    let toggle = {
        let id = id.clone();
        move |_| {
            open.update(|open| *open = !*open);
            if open.get_untracked() {
                load(id.clone());
            }
        }
    };
    let reload = move |_| load(id.clone());
    view! {
        <div class="logs">
            <button type="button" class="quiet" on:click=toggle>
                {move || if open.get() { "Hide logs" } else { "Show logs" }}
            </button>
            <Show when=move || open.get()>
                <button type="button" class="quiet" on:click=reload.clone()>"Refresh"</button>
                {move || match logs.get() {
                    None => view! { <p class="empty">"Loading…"</p> }.into_any(),
                    Some(Err(error)) => view! { <p class="error">{error}</p> }.into_any(),
                    Some(Ok(lines)) if lines.is_empty() => view! { <p class="empty">"No logs yet."</p> }.into_any(),
                    Some(Ok(lines)) => view! {
                        <pre>{lines.iter().map(log_line).collect::<Vec<_>>().join("\n")}</pre>
                    }.into_any(),
                }}
            </Show>
        </div>
    }
}

fn log_line(log: &LogView) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "milliseconds since 1970 fit in f64"
    )]
    let ms = (log.wall_us / 1000) as f64;
    let time: String = js_sys::Date::new(&ms.into())
        .to_locale_time_string("en-GB")
        .into();
    let mut line = format!(
        "{time} {:<5} {}",
        format!("{:?}", log.level).to_uppercase(),
        log.message
    );
    for (key, value) in &log.fields {
        let _ = write!(line, " {key}={value}");
    }
    line
}

#[component]
fn NowPlaying(source: Memo<Option<SourceId>>) -> impl IntoView {
    let view = select(move |state| {
        let id = source.get()?;
        state.as_ref()?.sources.iter().find(|s| s.id == id).cloned()
    });
    move || {
        view.get().map(|source| {
            let playing = source.stream.is_some();
            let cover = source.track.as_ref().and_then(|t| t.cover_url.clone());
            let line = match (&source.track, playing) {
                (Some(track), _) => format!("{} · {}", track.title, track.artists.join(", ")),
                (None, true) => "Playing".to_owned(),
                (None, false) => "Idle".to_owned(),
            };
            view! {
                <div class="now-playing" class:idle=!playing>
                    {cover.map(|src| view! { <img src=src alt="" /> })}
                    <div>
                        <strong>{source.name}</strong>
                        <span>{line}</span>
                    </div>
                </div>
            }
        })
    }
}

#[component]
fn SourcePicker(
    current: Memo<Option<SourceId>>,
    #[prop(into)] on_pick: Callback<Option<SourceId>>,
) -> impl IntoView {
    let sources = select(|state| {
        list(state, |s| {
            s.sources.iter().map(|s| (s.id, s.name.clone())).collect()
        })
    });
    view! {
        <select on:change=move |ev| on_pick.run(event_target_value(&ev).parse().ok().map(SourceId))>
            <option value="" prop:selected=move || current.get().is_none()>"Nothing"</option>
            <For
                each=move || sources.get()
                key=Clone::clone
                children=move |(id, name)| view! {
                    <option value=id.0.to_string() prop:selected=move || current.get() == Some(id)>{name}</option>
                }
            />
        </select>
    }
}

#[component]
fn Sources() -> impl IntoView {
    let ids = select(|state| list(state, |s| s.sources.iter().map(|s| s.id).collect()));
    view! {
        <article class="card sources">
            <h2>"Sources"</h2>
            <p class="hint">"A source's volume is the casting app's slider. Each zone's volume scales it."</p>
            <For each=move || ids.get() key=|id| *id children=move |id| view! { <Source id /> } />
        </article>
    }
}

#[component]
fn Source(id: SourceId) -> impl IntoView {
    let server = server();
    let source = select(move |state| {
        state
            .as_ref()
            .and_then(|s| s.sources.iter().find(|s| s.id == id).cloned())
    });
    let volume = Memo::new(move |_| source.with(|s| s.as_ref().map_or(0, |s| s.volume.percent())));
    let label =
        Memo::new(move |_| source.with(|s| s.as_ref().map(source_label).unwrap_or_default()));
    view! {
        <div class="source">
            <span class="source-name">{move || label.get()}</span>
            <Slider
                label="Volume"
                value=volume
                on_input=move |v| server.send(AdminRequest::SetSourceVolume { source: id, volume: Volume::new(v) })
            />
        </div>
    }
}

fn source_label(source: &SourceView) -> String {
    let state = if source.stream.is_some() {
        "playing"
    } else {
        "idle"
    };
    format!("{} · {state}", source.name)
}

#[component]
fn Slider(
    label: &'static str,
    #[prop(into)] value: Signal<u8>,
    #[prop(into)] on_input: Callback<u8>,
) -> impl IntoView {
    view! {
        <label class="field slider">
            <span>{label}</span>
            <input
                type="range"
                min="0"
                max="100"
                prop:value=move || value.get().to_string()
                on:input=move |ev| {
                    if let Ok(v) = event_target_value(&ev).parse() {
                        on_input.run(v);
                    }
                }
            />
            <output>{move || value.get()}</output>
        </label>
    }
}

/// Asks once more before an action that loses settings. A second click
/// confirms, and leaving the button disarms it.
#[component]
fn ConfirmButton(
    label: &'static str,
    confirm: &'static str,
    #[prop(into)] on_confirm: Callback<()>,
) -> impl IntoView {
    let armed = RwSignal::new(false);
    view! {
        <button
            type="button"
            class="danger"
            class:armed=move || armed.get()
            on:click=move |_| {
                if armed.get_untracked() {
                    armed.set(false);
                    on_confirm.run(());
                } else {
                    armed.set(true);
                }
            }
            on:blur=move |_| armed.set(false)
        >
            {move || if armed.get() { confirm } else { label }}
        </button>
    }
}
