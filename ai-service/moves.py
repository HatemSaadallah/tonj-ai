"""
Move representation shared by the engine, heuristic, encoding and search.

Moves use Rust's Serde JSON format: unit variants are plain strings
(`"DrawFromHand"`, `"FlipWasteIntoHand"`), the others are single-key objects
(`{"Play": {"card": ..., "target": ...}}`, `{"DiscardToWaste": {"card": ...}}`).
The legacy dict form of unit variants (`{"DrawFromHand": null}`) is still accepted.
"""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
from typing import Any

# A card is `{"suit": str, "rank": str, "deck_id": int}`; state and moves are the
# Rust JSON wire format, so they stay plain JSON values.
Card = dict[str, Any]
Move = str | dict[str, Any]
GameState = dict[str, Any]
CardKey = tuple[str, str, int]
MoveKey = tuple[str, ...] | tuple[str, CardKey] | tuple[str, CardKey, str, int]

RANK_VAL: dict[str, int] = {
    "Ace": 1,
    "Two": 2,
    "Three": 3,
    "Four": 4,
    "Five": 5,
    "Six": 6,
    "Seven": 7,
    "Eight": 8,
    "Nine": 9,
    "Ten": 10,
    "Jack": 11,
    "Queen": 12,
    "King": 13,
}
RANK_NAMES: list[str] = list(RANK_VAL)
SUITS: list[str] = ["Clubs", "Diamonds", "Hearts", "Spades"]
SUIT_INDEX: dict[str, int] = {suit: i for i, suit in enumerate(SUITS)}
BLACK_SUITS = frozenset({"Clubs", "Spades"})
HOUSE_COUNT = 8
FOUNDATION_COUNT = 8

DRAW_FROM_HAND = "DrawFromHand"
FLIP_WASTE_INTO_HAND = "FlipWasteIntoHand"
PLAY = "Play"
DISCARD_TO_WASTE = "DiscardToWaste"


class MoveKind(Enum):
    PLAY = PLAY
    DRAW = DRAW_FROM_HAND
    FLIP = FLIP_WASTE_INTO_HAND
    DISCARD = DISCARD_TO_WASTE


class TargetKind(Enum):
    FOUNDATION = "Foundation"
    HOUSE = "House"
    OPPONENT_RESERVE = "OpponentReserve"
    OPPONENT_WASTE = "OpponentWaste"


TARGET_FIELD: dict[TargetKind, str] = {
    TargetKind.FOUNDATION: "index",
    TargetKind.HOUSE: "index",
    TargetKind.OPPONENT_RESERVE: "player",
    TargetKind.OPPONENT_WASTE: "player",
}


class SourceKind(Enum):
    HOUSE = "House"
    RESERVE = "Reserve"
    STAGED = "Staged"


@dataclass(frozen=True, slots=True)
class ParsedMove:
    kind: MoveKind
    card: Card | None = None
    target: TargetKind | None = None
    target_value: int = -1


def is_black(suit: str) -> bool:
    return suit in BLACK_SUITS


def card_key(card: Card) -> CardKey:
    return (card["suit"], card["rank"], card["deck_id"])


def parse_card(raw: object) -> Card | None:
    """Return a normalised 3-key card dict, or None if `raw` is not a valid card."""
    if not isinstance(raw, dict):
        return None
    suit = raw.get("suit")
    rank = raw.get("rank")
    deck_id = raw.get("deck_id")
    if not isinstance(suit, str) or not isinstance(rank, str):
        return None
    if suit not in SUIT_INDEX or rank not in RANK_VAL:
        return None
    if not isinstance(deck_id, int) or isinstance(deck_id, bool):
        return None
    return {"suit": suit, "rank": rank, "deck_id": deck_id}


def _parse_target(raw: object) -> tuple[TargetKind, int] | None:
    if not isinstance(raw, dict) or len(raw) != 1:
        return None
    ((name, body),) = raw.items()
    try:
        target = TargetKind(name)
    except ValueError:
        return None
    if not isinstance(body, dict):
        return None
    value = body.get(TARGET_FIELD[target])
    if not isinstance(value, int) or isinstance(value, bool):
        return None
    return target, value


def parse_move(move: object) -> ParsedMove | None:
    """Parse a Serde-format (or legacy dict-form) move. None if malformed."""
    if isinstance(move, str):
        if move == DRAW_FROM_HAND:
            return ParsedMove(MoveKind.DRAW)
        if move == FLIP_WASTE_INTO_HAND:
            return ParsedMove(MoveKind.FLIP)
        return None
    if not isinstance(move, dict) or len(move) != 1:
        return None
    ((name, body),) = move.items()
    if name == DRAW_FROM_HAND:
        return ParsedMove(MoveKind.DRAW)
    if name == FLIP_WASTE_INTO_HAND:
        return ParsedMove(MoveKind.FLIP)
    if not isinstance(body, dict):
        return None
    card = parse_card(body.get("card"))
    if card is None:
        return None
    if name == DISCARD_TO_WASTE:
        return ParsedMove(MoveKind.DISCARD, card)
    if name != PLAY:
        return None
    parsed_target = _parse_target(body.get("target"))
    if parsed_target is None:
        return None
    target, value = parsed_target
    return ParsedMove(MoveKind.PLAY, card, target, value)


def make_play(card: Card, target: TargetKind, value: int) -> Move:
    return {PLAY: {"card": card, "target": {target.value: {TARGET_FIELD[target]: value}}}}


def make_discard(card: Card) -> Move:
    return {DISCARD_TO_WASTE: {"card": card}}


def move_key(move: object) -> MoveKey | None:
    """Hashable identity of a move, independent of its JSON spelling."""
    parsed = parse_move(move)
    if parsed is None:
        return None
    return parsed_move_key(parsed)


def parsed_move_key(parsed: ParsedMove) -> MoveKey:
    if parsed.card is None:
        return (parsed.kind.value,)
    if parsed.target is None:
        return (parsed.kind.value, card_key(parsed.card))
    return (parsed.kind.value, card_key(parsed.card), parsed.target.value, parsed.target_value)
