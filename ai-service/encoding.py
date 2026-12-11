"""
Feature encoding for the Tonj actor-critic network.

`encode_state(state, player)` is canonical: it always describes the board from
`player`'s seat as (me, opponent), so one network plays both seats. `encode_move`
describes a move semantically (type, source slot, destination slot, card), so the
network scores each legal move on its own and is independent of list order.
"""

from __future__ import annotations

import numpy as np

from game_engine import (
    TOTAL_CARDS,
    card_could_go_to_foundation,
    foundation_card_count,
    has_foundation_play,
    locate_source,
)
from moves import (
    FOUNDATION_COUNT,
    HOUSE_COUNT,
    RANK_VAL,
    SUIT_INDEX,
    Card,
    GameState,
    Move,
    MoveKind,
    SourceKind,
    TargetKind,
    parse_move,
)

ENCODING_VERSION = 2
RANK_COUNT = 13
SUIT_COUNT = 4
# Normalisers for pile sizes (piles can exceed them when loaded; values just go above 1).
MAX_HOUSE_DEPTH = 13.0
MAX_RESERVE = 26.0
MAX_PILE = 52.0

CARD_DIM = 1 + SUIT_COUNT + RANK_COUNT
FOUNDATION_DIM = CARD_DIM + 1
HOUSE_DIM = 2 * CARD_DIM + 1
PLAYER_DIM = 3 * CARD_DIM + 3
GLOBAL_DIM = 3
STATE_DIM = FOUNDATION_COUNT * FOUNDATION_DIM + HOUSE_COUNT * HOUSE_DIM + 2 * PLAYER_DIM + GLOBAL_DIM

MOVE_TYPES = [MoveKind.PLAY, MoveKind.DRAW, MoveKind.FLIP, MoveKind.DISCARD]
# Source slots: 8 houses, reserve, staged hand.
SOURCE_RESERVE = HOUSE_COUNT
SOURCE_STAGED = HOUSE_COUNT + 1
SOURCE_DIM = HOUSE_COUNT + 2
# Destination slots: 8 foundations, 8 houses, opponent reserve, opponent waste, own waste.
DEST_HOUSE0 = FOUNDATION_COUNT
DEST_OPP_RESERVE = FOUNDATION_COUNT + HOUSE_COUNT
DEST_OPP_WASTE = DEST_OPP_RESERVE + 1
DEST_OWN_WASTE = DEST_OPP_WASTE + 1
DEST_DIM = DEST_OWN_WASTE + 1
MOVE_CARD_DIM = SUIT_COUNT + RANK_COUNT
MOVE_EXTRA_DIM = 3
MOVE_DIM = len(MOVE_TYPES) + SOURCE_DIM + DEST_DIM + MOVE_CARD_DIM + MOVE_EXTRA_DIM


def _write_card(out: np.ndarray, offset: int, card: Card | None) -> None:
    """Empty flag, suit one-hot, rank one-hot."""
    if card is None:
        out[offset] = 1.0
        return
    out[offset + 1 + SUIT_INDEX[card["suit"]]] = 1.0
    out[offset + 1 + SUIT_COUNT + RANK_VAL[card["rank"]] - 1] = 1.0


def _write_player(out: np.ndarray, offset: int, player: dict) -> None:
    reserve = player["reserve"]
    waste = player["waste"]
    _write_card(out, offset, reserve[-1] if reserve else None)
    _write_card(out, offset + CARD_DIM, player["staged_hand"])
    _write_card(out, offset + 2 * CARD_DIM, waste[-1] if waste else None)
    scalars = offset + 3 * CARD_DIM
    out[scalars] = len(player["hand"]) / MAX_PILE
    out[scalars + 1] = len(reserve) / MAX_RESERVE
    out[scalars + 2] = len(waste) / MAX_PILE


