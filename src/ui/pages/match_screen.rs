use crate::domain::rules::GameState;
use crate::ui::components::match_view::render_match;
use leptos::*;
use leptos_router::*;
use serde::{Deserialize, Serialize};

#[cfg(target_arch = "wasm32")]
type WsHandle = web_sys::WebSocket;
#[cfg(not(target_arch = "wasm32"))]
type WsHandle = ();

#[component]
pub fn MatchScreenPage() -> impl IntoView {
    let params = use_params_map();
    let match_id = move || params.with(|p| p.get("id").cloned().unwrap_or_default());
    let game_state = create_rw_signal::<Option<GameState>>(None);
    let events = create_rw_signal(Vec::<String>::new());
    let tonj_overlay = create_rw_signal(false);
    let guest_id = create_rw_signal::<Option<String>>(None);
    let ws_ref = create_rw_signal::<Option<WsHandle>>(None);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = &guest_id;

    #[cfg(target_arch = "wasm32")]
    {
        use crate::domain::rules::GameEvent;
        use gloo_timers::callback::Timeout;
        use js_sys::Date;
        use std::rc::Rc;
        use wasm_bindgen::closure::Closure;
        use wasm_bindgen::JsCast;
        use web_sys::{CloseEvent, Event, MessageEvent, WebSocket};

        let reconnect_delay = create_rw_signal(1000u32);
        let reconnect_tick = create_rw_signal(0u32);
        let ws_ref = ws_ref.clone();

        let ensure_guest_fn = {
            let guest_id = guest_id.clone();
            move || ensure_guest(guest_id.clone())
        };

        let connect = Rc::new({
            let match_id = match_id.clone();
            let game_state = game_state.clone();
            let events = events.clone();
            let tonj_overlay = tonj_overlay.clone();
            let reconnect_delay = reconnect_delay.clone();
            let reconnect_tick = reconnect_tick.clone();
            let ws_ref = ws_ref.clone();
            let guest_id = guest_id.clone();
            move || {
                let id = match_id();
                if id.is_empty() {
                    return;
                }
                let Some(guest_id) = guest_id.get_untracked() else {
                    return;
                };
                let window = web_sys::window();
                let host = window
                    .as_ref()
                    .and_then(|w| w.location().host().ok())
                    .unwrap_or_default();
                let protocol = window
                    .as_ref()
                    .and_then(|w| w.location().protocol().ok())
                    .unwrap_or_else(|| "http:".to_string());
                let ws_scheme = if protocol == "https:" { "wss" } else { "ws" };
                let url = format!("{}://{}/ws/matches/{}?guest_id={}", ws_scheme, host, id, guest_id);
                let ws = WebSocket::new(&url).ok();
                if ws.is_none() {
                    return;
                }
                let ws = ws.unwrap();
                ws.set_binary_type(web_sys::BinaryType::Arraybuffer);

                let onmessage_game = game_state.clone();
                let onmessage_events = events.clone();
                let onmessage_overlay = tonj_overlay.clone();
                let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
                    if let Ok(text) = e.data().dyn_into::<js_sys::JsString>() {
                        if let Ok(msg) =
                            serde_json::from_str::<ServerWsMessage>(&text.as_string().unwrap_or_default())
                        {
                            match msg.kind.as_str() {
                                "match_state" => {
                                    if let Ok(state) = serde_json::from_value::<GameState>(msg.payload) {
                                        onmessage_game.set(Some(state));
                                    }
                                }
                                "match_event" => {
                                    if let Ok(event) = serde_json::from_value::<GameEvent>(msg.payload.clone()) {
                                        if let GameEvent::Tonj { .. } = event {
                                            onmessage_overlay.set(true);
                                            let overlay = onmessage_overlay.clone();
                                            Timeout::new(1400, move || overlay.set(false)).forget();
                                        }
                                    }
                                    let mut log = onmessage_events.get_untracked();
                                    log.push(format!("{}: {}", Date::new_0().toISOString(), msg.payload));
                                    onmessage_events.set(log);
                                }
                                "error" => {
                                    let mut log = onmessage_events.get_untracked();
                                    log.push(format!("Error: {}", msg.payload));
                                    onmessage_events.set(log);
                                }
                                _ => {}
                            }
                        }
                    }
                });
                ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
                onmessage.forget();

                let onclose_delay = reconnect_delay.clone();
                let onclose_ws = ws_ref.clone();
                let tick = reconnect_tick.clone();
                let onclose = Closure::<dyn FnMut(CloseEvent)>::new(move |_| {
                    onclose_ws.set(None);
                    let delay = onclose_delay.get_untracked();
                    let next = (delay * 2).min(15000);
                    onclose_delay.set(next);
                    Timeout::new(delay, move || tick.update(|v| *v += 1)).forget();
                });
                ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
                onclose.forget();

                let onopen_delay = reconnect_delay.clone();
                let onopen = Closure::<dyn FnMut(Event)>::new(move |_| {
                    onopen_delay.set(1000);
                });
                ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
                onopen.forget();

                ws_ref.set(Some(ws));
            }
        });

        create_effect(move |_| {
            ensure_guest_fn();
        });

        create_effect(move |_| {
            let _ = reconnect_tick.get();
            connect();
        });
    }

    view! {
        <section class="space-y-4">
            <div class="flex items-center justify-between">
                <div>
                    <h1 class="text-2xl font-bold">"Match"</h1>
                    <p class="text-sm text-slate-300">"Match ID: " {match_id}</p>
                </div>
                <div class="pill text-xs text-slate-300 glow pulse">"Live"</div>
            </div>
            <Show when=move || tonj_overlay.get()>
                <div class="rounded-lg border border-amber-500 bg-amber-500/20 p-4 text-center text-2xl font-bold tonj-overlay">
                    "TONJ!"
                </div>
            </Show>
            <Show
                when=move || game_state.get().is_some()
                fallback=move || view! { <p>"Waiting for match state..."</p> }
            >
                {move || match game_state.get() {
                    Some(state) => render_match(state).into_view(),
                    None => view! { <></> }.into_view(),
                }}
            </Show>
            <div class="rounded-lg panel p-4">
                <h2 class="text-lg font-semibold">"Actions"</h2>
                <div class="flex flex-wrap gap-2">
                    <button
                        class="rounded bg-slate-700 px-3 py-2 text-xs font-semibold"
                        on:click=move |_| {
                            send_ws(ws_ref.get_untracked(), ClientWsMessage::draw());
                        }
                    >
                        "Draw"
                    </button>
                    <button
                        class="rounded bg-rose-600 px-3 py-2 text-xs font-semibold"
                        on:click=move |_| {
                            send_ws(ws_ref.get_untracked(), ClientWsMessage::resign());
                        }
                    >
                        "Resign"
                    </button>
                </div>
                <p class="mt-2 text-xs text-slate-400">
                    "UI controls are basic; moves can be expanded to clickable legal actions."
                </p>
            </div>
            <div class="rounded-lg panel p-4">
                <h2 class="text-lg font-semibold">"Events"</h2>
                <For
                    each=move || events.get()
                    key=|entry| entry.clone()
                    children=move |entry| view! { <p class="text-xs text-slate-300">{entry}</p> }
                />
            </div>
        </section>
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerWsMessage {
    kind: String,
    payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
struct ClientWsMessage {
    kind: String,
    payload: serde_json::Value,
}

impl ClientWsMessage {
    fn draw() -> Self {
        Self {
            kind: "play_move".to_string(),
            payload: serde_json::to_value(crate::domain::rules::Move::Draw).unwrap_or_default(),
        }
    }

    fn resign() -> Self {
        Self {
            kind: "resign".to_string(),
            payload: serde_json::Value::Null,
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn send_ws(ws: Option<WsHandle>, msg: ClientWsMessage) {
    if let Some(ws) = ws {
        if let Ok(text) = serde_json::to_string(&msg) {
            let _ = ws.send_with_str(&text);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn send_ws(_ws: Option<WsHandle>, _msg: ClientWsMessage) {}

#[cfg(target_arch = "wasm32")]
fn ensure_guest(guest_id: RwSignal<Option<String>>) {
    if let Ok(Some(storage)) = web_sys::window().unwrap().local_storage() {
        if let Ok(Some(existing)) = storage.get_item("tonj_guest_id") {
            guest_id.set(Some(existing));
            return;
        }
    }
    let window = web_sys::window().unwrap();
    let origin = window.location().origin().unwrap_or_default();
    let url = format!("{}/api/guest", origin);
    let guest_id_signal = guest_id.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let resp = reqwest_wasm::get(&url).await;
        if let Ok(resp) = resp {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                if let Some(id) = json.get("guest_id").and_then(|v| v.as_str()) {
                    if let Ok(Some(storage)) = web_sys::window().unwrap().local_storage() {
                        let _ = storage.set_item("tonj_guest_id", id);
                    }
                    guest_id_signal.set(Some(id.to_string()));
                }
            }
        }
    });
}
