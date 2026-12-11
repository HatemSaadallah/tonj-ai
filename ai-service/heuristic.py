"""
Rule-based Tonj player.

Moves are ranked by a fixed priority that mirrors winning Tonj strategy: empty your
own reserve, never miss a foundation play (that is a Tonj), load the opponent, and
only move cards between houses when it immediately unlocks one of those plays.
"""

from __future__ import annotations

from enum import IntEnum

from game_engine import (
    IN_PROGRESS,
    CardSource,
    apply_move,
    clone_state,
    legal_moves,
    locate_source,
    loop_fingerprint,
)
from moves import GameState, Move, MoveKind, ParsedMove, SourceKind, TargetKind, parse_move


class Priority(IntEnum):
    """Lower is better."""

    RESERVE_TO_FOUNDATION = 1
    ANY_TO_FOUNDATION = 2
    RESERVE_TO_OPPONENT = 3
    RESERVE_TO_HOUSE = 4
    STAGED_TO_OTHER = 5
    HOUSE_TO_OPPONENT = 6
    USEFUL_HOUSE_TO_HOUSE = 7
    FLIP_WASTE = 8
    DRAW_FROM_HAND = 9
    DISCARD = 10
    # Pure house shuffles: only chosen when nothing else is legal.
    HOUSE_SHUFFLE = 11
    UNKNOWN = 12


# Moves ranked at or above this are progress by themselves (no lookahead needed).
LAST_DIRECT_PRIORITY = Priority.HOUSE_TO_OPPONENT


def _target_rank(state: GameState, move: ParsedMove) -> int:
    """Tie-break inside a priority: opponent reserve, opponent waste, built house, empty house."""
    if move.target is TargetKind.OPPONENT_RESERVE:
        return 0
    if move.target is TargetKind.OPPONENT_WASTE:
        return 1
    if move.target is TargetKind.HOUSE and state["houses"][move.target_value]:
        return 2
    return 3


def _play_priority(move: ParsedMove, source: CardSource) -> Priority:
    kind = source[0]
    target = move.target
    to_opponent = target in (TargetKind.OPPONENT_RESERVE, TargetKind.OPPONENT_WASTE)
    if target is TargetKind.FOUNDATION:
        if kind is SourceKind.RESERVE:
            return Priority.RESERVE_TO_FOUNDATION
        return Priority.ANY_TO_FOUNDATION
    if kind is SourceKind.RESERVE:
        return Priority.RESERVE_TO_OPPONENT if to_opponent else Priority.RESERVE_TO_HOUSE
    if kind is SourceKind.STAGED:
        return Priority.STAGED_TO_OTHER
    if to_opponent:
        return Priority.HOUSE_TO_OPPONENT
    return Priority.HOUSE_SHUFFLE


def base_priority(state: GameState, player: int, move: Move) -> tuple[Priority, int]:
    """Priority without lookahead: house-to-house moves are all `HOUSE_SHUFFLE` here."""
    parsed = parse_move(move)
    if parsed is None:
        return Priority.UNKNOWN, 0
    match parsed.kind:
        case MoveKind.FLIP:
            return Priority.FLIP_WASTE, 0
        case MoveKind.DRAW:
            return Priority.DRAW_FROM_HAND, 0
        case MoveKind.DISCARD:
            return Priority.DISCARD, 0
    assert parsed.card is not None
    source = locate_source(state, player, parsed.card)
    if source is None:
        return Priority.UNKNOWN, 0
    return _play_priority(parsed, source), _target_rank(state, parsed)


def is_house_to_house(state: GameState, player: int, move: Move) -> bool:
    return base_priority(state, player, move)[0] is Priority.HOUSE_SHUFFLE


def house_move_is_useful(
    state: GameState, player: int, move: Move, recent_fingerprints: set[str] | None = None
) -> bool:
    """
    A house-to-house move is useful when, right after it, the same player has a move
    that is progress on its own (foundation, reserve or staged play, opponent load)
    that did not exist before, and the board does not repeat a recent fingerprint.
    """
    after = clone_state(state)
    if not apply_move(after, player, move):
        return False
    if after["status"] != IN_PROGRESS or after["turn_player"] != player:
        return False
    if recent_fingerprints and loop_fingerprint(after) in recent_fingerprints:
        return False
    return any(
        base_priority(after, player, follow_up)[0] <= LAST_DIRECT_PRIORITY
        for follow_up in legal_moves(after, player)
    )


def rank_moves(
    legal: list[Move],
    state: GameState,
    player: int,
    recent_fingerprints: set[str] | None = None,
    lookahead: bool = True,
) -> list[tuple[Priority, int, int]]:
    """(priority, tie-break, index) for every legal move, best first."""
    ranked = [(*base_priority(state, player, move), i) for i, move in enumerate(legal)]
    best_direct = min((p for p, _, _ in ranked), default=Priority.UNKNOWN)
    # House moves only matter when no direct-progress move exists; skip the lookahead otherwise.
    if lookahead and best_direct > LAST_DIRECT_PRIORITY:
        ranked = [
            (Priority.USEFUL_HOUSE_TO_HOUSE, tie, i)
            if priority is Priority.HOUSE_SHUFFLE
            and house_move_is_useful(state, player, legal[i], recent_fingerprints)
            else (priority, tie, i)
            for priority, tie, i in ranked
        ]
    ranked.sort()
    return ranked


def _least_repeating_shuffle(
    ranked: list[tuple[Priority, int, int]],
    legal: list[Move],
    state: GameState,
    player: int,
    recent_fingerprints: set[str],
) -> int:
    for _, _, i in ranked:
        after = clone_state(state)
        if apply_move(after, player, legal[i]) and loop_fingerprint(after) not in recent_fingerprints:
            return i
    return ranked[0][2]


def select_move_index(
    legal_moves: list[Move],
    state: GameState,
    player: int,
    recent_fingerprints: set[str] | None = None,
    lookahead: bool = True,
) -> int | None:
    """Index into `legal_moves` of the best move, or None when there are no moves."""
    if not legal_moves:
        return None
    ranked = rank_moves(legal_moves, state, player, recent_fingerprints, lookahead)
    best_priority = ranked[0][0]
    if best_priority is Priority.HOUSE_SHUFFLE and recent_fingerprints:
        return _least_repeating_shuffle(ranked, legal_moves, state, player, recent_fingerprints)
    return ranked[0][2]
