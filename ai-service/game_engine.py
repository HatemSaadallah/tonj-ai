"""
Tonj game engine: Python port of `src/domain/rules.rs` for simulation and search.

State is the Rust `GameState` JSON (plain dicts); moves use Rust's Serde format
(see `moves.py`). Cards are never mutated in place, so states can share card dicts.
"""

from __future__ import annotations

import random
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass, field

from moves import (
    DRAW_FROM_HAND,
    FLIP_WASTE_INTO_HAND,
    FOUNDATION_COUNT,
    HOUSE_COUNT,
    RANK_NAMES,
    RANK_VAL,
    SUITS,
    TARGET_FIELD,
    Card,
    GameState,
    Move,
    MoveKind,
    ParsedMove,
    SourceKind,
    TargetKind,
    is_black,
    make_discard,
    make_play,
    parse_move,
)

IN_PROGRESS = "InProgress"
FINISHED = "Finished"
DEFAULT_RESERVE_SIZE = 13
DEFAULT_MAX_MOVES = 2000
TOTAL_CARDS = 104
# Seeing the same full position twice in one turn means the turn is looping.
LOOP_REPEAT_LIMIT = 2

# (source kind, house index or -1)
CardSource = tuple[SourceKind, int]
Policy = Callable[[list[Move], GameState, int, set[str]], int | None]
StepCallback = Callable[[GameState, list[Move], int, int], None]


def by_seat(seats: list[Policy]) -> Policy:
    """One policy that hands each decision to the policy seated at `player`."""

    def policy(legal: list[Move], state: GameState, player: int, recent: set[str]) -> int | None:
        return seats[player](legal, state, player, recent)

    return policy


def standard_deck(deck_id: int) -> list[Card]:
    return [{"suit": s, "rank": r, "deck_id": deck_id} for s in SUITS for r in RANK_NAMES]


def deal_player(deck: list[Card], reserve_size: int) -> tuple[list[Card], list[Card], list[Card]]:
    """Split one shuffled 52-card deck into (reserve, 4 house cards, hand)."""
    reserve = deck[:reserve_size]
    houses = deck[reserve_size : reserve_size + 4]
    hand = deck[reserve_size + 4 :]
    return reserve, houses, hand


def _first_player_rank(card: Card) -> int:
    rank = RANK_VAL[card["rank"]]
    return 1 if rank == 1 else rank + 1


def who_starts(reserve_a: list[Card], reserve_b: list[Card]) -> int:
    top_a = _first_player_rank(reserve_a[-1]) if reserve_a else 0
    top_b = _first_player_rank(reserve_b[-1]) if reserve_b else 0
    return 0 if top_a <= top_b else 1


def _new_player(player_id: str, deck_id: int, reserve: list[Card], hand: list[Card]) -> dict:
    return {
        "id": player_id,
        "deck_id": deck_id,
        "reserve": reserve,
        "hand": hand,
        "staged_hand": None,
        "waste": [],
    }


def new_game(reserve_size: int = DEFAULT_RESERVE_SIZE, rng: random.Random | None = None) -> GameState:
    shuffler = rng or random.Random()
    deck0 = standard_deck(0)
    deck1 = standard_deck(1)
    shuffler.shuffle(deck0)
    shuffler.shuffle(deck1)
    reserve_a, houses_a, hand_a = deal_player(deck0, reserve_size)
    reserve_b, houses_b, hand_b = deal_player(deck1, reserve_size)
    houses = [[card] for card in houses_a] + [[card] for card in houses_b]
    return {
        "config": {"reserve_size": reserve_size},
        "status": IN_PROGRESS,
        "turn_player": who_starts(reserve_a, reserve_b),
        "players": [_new_player("p0", 0, reserve_a, hand_a), _new_player("p1", 1, reserve_b, hand_b)],
        "houses": houses,
        "foundations": [{"suit": None, "cards": []} for _ in range(FOUNDATION_COUNT)],
        "last_event": None,
        "winner": None,
    }


def clone_state(state: GameState) -> GameState:
    """Copy every mutable pile; card dicts are shared because they are never mutated."""
    players = [
        {**p, "reserve": list(p["reserve"]), "hand": list(p["hand"]), "waste": list(p["waste"])}
        for p in state["players"]
    ]
    return {
        **state,
        "players": players,
        "houses": [list(h) for h in state["houses"]],
        "foundations": [{"suit": f["suit"], "cards": list(f["cards"])} for f in state["foundations"]],
    }


