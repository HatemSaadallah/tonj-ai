#!/usr/bin/env python3
"""
Self-play reinforcement learning for Tonj.
The model plays against itself and improves from win/loss outcomes (REINFORCE).
"""
from __future__ import annotations

import argparse
import copy
import sys
from pathlib import Path

import torch
import torch.nn.functional as F

sys.path.insert(0, str(Path(__file__).resolve().parent))
from encoding import encode_state, legal_mask
from game_engine import new_game, legal_moves, apply_move
from model import TonjPolicy


ACTION_DIM = 256


def run_self_play_game(model: TonjPolicy, device: torch.device, temperature: float):
    """
    Run one game with the policy sampling moves. Returns trajectory of
    (state_vec, action_idx, log_prob, outcome, mask) for REINFORCE.
    """
    state = new_game(13)
    trajectory = []  # (state_vec, action_idx, log_prob)
    max_turns = 2000

    for _ in range(max_turns):
        if state.get("status") != "InProgress":
            break
        player = state["turn_player"]
        legal = legal_moves(state, player)
        if not legal:
            break

        state_vec = encode_state(state)
        mask = legal_mask(legal)
        if len(mask) < ACTION_DIM:
            mask = list(mask) + [0.0] * (ACTION_DIM - len(mask))
        else:
            mask = mask[:ACTION_DIM]

        x = torch.tensor(state_vec, dtype=torch.float32, device=device).unsqueeze(0)
        mask_t = torch.tensor(mask, dtype=torch.float32, device=device).unsqueeze(0)
        num_legal = min(len(legal), ACTION_DIM)

        with torch.no_grad():
            logits = model(x)
            logits = logits.masked_fill(mask_t < 0.5, -1e9)
            logits_valid = logits[:, :num_legal]
            probs = F.softmax(logits_valid / max(temperature, 1e-6), dim=1)
            dist = torch.distributions.Categorical(probs)
            action_idx = dist.sample().item()
            log_prob = dist.log_prob(torch.tensor(action_idx, device=device)).item()

        mv = legal[action_idx]
        trajectory.append((state_vec, action_idx, log_prob, player, mask))
        if not apply_move(state, player, mv):
            break

    # Compute outcome for each step
    winner = None
    if state.get("last_event") and isinstance(state["last_event"], dict) and "GameEnd" in state["last_event"]:
        winner = state["last_event"]["GameEnd"].get("winner")
    outcome = 1.0 if winner == 0 else (-1.0 if winner == 1 else 0.0)

    result = []
    for state_vec, action_idx, log_prob, player, mask in trajectory:
        traj_outcome = outcome if player == 0 else -outcome
        result.append((state_vec, action_idx, log_prob, traj_outcome, mask))
    return result, winner


def train():
    ap = argparse.ArgumentParser()
    ap.add_argument("--output", "-o", type=str, default="models/tonj_policy.pt")
    ap.add_argument("--from-checkpoint", type=str, default=None,
                    help="Load model to continue (e.g. models/tonj_policy.pt from BC training)")
    ap.add_argument("--games", "-n", type=int, default=100, help="Games per update")
    ap.add_argument("--updates", "-u", type=int, default=100, help="Number of REINFORCE updates")
    ap.add_argument("--lr", type=float, default=1e-4)
    ap.add_argument("--temperature", type=float, default=0.8, help="Sampling temperature (higher = more exploration)")
    ap.add_argument("--temp-decay", type=float, default=0.999, help="Temperature decay per update")
    args = ap.parse_args()

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    print(f"Using device: {device}", file=sys.stderr)

    model = TonjPolicy(state_dim=425, action_dim=ACTION_DIM)
    if args.from_checkpoint and Path(args.from_checkpoint).exists():
        try:
            state_dict = torch.load(args.from_checkpoint, map_location=device, weights_only=True)
        except TypeError:
            state_dict = torch.load(args.from_checkpoint, map_location=device)
        model.load_state_dict(state_dict)
        print(f"Loaded from {args.from_checkpoint}", file=sys.stderr)
    model = model.to(device)
    opt = torch.optim.Adam(model.parameters(), lr=args.lr)

    Path(args.output).parent.mkdir(parents=True, exist_ok=True)

    temp = args.temperature
    for update in range(args.updates):
        model.train()
        all_trajectories = []
        wins_p0 = 0
        wins_p1 = 0
        for g in range(args.games):
            traj, winner = run_self_play_game(model, device, temp)
            all_trajectories.append(traj)
            if winner == 0:
                wins_p0 += 1
            elif winner == 1:
                wins_p1 += 1

        # REINFORCE: loss = -E[outcome * log pi(a|s)]
        opt.zero_grad()
        loss_terms = []
        for traj in all_trajectories:
            for state_vec, action_idx, log_prob, outcome, mask in traj:
                if action_idx >= ACTION_DIM:
                    action_idx = 0
                x = torch.tensor(state_vec, dtype=torch.float32, device=device).unsqueeze(0)
                mask_t = torch.tensor(mask, dtype=torch.float32, device=device).unsqueeze(0)
                logits = model(x)
                logits = logits.masked_fill(mask_t < 0.5, -1e9)
                log_probs = F.log_softmax(logits, dim=1)
                lp = log_probs[0, action_idx]
                # Minimize -outcome * log_prob to maximize expected return
                loss_terms.append(-outcome * lp)

        if loss_terms:
            loss = torch.stack(loss_terms).mean()
            loss.backward()
            opt.step()
            avg_loss = loss.item()
        else:
            avg_loss = 0.0
        print(f"Update {update+1}/{args.updates} loss={avg_loss:.4f} wins_p0={wins_p0} wins_p1={wins_p1} temp={temp:.3f}")
        temp *= args.temp_decay

        if (update + 1) % 10 == 0:
            torch.save(model.state_dict(), args.output)
            print(f"  Saved to {args.output}")

    torch.save(model.state_dict(), args.output)
    print(f"Saved to {args.output}")


if __name__ == "__main__":
    train()
