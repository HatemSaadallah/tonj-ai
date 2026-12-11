"""
Determinized single-observer ISMCTS for Tonj.

Every iteration samples one determinization of the hidden cards (reserve and waste
below their tops, hands), walks a shared UCT tree whose edges are moves, finishes with a short heuristic
rollout and backs up a progress score. The search never reads the real hidden cards:
determinizations depend only on the observer's information set.
"""

from __future__ import annotations

import math
import random
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from enum import StrEnum

from game_engine import (
    IN_PROGRESS,
    apply_move,
    clone_state,
    force_end_turn,
    foundation_card_count,
    has_foundation_play,
    legal_moves,
    winner_of,
)
from heuristic import Priority, base_priority, rank_moves, select_move_index
from moves import Card, GameState, Move, MoveKey, card_key, move_key
from profiles import AiProfile
from state_json import state_from_json

# Pseudo-move used when the player to move has no legal move or only house shuffles.
PASS: Move = "Pass"
PASS_KEY: MoveKey = ("Pass",)
ROLLOUT_RANDOM_RATE = 0.1
# Profile rollout_depth is scaled to a move cap; most playouts stop earlier at the turn boundary.
ROLLOUT_MOVES_PER_DEPTH = 4
# Non-terminal scores stay inside (-1, 1) so a real win always beats a good position.
NON_TERMINAL_SCALE = 0.9

PriorFn = Callable[[GameState, int, list[Move]], list[float]]


class SearchSource(StrEnum):
    FORCED = "forced"
    RULE = "rule"
    MISTAKE = "mistake"
    ISMCTS = "ismcts"
    ISMCTS_MODEL = "ismcts+model"
    HEURISTIC = "heuristic"


@dataclass
class MoveChoice:
    move_index: int
    source: str
    iterations: int = 0
    elapsed_s: float = 0.0


@dataclass
class SearchNode:
    player_just_moved: int
    parent: SearchNode | None = None
    children: dict[MoveKey, SearchNode] = field(default_factory=dict)
    visits: int = 0
    total_reward: float = 0.0
    availability: int = 0
    prior: float = 0.0


# ---------------------------------------------------------------- determinization & scoring


def determinize(state: GameState, rng: random.Random) -> GameState:
    """
    Copy of `state` with every card a seated player cannot see (reserve and waste below
    their tops, hands) dealt at random from the unseen cards of the same deck, matching the
    Rust viewer projection. Visible cards, pile sizes and each slot's deck are kept.
    """
    det = clone_state(state)
    slots: list[tuple[list[Card], int]] = []
    pools: dict[int, list[Card]] = {}
    for p in det["players"]:
        hidden_piles = [(p["reserve"], len(p["reserve"]) - 1), (p["hand"], len(p["hand"]))]
        hidden_piles.append((p["waste"], len(p["waste"]) - 1))
        for pile, hidden_count in hidden_piles:
            for i in range(max(0, hidden_count)):
                slots.append((pile, i))
                pools.setdefault(pile[i]["deck_id"], []).append(pile[i])
    # Card backs show their deck, so each hidden slot keeps its deck; only faces are re-dealt.
    # Sorting first makes the deal depend only on which cards are unseen, not where they are.
    for deck_pool in pools.values():
        deck_pool.sort(key=card_key)
        rng.shuffle(deck_pool)
    cursors = dict.fromkeys(pools, 0)
    for pile, i in slots:
        deck = pile[i]["deck_id"]
        pile[i] = pools[deck][cursors[deck]]
        cursors[deck] += 1
    return det


def _cards_left(player: dict) -> int:
    staged = 1 if player["staged_hand"] is not None else 0
    return len(player["reserve"]) + len(player["hand"]) + len(player["waste"]) + staged


def evaluate(state: GameState, root_player: int, root_foundation_cards: int) -> float:
    """Score in [-1, 1] from `root_player`'s view: ±1 for a finished game."""
    winner = winner_of(state)
    if winner is not None:
        return 1.0 if winner == root_player else -1.0
    me = state["players"][root_player]
    opp = state["players"][1 - root_player]
    reserve_diff = len(opp["reserve"]) - len(me["reserve"])
    cards_diff = _cards_left(opp) - _cards_left(me)
    foundation_progress = foundation_card_count(state) - root_foundation_cards
    raw = 0.12 * reserve_diff + 0.04 * cards_diff + 0.01 * foundation_progress
    return NON_TERMINAL_SCALE * math.tanh(raw)


# ---------------------------------------------------------------- move generation for simulation