def foundation_card_count(state: GameState) -> int:
    return sum(len(f["cards"]) for f in state["foundations"])


def count_cards(state: GameState) -> int:
    total = sum(len(h) for h in state["houses"])
    total += foundation_card_count(state)
    for p in state["players"]:
        total += len(p["reserve"]) + len(p["hand"]) + len(p["waste"])
        total += 1 if p["staged_hand"] is not None else 0
    return total


# ---------------------------------------------------------------- placement rules


def can_play_to_foundation(state: GameState, card: Card, index: int) -> bool:
    cards = state["foundations"][index]["cards"]
    if not cards:
        return card["rank"] == "Ace"
    top = cards[-1]
    return top["suit"] == card["suit"] and RANK_VAL[top["rank"]] + 1 == RANK_VAL[card["rank"]]


def can_play_to_house(state: GameState, card: Card, index: int) -> bool:
    house = state["houses"][index]
    if not house:
        return True
    top = house[-1]
    if is_black(top["suit"]) == is_black(card["suit"]):
        return False
    return RANK_VAL[top["rank"]] == RANK_VAL[card["rank"]] + 1


def _loads_onto(pile: list[Card], card: Card) -> bool:
    if not pile:
        return False
    top = pile[-1]
    return top["suit"] == card["suit"] and abs(RANK_VAL[top["rank"]] - RANK_VAL[card["rank"]]) == 1


def can_load_opponent_reserve(state: GameState, card: Card, opp: int) -> bool:
    return _loads_onto(state["players"][opp]["reserve"], card)


def can_load_opponent_waste(state: GameState, card: Card, opp: int) -> bool:
    return _loads_onto(state["players"][opp]["waste"], card)


def card_could_go_to_foundation(state: GameState, card: Card) -> bool:
    return any(can_play_to_foundation(state, card, i) for i in range(FOUNDATION_COUNT))


def _house_move_allowed(state: GameState, card: Card, source: CardSource, target: int) -> bool:
    source_kind, source_index = source
    if source_kind is SourceKind.HOUSE:
        if target == source_index:
            return False
        # Moving a lone house card onto an empty house only shuffles the board forever.
        if len(state["houses"][source_index]) == 1 and not state["houses"][target]:
            return False
    return can_play_to_house(state, card, target)


def card_has_any_play(state: GameState, card: Card, player: int) -> bool:
    for i in range(HOUSE_COUNT):
        if can_play_to_foundation(state, card, i) or can_play_to_house(state, card, i):
            return True
    opp = 1 - player
    return can_load_opponent_reserve(state, card, opp) or can_load_opponent_waste(state, card, opp)


def available_sources(state: GameState, player: int) -> list[tuple[Card, CardSource]]:
    me = state["players"][player]
    staged = me["staged_hand"]
    # A drawn card is the only card the player may move until it is played or discarded.
    if staged is not None:
        return [(staged, (SourceKind.STAGED, -1))]
    sources: list[tuple[Card, CardSource]] = [
        (house[-1], (SourceKind.HOUSE, i)) for i, house in enumerate(state["houses"]) if house
    ]
    if me["reserve"]:
        sources.append((me["reserve"][-1], (SourceKind.RESERVE, -1)))
    return sources


def locate_source(state: GameState, player: int, card: Card) -> CardSource | None:
    me = state["players"][player]
    staged = me["staged_hand"]
    if staged is not None:
        return (SourceKind.STAGED, -1) if staged == card else None
    for i, house in enumerate(state["houses"]):
        if house and house[-1] == card:
            return (SourceKind.HOUSE, i)
    if me["reserve"] and me["reserve"][-1] == card:
        return (SourceKind.RESERVE, -1)
    return None


def reserve_blocks(state: GameState, player: int) -> bool:
    """A playable reserve top must be played before drawing or flipping."""
    reserve = state["players"][player]["reserve"]
    return bool(reserve) and card_has_any_play(state, reserve[-1], player)


def must_discard(state: GameState, player: int) -> bool:
    staged = state["players"][player]["staged_hand"]
    return staged is not None and not card_has_any_play(state, staged, player)


