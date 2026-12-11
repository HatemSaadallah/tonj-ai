"""Validate Rust `GameState` JSON at the service edge and normalise it for the engine."""

from __future__ import annotations

from game_engine import DEFAULT_RESERVE_SIZE, IN_PROGRESS
from moves import FOUNDATION_COUNT, HOUSE_COUNT, Card, GameState, parse_card


class InvalidStateError(ValueError):
    pass


def _cards(raw: object, where: str) -> list[Card]:
    if not isinstance(raw, list):
        raise InvalidStateError(f"{where} must be a list of cards")
    cards: list[Card] = []
    for item in raw:
        card = parse_card(item)
        if card is None:
            raise InvalidStateError(f"{where} contains an invalid card: {item!r}")
        cards.append(card)
    return cards


def _player(raw: object, index: int) -> dict:
    if not isinstance(raw, dict):
        raise InvalidStateError(f"players[{index}] must be an object")
    staged_raw = raw.get("staged_hand")
    staged = None if staged_raw is None else parse_card(staged_raw)
    if staged_raw is not None and staged is None:
        raise InvalidStateError(f"players[{index}].staged_hand is not a card")
    return {
        "id": str(raw.get("id", f"p{index}")),
        "deck_id": raw.get("deck_id", index),
        "reserve": _cards(raw.get("reserve"), f"players[{index}].reserve"),
        "hand": _cards(raw.get("hand"), f"players[{index}].hand"),
        "staged_hand": staged,
        "waste": _cards(raw.get("waste"), f"players[{index}].waste"),
    }


def _foundation(raw: object, index: int) -> dict:
    if not isinstance(raw, dict):
        raise InvalidStateError(f"foundations[{index}] must be an object")
    cards = _cards(raw.get("cards"), f"foundations[{index}].cards")
    return {"suit": cards[0]["suit"] if cards else None, "cards": cards}


def state_from_json(raw: object) -> GameState:
    """A fresh engine state built from Rust JSON; raises InvalidStateError if malformed."""
    if not isinstance(raw, dict):
        raise InvalidStateError("state must be an object")
    players = raw.get("players")
    houses = raw.get("houses")
    foundations = raw.get("foundations")
    if not isinstance(players, list) or len(players) != 2:
        raise InvalidStateError("state.players must hold exactly 2 players")
    if not isinstance(houses, list) or len(houses) != HOUSE_COUNT:
        raise InvalidStateError(f"state.houses must hold {HOUSE_COUNT} piles")
    if not isinstance(foundations, list) or len(foundations) != FOUNDATION_COUNT:
        raise InvalidStateError(f"state.foundations must hold {FOUNDATION_COUNT} piles")
    turn_player = raw.get("turn_player")
    if type(turn_player) is not int or turn_player not in (0, 1):
        raise InvalidStateError("state.turn_player must be 0 or 1")
    status = raw.get("status", IN_PROGRESS)
    if not isinstance(status, str):
        raise InvalidStateError("state.status must be a string")
    return {
        "config": raw.get("config") or {"reserve_size": DEFAULT_RESERVE_SIZE},
        "status": status,
        "turn_player": turn_player,
        "players": [_player(p, i) for i, p in enumerate(players)],
        "houses": [_cards(h, f"houses[{i}]") for i, h in enumerate(houses)],
        "foundations": [_foundation(f, i) for i, f in enumerate(foundations)],
        "last_event": raw.get("last_event"),
        "winner": raw.get("winner"),
    }