def _progress_indices(state: GameState, player: int, legal: list[Move]) -> list[int]:
    """Legal move indices best first, without house moves that unlock nothing."""
    ranked = rank_moves(legal, state, player)
    return [i for priority, _, i in ranked if priority is not Priority.HOUSE_SHUFFLE]


def tree_moves(state: GameState, player: int) -> list[Move]:
    """Legal moves without pointless house shuffles; PASS when nothing else is possible."""
    legal = legal_moves(state, player)
    progress = sorted(_progress_indices(state, player, legal))
    return [legal[i] for i in progress] or [PASS]


def _apply_sim(state: GameState, player: int, move: Move) -> None:
    if move == PASS:
        force_end_turn(state)
        return
    if not apply_move(state, player, move):
        raise RuntimeError(f"simulation produced an illegal move {move!r}")


def _rollout_move(state: GameState, player: int, rng: random.Random) -> Move:
    legal = legal_moves(state, player)
    if not legal:
        return PASS
    progress = _progress_indices(state, player, legal)
    if not progress:
        return PASS
    if len(progress) > 1 and rng.random() < ROLLOUT_RANDOM_RATE:
        return legal[rng.choice(progress)]
    return legal[progress[0]]


def rollout(state: GameState, root_player: int, depth: int, rng: random.Random) -> None:
    """
    Heuristic playout to the start of `root_player`'s next turn after the opponent has
    moved, capped at `depth * ROLLOUT_MOVES_PER_DEPTH` moves. Ending every playout at the
    same point of the turn cycle stops long, aimless turns from hiding the opponent's reply.
    """
    opponent_moved = state["turn_player"] != root_player
    for _ in range(depth * ROLLOUT_MOVES_PER_DEPTH):
        if state["status"] != IN_PROGRESS:
            return
        player = state["turn_player"]
        if player != root_player:
            opponent_moved = True
        elif opponent_moved:
            return
        _apply_sim(state, player, _rollout_move(state, player, rng))


# ---------------------------------------------------------------- tree search


def _key(move: Move) -> MoveKey:
    if move == PASS:
        return PASS_KEY
    key = move_key(move)
    if key is None:
        raise ValueError(f"unparseable move {move!r}")
    return key


@dataclass
class _Search:
    root_state: GameState
    root_player: int
    root_moves: list[Move]
    profile: AiProfile
    rng: random.Random
    priors: list[float] | None
    root: SearchNode
    root_foundation_cards: int
    # Range of backed-up values (root player's view), used to normalise Q into [0, 1].
    value_low: float = math.inf
    value_high: float = -math.inf

    def normalised_mean(self, node: SearchNode) -> float:
        mean = node.total_reward / node.visits
        spread = self.value_high - self.value_low
        if spread <= 1e-9:
            return 0.5
        if node.player_just_moved == self.root_player:
            return (mean - self.value_low) / spread
        return (mean + self.value_high) / spread


def _ucb(search: _Search, parent: SearchNode, child: SearchNode) -> float:
    c = search.profile.exploration_c
    # Position scores differ by a few hundredths; without normalising, exploration swamps them.
    mean = search.normalised_mean(child)
    explore = c * math.sqrt(math.log(max(child.availability, 1)) / child.visits)
    if search.priors is not None and parent is search.root:
        explore += c * child.prior * math.sqrt(parent.visits) / (1 + child.visits)
    return mean + explore


def _expansion_order(search: _Search, node: SearchNode, state: GameState, move: Move, index: int) -> float:
    if node is search.root and search.priors is not None:
        return -search.priors[index]
    if move == PASS:
        return float(Priority.UNKNOWN)
    return float(base_priority(state, state["turn_player"], move)[0])


def _descend(search: _Search, state: GameState) -> SearchNode:
    """Selection + expansion on one determinization; returns the node to back up from."""
    node = search.root
    while state["status"] == IN_PROGRESS:
        player = state["turn_player"]
        moves = search.root_moves if node is search.root else tree_moves(state, player)
        keyed = [(_key(m), m, i) for i, m in enumerate(moves)]
        untried = []
        for key, move, i in keyed:
            child = node.children.get(key)
            if child is None:
                untried.append((key, move, i))
            else:
                child.availability += 1
        if untried:
            key, move, i = min(untried, key=lambda t: _expansion_order(search, node, state, t[1], t[2]))
            prior = search.priors[i] if node is search.root and search.priors is not None else 0.0
            child = SearchNode(player_just_moved=player, parent=node, availability=1, prior=prior)
            node.children[key] = child
            _apply_sim(state, player, move)
            return child
        key, move, _ = max(keyed, key=lambda t: _ucb(search, node, node.children[t[0]]))
        _apply_sim(state, player, move)
        node = node.children[key]
    return node


