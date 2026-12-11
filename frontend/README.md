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

Imports use the `@/` alias for `src/` (set in `vite.config.ts` and `tsconfig.app.json`);
only files in the same folder import each other with `./`.

| Path | What it holds |
|---|---|
| `src/main.tsx`, `src/App.tsx` | Entry point (imports the stylesheets in cascade order) and routes |
| `src/engine/` | Pure game logic: state and move types (`types.ts`), move builders, client-side legal-move hints, state diffing for animations |
| `src/services/` | Browser and network I/O: REST client (`api.ts`), table theme, sound effects |
| `src/shared/` | Pieces used by more than one feature: `components/` (card face, brand, avatar, rules, theme picker), `hooks/`, `utils/` |
| `src/features/auth/` | `LoginPage` |
| `src/features/lobby/` | `DashboardPage` (create or join a match, ranked queue, leaderboard) |
| `src/features/match/` | `MatchPage`, the WebSocket client `hooks/useMatchSocket.ts` (sends `play_move` / `resign` / `ping`, applies `match_state` / `match_update`), match chrome in `components/` |
| `src/features/match/board/` | Board, player areas, centre piles, flying-card overlay; `hooks/` holds drag-and-drop, card animations and the turn timer |
| `src/styles/` | `index.css` (design tokens and primitives), `pages.css`, `parlour-social.css` |

Naming: PascalCase for components, camelCase for hooks and other modules, kebab-case for CSS.
A feature may import from `engine`, `services` and `shared`, but not from another feature.

The server is authoritative: client-side legal-move checks only drive the UI, and every move
is validated by the backend.
