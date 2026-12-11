# Tonj AI service (Python)

FastAPI service the Rust backend calls to choose the AI's move in Player-vs-AI matches.
The backend sends the state and the list of legal moves; the service answers with an index
into that list, so it can never play an illegal move.

## How it picks a move

1. **Determinized ISMCTS** (Information Set Monte Carlo Tree Search). Tonj hides cards, so
   each iteration samples one plausible deal of the unknown cards (a *determinization*)
   consistent with what the AI can see, then runs a UCT search step on it. Statistics are
   shared across determinizations at the information-set level, so the AI plans against all
   likely hidden hands instead of cheating with the real one.
   Rollouts are played by the heuristic up to the start of the AI's next turn (after the
   opponent has replied) and scored by reserve difference, cards left, foundation progress,
   and ±1 for a finished game.
2. **Heuristic** (`heuristic.py`) guides rollouts and is the fallback. Priority: reserve →
   foundation, any → foundation, reserve → opponent, reserve → house, staged card, house →
   opponent, house → house only when it unlocks one of those, flip, draw, discard.
   A missed foundation play is a Tonj, so whenever one exists it is played without searching.
3. **Neural actor-critic** (optional, `model.py` + `encoding.py`): scores each legal
   (state, move) pair (actor) and the position (critic). A schema-v2 checkpoint at
   `models/tonj_policy.pt` (or `TONJ_MODEL_PATH`) supplies the search's root priors.
   Legacy or mismatched checkpoints are refused at startup with a warning; the service then
   uses search + heuristic only.

The backend sends the full game state, but the search only uses what a seated player can
see (the same projection as `src/domain/viewer.rs`): hidden cards are re-dealt at random in
every iteration.

### Difficulty profiles

`ai_profile` in the request (`easy`, `medium`, `hard`, `insane`) selects a JSON file from
`AI_PROFILES_DIR` (in this repo: `assets/ai_profiles/`):

| Field | Meaning | easy → insane |
|---|---|---|
| `max_iterations` | ISMCTS iterations per move | 200 → 3000 |
| `exploration_c` | UCT exploration constant | 1.0 → 2.0 |
| `rollout_depth` | rollout cap (×4 moves); rollouts normally stop at the next turn | 10 → 36 |
| `mistake_rate` | chance of deliberately playing a weaker legal move (never a missed foundation play) | 0.35 → 0.02 |
| `time_budget_s` | optional; wall-clock limit per move, capped at 0.8 s | 0.15 → 0.8 |

Names that are missing or unknown fall back to `medium`. If the directory is not there, the
built-in copies of the four profiles are used.

Edit the JSON files to tune difficulty; no rebuild needed, the directory is mounted.

## API

- `GET /healthz` → `{ "ok": true, "model_loaded": false, "profiles": ["easy", "hard", "insane", "medium"] }`
- `POST /move`
  ```json
  {
    "state": { "...": "GameState JSON" },
    "player": 1,
    "ai_profile": "medium",
    "legal_moves": [ "...Move JSON..." ]
  }
  ```
  → `{ "move_index": 3, "source": "ismcts" }`

  `source` is one of `forced` (one legal move), `rule` (foundation play or a single sensible
  move), `mistake` (profile blunder), `ismcts`, `ismcts+model`, or `heuristic` (none of the
  backend's moves are legal for the Python engine). `player` outside 0/1, an empty
  `legal_moves` or a malformed state is answered with 422, and the backend falls back to its
  own heuristic.

## Run

### Docker (with the rest of the stack)

From the repo root:

```bash
docker compose up --build
```

The service listens on `127.0.0.1:3003` on the host and `http://ai-service:3003` inside the
compose network. Compose mounts, read-only:

- `ai-service/models/` → `/app/models`
- `assets/ai_profiles/` → `/app/ai_profiles` (with `AI_PROFILES_DIR=/app/ai_profiles`)

The image is built with `ai-service/` as its context, so **`ai-service/.dockerignore`**
applies, not the repo-root `.dockerignore`. It keeps `data/`, `models/`, caches and virtualenvs
out of the image; models are only ever mounted. The container runs as a non-root user
(uid 10001) with CPU-only PyTorch.

### Locally

```bash
cd ai-service
AI_PROFILES_DIR=../assets/ai_profiles \
  uv run --with-requirements requirements.txt uvicorn main:app --reload --port 3003
```

Then set `AI_SERVICE_URL=http://127.0.0.1:3003` in the repo-root `.env` and run the backend.
`requirements.txt` pulls the default (CUDA) PyTorch wheel; for a smaller CPU-only install,
install `torch` from `https://download.pytorch.org/whl/cpu` first, as the Dockerfile does.

### Tests

```bash
python3 -m unittest discover -s ai-service/tests -v   # from the repo root
```

Engine, heuristic, profile and ISMCTS tests need only the standard library; the encoding,
model and HTTP tests run when numpy, torch and fastapi/httpx are installed and are skipped
otherwise.

Compare difficulty levels (or the plain heuristic) head to head:

```bash
python3 benchmark.py --a hard --b heuristic -n 20 --no-mistakes
```

## Training

1. Generate expert games (self-play with the heuristic). Writes compressed `.npz` shards
   of (state features, legal-move features, expert move, outcome), about 10 KB per game:
   ```bash
   python generate_data.py -n 5000 -o data/training --max-moves 2000
   ```
2. Supervised pre-training (behavioural cloning, 90/10 train/validation split by game):
   ```bash
   python train.py --data data/training --epochs 10 --seed 0 -o models/tonj_policy.pt
   ```
3. Self-play PPO on top of it (value baseline, entropy bonus, periodic win rate against the
   heuristic; the best-scoring checkpoint is kept):
   ```bash
   python train_selfplay.py --from-checkpoint models/tonj_policy.pt -o models/tonj_policy.pt
   ```

Checkpoints are versioned (`schema_version: 2` with the encoding version and dimensions)
and are only ever loaded with `torch.load(..., weights_only=True)`. Changing `encoding.py`
means retraining.

`data/` and `models/*.pt` are git-ignored; copy a trained model to the server's
`ai-service/models/` and restart the service (see [DEPLOY.md](../DEPLOY.md)).
Background and ideas: [TRAINING_STRATEGY.md](TRAINING_STRATEGY.md).
