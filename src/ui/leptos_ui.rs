use crate::domain::rules::GameState;
use leptos::*;
use leptos_meta::*;
use leptos_router::*;
use serde::{Deserialize, Serialize};

#[cfg(target_arch = "wasm32")]
type WsHandle = web_sys::WebSocket;
#[cfg(not(target_arch = "wasm32"))]
type WsHandle = ();

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Html lang="en" />
        <Title text="Tonj" />
        <Style>
            {r#"
            :root { color-scheme: dark; }
            body { margin: 0; font-family: system-ui, -apple-system, sans-serif; }
            .bg-slate-900 { background: #0f172a; }
            .bg-slate-800\/60 { background: rgba(30, 41, 59, 0.6); }
            .text-white { color: #f8fafc; }
            .text-slate-300 { color: #cbd5f5; }
            .text-slate-400 { color: #94a3b8; }
            .text-slate-200 { color: #e2e8f0; }
            .text-xs { font-size: 0.75rem; }
            .text-sm { font-size: 0.875rem; }
            .text-lg { font-size: 1.125rem; }
            .text-xl { font-size: 1.25rem; }
            .text-2xl { font-size: 1.5rem; }
            .text-3xl { font-size: 1.875rem; }
            .font-semibold { font-weight: 600; }
            .font-bold { font-weight: 700; }
            .min-h-screen { min-height: 100vh; }
            .max-w-6xl { max-width: 72rem; }
            .mx-auto { margin-left: auto; margin-right: auto; }
            .p-6 { padding: 1.5rem; }
            .p-4 { padding: 1rem; }
            .p-3 { padding: 0.75rem; }
            .p-2 { padding: 0.5rem; }
            .mt-2 { margin-top: 0.5rem; }
            .space-y-4 > * + * { margin-top: 1rem; }
            .space-y-3 > * + * { margin-top: 0.75rem; }
            .space-y-2 > * + * { margin-top: 0.5rem; }
            .grid { display: grid; }
            .grid-cols-2 { grid-template-columns: repeat(2, minmax(0, 1fr)); }
            .gap-2 { gap: 0.5rem; }
            .gap-4 { gap: 1rem; }
            .flex { display: flex; }
            .flex-col { flex-direction: column; }
            .flex-wrap { flex-wrap: wrap; }
            .rounded { border-radius: 0.375rem; }
            .rounded-lg { border-radius: 0.5rem; }
            .border { border: 1px solid rgba(51, 65, 85, 0.6); }
            .border-slate-700 { border-color: rgba(51, 65, 85, 0.9); }
            .bg-emerald-600 { background: #059669; color: white; }
            .bg-sky-600 { background: #0284c7; color: white; }
            .bg-rose-600 { background: #e11d48; color: white; }
            .bg-slate-700 { background: #334155; color: white; }
            .bg-amber-500\/20 { background: rgba(245, 158, 11, 0.2); }
            .border-amber-500 { border-color: #f59e0b; }
            .text-center { text-align: center; }
            .w-full { width: 100%; }
            button { border: none; cursor: pointer; }
            select, input { color: #f8fafc; }
            "#}
        </Style>
        <div class="bg-slate-900 text-white min-h-screen">
            <Router>
                <main class="max-w-6xl mx-auto p-6">
                    <Routes>
                        <Route path="/" view=Dashboard />
                        <Route path="/login" view=Login />
                        <Route path="/match/:id" view=MatchScreen />
                    </Routes>
                </main>
            </Router>
        </div>
    }
}

#[component]
fn Login() -> impl IntoView {
    view! {
        <section class="space-y-4">
            <h1 class="text-2xl font-bold">"Anonymous Mode"</h1>
            <p>"Authentication is optional. A guest id is created automatically."</p>
            <div class="space-y-2">
                <p class="text-sm text-slate-300">"Optional: POST /api/auth/register or /api/auth/login"</p>
                <A href="/">"Go to dashboard"</A>
            </div>
        </section>
    }
}

#[component]
fn Dashboard() -> impl IntoView {
    let create_mode = create_rw_signal("pvp".to_string());
    let create_difficulty = create_rw_signal("easy".to_string());
    let invite_code = create_rw_signal(String::new());
    let status = create_rw_signal::<Option<String>>(None);
    let guest_id = create_rw_signal::<Option<String>>(None);

    #[cfg(target_arch = "wasm32")]
    {
        let guest_id = guest_id.clone();
        create_effect(move |_| {
            ensure_guest(guest_id.clone());
        });
    }

    view! {
        <section class="space-y-4">
            <h1 class="text-3xl font-bold">"Tonj Dashboard"</h1>
            <p>"Create a match or join with an invite code."</p>
            <Show when=move || status.get().is_some()>
                <div class="rounded-lg border border-slate-700 bg-slate-800/60 p-3 text-sm text-slate-200">
                    {move || status.get().unwrap_or_default()}
                </div>
            </Show>
            <div class="grid gap-4 md:grid-cols-2">
                <div class="rounded-lg border border-slate-700 p-4">
                    <h2 class="text-xl font-semibold">"Create Match"</h2>
                    <div class="space-y-3">
                        <div class="flex flex-col gap-2">
                            <label class="text-sm text-slate-300">"Mode"</label>
                            <select
                                class="rounded border border-slate-700 bg-slate-900 p-2 text-sm"
                                on:change=move |ev| create_mode.set(event_target_value(&ev))
                            >
                                <option value="pvp">"Player vs Player"</option>
                                <option value="pvai">"Player vs AI"</option>
                            </select>
                        </div>
                        <Show when=move || create_mode.get() == "pvai">
                            <div class="flex flex-col gap-2">
                                <label class="text-sm text-slate-300">"Difficulty"</label>
                                <select
                                    class="rounded border border-slate-700 bg-slate-900 p-2 text-sm"
                                    on:change=move |ev| create_difficulty.set(event_target_value(&ev))
                                >
                                    <option value="easy">"Easy"</option>
                                    <option value="medium">"Medium"</option>
                                    <option value="hard">"Hard"</option>
                                    <option value="insane">"Insane"</option>
                                </select>
                            </div>
                        </Show>
                        <button
                            class="rounded bg-emerald-600 px-4 py-2 text-sm font-semibold"
                            on:click=move |_| {
                                #[cfg(target_arch = "wasm32")]
                                {
                                    let mode = create_mode.get_untracked();
                                    let difficulty = create_difficulty.get_untracked();
                                    let guest = guest_id.get_untracked();
                                    create_match(mode, difficulty, guest, status.clone());
                                }
                            }
                        >
                            "Create"
                        </button>
                    </div>
                </div>
                <div class="rounded-lg border border-slate-700 p-4">
                    <h2 class="text-xl font-semibold">"Join Match"</h2>
                    <div class="space-y-3">
                        <input
                            class="w-full rounded border border-slate-700 bg-slate-900 p-2 text-sm"
                            placeholder="Invite code"
                            on:input=move |ev| invite_code.set(event_target_value(&ev))
                        />
                        <button
                            class="rounded bg-sky-600 px-4 py-2 text-sm font-semibold"
                            on:click=move |_| {
                                #[cfg(target_arch = "wasm32")]
                                {
                                    let code = invite_code.get_untracked();
                                    let guest = guest_id.get_untracked();
                                    join_match(code, guest, status.clone());
                                }
                            }
                        >
                            "Join"
                        </button>
                    </div>
                </div>
            </div>
        </section>
    }
}

#[component]
fn MatchScreen() -> impl IntoView {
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
            <h1 class="text-2xl font-bold">"Match"</h1>
            <p class="text-sm text-slate-300">"Match ID: " {match_id}</p>
            <Show when=move || tonj_overlay.get()>
                <div class="rounded-lg border border-amber-500 bg-amber-500/20 p-4 text-center text-2xl font-bold">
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
            <div class="rounded-lg border border-slate-700 p-4">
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
            <div class="rounded-lg border border-slate-700 p-4">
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

fn render_match(state: GameState) -> impl IntoView {
    let me = &state.players[0];
    let opp = &state.players[1];
    let foundations = state.foundations.clone();
    let turn_label = format!("Turn: Player {} ({:?})", state.turn_player + 1, state.phase);
    let legal = state.legal_moves(state.turn_player);
    view! {
        <div class="space-y-4">
            <p class="text-sm text-slate-300">{turn_label}</p>
            <LegalMoves moves=legal />
            <Foundations foundations=foundations />
            <div class="grid gap-4 md:grid-cols-2">
                <div class="rounded-lg border border-slate-700 p-4 space-y-2">
                    <h2 class="text-lg font-semibold">"Player 1"</h2>
                    <Zone label="Hand" cards=me.hand.clone() />
                    <Zone label="Fire" cards=me.fire.clone() />
                    <Houses houses=me.houses.clone() />
                </div>
                <div class="rounded-lg border border-slate-700 p-4 space-y-2">
                    <h2 class="text-lg font-semibold">"Player 2"</h2>
                    <Zone label="Hand" cards=opp.hand.clone() />
                    <Zone label="Fire" cards=opp.fire.clone() />
                    <Houses houses=opp.houses.clone() />
                </div>
            </div>
        </div>
    }
}

#[component]
fn Zone(label: &'static str, cards: Vec<crate::domain::rules::Card>) -> impl IntoView {
    view! {
        <div>
            <h3 class="text-sm text-slate-300">{label}</h3>
            <div class="flex flex-wrap gap-2">
                <For
                    each=move || cards.clone()
                    key=|card| format!("{:?}{:?}{}", card.suit, card.rank, card.deck_id)
                    children=move |card| view! {
                        <span class="rounded border border-slate-600 px-2 py-1 text-xs">
                            {format!("{:?} {:?}", card.rank, card.suit)}
                        </span>
                    }
                />
            </div>
        </div>
    }
}

#[component]
fn Houses(houses: [Vec<crate::domain::rules::Card>; 4]) -> impl IntoView {
    let houses = houses.into_iter().enumerate().collect::<Vec<_>>();
    view! {
        <div>
            <h3 class="text-sm text-slate-300">"Houses"</h3>
            <div class="grid grid-cols-2 gap-2">
                <For
                    each=move || houses.clone()
                    key=|(idx, _)| *idx
                    children=move |(_, house)| view! {
                        <div class="rounded border border-slate-700 p-2">
                            <For
                                each=move || house.clone()
                                key=|card| format!("{:?}{:?}{}", card.suit, card.rank, card.deck_id)
                                children=move |card| view! {
                                    <span class="mr-1 text-xs">
                                        {format!("{:?} {:?}", card.rank, card.suit)}
                                    </span>
                                }
                            />
                        </div>
                    }
                />
            </div>
        </div>
    }
}

#[component]
fn Foundations(foundations: Vec<crate::domain::rules::Foundation>) -> impl IntoView {
    let items = foundations.into_iter().enumerate().collect::<Vec<_>>();
    view! {
        <div class="rounded-lg border border-slate-700 p-4">
            <h3 class="text-sm text-slate-300">"Foundations"</h3>
            <div class="grid grid-cols-2 gap-2">
                <For
                    each=move || items.clone()
                    key=|(idx, _)| *idx
                    children=move |(_, foundation)| view! {
                        <div class="rounded border border-slate-700 p-2 text-xs">
                            <p>{format!("Suit: {:?}", foundation.suit)}</p>
                            <p>{format!("Cards: {}", foundation.cards.len())}</p>
                        </div>
                    }
                />
            </div>
        </div>
    }
}

#[component]
fn LegalMoves(moves: Vec<crate::domain::rules::Move>) -> impl IntoView {
    view! {
        <div class="rounded-lg border border-slate-700 p-4">
            <h3 class="text-sm text-slate-300">"Legal Moves (turn player)"</h3>
            <For
                each=move || moves.clone()
                key=|mv| format!("{:?}", mv)
                children=move |mv| view! { <p class="text-xs text-slate-300">{format!("{:?}", mv)}</p> }
            />
        </div>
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

#[cfg(target_arch = "wasm32")]
fn create_match(
    mode: String,
    difficulty: String,
    guest_id: Option<String>,
    status: RwSignal<Option<String>>,
) {
    let window = web_sys::window().unwrap();
    let origin = window.location().origin().unwrap_or_default();
    let url = format!("{}/api/matches", origin);
    wasm_bindgen_futures::spawn_local(async move {
        let body = if mode == "pvai" {
            serde_json::json!({ "mode": mode, "difficulty": difficulty })
        } else {
            serde_json::json!({ "mode": mode })
        };
        let client = reqwest_wasm::Client::new();
        let mut req = client.post(url).json(&body);
        if let Some(guest) = guest_id {
            req = req.header("x-guest-id", guest);
        }
        let resp = req.send().await;
        match resp {
            Ok(resp) => {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(id) = json.get("id").and_then(|v| v.as_str()) {
                        let _ = window.location().set_href(&format!("/match/{}", id));
                    } else {
                        status.set(Some("Failed to create match".to_string()));
                    }
                }
            }
            Err(_) => status.set(Some("Network error".to_string())),
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn join_match(code: String, guest_id: Option<String>, status: RwSignal<Option<String>>) {
    if code.trim().is_empty() {
        status.set(Some("Invite code required".to_string()));
        return;
    }
    let window = web_sys::window().unwrap();
    let origin = window.location().origin().unwrap_or_default();
    let url = format!("{}/api/matches/join", origin);
    wasm_bindgen_futures::spawn_local(async move {
        let body = serde_json::json!({ "invite_code": code });
        let client = reqwest_wasm::Client::new();
        let mut req = client.post(url).json(&body);
        if let Some(guest) = guest_id {
            req = req.header("x-guest-id", guest);
        }
        let resp = req.send().await;
        match resp {
            Ok(resp) => {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(id) = json.get("id").and_then(|v| v.as_str()) {
                        let _ = window.location().set_href(&format!("/match/{}", id));
                    } else {
                        status.set(Some("Failed to join match".to_string()));
                    }
                }
            }
            Err(_) => status.set(Some("Network error".to_string())),
        }
    });
}
