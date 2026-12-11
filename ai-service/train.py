#!/usr/bin/env python3
"""
Behavioural cloning for the Tonj actor-critic from generate_data.py shards.

The policy head learns the expert's move (cross-entropy over that position's legal
moves); the value head learns the game outcome. Data is split 90/10 by game.

    uv run python train.py --data data/training -o models/tonj_policy.pt --epochs 10
"""

from __future__ import annotations

import argparse
import logging
import random
import sys
import time
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import torch
import torch.nn.functional as F

from dataset import SampleArrays, load_dataset, pad_moves
from model import TonjActorCritic, save_checkpoint

log = logging.getLogger("train")
# Imitate moves from lost games less strongly than moves from won games.
LOSS_WEIGHT_FOR_LOST_GAMES = 0.5


@dataclass
class EpochStats:
    policy_loss: float = 0.0
    value_loss: float = 0.0
    correct: int = 0
    samples: int = 0

    @property
    def accuracy(self) -> float:
        return self.correct / max(self.samples, 1)

    def mean(self, total: float) -> float:
        return total / max(self.samples, 1)


def set_seed(seed: int) -> None:
    random.seed(seed)
    np.random.seed(seed)
    torch.manual_seed(seed)


def split_by_game(
    data: SampleArrays, val_fraction: float, rng: np.random.Generator
) -> tuple[np.ndarray, np.ndarray]:
    """Train/validation position indices with whole games on one side, so positions don't leak."""
    games = np.unique(data.game_id)
    rng.shuffle(games)
    val_count = max(1, round(len(games) * val_fraction)) if len(games) > 1 else 0
    val_games = set(games[:val_count].tolist())
    is_val = np.array([g in val_games for g in data.game_id.tolist()], dtype=bool)
    return np.flatnonzero(~is_val), np.flatnonzero(is_val)


def iterate_batches(
    indices: np.ndarray, batch_size: int, rng: np.random.Generator | None
) -> Iterator[np.ndarray]:
    order = indices.copy()
    if rng is not None:
        rng.shuffle(order)
    for start in range(0, len(order), batch_size):
        yield order[start : start + batch_size]


def batch_tensors(data: SampleArrays, idx: np.ndarray, device: torch.device) -> dict[str, torch.Tensor]:
    moves, mask = pad_moves(data.move_vecs, data.move_offsets, idx)
    return {
        "states": torch.from_numpy(data.states[idx].astype(np.float32)).to(device),
        "moves": torch.from_numpy(moves).to(device),
        "mask": torch.from_numpy(mask).to(device),
        "expert": torch.from_numpy(data.expert_idx[idx].astype(np.int64)).to(device),
        "outcome": torch.from_numpy(data.outcome[idx].astype(np.float32)).to(device),
    }


def run_epoch(
    model: TonjActorCritic,
    data: SampleArrays,
    batches: Iterator[np.ndarray],
    device: torch.device,
    value_coef: float,
    optimizer: torch.optim.Optimizer | None,
) -> EpochStats:
    """One pass over `batches`; trains when an optimizer is given, otherwise evaluates."""
    stats = EpochStats()
    model.train(optimizer is not None)
    for idx in batches:
        batch = batch_tensors(data, idx, device)
        with torch.set_grad_enabled(optimizer is not None):
            logits, values = model(batch["states"], batch["moves"], batch["mask"])
            per_sample = F.cross_entropy(logits, batch["expert"], reduction="none")
            weights = torch.where(batch["outcome"] < 0, LOSS_WEIGHT_FOR_LOST_GAMES, 1.0)
            policy_loss = (per_sample * weights).mean()
            value_loss = F.mse_loss(values, batch["outcome"])
            loss = policy_loss + value_coef * value_loss
        if optimizer is not None:
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
        count = len(idx)
        stats.samples += count
        stats.policy_loss += policy_loss.item() * count
        stats.value_loss += value_loss.item() * count
        stats.correct += int((logits.argmax(dim=1) == batch["expert"]).sum().item())
    return stats


def parse_args() -> argparse.Namespace:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", "-d", default="data/training", help="directory of generate_data.py shards")
    ap.add_argument("--output", "-o", default="models/tonj_policy.pt")
    ap.add_argument("--epochs", type=int, default=10)
    ap.add_argument("--batch-size", type=int, default=256)
    ap.add_argument("--lr", type=float, default=1e-3)
    ap.add_argument("--hidden-dim", type=int, default=256)
    ap.add_argument("--value-coef", type=float, default=0.5)
    ap.add_argument("--val-fraction", type=float, default=0.1)
    ap.add_argument("--max-samples", type=int, default=None)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    return ap.parse_args()


def log_epoch(epoch: int, epochs: int, fit: EpochStats, val: EpochStats) -> None:
    log.info(
        "epoch %d/%d train: policy %.4f value %.4f acc %.3f | val: policy %.4f value %.4f acc %.3f",
        epoch,
        epochs,
        fit.mean(fit.policy_loss),
        fit.mean(fit.value_loss),
        fit.accuracy,
        val.mean(val.policy_loss),
        val.mean(val.value_loss),
        val.accuracy,
    )


def checkpoint_metadata(args: argparse.Namespace, epoch: int, val: EpochStats, positions: int) -> dict:
    return {
        "trainer": "behavior_cloning",
        "epoch": epoch,
        "val_accuracy": val.accuracy,
        "val_policy_loss": val.mean(val.policy_loss),
        "seed": args.seed,
        "positions": positions,
        "created_unix": int(time.time()),
    }


def train(args: argparse.Namespace) -> int:
    data_dir = Path(args.data)
    if not data_dir.is_dir():
        log.error("data directory %s not found; run generate_data.py first", data_dir)
        return 1
    set_seed(args.seed)
    rng = np.random.default_rng(args.seed)
    data = load_dataset(data_dir, args.max_samples)
    if len(data) == 0:
        log.error("no positions in %s", data_dir)
        return 1
    train_idx, val_idx = split_by_game(data, args.val_fraction, rng)
    log.info("%d positions: %d train / %d validation", len(data), len(train_idx), len(val_idx))
    device = torch.device(args.device)
    model = TonjActorCritic(hidden_dim=args.hidden_dim).to(device)
    optimizer = torch.optim.Adam(model.parameters(), lr=args.lr)
    if len(val_idx) == 0:
        log.warning("no validation games (need at least 2 games); selecting checkpoints by train accuracy")
    best_accuracy = -1.0
    for epoch in range(1, args.epochs + 1):
        batches = iterate_batches(train_idx, args.batch_size, rng)
        fit = run_epoch(model, data, batches, device, args.value_coef, optimizer)
        val = run_epoch(
            model, data, iterate_batches(val_idx, args.batch_size, None), device, args.value_coef, None
        )
        log_epoch(epoch, args.epochs, fit, val)
        accuracy = val.accuracy if val.samples else fit.accuracy
        if accuracy > best_accuracy:
            best_accuracy = accuracy
            save_checkpoint(model, Path(args.output), checkpoint_metadata(args, epoch, val, len(data)))
            log.info("saved checkpoint to %s (selection acc %.3f)", args.output, accuracy)
    return 0


def main() -> int:
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    return train(parse_args())


if __name__ == "__main__":
    sys.exit(main())
