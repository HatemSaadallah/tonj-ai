# Tonj

**Two-player Tonj (Russian Bank / Crapette) in the browser, against a friend or a search-based AI.**

[![CI](https://github.com/HatemSaadallah/tonj-ai/actions/workflows/ci.yml/badge.svg)](https://github.com/HatemSaadallah/tonj-ai/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-Axum%200.7-000000?logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)
![Python](https://img.shields.io/badge/Python-3.12-3776AB?logo=python&logoColor=white)

A Rust (Axum + Tokio) server owns every match, enforces the rules, runs ranked matchmaking,
and computes Elo ratings. A React + TypeScript SPA renders the table, a Python service
chooses the AI's moves, and MongoDB stores users, sessions, ratings and matches.

---

## Screenshots

| Velvet & Brass Lobby (Ranked · Private · AI) | Live Match vs. Humanized AI Opponent |
| :---: | :---: |
| ![Velvet & Brass Lobby](docs/screenshots/lobby-velvet.png) | ![Live PvAI Match](docs/screenshots/match-velvet-ai.png) |

| Midnight Royal Theme — PvP Table & Live Chat | Damascus Crimson Theme & Profile Theme Picker |
| :---: | :---: |
| ![Midnight Royal PvP Chat](docs/screenshots/match-pvp-midnight.png) | ![Damascus Crimson Theme Picker](docs/screenshots/lobby-crimson-themes.png) |

---

## Features

**Authoritative game server**
- The full ruleset (deal, legal moves, reserve priority, automatic *Tonj* penalty, win
  detection) lives in a pure Rust domain layer with no I/O. Clients only send moves, and the
  server checks every one of them.
- **Per-viewer state projection.** Each player gets only their own view of the game: board
  cards, the top cards of reserves and wastes, and counts for the face-down piles. Buried
  reserve cards and face-down hand cards never leave the server.
- 20-second turn timer. When a player's timer runs out, the server plays a legal move for
  them, and a match is forfeited after repeated consecutive timeouts.

**Multiplayer, Ranked Elo & Social**
- **Skill-based ranked matchmaking & Elo leaderboard.** Join the live ranked queue to be
  paired with an opponent near your Elo rating (expanding search window over wait time) and
  climb six parlour tiers from *Novice* to *Sultan*.
- Private player-vs-player tables over WebSocket, started with a 6-character invite code and
  shareable link (`/?invite=CODE`) that fills in the join form automatically.
- **PvP live chat & Jawaker-style quick reactions.** When two humans play, a slide-out chat
  drawer (with unread counter, quick phrases, 50-message replay history and anti-spam limits)
  and 8 floating tabletop reactions (`👏`, `🔥`, `😂`, `😱`, `👑`, `☕`, `🤝`, `⚡ Tonj!`) appear.
  Chat and reactions are disabled in PvAI matches.
- **Humanized opponents & Jawaker-style player crests.** Both players sit beside circular
  ornate SVG medallions with an integrated turn-countdown ring and Elo pills, and AI opponents
  take humanized Arab names (`Tariq`, `Layla`, `Kareem`, `Yasmine`, `Omar`, …) paired with
  difficulty tags.
- Resign at any time. If the connection drops, the client reconnects automatically with
  exponential backoff and gets a fresh state snapshot.

**AI opponent**
- **Determinized ISMCTS** (Information Set Monte Carlo Tree Search). Each iteration deals the
  hidden cards in a way consistent with what the AI can see, so the AI never looks at the
  real hidden cards.
- **Four difficulty profiles**, `easy`, `medium`, `hard` and `insane`, kept as editable JSON
  in [`assets/ai_profiles/`](assets/ai_profiles). They set the number of search iterations
  (200 → 3000), the exploration constant, the rollout depth and a deliberate-mistake rate.
- **Optional neural priors.** A PyTorch state-action actor-critic can supply the search's
  root priors. The repo includes the pipeline to train one: heuristic self-play data,
  behavioural cloning, then self-play PPO. Model weights are not committed. Without them the
  service uses search and the heuristic only.
- The service answers with an index into the backend's list of legal moves, so it can never
  play an illegal move. If the service is unavailable, the backend uses its own heuristic.

**Accounts and sessions**
- Email/password accounts hashed with Argon2id, plus optional Google OAuth.
- Guests can play without an account. Their identity is kept in an encrypted, tamper-proof
  `tonj_guest` cookie derived from `COOKIE_SECRET`.
- Rate limiting on register, login and match creation.

**Table feel & Themes**
- **Four curated card-parlour themes** (`Velvet & Brass`, `Midnight Royal`, `Damascus Crimson`,
  `Desert Oasis`) saved per player in MongoDB (for signed-in accounts) or cookie/localStorage
  (for guests), switchable live from both the lobby and match HUD.
- 5:7 ivory-linen playing cards with dual corner indices, royal SVG medallions (`A/J/Q/K`),
  distinct deck-colored filigree backs, 3D stack thickness, instant drag-and-drop landing,
  350 ms spring-arc click/opponent animations, foundation sparkle bursts, and an in-game rules
  reference.
- Studio Web Audio tabletop SFX (pink-noise felt card snap, linen draw slide, pentatonic
  combo-escalating marimba foundation chimes, woodblock timer tick, a startling tabletop slam
  + brass stinger + spoken *"TONJ!"* callout on missed foundations, and victory/defeat harp
  cadences) synthesized at runtime with zero audio files. A mute toggle is saved in
  `localStorage`.

---

## AI Architecture & Training Methodology

Tonj is a 2-player, 104-card **imperfect-information** game with variable-length combo turns
and a dynamic legal action set $\mathcal{A}(s)$ whose size and ordering change every move.

### 1. Order-Invariant State–Action Actor–Critic

Rather than predicting logits over fragile list indices, [`TonjActorCritic`](ai-service/model.py)
encodes the board **canonically** from the active player $p$'s perspective $\phi_{\text{state}}(s, p) \in \mathbb{R}^{d_s}$
(always encoding `(me, opponent)` across all 8 foundations, 8 houses with top/buried cards and
depths, visible reserve/waste tops, staged card, and normalized pile counts) **once** into a
shared hidden state $h_s = g_\theta(\phi_{\text{state}}(s, p)) \in \mathbb{R}^{256}$.

Each legal move $a_i \in \mathcal{A}(s)$ is encoded explicitly as $\phi_{\text{move}}(a_i, s, p) \in \mathbb{R}^{d_a}$
(move type, source slot, destination slot, and card suit/rank) and scored against $h_s$ in a
single batched pass:

```math
z_i = f_\theta\big(h_s,\; \phi_{\text{move}}(a_i, s, p)\big), \qquad
\pi_\theta^{(T)}(a_i \mid s, p) = \frac{\exp(z_i / T)}{\sum_{a_j \in \mathcal{A}(s)} \exp(z_j / T)}, \qquad
V_\theta(s, p) = \tanh\big(v_\theta(h_s)\big) \in [-1, 1]
```

Because every candidate move is scored through its own semantic feature vector, the policy is
strictly **permutation-invariant** to the order of `legal_moves`.

### 2. Stage 1 — Behavioral Cloning (Supervised Warm-Start)

1. **Data generation (`generate_data.py`):** 8,000 full self-play games of the cycle-free
   reserve-first heuristic produced **2,174,599 non-forced decision positions** compressed into
   sharded `.npz` archives (99.9% game completion rate, 0.1% move cap, 407.6 avg moves).
2. **Leak-free split (`train.py`):** Positions are split **90% / 10% by whole game ID**
   (1,957,936 train / 216,663 validation) so correlated states from the same deal never leak
   across splits.
3. **Joint policy + value loss:** For each position $`(s, a^*, y)`$ with expert move $`a^*`$ and
   terminal game outcome $`y \in \{-1, 0, +1\}`$ from the acting player's perspective:

```math
\mathcal{L}_{\text{BC}}(\theta) = \mathbb{E}_{(s, a^*, y)}\left[ -w(y)\,\log \pi_\theta^{(1)}(a^* \mid s) + c_v \big(V_\theta(s) - y\big)^2 \right],
\qquad
w(y) = \begin{cases} 1.0 & \text{if } y \ge 0 \\ 0.5 & \text{if } y < 0 \end{cases}
```

with $c_v = 0.5$, Adam ($\text{lr} = 10^{-3}$), batch size $512$, trained for 20 epochs on an
NVIDIA A100 MIG (`3g.40gb`).

### 3. Stage 2 — On-Policy Tempered PPO Self-Play

Starting from the BC checkpoint, [`train_selfplay.py`](ai-service/train_selfplay.py) collects
batches of full self-play games under the tempered policy $\pi_{\theta_{\text{old}}}^{(T)}$
($T = 0.9$) and stores exact sampling log-probabilities so importance ratios stay strictly
on-policy:

```math
r_t(\theta) = \exp\Big(\log \pi_\theta^{(T)}(a_t \mid s_t) - \log \pi_{\theta_{\text{old}}}^{(T)}(a_t \mid s_t)\Big)
```

Using undiscounted Monte-Carlo terminal returns $`G_t \in \{-1, 0, +1\}`$ (which naturally handle
multi-move combo turns without per-action discount collapse) and batch-standardized advantages:

```math
\hat{A}_t = \frac{(G_t - V_{\theta_{\text{old}}}(s_t)) - \mu}{\sigma + 10^{-8}}
```

the clipped PPO objective optimizes:

```math
\mathcal{L}_{\text{PPO}}(\theta) = \mathbb{E}_t\left[
  -\min\Big(r_t(\theta)\hat{A}_t,\; \operatorname{clip}\big(r_t(\theta),\, 1-\epsilon,\, 1+\epsilon\big)\hat{A}_t\Big)
  + c_v \big(V_\theta(s_t) - G_t\big)^2
  - c_e\,\mathcal{H}\big(\pi_\theta^{(T)}(\cdot \mid s_t)\big)
\right]
```

with $\epsilon = 0.2$, $c_v = 0.5$, $c_e = 0.01$, gradient norm clipping at $0.5$, and 4 PPO
epochs per 48-game rollout batch.

### 4. Inference — Determinized ISMCTS

At serving time, [`ismcts.py`](ai-service/ismcts.py) handles hidden cards (buried reserves,
face-down hands, and buried waste) without peeking by sampling **deck-consistent
determinizations** $w \sim P(\cdot \mid I_t)$ from the player's observable information set
$I_t$. Each iteration runs tree selection with exploration constant $c$ (combining visit counts
$N(s, a)$ and optional root policy priors $`P_\theta(a \mid s)`$):

```math
a^* = \arg\max_{a \in \mathcal{A}(s)} \left( \bar{Q}(s, a) + c\, P_\theta(a \mid s)\,\frac{\sqrt{N(s)}}{1 + N(s, a)} \right)
```

followed by bounded heuristic rollouts evaluated at a consistent turn boundary, strictly capped
below the backend's 2-second HTTP timeout (0.10 s `easy` → 0.80 s `insane`).

### 5. Paired Evaluation Results (A100 Run)

Evaluated on **100 paired duplicate-deal games** (50 deals played twice, swapping Seat 0 and
Seat 1 to cancel first-player advantage):

| Matchup (100 paired games) | Result | Unfinished | Takeaway |
|---|---:|---:|---|
| **BC (`tonj_bc.pt`, greedy)** vs. **Heuristic** | **56.0%** (56–44) | 0 | **96.3%** val accuracy; beats heuristic in pure policy-only mode |
| **PPO (`tonj_ppo.pt`, greedy)** vs. **Heuristic** | 40.0% (40–60) | 0 | Pure self-play without an opponent pool drifts against the heuristic |
| **PPO (`tonj_ppo.pt`)** vs. **BC (`tonj_bc.pt`)** | 51.0% (51–48) | 1 | Slight edge in self-play mirror; automated gate selects BC checkpoint |

Accordingly, the automated promotion gate selects the BC checkpoint (`56.0%` vs. heuristic) as
the default root prior.

### 6. Engineering & AI Analysis

Building and benchmarking the end-to-end stack surfaced several concrete findings:

1. **Eliminating self-play livelocks (0% → 99.9% completion).** Early heuristic rollouts stalled
   at 0% completion under the move cap because two-card house transfers formed alternating
   cycles (`House i ↔ House j`). Adding per-turn state-fingerprint loop detection, reserve-first
   priority scoring, and uncovering bonuses raised full-game completion from `0%` to **`99.9%`**
   across 8,000 games (`407.6` mean moves), producing clean terminal signals for both BC and
   ISMCTS rollouts.
2. **Why semantic state–action scoring beats fixed action heads.** In Tonj, legal moves vary
   widely in length and ordering every turn (from 1 forced move to 40+ cross-zone plays).
   Encoding each candidate move explicitly with `(type, source, target, card)` and scoring it
   against a single shared board embedding `h_s` guarantees permutation invariance and lets the
   BC model reach **96.3% top-1 validation accuracy** on unseen deals with only ~2.0 MB of
   weights.
3. **Why BC outperformed unanchored PPO against the heuristic (`56%` vs. `40%`).** Pure
   latest-vs-latest PPO self-play quickly developed narrow counter-strategies against itself
   (beating BC `51–48` in the mirror) while drifting away from generalizable play against the
   reserve-first heuristic (`40–60`). Additionally, because each Tonj deal generates ~270
   strongly correlated states sharing one binary outcome $`G_t \in \{-1, +1\}`$, the value head
   overfits faster than the policy head. Anchoring RL with a mixed opponent pool (latest +
   historical checkpoints + heuristic), KL regularization toward $\pi_{\text{BC}}$, and
   stronger value-head dropout/weight decay is the clear next step.
4. **Authoritative server invariants & hidden-information hygiene.** Rather than trusting the
   client or leaking deck orders over WebSocket, every match runs inside a single-writer
   `MatchActor` owning the authoritative `GameState`. Outgoing frames pass through
   `to_viewer()` to strip buried cards and user IDs, while `ai-service` receives only the
   visible state plus determinized samples—making client-side card peeking structurally
   impossible.

---

## Elo Rating System & Ranked Matchmaking

Player skill is tracked in [`src/domain/elo.rs`](src/domain/elo.rs) and persisted per user
(registered accounts and guests alike) in MongoDB's `ratings` collection.

### Rating Update Math

Every player starts at $R_0 = 1200$ with a rating floor of $R_{\min} = 100$. Given ratings
$R_A, R_B$ and games played $n_A$, the expected win probability and piecewise $K$-factor are:

```math
E_A = \frac{1}{1 + 10^{(R_B - R_A) / 400}}, \qquad
K(R_A, n_A) = \begin{cases}
  40 & \text{if } n_A < 15 \;\text{(provisional)} \\
  16 & \text{if } R_A \ge 2000 \;\text{(high-rated stability)} \\
  24 & \text{otherwise}
\end{cases}
```

When a match finishes with outcome $`S_A \in \{0, 1\}`$, the post-match rating update is:

```math
\Delta R_A = \max\Big(R_{\min},\; R_A + \operatorname{round}\big(K(R_A, n_A)\, w\, (S_A - E_A)\big)\Big) - R_A
```

- **PvP matches** use full weight $w = 1.0$ for both seats.
- **PvAI matches** use half weight $w = 0.5$ against fixed AI anchor ratings (`easy = 900`,
  `medium = 1150`, `hard = 1400`, `insane = 1650`).
- Settlement runs **idempotently once** inside `MatchActor` on transition to `Finished`,
  persisting `elo_applied`, `elo_deltas`, and `player_elos` before broadcasting the final
  `match_update` frame so reconnects never double-rate a game.

| Elo Range | Rank Tier |
|---|---|
| `< 1100` | Novice |
| `1100 – 1299` | Apprentice |
| `1300 – 1499` | Tactician |
| `1500 – 1699` | Master |
| `1700 – 1899` | Grandmaster |
| `≥ 1900` | Sultan |

### Expanding-Window Matchmaking Queue

[`src/app/matchmaking.rs`](src/app/matchmaking.rs) pairs queued players by closest rating
within a tolerance window that widens smoothly the longer a player waits:

```math
\Delta_{\max}(t) = \min\Big(500,\; 100 + 50\,\Big\lfloor \frac{t}{10\text{ s}} \Big\rfloor\Big)
```

Two queued players $A$ and $B$ are eligible to match whenever
$`|R_A - R_B| \le \max\big(\Delta_{\max}(t_A),\, \Delta_{\max}(t_B)\big)`$, always selecting
the eligible opponent with the smallest $`|R_A - R_B|`$. Heartbeat polling automatically prunes
disconnected players after 20 seconds.

---

## Architecture

```mermaid
flowchart LR
    SPA["React + Vite SPA<br/>(TypeScript)"]
    API["Rust backend<br/>Axum · Tokio<br/>rules engine + match actors"]
    DB[("MongoDB<br/>users · sessions · ratings · matches")]
    AI["Python AI service<br/>FastAPI · ISMCTS<br/>optional PyTorch priors"]

    SPA -- "HTTP /api/*<br/>WebSocket /ws/matches/:id" --> API
    API --> DB
    API -- "POST /move<br/>(state + legal moves)" --> AI
```

| Path | Contents |
|---|---|
| `src/domain/` | Pure game rules (deal, legal moves, Tonj, win detection), viewer projection, and Elo rating math. No I/O. |
| `src/app/` | HTTP routes, auth, rate limiting, ranked matchmaking queue, leaderboard, profile themes, WebSocket chat/reactions, and `MatchActor` lifecycle. |
| `src/infra/` | MongoDB repository (`users`, `sessions`, `ratings`, `matches`) and document models. |
| `ai-service/` | Python AI: ISMCTS, heuristic, canonical encoding, actor-critic model and training scripts. See [ai-service/README.md](ai-service/README.md). |
| `assets/ai_profiles/` | The four difficulty profiles (JSON). |
| `frontend/` | Feature-organized React 19 + TypeScript SPA (`engine/`, `services/`, `shared/`, `features/{auth,lobby,match}/`, `styles/`). See [frontend/README.md](frontend/README.md). |

In production the backend also serves the built SPA from `frontend/dist`, and any route it
doesn't recognise gets `index.html` so client-side routing works.

---

## Quick start

### Native development (the lightest option)

You need Rust (stable), Node.js 22 and Docker (only to run MongoDB).

```bash
cp .env.example .env              # the defaults work for local development
docker compose up -d mongodb      # or any MongoDB listening on 127.0.0.1:27017

cargo run                         # backend on :3000
cd frontend && npm install && npm run dev   # Vite on :5173, proxies /api and /ws to :3000
```

Open <http://localhost:5173>. AI matches work right away using the backend's built-in
heuristic. To play against the ISMCTS service, start it as well and point the backend at it:

```bash
cd ai-service
AI_PROFILES_DIR=../assets/ai_profiles \
  uv run --with-requirements requirements.txt uvicorn main:app --port 3003
# then in .env:  AI_SERVICE_URL=http://127.0.0.1:3003
```

`requirements.txt` installs the default (CUDA) PyTorch wheel. For a smaller install, first
install the CPU-only `torch` from `https://download.pytorch.org/whl/cpu`.

### Full stack with Docker Compose

```bash
docker compose up --build
```

- <http://localhost:3001>: frontend (Vite dev server with hot reload)
- <http://localhost:3002>: backend (reloads on changes via `cargo watch`)
- MongoDB (27017) and the AI service (3003) are published on `127.0.0.1` only

### Production

[DEPLOY.md](DEPLOY.md) covers the production Compose file (healthchecks, memory limits, log
rotation), HTTPS with Caddy or Nginx, helper scripts for AWS EC2, building images off the
server, MongoDB auth and backups. Every environment variable is documented in
[.env.example](.env.example).

---

## Rules & protocol

The exact ruleset the engine enforces is in **[RULES.md](RULES.md)**: the deal, target
zones, reserve priority, the automatic Tonj rule, turn endings and what each player is allowed
to see. The Rust engine is the authority. The Python AI engine and the frontend's move hints
copy its rules.

### REST

| Method & path | Purpose |
|---|---|
| `POST /api/auth/register` · `POST /api/auth/login` | `{ email, password }` |
| `POST /api/auth/logout` · `GET /api/auth/me` | End the session / current user |
| `GET /api/auth/providers` | `{ google: bool }` |
| `GET /api/auth/google` · `GET /api/auth/google/callback` | Google OAuth (when configured) |
| `GET /api/guest` | `{ guest_id, authenticated, email, theme, elo, rank_tier, games_played, wins, losses }`, sets `tonj_guest` cookie |
| `POST /api/profile/theme` | `{ theme: "velvet" \| "midnight" \| "crimson" \| "oasis" }`, saves player theme |
| `POST /api/matchmaking/join` | Join the ranked Elo queue; returns `queued` or immediate `matched` |
| `GET /api/matchmaking/status` | Heartbeat + expanded-window match check (`idle` \| `queued` \| `matched`) |
| `POST /api/matchmaking/leave` | Remove caller from the ranked matchmaking queue |
| `GET /api/leaderboard` | `{ entries, me }`: top ranked players and caller's standing |
| `POST /api/matches` | `{ mode: "pvp" \| "pvai", difficulty?: "easy" \| "medium" \| "hard" \| "insane" }` |
| `POST /api/matches/join` | `{ invite_code }` |
| `GET /api/matches/:id` | Your projected view of a match |
| `GET /healthz` | `{ "status": "ok" }`, or 503 if MongoDB is unreachable |

### WebSocket: `GET /ws/matches/:id`

Requires the session or guest cookie of a player seated in the match. Every message is JSON
of the form `{ "kind": "...", "payload": { ... } }`.

| Direction | `kind` | Payload / meaning |
|---|---|---|
| client → server | `play_move` | The move to play |
| client → server | `chat_message` | `{ text }` (PvP only, max 240 chars, rate-limited) |
| client → server | `reaction` | `{ kind }` (PvP only: `applause`, `fire`, `laugh`, `shock`, `crown`, `coffee`, `good_luck`, `tonj_taunt`) |
| client → server | `resign` | `{}` |
| client → server | `ping` | `{}` |
| server → client | `match_state` | Full projected state, sent on connect |
| server → client | `match_update` | `{ state, version }` after any move, yours, your opponent's or the AI's |
| server → client | `chat_history` | `{ messages }` (PvP only, last 50 messages on connect) |
| server → client | `chat_message` | `{ id, sender_seat, sender_name, text, sent_at_ms }` (PvP only) |
| server → client | `reaction` | `{ id, sender_seat, sender_name, kind, sent_at_ms }` (PvP only) |
| server → client | `pong` | Reply to `ping` |
| server → client | `error` | `{ reason }`: illegal move, not your turn, match finished, … |

---

## Testing & CI

[GitHub Actions](.github/workflows/ci.yml) runs these on every push to `main` and on every
pull request:

```bash
# Rust: format, lint, test
cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test

# Frontend: lint and type-checked production build
cd frontend && npm ci && npm run lint && npm run build

# Python AI service
cd ai-service && python3 -m unittest discover -s tests -v

# Shell script syntax
for s in scripts/*.sh; do bash -n "$s"; done
```

CI also validates both Compose files with `docker compose config`. The AI engine, heuristic,
profile and ISMCTS tests need only the Python standard library. The encoding, model and HTTP
tests run when numpy, torch and fastapi/httpx are installed and are skipped otherwise.

To compare AI strengths head to head:

```bash
cd ai-service && python3 benchmark.py --a hard --b heuristic -n 20 --no-mistakes
```

---

## License

[MIT](LICENSE)
