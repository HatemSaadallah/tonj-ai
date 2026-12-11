# Tonj frontend

React 19 + TypeScript SPA built with Vite. It talks to the Rust backend over `/api/*` (JSON)
and `/ws/matches/:id` (WebSocket). In production the backend serves the built `dist/`.

## Scripts

```bash
npm ci            # install exact versions from package-lock.json
npm run dev       # dev server on :5173 with HMR
npm run lint      # ESLint
npm run build     # type-check (tsc -b) and build to dist/
npm run preview   # serve dist/ locally
```

## Dev server and backend

`vite.config.ts` proxies `/api`, `/ws` and `/healthz` to the backend so cookies stay
same-origin:

| Variable | Default | Used by |
|---|---|---|
| `VITE_API_TARGET` | `http://localhost:3000` | proxy target for `/api`, `/healthz` |
| `VITE_WS_TARGET` | `ws://localhost:3000` | proxy target for `/ws` |

Run the backend with `cargo run` from the repo root, then `npm run dev` here and open
http://localhost:5173. With Docker (`docker compose up` at the root) the dev server is on
http://localhost:3001 and proxies to the `backend-dev` container.

## Layout

| Path | What it holds |
|---|---|
| `src/pages/` | `Login`, `Dashboard` (create or join a match), `Match` (the game screen) |
| `src/components/game-board/` | Board, player areas, centre piles, drag-and-drop, card animations, turn timer |
| `src/useMatchSocket.ts` | WebSocket client: sends `play_move` / `resign` / `ping`, applies `match_state` / `match_update` |
| `src/api.ts` | REST calls (auth, guest, matches) |
| `src/game-types.ts`, `src/moves.ts`, `src/legal-moves.ts` | Game state and move types, client-side legal-move hints |
| `src/state-diff.ts`, `src/sounds.ts` | Animating state changes, sound effects |

The server is authoritative: client-side legal-move checks only drive the UI, and every move
is validated by the backend.
