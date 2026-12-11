#!/usr/bin/env python3
"""
Play AI profiles against each other (or the plain heuristic) and report win rates.

    uv run python benchmark.py --a hard --b heuristic -n 20 --budget-scale 0.25
"""

from __future__ import annotations

import argparse
import logging
import random
import sys
from dataclasses import replace

from game_engine import DEFAULT_MAX_MOVES, Policy, by_seat, run_game
from heuristic import select_move_index
from ismcts import choose_move
from moves import GameState, Move
from profiles import AiProfile, load_profiles

log = logging.getLogger("benchmark")
HEURISTIC = "heuristic"


def make_policy(
    name: str, profiles: dict[str, AiProfile], budget_scale: float, mistakes: bool, seed: int
) -> Policy:
    if name == HEURISTIC:
        return select_move_index
    profile = profiles[name]
    scaled = replace(profile, time_budget_s=profile.time_budget_s * budget_scale)
    if not mistakes:
        scaled = replace(scaled, mistake_rate=0.0)
    rng = random.Random(seed)

    def policy(legal: list[Move], state: GameState, player: int, _recent: set[str]) -> int:
        return choose_move(state, player, legal, scaled, rng=rng).move_index

    return policy


def play_match(
    name_a: str, name_b: str, games: int, budget_scale: float, mistakes: bool, max_moves: int
) -> dict[str, int]:
    profiles = load_profiles()
    tally = {name_a: 0, name_b: 0, "unfinished": 0}
    for game in range(games):
        # Alternate seats so neither side keeps the first-player advantage.
        seat_names = (name_a, name_b) if game % 2 == 0 else (name_b, name_a)
        seats = [
            make_policy(n, profiles, budget_scale, mistakes, game * 2 + i) for i, n in enumerate(seat_names)
        ]

        result = run_game(
            select_move_fn=by_seat(seats), max_moves=max_moves, rng=random.Random(10_000 + game)
        )
        label = "unfinished" if result.winner is None else seat_names[result.winner]
        tally[label] += 1
        log.info("game %d/%d: winner=%s moves=%d", game + 1, games, label, result.moves)
    return tally


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--a", default="hard", help="profile name or 'heuristic'")
    ap.add_argument("--b", default=HEURISTIC, help="profile name or 'heuristic'")
    ap.add_argument("--games", "-n", type=int, default=20)
    ap.add_argument("--budget-scale", type=float, default=1.0, help="multiply every profile's time budget")
    ap.add_argument("--max-moves", type=int, default=DEFAULT_MAX_MOVES)
    ap.add_argument("--no-mistakes", action="store_true", help="set every mistake_rate to 0")
    args = ap.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(message)s")
    if args.a == args.b:
        log.error("--a and --b must differ")
        return 2
    tally = play_match(args.a, args.b, args.games, args.budget_scale, not args.no_mistakes, args.max_moves)
    print(tally)
    return 0


if __name__ == "__main__":
    sys.exit(main())
