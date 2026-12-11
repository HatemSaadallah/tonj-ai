#!/usr/bin/env python3
"""
Self-play PPO for the Tonj actor-critic.

Each update plays `--games` self-play games, sampling moves from the tempered policy
softmax(logits / T) and storing log-probabilities of exactly that distribution. The PPO
loss recomputes them with the same temperature, so the importance ratio is on-policy.
Advantages are Monte-Carlo outcomes minus the value baseline, normalised per update.

    uv run python train_selfplay.py --from-checkpoint models/tonj_policy.pt -o models/tonj_policy.pt
"""

from __future__ import annotations

import argparse
import logging
import random
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
import torch
import torch.nn.functional as F

from dataset import offsets_from_counts, outcome_for, pad_moves
from encoding import MOVE_DIM, STATE_DIM, encode_moves, encode_state
from game_engine import DEFAULT_MAX_MOVES, Policy, by_seat, run_game
from heuristic import select_move_index
from model import TonjActorCritic, load_checkpoint, save_checkpoint
from moves import GameState, Move

log = logging.getLogger("train_selfplay")


@dataclass
class Rollouts:
    """Flat buffers of decision points (positions with more than one legal move)."""

    states: list[np.ndarray] = field(default_factory=list)
    move_blocks: list[np.ndarray] = field(default_factory=list)
    actions: list[int] = field(default_factory=list)
    log_probs: list[float] = field(default_factory=list)
    players: list[int] = field(default_factory=list)
    returns: list[float] = field(default_factory=list)

    def __len__(self) -> int:
        return len(self.actions)


@dataclass
class UpdateBatch:
    states: torch.Tensor
    moves: torch.Tensor
    mask: torch.Tensor
    actions: torch.Tensor
    old_log_probs: torch.Tensor
    returns: torch.Tensor
    advantages: torch.Tensor


def sampling_policy(
    model: TonjActorCritic, temperature: float, buffer: Rollouts, rng: torch.Generator
) -> Policy:
    def policy(legal: list[Move], state: GameState, player: int, _recent: set[str]) -> int:
        if len(legal) == 1:
            return 0
        state_vec = encode_state(state, player)
        move_vecs = encode_moves(legal, state, player)
        with torch.inference_mode():
            logits, _ = model.score_moves(torch.from_numpy(state_vec), torch.from_numpy(move_vecs))
            log_probs = F.log_softmax(logits / temperature, dim=0)
            action = int(torch.multinomial(log_probs.exp(), 1, generator=rng).item())
        buffer.states.append(state_vec)
        buffer.move_blocks.append(move_vecs)
        buffer.actions.append(action)
        buffer.log_probs.append(float(log_probs[action]))
        buffer.players.append(player)
        return action

    return policy


def greedy_policy(model: TonjActorCritic) -> Policy:
    def policy(legal: list[Move], state: GameState, player: int, _recent: set[str]) -> int:
        if len(legal) == 1:
            return 0
        state_vec = torch.from_numpy(encode_state(state, player))
        move_vecs = torch.from_numpy(encode_moves(legal, state, player))
        with torch.inference_mode():
            logits, _ = model.score_moves(state_vec, move_vecs)
        return int(logits.argmax().item())

    return policy


def collect(
    model: TonjActorCritic, args: argparse.Namespace, seed: int, torch_rng: torch.Generator
) -> Rollouts:
    model.eval()
    buffer = Rollouts()
    winners: list[int | None] = []
    for game in range(args.games):
        start = len(buffer)
        policy = sampling_policy(model, args.temperature, buffer, torch_rng)
        result = run_game(select_move_fn=policy, max_moves=args.max_moves, rng=random.Random(seed + game))
        winners.append(result.winner)
        buffer.returns.extend(float(outcome_for(p, result.winner)) for p in buffer.players[start:])
    finished = sum(w is not None for w in winners)
    log.info("collected %d decisions from %d games (%d finished)", len(buffer), args.games, finished)
    return buffer


def to_batch(buffer: Rollouts, model: TonjActorCritic, device: torch.device) -> UpdateBatch:
    counts = np.array([b.shape[0] for b in buffer.move_blocks], dtype=np.int64)
    offsets = offsets_from_counts(counts)
    moves, mask = pad_moves(np.concatenate(buffer.move_blocks), offsets, np.arange(len(buffer)))
    states = torch.from_numpy(np.stack(buffer.states)).to(device)
    moves_t = torch.from_numpy(moves).to(device)
    mask_t = torch.from_numpy(mask).to(device)
    returns = torch.tensor(buffer.returns, dtype=torch.float32, device=device)
    with torch.no_grad():
        _, values = model(states, moves_t, mask_t)
    advantages = returns - values
    # Population std: a single decision normalises to 0 instead of NaN.
    advantages = (advantages - advantages.mean()) / (advantages.std(correction=0) + 1e-8)
    return UpdateBatch(
        states=states,
        moves=moves_t,
        mask=mask_t,
        actions=torch.tensor(buffer.actions, dtype=torch.int64, device=device),
        old_log_probs=torch.tensor(buffer.log_probs, dtype=torch.float32, device=device),
        returns=returns,
        advantages=advantages,
    )


