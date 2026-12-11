# Tonj (2-player online card game)

Two-player Tonj, played in the browser against a friend or an AI.
A Rust (Axum) backend runs the matches, a Python service picks AI moves, and MongoDB stores
users and matches.

## Architecture

```
browser (React + Vite SPA)
   │  HTTP /api/*  +  WebSocket /ws/matches/:id      (cookies: session or guest)
   ▼
Rust backend (Axum, Tokio)  ──HTTP POST /move──▶  Python AI service (FastAPI)
   │                                               ISMCTS + heuristic + optional NN
   ▼
MongoDB (users, sessions, matches)
```

| Path | What it holds |
|---|---|
| `src/domain/` | Game rules: state, legal moves, applying moves, win detection. No I/O. |
| `src/app/` | HTTP routes, auth, WebSocket handler, `MatchManager` (live matches, AI turns, per-viewer state projection). |
| `src/infra/` | MongoDB repository and document models. |
| `ai-service/` | Python AI: Determinized ISMCTS with a heuristic rollout policy, plus an optional neural actor-critic (state-action model). See [ai-service/README.md](ai-service/README.md). |
| `assets/ai_profiles/*.json` | Difficulty profiles (`easy`, `medium`, `hard`, `insane`): search iterations, exploration constant, rollout depth, mistake rate. |
| `frontend/` | React + TypeScript SPA. See [frontend/README.md](frontend/README.md). |

In production the backend also serves the built SPA from `frontend/dist` and falls back to
`index.html` for client-side routes.

### Auth

One cookie-based scheme covers both kinds of player:

- **Registered users**: email/password (Argon2id) or Google OAuth. Login creates a server-side
  session referenced by the HTTP-only `tonj_session` cookie.
- **Guests**: no account needed. `GET /api/guest` (or the first match request) sets a signed
  `tonj_guest` cookie holding a guest id. The signature uses `COOKIE_SECRET`, so a guest id
  cannot be forged.

Every route and the WebSocket resolve the caller to one player id from whichever cookie is
present, registered session first.

### Hidden information

Tonj has hidden cards. The server keeps the full game state and sends each player a
**projection** of it: their own cards in full, the opponent's hidden piles as counts only.
The AI service receives the state the server chooses to send it and determinizes the unknown
cards itself.

## API

### Auth
- `POST /api/auth/register` `{ email, password }`
- `POST /api/auth/login` `{ email, password }`
- `POST /api/auth/logout`
- `GET /api/auth/me`
- `GET /api/auth/providers` → `{ google: bool }`
- `GET /api/auth/google`, `GET /api/auth/google/callback` (when Google OAuth is configured)

### Guest
- `GET /api/guest` → `{ guest_id }` and sets the `tonj_guest` cookie

### Matches
- `POST /api/matches` `{ mode: "pvp" | "pvai", difficulty?: "easy" | "medium" | "hard" | "insane" }`
- `POST /api/matches/join` `{ invite_code }`
- `GET /api/matches/:id`
- `GET /play?mode=…&difficulty=…`, `GET /join?invite_code=…` (browser shortcuts that redirect into a match)

### Health
- `GET /healthz` → `{ "status": "ok" }`

### WebSocket: `GET /ws/matches/:id`

Requires the session or guest cookie of a player in the match. Messages are JSON
`{ "kind": "...", "payload": { ... } }`.

Client → server:

| kind | payload |
|---|---|
| `play_move` | the move to play |
| `resign` | `{}` |
| `ping` | `{}` |

Server → client:

| kind | meaning |
|---|---|
| `match_state` | full projected state, sent on connect |
| `match_update` | projected state after any move (yours, the opponent's or the AI's) |
| `pong` | reply to `ping` |
| `error` | the request was rejected (illegal move, not your turn, ...) |

## Development

### Native (two or three terminals)

```bash
cp .env.example .env        # defaults work for local dev; the backend loads it via dotenvy
docker compose up -d mongodb  # or any MongoDB on 127.0.0.1:27017

cargo run                   # backend on :3000
cd frontend && npm install && npm run dev   # Vite on :5173, proxies /api and /ws to :3000
```

Open http://localhost:5173. The default `.env` has `MONGO_URI=mongodb://127.0.0.1:27017`.

For AI matches with the Python service, run it too and set `AI_SERVICE_URL` in `.env`:

```bash
cd ai-service && uv run --with-requirements requirements.txt uvicorn main:app --port 3003
# .env: AI_SERVICE_URL=http://127.0.0.1:3003
```

### Docker

```bash
docker compose up --build
```

- http://localhost:3001: React (Vite dev server with HMR)
- http://localhost:3002: backend (direct, with `cargo watch` reloads)
- MongoDB and the AI service are published on `127.0.0.1` only (27017, 3003)

Compose reads `.env` if it exists but always points the backend at the `mongodb` and
`ai-service` containers. After changing `frontend/package.json`, rebuild and drop the cached
`node_modules` volume: `docker compose down && docker volume rm tonj-ai_tonj-node-modules && docker compose up --build`.

### Checks (same as CI)

```bash
cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && npm ci && npm run lint && npm run build
cd ai-service && python3 -m unittest discover -s tests -v
for s in scripts/*.sh; do bash -n "$s"; done
```

## Environment

See [.env.example](.env.example) for every variable with comments:
`BIND_ADDR`, `MONGO_URI`, `MONGO_DB`, `COOKIE_SECRET`, `COOKIE_SECURE`, `CORS_ORIGINS`,
`BASE_URL`, `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `AI_SERVICE_URL`, `AI_PROFILES_DIR`,
`RUST_LOG`.

## Deployment

See [DEPLOY.md](DEPLOY.md): Docker Compose behind Caddy (HTTPS), with AWS EC2 helper scripts
in `scripts/`.
