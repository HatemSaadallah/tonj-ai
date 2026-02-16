"""
Tonj AI service: HTTP API for the Rust backend to request AI moves.
"""
from typing import Any, List

from fastapi import FastAPI
from pydantic import BaseModel

from heuristic import select_move_index

app = FastAPI(title="Tonj AI Service")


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
    """Pick a move from legal_moves using the heuristic (or future NN/MCTS)."""
    idx = select_move_index(req.legal_moves, req.state, req.player)
    if idx is None:
        idx = 0
    return MoveResponse(move_index=idx)
