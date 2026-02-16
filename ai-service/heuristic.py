"""
Heuristic AI for Tonj: prioritizes foundation plays, then houses, etc.
Mirrors the Rust pick_auto_move logic.
"""
from __future__ import annotations

from typing import Optional


def move_priority(move_obj) -> int:
    """Lower = worse, higher = better. We pick the move with highest priority."""
    if isinstance(move_obj, str):
        if move_obj == "DrawFromHand":
            return 0
        if move_obj == "Resign":
            return -1
        return -1
    if not isinstance(move_obj, dict):
        return -1
    if "Play" in move_obj:
        target = move_obj["Play"].get("target", {})
        if isinstance(target, dict):
            if "Foundation" in target:
                return 4
            if "House" in target:
                return 3
            if "OpponentReserve" in target or "OpponentWaste" in target:
                return 2
        return 2  # generic play
    if "DiscardToWaste" in move_obj:
        return 1
    if "DrawFromHand" in move_obj:
        return 0
    if "Resign" in move_obj:
        return -1
    return -1


def select_move_index(legal_moves: list, state: dict, player: int) -> Optional[int]:
    """Pick the best move by heuristic priority. Returns index into legal_moves."""
    if not legal_moves:
        return None

    # Sort by priority descending (best first)
    indexed = [(i, move_priority(m)) for i, m in enumerate(legal_moves)]
    indexed.sort(key=lambda x: -x[1])
    return indexed[0][0]
