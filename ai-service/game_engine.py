"""
Tonj game engine - Python port for training/simulation.
Works with JSON-serializable dicts matching the Rust GameState/Move format.
"""
from __future__ import annotations

import copy
import random
from typing import Any, Optional


# Rank order: Ace=1, Two=2, ..., King=13
RANK_VAL = {"Ace": 1, "Two": 2, "Three": 3, "Four": 4, "Five": 5, "Six": 6,
            "Seven": 7, "Eight": 8, "Nine": 9, "Ten": 10, "Jack": 11, "Queen": 12, "King": 13}
RANK_NAMES = list(RANK_VAL.keys())
SUITS = ["Clubs", "Diamonds", "Hearts", "Spades"]
BLACK = {"Clubs", "Spades"}
RED = {"Diamonds", "Hearts"}


def card_color(suit: str) -> str:
    return "Black" if suit in BLACK else "Red"


def rank_adjacent(r1: str, r2: str) -> bool:
    return abs(RANK_VAL.get(r1, 0) - RANK_VAL.get(r2, 0)) == 1


def standard_deck(deck_id: int) -> list[dict]:
    cards = []
    for suit in SUITS:
        for rank in RANK_NAMES:
            cards.append({"suit": suit, "rank": rank, "deck_id": deck_id})
    return cards


def deal_player(deck: list[dict], reserve_size: int) -> tuple[list, list, list]:
    """deck is 52 cards (one deck). Returns (reserve, houses[4], hand)."""
    reserve = deck[:reserve_size]
    houses = deck[reserve_size : reserve_size + 4]
    hand = deck[reserve_size + 4 :]
    return reserve, houses, hand


def who_starts(reserve_a: list, reserve_b: list) -> int:
    def rank_first(r: str) -> int:
        v = RANK_VAL.get(r, 0)
        return 1 if r == "Ace" else (v + 1 if v > 0 else 0)

    top_a = rank_first(reserve_a[-1]["rank"]) if reserve_a else 0
    top_b = rank_first(reserve_b[-1]["rank"]) if reserve_b else 0
    return 0 if top_a <= top_b else 1


def card_eq(a: dict, b: dict) -> bool:
    return a.get("suit") == b.get("suit") and a.get("rank") == b.get("rank") and a.get("deck_id") == b.get("deck_id")


def new_game(reserve_size: int = 13) -> dict:
    """Create a new game state (deep copy friendly)."""
    deck0 = standard_deck(0)
    deck1 = standard_deck(1)
    random.shuffle(deck0)
    random.shuffle(deck1)

    reserve_a, houses_a, hand_a = deal_player(deck0, reserve_size)
    reserve_b, houses_b, hand_b = deal_player(deck1, reserve_size)

    houses = [
        [houses_a[0]] if len(houses_a) > 0 else [],
        [houses_a[1]] if len(houses_a) > 1 else [],
        [houses_a[2]] if len(houses_a) > 2 else [],
        [houses_a[3]] if len(houses_a) > 3 else [],
        [houses_b[0]] if len(houses_b) > 0 else [],
        [houses_b[1]] if len(houses_b) > 1 else [],
        [houses_b[2]] if len(houses_b) > 2 else [],
        [houses_b[3]] if len(houses_b) > 3 else [],
    ]

    first = who_starts(reserve_a, reserve_b)

    return {
        "config": {"reserve_size": reserve_size},
        "status": "InProgress",
        "turn_player": first,
        "players": [
            {"id": "p0", "deck_id": 0, "reserve": reserve_a, "hand": hand_a, "staged_hand": None, "waste": []},
            {"id": "p1", "deck_id": 1, "reserve": reserve_b, "hand": hand_b, "staged_hand": None, "waste": []},
        ],
        "houses": houses,
        "foundations": [{"suit": None, "cards": []} for _ in range(8)],
        "last_event": None,
    }


def _available_cards(state: dict, player: int) -> list[dict]:
    me = state["players"][player]
    if me.get("staged_hand"):
        return [me["staged_hand"]]
    cards = []
    for house in state["houses"]:
        if house:
            cards.append(house[-1])
    if me.get("reserve"):
        cards.append(me["reserve"][-1])
    return cards


def _can_play_to_foundation(state: dict, card: dict, idx: int) -> bool:
    f = state["foundations"][idx]
    if not f.get("cards"):
        return card["rank"] == "Ace"
    top = f["cards"][-1]
    rv = RANK_VAL.get(card["rank"], 0)
    tv = RANK_VAL.get(top["rank"], 0)
    return top["suit"] == card["suit"] and tv + 1 == rv


def _can_play_to_house(state: dict, card: dict, idx: int) -> bool:
    house = state["houses"][idx]
    if not house:
        return True
    top = house[-1]
    if card_color(top["suit"]) == card_color(card["suit"]):
        return False
    rv = RANK_VAL.get(card["rank"], 0)
    tv = RANK_VAL.get(top["rank"], 0)
    return tv == rv + 1