def _iterate(search: _Search) -> None:
    state = determinize(search.root_state, search.rng)
    leaf = _descend(search, state)
    rollout(state, search.root_player, search.profile.rollout_depth, search.rng)
    value = evaluate(state, search.root_player, search.root_foundation_cards)
    search.value_low = min(search.value_low, value)
    search.value_high = max(search.value_high, value)
    node: SearchNode | None = leaf
    while node is not None:
        node.visits += 1
        node.total_reward += value if node.player_just_moved == search.root_player else -value
        node = node.parent


def run_search(
    state: GameState,
    player: int,
    root_moves: list[Move],
    profile: AiProfile,
    rng: random.Random,
    priors: list[float] | None = None,
    deadline: float | None = None,
) -> tuple[int, int]:
    """
    (index into `root_moves` with most visits, iterations run). Stops at max_iterations or
    before an iteration as long as the previous one would cross `deadline` (perf_counter time,
    default: now + the profile budget).
    """
    stop_at = deadline if deadline is not None else time.perf_counter() + profile.time_budget_s
    search = _Search(
        root_state=state,
        root_player=player,
        root_moves=root_moves,
        profile=profile,
        rng=rng,
        priors=priors,
        root=SearchNode(player_just_moved=1 - player),
        root_foundation_cards=foundation_card_count(state),
    )
    iterations = 0
    last_duration = 0.0
    while iterations < profile.max_iterations:
        started = time.perf_counter()
        if started + last_duration >= stop_at:
            break
        _iterate(search)
        last_duration = time.perf_counter() - started
        iterations += 1

    def score(i: int) -> tuple[int, float]:
        child = search.root.children.get(_key(root_moves[i]))
        if child is None or child.visits == 0:
            return (0, -math.inf)
        return (child.visits, child.total_reward / child.visits)

    return max(range(len(root_moves)), key=score), iterations


# ---------------------------------------------------------------- entry point


def _root_indices(state: GameState, player: int, moves: list[Move]) -> list[int]:
    """
    Indices worth searching. House-to-house moves follow the heuristic's rule (useful, and
    only when no direct-progress move exists): the backend calls are stateless, so anything
    looser lets consecutive searches shuffle cards back and forth.
    """
    return sorted(_progress_indices(state, player, moves)) or list(range(len(moves)))


def _mistake(rng: random.Random, root: list[int], best: int) -> int | None:
    """A random sensible move other than the best one (never a missed foundation play)."""
    alternatives = [i for i in root if i != best]
    return rng.choice(alternatives) if alternatives else None


def choose_move(
    raw_state: object,
    player: int,
    request_moves: list[Move],
    profile: AiProfile,
    prior_fn: PriorFn | None = None,
    rng: random.Random | None = None,
) -> MoveChoice:
    """
    Pick an index into `request_moves` (the backend's legal list). Only moves the Python
    engine also considers legal are searched; raises InvalidStateError on a bad state.
    """
    started = time.perf_counter()
    chooser = rng or random.Random()
    state = state_from_json(raw_state)
    engine_keys = {move_key(m) for m in legal_moves(state, player)}
    usable = [i for i, m in enumerate(request_moves) if move_key(m) in engine_keys]
    if not usable:
        fallback = select_move_index(request_moves, state, player)
        return MoveChoice(fallback or 0, SearchSource.HEURISTIC)
    if len(usable) == 1:
        return MoveChoice(usable[0], SearchSource.FORCED)
    moves = [request_moves[i] for i in usable]
    best = select_move_index(moves, state, player) or 0
    # Skipping an available foundation play is a Tonj, so never search or blunder here.
    if has_foundation_play(state, player):
        return MoveChoice(usable[best], SearchSource.RULE)
    root = _root_indices(state, player, moves)
    if chooser.random() < profile.mistake_rate:
        mistake = _mistake(chooser, root, best)
        if mistake is not None:
            return MoveChoice(usable[mistake], SearchSource.MISTAKE)
    if len(root) == 1:
        return MoveChoice(usable[root[0]], SearchSource.RULE)
    root_moves = [moves[i] for i in root]
    priors = prior_fn(state, player, root_moves) if prior_fn is not None else None
    deadline = started + profile.time_budget_s
    picked, iterations = run_search(state, player, root_moves, profile, chooser, priors, deadline)
    if iterations == 0:
        return MoveChoice(usable[best], SearchSource.HEURISTIC, 0, time.perf_counter() - started)
    source = SearchSource.ISMCTS_MODEL if priors is not None else SearchSource.ISMCTS
    elapsed = time.perf_counter() - started
    return MoveChoice(usable[root[picked]], source, iterations, elapsed)
