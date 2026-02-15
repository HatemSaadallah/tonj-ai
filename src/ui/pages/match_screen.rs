use leptos::*;
use leptos_router::*;

const MATCH_SCREEN_BOOTSTRAP: &str = r##"
(async function () {
  const matchId = document.getElementById("match-id")?.textContent || "";
  if (!matchId) return;
  const protocol = window.location.protocol === "https:" ? "wss" : "ws";
  const stateEl = document.getElementById("match-state");
  const logEl = document.getElementById("event-log");
  const tonjEl = document.getElementById("tonj-overlay");
  const drawBtn = document.getElementById("action-draw");
  const resignBtn = document.getElementById("action-resign");

  function log(msg) {
    if (!logEl) return;
    logEl.textContent += msg + "\n";
  }

  let guestId = "";
  try {
    const res = await fetch("/api/guest");
    const data = await res.json();
    guestId = data.guest_id || "";
  } catch (e) {
    log("guest error");
  }

  const wsUrl = `${protocol}://${window.location.host}/ws/matches/${matchId}` + (guestId ? `?guest_id=${guestId}` : "");
  const ws = new WebSocket(wsUrl);

  ws.onopen = () => log("ws connected");
  ws.onerror = () => log("ws error");
  ws.onclose = () => log("ws closed");

  ws.onmessage = (evt) => {
    try {
      const msg = JSON.parse(evt.data);
      if (msg.kind === "match_state" && stateEl) {
        stateEl.textContent = JSON.stringify(msg.payload, null, 2);
      }
      if (msg.kind === "match_event") {
        log("event: " + JSON.stringify(msg.payload));
        if (msg.payload && msg.payload.Tonj && tonjEl) {
          tonjEl.style.display = "block";
          setTimeout(() => (tonjEl.style.display = "none"), 1400);
        }
      }
      if (msg.kind === "error") {
        log("error: " + JSON.stringify(msg.payload));
      }
    } catch (e) {
      log("parse error");
    }
  };

  if (drawBtn) {
    drawBtn.addEventListener("click", () => {
      ws.send(JSON.stringify({ kind: "play_move", payload: "Draw" }));
    });
  }
  if (resignBtn) {
    resignBtn.addEventListener("click", () => {
      ws.send(JSON.stringify({ kind: "resign", payload: null }));
    });
  }
})();
"##;

#[component]
pub fn MatchScreenPage() -> impl IntoView {
    let params = use_params_map();
    let match_id = move || params.with(|p| p.get("id").cloned().unwrap_or_default());

    view! {
        <section class="space-y-4">
            <div class="flex items-center justify-between">
                <div>
                    <h1 class="text-2xl font-bold">"Match"</h1>
                    <p class="text-sm text-slate-300">
                        "Match ID: "
                        <span id="match-id">{match_id}</span>
                    </p>
                </div>
                <div class="pill text-xs text-slate-300 glow pulse">"Live"</div>
            </div>
            <div id="tonj-overlay" class="rounded-lg border border-amber-500 bg-amber-500/20 p-4 text-center text-2xl font-bold tonj-overlay" style="display:none;">
                "TONJ!"
            </div>
            <div class="rounded-xl table p-4 space-y-4">
                <p class="text-sm text-slate-300">"Match state (live)"</p>
                <pre id="match-state" class="text-xs text-slate-200 card p-3">"Waiting for match state..."</pre>
            </div>
            <div class="rounded-lg panel p-4">
                <h2 class="text-lg font-semibold">"Actions"</h2>
                <div class="flex flex-wrap gap-2">
                    <button
                        id="action-draw"
                        class="rounded bg-slate-700 px-3 py-2 text-xs font-semibold"
                    >
                        "Draw"
                    </button>
                    <button
                        id="action-resign"
                        class="rounded bg-rose-600 px-3 py-2 text-xs font-semibold"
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
                <pre id="event-log" class="text-xs text-slate-300">""</pre>
            </div>
            <Script>{MATCH_SCREEN_BOOTSTRAP}</Script>
        </section>
    }
}