def ppo_loss(
    model: TonjActorCritic, batch: UpdateBatch, idx: torch.Tensor, args: argparse.Namespace
) -> torch.Tensor:
    logits, values = model(batch.states[idx], batch.moves[idx], batch.mask[idx])
    log_probs = F.log_softmax(logits / args.temperature, dim=1)
    new_log_probs = log_probs.gather(1, batch.actions[idx].unsqueeze(1)).squeeze(1)
    ratio = torch.exp(new_log_probs - batch.old_log_probs[idx])
    advantages = batch.advantages[idx]
    clipped = torch.clamp(ratio, 1.0 - args.clip, 1.0 + args.clip)
    policy_loss = -torch.min(ratio * advantages, clipped * advantages).mean()
    value_loss = F.mse_loss(values, batch.returns[idx])
    probs = log_probs.exp()
    entropy = -(probs * log_probs).masked_fill(~batch.mask[idx], 0.0).sum(dim=1).mean()
    return policy_loss + args.value_coef * value_loss - args.entropy_coef * entropy


def update(
    model: TonjActorCritic, optimizer: torch.optim.Optimizer, batch: UpdateBatch, args: argparse.Namespace
) -> float:
    model.train()
    total = 0.0
    steps = 0
    size = batch.states.shape[0]
    for _ in range(args.ppo_epochs):
        order = torch.randperm(size, device=batch.states.device)
        for start in range(0, size, args.minibatch_size):
            loss = ppo_loss(model, batch, order[start : start + args.minibatch_size], args)
            optimizer.zero_grad()
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), args.max_grad_norm)
            optimizer.step()
            total += loss.item()
            steps += 1
    return total / max(steps, 1)


def win_rate_vs_heuristic(model: TonjActorCritic, games: int, max_moves: int, seed: int) -> float:
    model.eval()
    learner = greedy_policy(model)
    wins = 0
    for game in range(games):
        learner_seat = game % 2
        seats: list[Policy] = [select_move_index, select_move_index]
        seats[learner_seat] = learner
        result = run_game(select_move_fn=by_seat(seats), max_moves=max_moves, rng=random.Random(seed + game))
        wins += int(result.winner == learner_seat)
    return wins / max(games, 1)


def parse_args() -> argparse.Namespace:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--output", "-o", default="models/tonj_policy.pt")
    ap.add_argument("--from-checkpoint", default=None, help="schema-v2 checkpoint to continue from")
    ap.add_argument("--games", "-n", type=int, default=32, help="self-play games per update")
    ap.add_argument("--updates", "-u", type=int, default=100)
    ap.add_argument("--lr", type=float, default=3e-4)
    ap.add_argument("--temperature", type=float, default=1.0, help="sampling temperature (fixed)")
    ap.add_argument("--clip", type=float, default=0.2)
    ap.add_argument("--ppo-epochs", type=int, default=4)
    ap.add_argument("--minibatch-size", type=int, default=512)
    ap.add_argument("--value-coef", type=float, default=0.5)
    ap.add_argument("--entropy-coef", type=float, default=0.01)
    ap.add_argument("--max-grad-norm", type=float, default=0.5)
    ap.add_argument("--max-moves", type=int, default=DEFAULT_MAX_MOVES)
    ap.add_argument("--eval-every", type=int, default=10, help="updates between evaluations")
    ap.add_argument("--eval-games", type=int, default=20)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    return ap.parse_args()


def initial_model(args: argparse.Namespace) -> TonjActorCritic:
    if args.from_checkpoint:
        log.info("continuing from %s", args.from_checkpoint)
        return load_checkpoint(Path(args.from_checkpoint), "cpu")
    return TonjActorCritic(STATE_DIM, MOVE_DIM)


def train(args: argparse.Namespace) -> int:
    random.seed(args.seed)
    np.random.seed(args.seed)
    torch.manual_seed(args.seed)
    torch_rng = torch.Generator().manual_seed(args.seed)
    device = torch.device(args.device)
    # Games are played on the CPU copy; updates run on `device`.
    actor = initial_model(args)
    learner = TonjActorCritic(STATE_DIM, MOVE_DIM, actor.hidden_dim).to(device)
    learner.load_state_dict(actor.state_dict())
    optimizer = torch.optim.Adam(learner.parameters(), lr=args.lr)
    best_win_rate = -1.0
    for step in range(1, args.updates + 1):
        buffer = collect(actor, args, args.seed + step * args.games * 7, torch_rng)
        if len(buffer) == 0:
            log.warning("update %d: no decision points collected", step)
            continue
        loss = update(learner, optimizer, to_batch(buffer, learner, device), args)
        actor.load_state_dict({k: v.cpu() for k, v in learner.state_dict().items()})
        log.info("update %d/%d loss %.4f", step, args.updates, loss)
        if step % args.eval_every == 0 or step == args.updates:
            win_rate = win_rate_vs_heuristic(actor, args.eval_games, args.max_moves, 1_000_000 + step)
            log.info("update %d: win rate vs heuristic %.1f%%", step, 100 * win_rate)
            if win_rate > best_win_rate:
                best_win_rate = win_rate
                meta = {"trainer": "ppo_selfplay", "update": step, "win_rate_vs_heuristic": win_rate}
                meta |= {"seed": args.seed, "created_unix": int(time.time())}
                save_checkpoint(actor, Path(args.output), meta)
                log.info("saved checkpoint to %s", args.output)
    return 0


def main() -> int:
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(message)s")
    return train(parse_args())


if __name__ == "__main__":
    sys.exit(main())
