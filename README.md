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
docker compose up --build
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
  rules.rs        (game state machine + rules + tests)
  ai.rs           (bots + ISMCTS)
  auth.rs         (optional auth + guest mode)
  db.rs           (MongoDB layer)
  match_manager.rs
  ws.rs
  routes.rs
  leptos_ui.rs
assets/
  ai_profiles/
```

## Notes
- Server is authoritative; clients send intents only.
- Match state is persisted in MongoDB for reconnection support.