def can_flip_waste(state: GameState, player: int) -> bool:
    me = state["players"][player]
    if me["staged_hand"] is not None or me["hand"] or not me["waste"]:
        return False
    return not reserve_blocks(state, player)


def can_draw_from_hand(state: GameState, player: int) -> bool:
    me = state["players"][player]
    if me["staged_hand"] is not None or not me["hand"]:
        return False
    return not reserve_blocks(state, player)


def first_foundation_playable_card(state: GameState, player: int) -> Card | None:
    for card, _ in available_sources(state, player):
        if card_could_go_to_foundation(state, card):
            return card
    return None


def has_foundation_play(state: GameState, player: int) -> bool:
    return first_foundation_playable_card(state, player) is not None


def _card_moves(state: GameState, player: int, card: Card, source: CardSource) -> list[Move]:
    moves: list[Move] = []
    for i in range(FOUNDATION_COUNT):
        if can_play_to_foundation(state, card, i):
            moves.append(make_play(card, TargetKind.FOUNDATION, i))
    for i in range(HOUSE_COUNT):
        if _house_move_allowed(state, card, source, i):
            moves.append(make_play(card, TargetKind.HOUSE, i))
    opp = 1 - player
    if can_load_opponent_reserve(state, card, opp):
        moves.append(make_play(card, TargetKind.OPPONENT_RESERVE, opp))
    if can_load_opponent_waste(state, card, opp):
        moves.append(make_play(card, TargetKind.OPPONENT_WASTE, opp))
    return moves


def has_legal_move(state: GameState, player: int) -> bool:
    """Same answer as `bool(legal_moves(...))`, stopping at the first move found."""
    if player not in (0, 1) or state["status"] != IN_PROGRESS or state["turn_player"] != player:
        return False
    sources = available_sources(state, player)
    if any(_card_moves(state, player, card, source) for card, source in sources):
        return True
    if state["players"][player]["staged_hand"] is not None:
        return True
    return can_flip_waste(state, player) or can_draw_from_hand(state, player)


def legal_moves(state: GameState, player: int) -> list[Move]:
    """Legal moves in Rust order: card plays, then discard, flip, draw."""
    if player not in (0, 1) or state["status"] != IN_PROGRESS or state["turn_player"] != player:
        return []
    moves: list[Move] = []
    for card, source in available_sources(state, player):
        moves.extend(_card_moves(state, player, card, source))
    staged = state["players"][player]["staged_hand"]
    if staged is not None:
        moves.append(make_discard(staged))
        return moves
    if can_flip_waste(state, player):
        moves.append(FLIP_WASTE_INTO_HAND)
    if can_draw_from_hand(state, player):
        moves.append(DRAW_FROM_HAND)
    return moves


# ---------------------------------------------------------------- turn flow


def _maybe_flip_waste(state: GameState, player: int) -> None:
    me = state["players"][player]
    if not me["hand"] and me["waste"] and me["staged_hand"] is None:
        me["hand"] = me["waste"][::-1]
        me["waste"] = []


def _end_turn(state: GameState) -> None:
    state["turn_player"] = 1 - state["turn_player"]
    _maybe_flip_waste(state, state["turn_player"])
    last = state.get("last_event")
    # Discarded / Tonj are the primary turn-ending events for the UI; keep them.
    if not (isinstance(last, dict) and ("Discarded" in last or "Tonj" in last)):
        state["last_event"] = {"TurnPassed": {"next_player": state["turn_player"]}}


def force_end_turn(state: GameState) -> None:
    """Pass the turn (Rust `force_end_turn`), used to break house-shuffle loops."""
    if state["status"] == IN_PROGRESS:
        _end_turn(state)


def _steal_turn(state: GameState, offender: int, missed_card: Card | None) -> None:
    thief = 1 - offender
    state["turn_player"] = thief
    _maybe_flip_waste(state, thief)
    state["last_event"] = {"Tonj": {"player": thief, "missed_card": missed_card}}


def _check_win(state: GameState) -> bool:
    for i, p in enumerate(state["players"]):
        if not p["hand"] and not p["reserve"] and not p["waste"] and p["staged_hand"] is None:
            state["status"] = FINISHED
            state["winner"] = i
            state["last_event"] = {"GameEnd": {"winner": i}}
            return True
    return False