def _can_load_opponent_reserve(state: dict, card: dict, opp: int) -> bool:
    opp_reserve = state["players"][opp].get("reserve", [])
    if not opp_reserve:
        return False
    top = opp_reserve[-1]
    return top["suit"] == card["suit"] and rank_adjacent(top["rank"], card["rank"])


def _can_load_opponent_waste(state: dict, card: dict, opp: int) -> bool:
    opp_waste = state["players"][opp].get("waste", [])
    if not opp_waste:
        return False
    top = opp_waste[-1]
    return top["suit"] == card["suit"] and rank_adjacent(top["rank"], card["rank"])


def _card_has_any_play(state: dict, card: dict, player: int) -> bool:
    for i in range(8):
        if _can_play_to_foundation(state, card, i) or _can_play_to_house(state, card, i):
            return True
    opp = 1 - player
    return _can_load_opponent_reserve(state, card, opp) or _can_load_opponent_waste(state, card, opp)


def _can_flip_waste(state: dict, player: int) -> bool:
    me = state["players"][player]
    if me.get("staged_hand"):
        return False
    if me.get("hand") or not me.get("waste"):
        return False
    reserve_top = me.get("reserve") and me["reserve"][-1]
    if reserve_top and _card_has_any_play(state, reserve_top, player):
        return False
    return True


def _can_draw_from_hand(state: dict, player: int) -> bool:
    me = state["players"][player]
    if me.get("staged_hand"):
        return False
    reserve_top = me.get("reserve") and me["reserve"][-1]
    if reserve_top and _card_has_any_play(state, reserve_top, player):
        return False
    return bool(me.get("hand"))


def _must_discard(state: dict, player: int) -> bool:
    me = state["players"][player]
    staged = me.get("staged_hand")
    if not staged:
        return False
    return not _card_has_any_play(state, staged, player)


def legal_moves(state: dict, player: int) -> list[dict]:
    """Return list of legal moves (Rust JSON format)."""
    if state.get("status") != "InProgress" or state.get("turn_player") != player:
        return []
    moves = []
    me = state["players"][player]
    for card in _available_cards(state, player):
        for i in range(8):
            if _can_play_to_foundation(state, card, i):
                moves.append({"Play": {"card": dict(card), "target": {"Foundation": {"index": i}}}})
        for i in range(8):
            if _can_play_to_house(state, card, i):
                moves.append({"Play": {"card": dict(card), "target": {"House": {"index": i}}}})
        opp = 1 - player
        if _can_load_opponent_reserve(state, card, opp):
            moves.append({"Play": {"card": dict(card), "target": {"OpponentReserve": {"player": opp}}}})
        if _can_load_opponent_waste(state, card, opp):
            moves.append({"Play": {"card": dict(card), "target": {"OpponentWaste": {"player": opp}}}})
    if _must_discard(state, player) and me.get("staged_hand"):
        moves.append({"DiscardToWaste": {"card": dict(me["staged_hand"])}})
    if _can_flip_waste(state, player) and not _must_discard(state, player):
        moves.append({"FlipWasteIntoHand": None})
    if _can_draw_from_hand(state, player) and not _must_discard(state, player):
        moves.append({"DrawFromHand": None})
    return moves


def _has_foundation_play(state: dict, player: int) -> bool:
    for card in _available_cards(state, player):
        for i in range(8):
            if _can_play_to_foundation(state, card, i):
                return True
    return False


def _maybe_flip_waste(state: dict, player: int) -> None:
    me = state["players"][player]
    if not me.get("hand") and me.get("waste") and not me.get("staged_hand"):
        me["hand"] = list(reversed(me["waste"]))
        me["waste"] = []


def _take_card(state: dict, player: int, card: dict) -> Optional[tuple[str, Optional[int]]]:
    """Returns (source_type, house_index or None)."""
    for i, house in enumerate(state["houses"]):
        if house and card_eq(house[-1], card):
            state["houses"][i].pop()
            return ("house", i)
    me = state["players"][player]
    if me.get("reserve") and card_eq(me["reserve"][-1], card):
        me["reserve"].pop()
        return ("reserve", None)
    if me.get("staged_hand") and card_eq(me["staged_hand"], card):
        me["staged_hand"] = None
        return ("staged", None)
    return None


def _put_card_back(state: dict, player: int, card: dict, source: tuple[str, Optional[int]]) -> None:
    src, house_idx = source
    if src == "house" and house_idx is not None:
        state["houses"][house_idx].append(card)
    elif src == "reserve":
        state["players"][player]["reserve"].append(card)
    elif src == "staged":
        state["players"][player]["staged_hand"] = card


