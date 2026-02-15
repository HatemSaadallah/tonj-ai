# Tonj (2-Player Online Card Game)

Production-ready starter for a Jawaker-style 2-player Tonj game using Rust + Leptos + Axum + MongoDB.

## Tech Stack
- **Frontend**: Leptos (SSR)
- **Backend**: Axum (Tokio runtime) + WebSocket
- **Database**: MongoDB
- **Auth**: Email/password + Argon2id + HTTP-only cookie sessions
- **Containerization**: Docker + docker-compose

## Quick Start
```bash
cargo leptos build
docker compose up --build
```

Or for dev with hot reload:
```bash
cargo leptos watch
```

```bash
cargo test
```

## Environment
Copy `.env.example` into `.env` and adjust:
- `BIND_ADDR`
- `MONGO_URI`
- `MONGO_DB`
- `COOKIE_SECRET`
- `COOKIE_SECURE`

## Anonymous Mode
Authentication is optional. By default the app runs in **anonymous mode** using a `tonj_guest` cookie.
The UI calls `GET /api/guest` on load to mint a guest id and reuses it for WebSocket and match routes.

## API Overview
### Auth (optional)
- `POST /api/auth/register` `{ email, password }`
- `POST /api/auth/login` `{ email, password }`
- `POST /api/auth/logout`
- `GET /api/auth/me`

### Guest
- `GET /api/guest` -> `{ guest_id }` + sets `tonj_guest` cookie

### Matches
- `POST /api/matches` `{ mode: "pvp" | "pvai", difficulty?: "easy" | "medium" | "hard" | "insane" }`
- `POST /api/matches/join` `{ invite_code }`
- `GET /api/matches/:id`

### WebSocket
`GET /ws/matches/:id` (requires session cookie)

Client -> server messages:
- `join_match`
- `play_move`
- `request_tonj_interrupt`
- `resign`
- `ping`

Server -> client messages:
- `match_state`
- `legal_moves` (optional)
- `match_event`
- `error`

## AI Profiles
Profiles live in `assets/ai_profiles/{easy,medium,hard,insane}.json` and are loaded at match creation.

## Game Rules
Rules are implemented in `crates/core_rules` with configurable knobs:
- Two standard decks (52 each)
- 4 house piles per player (descending, alternating colors)
- Foundations start with Aces and build ascending A→K
- Fire zone for discards
- TONJ interrupt mechanic (opponent can play during your turn)

## Project Structure
```
src/
  domain/
    rules.rs        (game state machine + rules + tests)
  ai/
    bots.rs         (heuristic + ISMCTS bots)
  app/
    state.rs        (config, app state, API DTOs)
    auth.rs         (optional auth + guest mode)
    routes.rs       (REST endpoints)
    match_manager.rs (match actor + persistence)
    ws.rs           (WebSocket handlers)
  infra/
    db.rs           (MongoDB access)
    models.rs       (DB models)
  ui/
    leptos_ui.rs    (Leptos pages + WS client)
```

### Layering Guidelines
- `domain/`: pure game logic; no IO, no DB, no web dependencies.
- `ai/`: AI strategies that operate only on domain state.
- `app/`: HTTP/WS handlers, orchestration, and app state.
- `infra/`: database access and persistence models.
- `ui/`: Leptos views and browser-only WebSocket client.

Keep dependencies one-way (UI -> app/domain, app -> domain/infra, infra -> none).
Avoid importing `app` or `infra` from `domain` or `ai`.

```
assets/
  ai_profiles/
```

## Notes
- Server is authoritative; clients send intents only.
- Match state is persisted in MongoDB for reconnection support.
