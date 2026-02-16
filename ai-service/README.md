# Tonj AI Service (Python)

HTTP API for the Rust backend to request AI moves. Replaces in-process Rust AI with a Python service.

## Run with Docker (recommended)

From the project root:

```bash
# 1. Train a model (optional; heuristic used if no model)
cd ai-service && python generate_data.py -n 500 -o data/training.ndjson
python train.py -o models/tonj_policy.pt
cd ..

# 2. Start all services
docker compose up backend-dev frontend-dev ai-service mongodb
```

- **Frontend**: http://localhost:3001  
- **Backend API**: http://localhost:3002  
- **AI service**: http://localhost:3003 (internal)

Create a **Player vs AI** match and play. The trained model in `ai-service/models/tonj_policy.pt` is mounted into the container; if missing, the heuristic is used.

## Run locally

```bash
pip3 install -r requirements.txt
python3 -m uvicorn main:app --reload --port 3003
```

Then set `AI_SERVICE_URL=http://localhost:3003` when running the backend.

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

## Training the model

1. **Generate data** (runs self-play with heuristic expert):
   ```bash
   pip install -r requirements.txt
   python generate_data.py -n 5000 -o data/training.ndjson
   ```

2. **Train**:
   ```bash
   python train.py --data data/training.ndjson --epochs 10 -o models/tonj_policy.pt
   ```

3. **Use**: The AI service automatically loads `models/tonj_policy.pt` if present; otherwise falls back to heuristic.

## Extending

- **Heuristic** (fallback): `heuristic.py` – prioritizes foundation plays, then houses, etc.
- **Neural net** (trained): `model.py` + `encoding.py` – behavioral cloning from expert games.
- **MCTS/ISMCTS**: Add a Python implementation that simulates games; use the same `/move` interface.
