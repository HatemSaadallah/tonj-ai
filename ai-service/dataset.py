"""
Compact on-disk format for imitation-learning data.

A dataset is a directory of compressed `.npz` shards. Each shard holds, per position:
the encoded state, a slice of the flat move-feature matrix (one row per legal move),
the expert's move index, the outcome for the player to move and the game id.
"""

from __future__ import annotations

import logging
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np

from encoding import MOVE_DIM, STATE_DIM

log = logging.getLogger(__name__)
SHARD_GLOB = "shard_*.npz"
# Features are one-hots and small fractions, so half precision loses nothing useful.
STORAGE_DTYPE = np.float16


@dataclass
class GameSamples:
    """Positions recorded from one game (outcome filled in once the game ends)."""

    states: list[np.ndarray] = field(default_factory=list)
    move_blocks: list[np.ndarray] = field(default_factory=list)
    expert_idx: list[int] = field(default_factory=list)
    players: list[int] = field(default_factory=list)

    def add(self, state_vec: np.ndarray, move_vecs: np.ndarray, expert: int, player: int) -> None:
        self.states.append(state_vec.astype(STORAGE_DTYPE))
        self.move_blocks.append(move_vecs.astype(STORAGE_DTYPE))
        self.expert_idx.append(expert)
        self.players.append(player)

    def __len__(self) -> int:
        return len(self.states)


@dataclass
class SampleArrays:
    states: np.ndarray
    move_vecs: np.ndarray
    move_offsets: np.ndarray
    expert_idx: np.ndarray
    outcome: np.ndarray
    game_id: np.ndarray

    def __len__(self) -> int:
        return int(self.states.shape[0])


def outcome_for(player: int, winner: int | None) -> int:
    if winner is None:
        return 0
    return 1 if winner == player else -1


def _empty_arrays() -> SampleArrays:
    return SampleArrays(
        states=np.zeros((0, STATE_DIM), dtype=STORAGE_DTYPE),
        move_vecs=np.zeros((0, MOVE_DIM), dtype=STORAGE_DTYPE),
        move_offsets=np.zeros(1, dtype=np.int64),
        expert_idx=np.zeros(0, dtype=np.int16),
        outcome=np.zeros(0, dtype=np.int8),
        game_id=np.zeros(0, dtype=np.int32),
    )


def concat_arrays(parts: list[SampleArrays]) -> SampleArrays:
    parts = [p for p in parts if len(p)]
    if not parts:
        return _empty_arrays()
    offsets = [np.zeros(1, dtype=np.int64)]
    base = 0
    for part in parts:
        offsets.append(part.move_offsets[1:] + base)
        base += int(part.move_offsets[-1])
    return SampleArrays(
        states=np.concatenate([p.states for p in parts]),
        move_vecs=np.concatenate([p.move_vecs for p in parts]),
        move_offsets=np.concatenate(offsets),
        expert_idx=np.concatenate([p.expert_idx for p in parts]),
        outcome=np.concatenate([p.outcome for p in parts]),
        game_id=np.concatenate([p.game_id for p in parts]),
    )


def game_to_arrays(samples: GameSamples, winner: int | None, game_id: int) -> SampleArrays:
    if not len(samples):
        return _empty_arrays()
    counts = np.array([block.shape[0] for block in samples.move_blocks], dtype=np.int64)
    return SampleArrays(
        states=np.stack(samples.states),
        move_vecs=np.concatenate(samples.move_blocks),
        move_offsets=offsets_from_counts(counts),
        expert_idx=np.array(samples.expert_idx, dtype=np.int16),
        outcome=np.array([outcome_for(p, winner) for p in samples.players], dtype=np.int8),
        game_id=np.full(len(samples), game_id, dtype=np.int32),
    )


class ShardWriter:
    """Buffers games and writes a compressed shard every `games_per_shard` games."""

    def __init__(self, directory: Path, games_per_shard: int, overwrite: bool = False):
        self.directory = directory
        self.games_per_shard = games_per_shard
        self.pending: list[SampleArrays] = []
        self.shards_written = 0
        self.samples_written = 0
        directory.mkdir(parents=True, exist_ok=True)
        existing = sorted(directory.glob(SHARD_GLOB))
        # Old shards would be loaded together with the new ones and share their game ids.
        if existing and not overwrite:
            raise FileExistsError(f"{directory} already holds {len(existing)} shards")
        for path in existing:
            path.unlink()

    def add_game(self, arrays: SampleArrays) -> None:
        self.pending.append(arrays)
        if len(self.pending) >= self.games_per_shard:
            self.flush()

    def flush(self) -> None:
        merged = concat_arrays(self.pending)
        self.pending = []
        if not len(merged):
            return
        path = self.directory / f"shard_{self.shards_written:05d}.npz"
        np.savez_compressed(
            path,
            states=merged.states,
            move_vecs=merged.move_vecs,
            move_offsets=merged.move_offsets,
            expert_idx=merged.expert_idx,
            outcome=merged.outcome,
            game_id=merged.game_id,
        )
        self.shards_written += 1
        self.samples_written += len(merged)
        log.info("wrote %s (%d positions)", path, len(merged))


def load_dataset(directory: Path, max_samples: int | None = None) -> SampleArrays:
    parts: list[SampleArrays] = []
    total = 0
    for path in sorted(directory.glob(SHARD_GLOB)):
        with np.load(path) as shard:
            arrays = SampleArrays(**{name: shard[name] for name in shard.files})
        if arrays.states.shape[1] != STATE_DIM or arrays.move_vecs.shape[1] != MOVE_DIM:
            raise ValueError(f"{path} was written with a different encoding; regenerate the data")
        parts.append(arrays)
        total += len(arrays)
        if max_samples is not None and total >= max_samples:
            break
    data = concat_arrays(parts)
    if max_samples is not None and len(data) > max_samples:
        data = take(data, np.arange(max_samples))
    return data


def take(data: SampleArrays, indices: np.ndarray) -> SampleArrays:
    """Subset of positions, with their move rows copied and offsets rebuilt."""
    starts = data.move_offsets[indices]
    ends = data.move_offsets[indices + 1]
    rows = (
        np.concatenate([np.arange(s, e) for s, e in zip(starts, ends, strict=True)]) if len(indices) else []
    )
    counts = ends - starts
    return SampleArrays(
        states=data.states[indices],
        move_vecs=data.move_vecs[np.asarray(rows, dtype=np.int64)],
        move_offsets=offsets_from_counts(counts),
        expert_idx=data.expert_idx[indices],
        outcome=data.outcome[indices],
        game_id=data.game_id[indices],
    )


def offsets_from_counts(counts: np.ndarray) -> np.ndarray:
    """Start offsets of consecutive blocks of `counts` rows, plus the total at the end."""
    return np.concatenate([np.zeros(1, dtype=np.int64), np.cumsum(counts)])


def pad_moves(
    move_vecs: np.ndarray, move_offsets: np.ndarray, indices: np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """(B, M_max, MOVE_DIM) float32 move tensor and (B, M_max) bool mask for `indices`."""
    counts = move_offsets[indices + 1] - move_offsets[indices]
    width = int(counts.max()) if len(indices) else 0
    padded = np.zeros((len(indices), width, move_vecs.shape[1]), dtype=np.float32)
    mask = np.zeros((len(indices), width), dtype=bool)
    for row, (start, count) in enumerate(zip(move_offsets[indices], counts, strict=True)):
        padded[row, :count] = move_vecs[start : start + count]
        mask[row, :count] = True
    return padded, mask
