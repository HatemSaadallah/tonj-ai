"""
State and action encoding for the Tonj policy network.
Fixed-size vector representation for training and inference.
"""
from __future__ import annotations

import numpy as np
from typing import Any

# Dimensions
RANK_COUNT = 13
SUIT_COUNT = 4
FOUNDATION_COUNT = 8
HOUSE_COUNT = 8
MAX_HOUSE_DEPTH = 20  # Max cards we encode per house (top cards)
MAX_HAND = 35
MAX_RESERVE = 13
MAX_WASTE = 35

# One-hot sizes
CARD_ENCODING = 4 + 13 + 2  # suit(4) + rank(13) + deck_id(2, one-hot for 0/1)
HOUSE_SLOT = CARD_ENCODING  # one house pile top card
FOUNDATION_SLOT = 4 + 13 + 1  # suit(4) + rank(13) + empty(1)
# Simpler: per foundation just top rank (0-13, 0=empty) + suit (0-4, 0=empty) = 14+5 = 19 per foundation? 
# Keep it manageable: 8 foundations * (1 + 13) = 112 (empty flag + rank)
# 8 houses: we only need top card each = 8 * 19 = 152
# Player 0: reserve_top, staged, waste_top, hand_size, reserve_size, waste_size
# Player 1: same
# turn_player: 1
# Total rough: 112 + 152 + 6*20 + 1 = ~400

def encode_card(card: dict | None) -> np.ndarray:
    """Encode a single card to a fixed vector. 19 dims."""
    vec = np.zeros(19, dtype=np.float32)
    if card is None:
        vec[0] = 1.0  # empty flag
        return vec
    # suit one-hot (4)
    suit = card.get("suit", "")
    suit_idx = {"Clubs": 0, "Diamonds": 1, "Hearts": 2, "Spades": 3}.get(suit, 0)
    vec[1 + suit_idx] = 1.0
    # rank 1-13 (13 dims)
    rank = card.get("rank", "Ace")
    rv = {"Ace": 1, "Two": 2, "Three": 3, "Four": 4, "Five": 5, "Six": 6,
          "Seven": 7, "Eight": 8, "Nine": 9, "Ten": 10, "Jack": 11, "Queen": 12, "King": 13}.get(rank, 1)
    vec[5 + rv - 1] = 1.0
    # deck_id (1)
    vec[18] = float(card.get("deck_id", 0))
    return vec


def encode_state(state: dict) -> np.ndarray:
    """
    Encode game state to a fixed-size vector.
    ~450 dimensions for a compact representation.
    """
    parts = []

    # 8 foundations: top card each (19 dims) or empty
    for f in state.get("foundations", [{}] * 8)[:8]:
        cards = f.get("cards", [])
        top = cards[-1] if cards else None
        parts.append(encode_card(top))

    # 8 houses: top card each
    for h in state.get("houses", [[]] * 8)[:8]:
        top = h[-1] if h else None
        parts.append(encode_card(top))

    # Player 0: reserve top, staged, waste top, hand_len (norm), reserve_len (norm), waste_len (norm)
    p0 = state.get("players", [{}])[0] if state.get("players") else {}
    r0 = p0.get("reserve", [])
    w0 = p0.get("waste", [])
    parts.append(encode_card(r0[-1] if r0 else None))
    parts.append(encode_card(p0.get("staged_hand")))
    parts.append(encode_card(w0[-1] if w0 else None))
    parts.append(np.array([len(p0.get("hand", [])) / MAX_HAND], dtype=np.float32))
    parts.append(np.array([len(r0) / MAX_RESERVE], dtype=np.float32))
    parts.append(np.array([len(w0) / MAX_WASTE], dtype=np.float32))

    # Player 1: same
    p1 = state.get("players", [{}])[1] if len(state.get("players", [])) > 1 else {}
    r1 = p1.get("reserve", [])
    w1 = p1.get("waste", [])
    parts.append(encode_card(r1[-1] if r1 else None))
    parts.append(encode_card(p1.get("staged_hand")))
    parts.append(encode_card(w1[-1] if w1 else None))
    parts.append(np.array([len(p1.get("hand", [])) / MAX_HAND], dtype=np.float32))
    parts.append(np.array([len(r1) / MAX_RESERVE], dtype=np.float32))
    parts.append(np.array([len(w1) / MAX_WASTE], dtype=np.float32))

    # Turn player
    parts.append(np.array([float(state.get("turn_player", 0))], dtype=np.float32))

    return np.concatenate(parts).astype(np.float32)


def move_to_index(move: Any, legal_moves: list) -> int:
    """Find index of move in legal_moves. Returns 0 if not found."""
    for i, m in enumerate(legal_moves):
        if moves_eq(m, move):
            return i
    return 0


def moves_eq(a: Any, b: Any) -> bool:
    """Check if two moves are equal."""
    if a == b:
        return True
    if isinstance(a, str) or isinstance(b, str):
        return a == b
    if isinstance(a, dict) and isinstance(b, dict):
        if "Play" in a and "Play" in b:
            return _play_eq(a["Play"], b["Play"])
        if "DiscardToWaste" in a and "DiscardToWaste" in b:
            return _card_eq(a["DiscardToWaste"]["card"], b["DiscardToWaste"]["card"])
        if "FlipWasteIntoHand" in a and "FlipWasteIntoHand" in b:
            return True
        if "DrawFromHand" in a and "DrawFromHand" in b:
            return True
    return False


def _play_eq(pa: dict, pb: dict) -> bool:
    if not _card_eq(pa.get("card"), pb.get("card")):
        return False
    ta, tb = pa.get("target"), pb.get("target")
    if ta is None or tb is None:
        return ta == tb
    for key in ["Foundation", "House", "OpponentReserve", "OpponentWaste"]:
        if key in ta and key in tb:
            return ta[key] == tb[key]
    return False


def _card_eq(a: dict | None, b: dict | None) -> bool:
    if a is None or b is None:
        return a == b
    return (a.get("suit") == b.get("suit") and
            a.get("rank") == b.get("rank") and
            a.get("deck_id") == b.get("deck_id"))


def legal_mask(legal_moves: list, max_actions: int = 256) -> np.ndarray:
    """Create a mask of 1s for legal move indices, 0s elsewhere. Padding to max_actions."""
    mask = np.zeros(max_actions, dtype=np.float32)
    for i in range(min(len(legal_moves), max_actions)):
        mask[i] = 1.0
    return mask


def encode_action(legal_moves: list, chosen_index: int, max_actions: int = 256) -> tuple[np.ndarray, np.ndarray]:
    """
    Encode action as one-hot over legal moves (masked).
    Returns (action_onehot, legal_mask).
    """
    mask = legal_mask(legal_moves, max_actions)
    onehot = np.zeros(max_actions, dtype=np.float32)
    if 0 <= chosen_index < len(legal_moves) and chosen_index < max_actions:
        onehot[chosen_index] = 1.0
    return onehot, mask