def apply_move(state: dict, player: int, mv: Any) -> bool:
    """Apply move in-place. Returns True if successful."""
    if state.get("status") != "InProgress" or state.get("turn_player") != player:
        return False

    if mv == "FlipWasteIntoHand" or (isinstance(mv, dict) and "FlipWasteIntoHand" in mv):
        me = state["players"][player]
        if me.get("staged_hand") or me.get("hand") or not me.get("waste"):
            return False
        me["hand"] = list(reversed(me["waste"]))
        me["waste"] = []
        return True

    if mv == "DrawFromHand" or (isinstance(mv, dict) and "DrawFromHand" in mv):
        me = state["players"][player]
        if me.get("staged_hand") or not me.get("hand"):
            return False
        triggers_tonj = _has_foundation_play(state, player)
        card = me["hand"].pop()
        me["staged_hand"] = card
        if triggers_tonj:
            state["turn_player"] = 1 - player
            _maybe_flip_waste(state, 1 - player)
        return True

    if isinstance(mv, dict) and "DiscardToWaste" in mv:
        card = mv["DiscardToWaste"]["card"]
        me = state["players"][player]
        if not me.get("staged_hand") or not card_eq(me["staged_hand"], card):
            return False
        triggers_tonj = _has_foundation_play(state, player)
        me["staged_hand"] = None
        me["waste"].append(card)
        if triggers_tonj:
            state["turn_player"] = 1 - player
            _maybe_flip_waste(state, 1 - player)
        else:
            _end_turn(state)
        return True

    if isinstance(mv, dict) and "Play" in mv:
        data = mv["Play"]
        card = data["card"]
        target = data["target"]
        is_foundation = "Foundation" in target
        triggers_tonj = not is_foundation and _has_foundation_play(state, player)

        taken = _take_card(state, player, card)
        if taken is None:
            return False

        if "Foundation" in target:
            idx = target["Foundation"]["index"]
            if not _can_play_to_foundation(state, card, idx):
                _put_card_back(state, player, card, taken)
                return False
            f = state["foundations"][idx]
            if not f["cards"]:
                f["suit"] = card["suit"]
            f["cards"].append(card)
        elif "House" in target:
            idx = target["House"]["index"]
            if not _can_play_to_house(state, card, idx):
                _put_card_back(state, player, card, taken)
                return False
            state["houses"][idx].append(card)
        elif "OpponentReserve" in target:
            opp = target["OpponentReserve"]["player"]
            if not _can_load_opponent_reserve(state, card, opp):
                _put_card_back(state, player, card, taken)
                return False
            state["players"][opp]["reserve"].append(card)
        elif "OpponentWaste" in target:
            opp = target["OpponentWaste"]["player"]
            if not _can_load_opponent_waste(state, card, opp):
                _put_card_back(state, player, card, taken)
                return False
            state["players"][opp]["waste"].append(card)
        else:
            _put_card_back(state, player, card, taken)
            return False

        _check_win(state)
        if triggers_tonj:
            state["turn_player"] = 1 - player
            _maybe_flip_waste(state, 1 - player)
        else:
            _end_turn_or_continue(state, player)
        return True

    return False


def _check_win(state: dict) -> None:
    for i, p in enumerate(state["players"]):
        if not p.get("hand") and not p.get("reserve") and not p.get("waste") and not p.get("staged_hand"):
            state["status"] = "Finished"
            state["last_event"] = {"GameEnd": {"winner": i}}
            return


def _has_play_move(state: dict, player: int) -> bool:
    for m in legal_moves(state, player):
        if isinstance(m, dict) and "Play" in m:
            return True
    return False


def _end_turn_or_continue(state: dict, player: int) -> None:
    if _has_play_move(state, player) or _can_draw_from_hand(state, player) or _can_flip_waste(state, player):
        return
    me = state["players"][player]
    if not me.get("hand"):
        _end_turn(state)


def _end_turn(state: dict) -> None:
    state["turn_player"] = 1 - state["turn_player"]
    _maybe_flip_waste(state, state["turn_player"])


def run_game(reserve_size: int = 13, select_move_fn=None) -> tuple[dict, list[tuple[dict, list, int, float]], Optional[int]]:
    """
    Run a full game. select_move_fn(state, legal_moves, player) -> move_index.
    Returns (final_state, [(state, legal_moves, expert_idx, outcome)], winner).
    """
    from heuristic import select_move_index
    policy = select_move_fn or select_move_index

    state = new_game(reserve_size)
    trajectory = []
    max_turns = 2000
    turn = 0
    while state["status"] == "InProgress" and turn < max_turns:
        turn += 1
        player = state["turn_player"]
        legal = legal_moves(state, player)
        if not legal:
            break
        idx = policy(legal, state, player)
        if idx is None:
            idx = 0
        mv = legal[idx]
        trajectory.append((copy.deepcopy(state), [copy.deepcopy(m) for m in legal], idx, 0.0))
        if not apply_move(state, player, mv):
            break

    winner = None
    if state.get("last_event") and isinstance(state["last_event"], dict) and "GameEnd" in state["last_event"]:
        winner = state["last_event"]["GameEnd"].get("winner")

    outcome = 1.0 if winner == 0 else (-1.0 if winner == 1 else 0.0)
    for i, t in enumerate(trajectory):
        s, lm, ei, _ = t
        # outcome from player 0's perspective
        traj_player = s["turn_player"]
        traj_outcome = outcome if traj_player == 0 else -outcome
        trajectory[i] = (s, lm, ei, traj_outcome)

    return state, trajectory, winner
