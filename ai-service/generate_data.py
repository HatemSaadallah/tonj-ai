#!/usr/bin/env python3
"""
Generate training data by running games with the heuristic expert.
Output: NDJSON with (state_encoding, legal_mask, expert_idx, outcome) per step.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from encoding import encode_state, legal_mask  # legal_mask uses max_actions=256
from game_engine import run_game


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", "-n", type=int, default=1000, help="Number of games to run")
    ap.add_argument("--output", "-o", type=str, default="data/training.ndjson", help="Output file")
    ap.add_argument("--max-moves", type=int, default=2000, help="Max moves per game (safety)")
    args = ap.parse_args()

    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    total_samples = 0
    with open(out_path, "w") as f:
        for g in range(args.games):
            if g > 0 and g % 100 == 0:
                print(f"Game {g}/{args.games} ...", file=sys.stderr)
            try:
                _, trajectory, winner = run_game()
            except Exception as e:
                print(f"Game {g} error: {e}", file=sys.stderr)
                continue
            for state, legal_moves, expert_idx, outcome in trajectory:
                state_vec = encode_state(state)
                mask = legal_mask(legal_moves)
                # Store as list for JSON; mask as list
                # Truncate to 256 actions (model output dim)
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

    print(f"Wrote {total_samples} samples to {out_path}", file=sys.stderr)


if __name__ == "__main__":
    main()