def winner_of(state: GameState) -> int | None:
    if state["status"] != FINISHED:
        return None
    return state.get("winner")


# ---------------------------------------------------------------- apply


def _apply_flip(state: GameState, player: int) -> bool:
    if not can_flip_waste(state, player):
        return False
    me = state["players"][player]
    me["hand"] = me["waste"][::-1]
    me["waste"] = []
    state["last_event"] = {"FlipWasteIntoHand": {"player": player}}
    return True


def _apply_draw(state: GameState, player: int) -> bool:
    if not can_draw_from_hand(state, player):
        return False
    # Checked before popping: a Tonj'd draw leaves the card in hand, so no staged
    # card is stranded on a player who no longer has the turn.
    missed_card = first_foundation_playable_card(state, player)
    if missed_card is not None:
        _steal_turn(state, player, missed_card)
        return True
    me = state["players"][player]
    me["staged_hand"] = me["hand"].pop()
    state["last_event"] = {"DrawFromHand": {"player": player}}
    return True


def _apply_discard(state: GameState, player: int, card: Card) -> bool:
    me = state["players"][player]
    if me["staged_hand"] != card:
        return False
    # Any drawn staged card may be dumped to waste; dumping one that fits a
    # foundation still puts it in waste and triggers Tonj.
    triggers_tonj = card_could_go_to_foundation(state, card)
    me["staged_hand"] = None
    me["waste"].append(card)
    if triggers_tonj:
        _steal_turn(state, player, card)
    else:
        state["last_event"] = {"Discarded": {"player": player, "card": card}}
        _end_turn(state)
    return True


def _target_accepts(state: GameState, player: int, move: ParsedMove, source: CardSource) -> bool:
    card = move.card
    value = move.target_value
    assert card is not None
    match move.target:
        case TargetKind.FOUNDATION:
            return 0 <= value < FOUNDATION_COUNT and can_play_to_foundation(state, card, value)
        case TargetKind.HOUSE:
            return 0 <= value < HOUSE_COUNT and _house_move_allowed(state, card, source, value)
        case TargetKind.OPPONENT_RESERVE:
            return value == 1 - player and can_load_opponent_reserve(state, card, value)
        case TargetKind.OPPONENT_WASTE:
            return value == 1 - player and can_load_opponent_waste(state, card, value)
    return False


def _remove_from_source(state: GameState, player: int, source: CardSource) -> None:
    kind, index = source
    me = state["players"][player]
    if kind is SourceKind.HOUSE:
        state["houses"][index].pop()
    elif kind is SourceKind.RESERVE:
        me["reserve"].pop()
    else:
        me["staged_hand"] = None


def _place(state: GameState, card: Card, target: TargetKind, value: int) -> None:
    if target is TargetKind.FOUNDATION:
        foundation = state["foundations"][value]
        if not foundation["cards"]:
            foundation["suit"] = card["suit"]
        foundation["cards"].append(card)
    elif target is TargetKind.HOUSE:
        state["houses"][value].append(card)
    elif target is TargetKind.OPPONENT_RESERVE:
        state["players"][value]["reserve"].append(card)
    else:
        state["players"][value]["waste"].append(card)


def _apply_play(state: GameState, player: int, move: ParsedMove) -> bool:
    card = move.card
    target = move.target
    if card is None or target is None:
        return False
    source = locate_source(state, player, card)
    if source is None or not _target_accepts(state, player, move, source):
        return False
    # Tonj only when the played card itself could have gone to a foundation.
    triggers_tonj = target is not TargetKind.FOUNDATION and card_could_go_to_foundation(state, card)
    _remove_from_source(state, player, source)
    _place(state, card, target, move.target_value)
    target_body = {TARGET_FIELD[target]: move.target_value}
    state["last_event"] = {
        "CardPlayed": {"player": player, "card": card, "target": {target.value: target_body}}
    }
    # A finished game ends here: no Tonj and no turn change after the winning card.
    if _check_win(state):
        return True
    if triggers_tonj:
        _steal_turn(state, player, card)
    elif not has_legal_move(state, player):
        _end_turn(state)
    return True


