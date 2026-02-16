#!/usr/bin/env python3
"""
Generate training data by running games with the heuristic expert.
Output: NDJSON with (state_encoding, legal_mask, expert_idx, outcome) per step.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
from concurrent.futures import ProcessPoolExecutor, as_completed
from pathlib import Path

from encoding import encode_state, legal_mask  # legal_mask uses max_actions=256
from game_engine import run_game


def _run_one_game(_: int) -> tuple[list, int | None]:
    """Run a single game. Returns (trajectory, winner). For ProcessPoolExecutor."""
    _, trajectory, winner = run_game()
    return trajectory, winner


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", "-n", type=int, default=1000, help="Number of games to run")
    ap.add_argument("--output", "-o", type=str, default="data/training.ndjson", help="Output file")
    ap.add_argument("--max-moves", type=int, default=2000, help="Max moves per game (safety)")
    ap.add_argument("--workers", "-j", type=int, default=None, help="Parallel workers (default: CPU count - 1)")
    args = ap.parse_args()

    workers = args.workers or max(1, (os.cpu_count() or 4) - 1)
    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    total_samples = 0
    games_done = 0
    errors = 0

    with open(out_path, "w") as f:
        with ProcessPoolExecutor(max_workers=workers) as executor:
            futures = {executor.submit(_run_one_game, i): i for i in range(args.games)}
            for future in as_completed(futures):
                try:
                    trajectory, _ = future.result()
                    for state, legal_moves, expert_idx, outcome in trajectory:
                        state_vec = encode_state(state)
                        mask = legal_mask(legal_moves)
                        if expert_idx >= 256:
                            expert_idx = 0
                        obj = {
                            "state": state_vec.tolist(),
                            "legal_mask": mask.tolist()[:256],
                            "expert_idx": min(expert_idx, 255),
                            "outcome": outcome,
                        }
                        f.write(json.dumps(obj) + "\n")
                        total_samples += 1
                    games_done += 1
                    if games_done % 100 == 0:
                        print(f"Game {games_done}/{args.games} ...", file=sys.stderr)
                except Exception as e:
                    errors += 1
                    print(f"Game error: {e}", file=sys.stderr)

    print(f"Wrote {total_samples} samples from {games_done} games ({errors} errors) to {out_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
