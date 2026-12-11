"""
Tonj AI service: HTTP API the Rust backend calls to pick AI moves.

Profiles and the optional model are loaded once at startup. Every move is chosen by
ISMCTS for the requested difficulty profile, with network priors when a schema-v2
checkpoint is available and plain heuristic rollouts otherwise.
"""

from __future__ import annotations

import logging
import os
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from fastapi import FastAPI, HTTPException, Request
from pydantic import BaseModel, Field

from ismcts import PriorFn, choose_move
from profiles import AiProfile, load_profiles, resolve_profile
from state_json import InvalidStateError

log = logging.getLogger("tonj_ai")
MODEL_PATH_ENV = "TONJ_MODEL_PATH"
DEFAULT_MODEL_PATH = Path(__file__).resolve().parent / "models" / "tonj_policy.pt"


@dataclass(frozen=True)
class ServiceResources:
    """Read-only after startup, so request threads can share it without locking."""

    profiles: dict[str, AiProfile]
    priors: PriorFn | None


def model_path() -> Path:
    configured = os.environ.get(MODEL_PATH_ENV)
    return Path(configured) if configured else DEFAULT_MODEL_PATH


def load_priors(path: Path) -> PriorFn | None:
    if not path.exists():
        log.info("No model at %s; ISMCTS will use heuristic rollouts only", path)
        return None
    try:
        # torch is optional for serving: without it the service runs heuristic-only.
        from model import IncompatibleCheckpointError, ModelPriors, load_checkpoint
    except ImportError as err:
        log.warning("Model %s present but torch is unavailable (%s); not loading it", path, err)
        return None
    try:
        network = load_checkpoint(path, "cpu")
    except IncompatibleCheckpointError as err:
        log.warning("Ignoring incompatible model %s: %s. Retrain with train.py.", path, err)
        return None
    log.info("Loaded schema-v2 model from %s", path)
    return ModelPriors(network)


def load_resources() -> ServiceResources:
    profiles = load_profiles()
    priors = load_priors(model_path())
    log.info("AI profiles ready: %s; model loaded: %s", ", ".join(sorted(profiles)), priors is not None)
    return ServiceResources(profiles=profiles, priors=priors)


@asynccontextmanager
async def lifespan(app: FastAPI) -> AsyncIterator[None]:
    logging.basicConfig(
        level=os.environ.get("LOG_LEVEL", "INFO"), format="%(asctime)s %(levelname)s %(name)s %(message)s"
    )
    app.state.resources = load_resources()
    yield


app = FastAPI(title="Tonj AI Service", lifespan=lifespan)


class MoveRequest(BaseModel):
    state: dict[str, Any]
    player: int = Field(ge=0, le=1)
    ai_profile: str = ""
    legal_moves: list[Any] = Field(min_length=1)


class MoveResponse(BaseModel):
    move_index: int
    source: str


def _resources(request: Request) -> ServiceResources:
    return request.app.state.resources


@app.get("/healthz")
def health(request: Request) -> dict[str, Any]:
    resources = _resources(request)
    return {"ok": True, "model_loaded": resources.priors is not None, "profiles": sorted(resources.profiles)}


@app.post("/move", response_model=MoveResponse)
def move(req: MoveRequest, request: Request) -> MoveResponse:
    """Index into `legal_moves` chosen by ISMCTS for `ai_profile` (unknown names use medium)."""
    resources = _resources(request)
    profile = resolve_profile(resources.profiles, req.ai_profile)
    try:
        choice = choose_move(req.state, req.player, req.legal_moves, profile, resources.priors)
    except InvalidStateError as err:
        raise HTTPException(status_code=422, detail=f"invalid state: {err}") from err
    log.debug(
        "profile=%s player=%d moves=%d -> %d via %s (%d iterations, %.3fs)",
        profile.name,
        req.player,
        len(req.legal_moves),
        choice.move_index,
        choice.source,
        choice.iterations,
        choice.elapsed_s,
    )
    return MoveResponse(move_index=choice.move_index, source=choice.source)
