# Tonj AI Service (Python)

HTTP API for the Rust backend to request AI moves. Replaces in-process Rust AI with a Python service.

## Run locally

```bash
pip3 install -r requirements.txt
python3 -m uvicorn main:app --reload --port 3003
```

(If scripts like `uvicorn` aren't on PATH, use `python3 -m uvicorn` instead.)

Then set `AI_SERVICE_URL=http://localhost:3003` when running the backend.

## Docker

The `ai-service` is included in `docker-compose`. The backend-dev container gets `AI_SERVICE_URL=http://ai-service:3003` automatically.

```bash
docker compose up backend-dev frontend-dev ai-service mongodb
```

## API

- `GET /healthz` – health check
- `POST /move` – request body:
  ```json
  {
    "state": { /* GameState JSON */ },
    "player": 0,
    "ai_profile": "easy",
    "legal_moves": [ /* array of Move JSON */ ]
  }
  ```
  Response: `{ "move_index": 3 }` (index into `legal_moves`)

## Extending

- **Heuristic** (current): `heuristic.py` – prioritizes foundation plays, then houses, etc.
- **MCTS/ISMCTS**: Add a Python implementation that simulates games; use the same `/move` interface.
- **Neural net**: Load `tonj_policy.safetensors` with `safetensors` + PyTorch/JAX; encode state, run inference, return action index. Share `ai/encoding.rs` logic or port to Python.
