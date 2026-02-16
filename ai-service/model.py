"""
Policy network for Tonj. Input: state encoding. Output: logits over legal moves.
"""
from __future__ import annotations

import torch
import torch.nn as nn

# State dim from encoding: 8 foundations * 19 + 8 houses * 19 + 6 cards * 19 + 6 scalars + 1 = 425
STATE_DIM = 425
DEFAULT_ACTION_DIM = 256


class TonjPolicy(nn.Module):
    def __init__(self, state_dim: int = STATE_DIM, hidden_dim: int = 256, action_dim: int = DEFAULT_ACTION_DIM):
        super().__init__()
        self.net = nn.Sequential(
            nn.Linear(state_dim, hidden_dim),
            nn.ReLU(),
            nn.Linear(hidden_dim, hidden_dim),
            nn.ReLU(),
            nn.Linear(hidden_dim, action_dim),
        )
        self.action_dim = action_dim

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.net(x)


def load_model(path: str, device: str = "cpu") -> TonjPolicy:
    """Load model from path."""
    model = TonjPolicy(state_dim=STATE_DIM)
    try:
        state = torch.load(path, map_location=device, weights_only=True)
    except TypeError:
        state = torch.load(path, map_location=device)
    model.load_state_dict(state)
    model.eval()
    return model