def encode_state(state: GameState, player: int) -> np.ndarray:
    """STATE_DIM float32 vector of the board as seen from `player`'s seat."""
    out = np.zeros(STATE_DIM, dtype=np.float32)
    offset = 0
    for foundation in state["foundations"]:
        cards = foundation["cards"]
        _write_card(out, offset, cards[-1] if cards else None)
        out[offset + CARD_DIM] = len(cards) / RANK_COUNT
        offset += FOUNDATION_DIM
    for house in state["houses"]:
        _write_card(out, offset, house[-1] if house else None)
        _write_card(out, offset + CARD_DIM, house[-2] if len(house) > 1 else None)
        out[offset + 2 * CARD_DIM] = len(house) / MAX_HOUSE_DEPTH
        offset += HOUSE_DIM
    _write_player(out, offset, state["players"][player])
    offset += PLAYER_DIM
    _write_player(out, offset, state["players"][1 - player])
    offset += PLAYER_DIM
    out[offset] = sum(1 for h in state["houses"] if not h) / HOUSE_COUNT
    out[offset + 1] = foundation_card_count(state) / TOTAL_CARDS
    is_my_turn = state["turn_player"] == player
    out[offset + 2] = 1.0 if is_my_turn and has_foundation_play(state, player) else 0.0
    return out


def _destination_slot(target: TargetKind, value: int) -> int:
    if target is TargetKind.FOUNDATION:
        return value
    if target is TargetKind.HOUSE:
        return DEST_HOUSE0 + value
    if target is TargetKind.OPPONENT_RESERVE:
        return DEST_OPP_RESERVE
    return DEST_OPP_WASTE


def _source_slot(state: GameState, player: int, card: Card) -> int | None:
    source = locate_source(state, player, card)
    if source is None:
        return None
    kind, index = source
    if kind is SourceKind.HOUSE:
        return index
    return SOURCE_RESERVE if kind is SourceKind.RESERVE else SOURCE_STAGED


def encode_move(move: Move, state: GameState, player: int) -> np.ndarray:
    """MOVE_DIM float32 vector: type, source slot, destination slot, card, extras."""
    out = np.zeros(MOVE_DIM, dtype=np.float32)
    parsed = parse_move(move)
    if parsed is None:
        raise ValueError(f"cannot encode malformed move {move!r}")
    out[MOVE_TYPES.index(parsed.kind)] = 1.0
    card = parsed.card
    if card is None:
        return out
    source_base = len(MOVE_TYPES)
    dest_base = source_base + SOURCE_DIM
    card_base = dest_base + DEST_DIM
    extra_base = card_base + MOVE_CARD_DIM
    out[card_base + SUIT_INDEX[card["suit"]]] = 1.0
    out[card_base + SUIT_COUNT + RANK_VAL[card["rank"]] - 1] = 1.0
    if parsed.kind is MoveKind.DISCARD:
        out[source_base + SOURCE_STAGED] = 1.0
        out[dest_base + DEST_OWN_WASTE] = 1.0
        return out
    source = _source_slot(state, player, card)
    if source is not None:
        out[source_base + source] = 1.0
        if source < HOUSE_COUNT:
            out[extra_base + 1] = (len(state["houses"][source]) - 1) / MAX_HOUSE_DEPTH
    assert parsed.target is not None
    out[dest_base + _destination_slot(parsed.target, parsed.target_value)] = 1.0
    if parsed.target is TargetKind.HOUSE and not state["houses"][parsed.target_value]:
        out[extra_base] = 1.0
    if parsed.target is not TargetKind.FOUNDATION and card_could_go_to_foundation(state, card):
        out[extra_base + 2] = 1.0
    return out


def encode_moves(moves: list[Move], state: GameState, player: int) -> np.ndarray:
    """(len(moves), MOVE_DIM) float32 matrix."""
    if not moves:
        return np.zeros((0, MOVE_DIM), dtype=np.float32)
    return np.stack([encode_move(m, state, player) for m in moves])