def apply_move(state: GameState, player: int, mv: object) -> bool:
    """Apply `mv` in place. Returns False (state untouched) if the move is illegal."""
    if player not in (0, 1) or state["status"] != IN_PROGRESS or state["turn_player"] != player:
        return False
    parsed = parse_move(mv)
    if parsed is None:
        return False
    match parsed.kind:
        case MoveKind.FLIP:
            return _apply_flip(state, player)
        case MoveKind.DRAW:
            return _apply_draw(state, player)
        case MoveKind.DISCARD:
            assert parsed.card is not None
            return _apply_discard(state, player, parsed.card)
        case MoveKind.PLAY:
            return _apply_play(state, player, parsed)
    return False


# ---------------------------------------------------------------- fingerprints & full games


def _debug_card(card: Card, with_deck: bool) -> str:
    if with_deck:
        return f"({card['suit']}, {card['rank']}, {card['deck_id']})"
    return f"({card['suit']}, {card['rank']})"


def loop_fingerprint(state: GameState) -> str:
    """Same string as Rust `GameState::loop_fingerprint` (house and foundation tops)."""
    parts = [_debug_card(h[-1], True) if h else "E" for h in state["houses"]]
    parts.extend(_debug_card(f["cards"][-1], False) if f["cards"] else "E" for f in state["foundations"])
    return "".join(parts)


def _position_key(state: GameState) -> str:
    """Board fingerprint plus pile sizes: a repeat within a turn is a genuine cycle."""
    piles = [
        (len(p["reserve"]), len(p["hand"]), len(p["waste"]), p["staged_hand"] is not None)
        for p in state["players"]
    ]
    return f"{loop_fingerprint(state)}|{piles}"


@dataclass
class TurnTracker:
    """Positions seen during the current turn, reset whenever the turn changes hands."""

    owner: int = -1
    fingerprints: set[str] = field(default_factory=set)
    positions: Counter[str] = field(default_factory=Counter)

    def observe(self, state: GameState) -> bool:
        """Record the position; True when it repeats one already seen this turn."""
        if state["turn_player"] != self.owner:
            self.owner = state["turn_player"]
            self.fingerprints.clear()
            self.positions.clear()
        self.fingerprints.add(loop_fingerprint(state))
        key = _position_key(state)
        self.positions[key] += 1
        return self.positions[key] >= LOOP_REPEAT_LIMIT


@dataclass
class GameResult:
    final_state: GameState
    winner: int | None
    moves: int
    capped: bool
    forced_passes: int


def run_game(
    reserve_size: int = DEFAULT_RESERVE_SIZE,
    select_move_fn: Policy | None = None,
    max_moves: int = DEFAULT_MAX_MOVES,
    rng: random.Random | None = None,
    on_step: StepCallback | None = None,
) -> GameResult:
    """
    Play one game. `select_move_fn(legal, state, player, recent_fingerprints)` returns an
    index into `legal`; `on_step(state, legal, index, player)` sees each decision before it
    is applied. A turn that revisits a position is force-ended, like the Rust match manager.
    """
    if select_move_fn is None:
        # Imported here because heuristic.py depends on this module.
        from heuristic import select_move_index

        select_move_fn = select_move_index
    state = new_game(reserve_size, rng)
    tracker = TurnTracker()
    tracker.observe(state)
    moves = 0
    forced_passes = 0
    idle_passes = 0
    while state["status"] == IN_PROGRESS and moves < max_moves:
        moves += 1
        player = state["turn_player"]
        legal = legal_moves(state, player)
        if not legal:
            idle_passes += 1
            if idle_passes >= 2:
                break
            force_end_turn(state)
            tracker.observe(state)
            continue
        idle_passes = 0
        index = select_move_fn(legal, state, player, set(tracker.fingerprints))
        chosen = 0 if index is None else index
        if on_step is not None:
            on_step(state, legal, chosen, player)
        if not apply_move(state, player, legal[chosen]):
            raise RuntimeError(f"engine rejected its own legal move {legal[chosen]!r}")
        if state["status"] == IN_PROGRESS and tracker.observe(state):
            forced_passes += 1
            force_end_turn(state)
            tracker.observe(state)
    capped = state["status"] == IN_PROGRESS
    return GameResult(state, winner_of(state), moves, capped, forced_passes)
