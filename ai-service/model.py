"""
Actor-critic network for Tonj.

The network scores every legal (state, move) pair independently, so its output does not
depend on the order of the legal-move list, and predicts a state value in [-1, 1].
Checkpoints are versioned dicts loaded with `weights_only=True` only.
"""

from __future__ import annotations

import pickle
from pathlib import Path

import torch
from torch import nn

from encoding import ENCODING_VERSION, MOVE_DIM, STATE_DIM, encode_moves, encode_state
from moves import GameState, Move

SCHEMA_VERSION = 2
DEFAULT_HIDDEN_DIM = 256
# Finite, so dividing by a sampling temperature < 1 cannot overflow to -inf (NaN gradients).
PADDING_LOGIT = -1e9
MetadataValue = int | float | str


class IncompatibleCheckpointError(ValueError):
    pass


class TonjActorCritic(nn.Module):
    def __init__(
        self, state_dim: int = STATE_DIM, move_dim: int = MOVE_DIM, hidden_dim: int = DEFAULT_HIDDEN_DIM
    ):
        super().__init__()
        self.state_dim = state_dim
        self.move_dim = move_dim
        self.hidden_dim = hidden_dim
        self.state_encoder = nn.Sequential(
            nn.Linear(state_dim, hidden_dim), nn.ReLU(), nn.Linear(hidden_dim, hidden_dim), nn.ReLU()
        )
        self.move_encoder = nn.Sequential(
            nn.Linear(move_dim, hidden_dim), nn.ReLU(), nn.Linear(hidden_dim, hidden_dim), nn.ReLU()
        )
        self.scorer = nn.Sequential(
            nn.Linear(3 * hidden_dim, hidden_dim), nn.ReLU(), nn.Linear(hidden_dim, 1)
        )
        self.value_head = nn.Sequential(
            nn.Linear(hidden_dim, hidden_dim // 2), nn.ReLU(), nn.Linear(hidden_dim // 2, 1), nn.Tanh()
        )

    def forward(
        self, states: torch.Tensor, moves: torch.Tensor, mask: torch.Tensor
    ) -> tuple[torch.Tensor, torch.Tensor]:
        """
        states (B, state_dim), moves (B, M, move_dim), mask (B, M) bool of real moves.
        Returns logits (B, M) with padded slots at PADDING_LOGIT, and values (B,).
        """
        state_h = self.state_encoder(states)
        move_h = self.move_encoder(moves)
        state_rep = state_h.unsqueeze(1).expand_as(move_h)
        joint = torch.cat([state_rep, move_h, state_rep * move_h], dim=-1)
        logits = self.scorer(joint).squeeze(-1)
        logits = logits.masked_fill(~mask, PADDING_LOGIT)
        values = self.value_head(state_h).squeeze(-1)
        return logits, values

    def score_moves(
        self, state_vec: torch.Tensor, move_vecs: torch.Tensor
    ) -> tuple[torch.Tensor, torch.Tensor]:
        """One position: state_vec (state_dim,), move_vecs (M, move_dim) -> logits (M,), value ()."""
        mask = torch.ones(1, move_vecs.shape[0], dtype=torch.bool, device=move_vecs.device)
        logits, values = self(state_vec.unsqueeze(0), move_vecs.unsqueeze(0), mask)
        return logits[0], values[0]


def save_checkpoint(model: TonjActorCritic, path: Path, metadata: dict[str, MetadataValue]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "schema_version": SCHEMA_VERSION,
        "encoding_version": ENCODING_VERSION,
        "state_dim": model.state_dim,
        "move_dim": model.move_dim,
        "hidden_dim": model.hidden_dim,
        "state_dict": model.state_dict(),
        "metadata": metadata,
    }
    torch.save(payload, path)


def _require(payload: dict, field: str, expected: int) -> None:
    if payload.get(field) != expected:
        raise IncompatibleCheckpointError(f"{field}={payload.get(field)!r}, this code needs {expected}")


def load_checkpoint(path: Path, device: str = "cpu") -> TonjActorCritic:
    """Load a schema-v2 checkpoint; raises IncompatibleCheckpointError for anything else."""
    try:
        payload = torch.load(path, map_location=device, weights_only=True)
    except (pickle.UnpicklingError, RuntimeError, EOFError) as err:
        raise IncompatibleCheckpointError(f"cannot read {path} as a weights-only checkpoint: {err}") from err
    if not isinstance(payload, dict) or "schema_version" not in payload:
        raise IncompatibleCheckpointError(f"{path} is a legacy checkpoint without schema metadata")
    _require(payload, "schema_version", SCHEMA_VERSION)
    _require(payload, "encoding_version", ENCODING_VERSION)
    _require(payload, "state_dim", STATE_DIM)
    _require(payload, "move_dim", MOVE_DIM)
    hidden_dim = payload.get("hidden_dim", DEFAULT_HIDDEN_DIM)
    model = TonjActorCritic(STATE_DIM, MOVE_DIM, int(hidden_dim))
    try:
        model.load_state_dict(payload["state_dict"])
    except (RuntimeError, KeyError) as err:
        raise IncompatibleCheckpointError(f"{path} weights do not fit the network: {err}") from err
    model.to(device)
    model.eval()
    return model


class ModelPriors:
    """Move priors for ISMCTS: softmax of the network's move scores."""

    def __init__(self, model: TonjActorCritic):
        self.model = model.eval()

    def __call__(self, state: GameState, player: int, moves: list[Move]) -> list[float]:
        device = next(self.model.parameters()).device
        state_vec = torch.from_numpy(encode_state(state, player)).to(device)
        move_vecs = torch.from_numpy(encode_moves(moves, state, player)).to(device)
        with torch.inference_mode():
            logits, _ = self.model.score_moves(state_vec, move_vecs)
            return torch.softmax(logits, dim=0).tolist()
