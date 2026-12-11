#!/usr/bin/env python3
"""
Generate imitation-learning data from heuristic self-play.

Writes compressed shards of (state_vec, move_vecs, expert_idx, outcome) to a directory
(see dataset.py). Positions with a single legal move are skipped unless --keep-forced.

    uv run python generate_data.py -n 5000 -o data/training
"""

from __future__ import annotations

import argparse
import logging
import os
import random
import sys
from concurrent.futures import FIRST_COMPLETED, Future, ProcessPoolExecutor, wait
from dataclasses import dataclass
from pathlib import Path

from dataset import GameSamples, SampleArrays, ShardWriter, game_to_arrays
from encoding import encode_moves, encode_state
from game_engine import DEFAULT_MAX_MOVES, run_game
from moves import GameState, Move

log = logging.getLogger("generate_data")
# Bound on in-flight futures per worker, so finished games are written, not hoarded.
IN_FLIGHT_PER_WORKER = 4
WORKER_ERRORS = (RuntimeError, ValueError, KeyError, IndexError)


@dataclass(frozen=True)
class GameJob:
    game_id: int
    seed: int
    max_moves: int
    keep_forced: bool


@dataclass
class GameOutcome:
    game_id: int
    winner: int | None
    moves: int
    capped: bool
    arrays: SampleArrays


@dataclass
class RunStats:
    completed: int = 0
    errors: int = 0
    finished: int = 0
    capped: int = 0
    total_moves: int = 0

    def record(self, outcome: GameOutcome) -> None:
        self.completed += 1
        self.total_moves += outcome.moves
        if outcome.winner is not None:
            self.finished += 1
        if outcome.capped:
            self.capped += 1


def play_one(job: GameJob) -> GameOutcome:
    samples = GameSamples()

    def record(state: GameState, legal: list[Move], expert: int, player: int) -> None:
        if len(legal) > 1 or job.keep_forced:
            samples.add(encode_state(state, player), encode_moves(legal, state, player), expert, player)

    result = run_game(max_moves=job.max_moves, rng=random.Random(job.seed), on_step=record)
    arrays = game_to_arrays(samples, result.winner, job.game_id)
    return GameOutcome(job.game_id, result.winner, result.moves, result.capped, arrays)


def _collect(future: Future[GameOutcome], stats: RunStats, writer: ShardWriter) -> None:
    try:
        outcome = future.result()
    except WORKER_ERRORS:
        stats.errors += 1
        log.exception("game failed")
        return
    stats.record(outcome)
    writer.add_game(outcome.arrays)


def generate(args: argparse.Namespace, workers: int) -> RunStats:
    stats = RunStats()
    writer = ShardWriter(Path(args.output), args.games_per_shard, args.overwrite)
    jobs = (GameJob(i, args.seed + i, args.max_moves, args.keep_forced) for i in range(args.games))
    window = workers * IN_FLIGHT_PER_WORKER
    with ProcessPoolExecutor(max_workers=workers) as pool:
        pending: set[Future[GameOutcome]] = set()
        for job in jobs:
            pending.add(pool.submit(play_one, job))
            if len(pending) < window:
                continue
            done, pending = wait(pending, return_when=FIRST_COMPLETED)
            for future in done:
                _collect(future, stats, writer)
            if stats.completed and stats.completed % 100 == 0:
                log.info("%d/%d games done", stats.completed, args.games)
        for future in wait(pending).done:
            _collect(future, stats, writer)
    writer.flush()
    log.info(
        "wrote %d positions in %d shards to %s", writer.samples_written, writer.shards_written, args.output
    )
    return stats


def report(stats: RunStats, requested: int) -> None:
    done = max(stats.completed, 1)
    log.info(
        "games: %d requested, %d completed, %d errors | winner %.1f%% | move cap %.1f%% | avg moves %.1f",
        requested,
        stats.completed,
        stats.errors,
        100.0 * stats.finished / done,
        100.0 * stats.capped / done,
        stats.total_moves / done,
    )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--games", "-n", type=int, default=1000)
    ap.add_argument("--output", "-o", default="data/training", help="output directory for shards")
    ap.add_argument("--max-moves", type=int, default=DEFAULT_MAX_MOVES, help="move cap per game")
    ap.add_argument("--workers", "-j", type=int, default=None, help="default: CPU count - 1")
    ap.add_argument("--games-per-shard", type=int, default=200)
    ap.add_argument("--seed", type=int, default=0, help="game i uses seed + i")
    ap.add_argument("--keep-forced", action="store_true", help="also store single-move positions")
    ap.add_argument("--overwrite", action="store_true", help="delete shards already in --output first")
    args = ap.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    workers = args.workers or max(1, (os.cpu_count() or 2) - 1)
    try:
        stats = generate(args, workers)
    except FileExistsError as err:
        log.error("%s; pass --overwrite to replace them or choose another --output", err)
        return 2
    report(stats, args.games)
    if stats.completed == 0:
        log.error("every game failed")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
