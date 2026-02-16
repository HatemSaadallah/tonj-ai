# Tonj (2-Player Online Card Game)

Jawaker-style 2-player Tonj game using Rust + React + Axum + MongoDB.

## Tech Stack
- **Frontend**: React + TypeScript + Vite
- **Backend**: Axum (Tokio runtime) + WebSocket
- **Database**: MongoDB
- **Auth**: Email/password + Argon2id + HTTP-only cookie sessions
- **Containerization**: Docker + docker-compose

## Quick Start

### Development (two terminals)
```bash
# Terminal 1: backend
cargo run

# Terminal 2: frontend (Vite dev server with HMR)
cd frontend && npm install && npm run dev
```
Then open http://localhost:5173 (Vite proxies /api and /ws to the backend).

### Docker
```bash
docker compose up --build backend-dev frontend-dev ai-service mongodb
```
- **http://localhost:3001** – React (Vite dev server with HMR)
- **http://localhost:3002** – Backend API (direct)
- **ai-service** – Python AI (uses trained model from `ai-service/models/` if present)

### Production
```bash
cd frontend && npm run build
cargo build --release
# or
docker compose up --build app mongodb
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

## Project Structure
```
frontend/           React + Vite SPA
src/
  domain/           game logic
  ai/               heuristic + ISMCTS bots
  app/              auth, routes, match_manager, ws
  infra/            MongoDB
```
