"""
Tonj AI service: HTTP API for the Rust backend to request AI moves.
"""
from pathlib import Path
from typing import Any, List, Optional

import torch
from fastapi import FastAPI
from pydantic import BaseModel

from encoding import encode_state, legal_mask
from heuristic import select_move_index
from model import TonjPolicy

app = FastAPI(title="Tonj AI Service")

_MODEL: Optional[TonjPolicy] = None
_MODEL_PATH = Path(__file__).parent / "models" / "tonj_policy.pt"


def _load_model() -> Optional[TonjPolicy]:
    global _MODEL
    if _MODEL is not None:
        return _MODEL
    if _MODEL_PATH.exists():
        try:
            model = TonjPolicy()
            state = torch.load(_MODEL_PATH, map_location="cpu", weights_only=True)
            model.load_state_dict(state)
            model.eval()
            _MODEL = model
        except TypeError:
            try:
                model = TonjPolicy()
                model.load_state_dict(torch.load(_MODEL_PATH, map_location="cpu"))
                model.eval()
                _MODEL = model
            except Exception:
                pass
        except Exception:
            pass
    return _MODEL


def _model_predict(state: dict, legal_moves: List[Any], player: int) -> Optional[int]:
    model = _load_model()
    if model is None:
        return None
    try:
        state_vec = encode_state(state)
        mask = legal_mask(legal_moves)
        with torch.no_grad():
            x = torch.tensor(state_vec, dtype=torch.float32).unsqueeze(0)
            logits = model(x)
            mask_t = torch.tensor(mask, dtype=torch.float32)
            logits = logits.masked_fill(mask_t.unsqueeze(0) < 0.5, -1e9)
            idx = logits.argmax(dim=1).item()
        if idx < len(legal_moves):
            return idx
    except Exception:
        pass
    return None


class MoveRequest(BaseModel):
    state: dict
    player: int
    ai_profile: str
    legal_moves: List[Any]


class MoveResponse(BaseModel):
    move_index: int


@app.get("/healthz")
def health():
    return {"ok": True}


@app.post("/move", response_model=MoveResponse)
def move(req: MoveRequest) -> MoveResponse:
    """Pick a move: use trained model if available, else heuristic."""
    idx = _model_predict(req.state, req.legal_moves, req.player)
    if idx is None:
        idx = select_move_index(req.legal_moves, req.state, req.player)
    if idx is None:
        idx = 0
    return MoveResponse(move_index=idx)
