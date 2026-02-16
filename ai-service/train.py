#!/usr/bin/env python3
"""
Train the Tonj policy network via behavioral cloning.
Reads NDJSON from generate_data.py output.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

import torch
import torch.nn as nn
import torch.nn.functional as F
from torch.utils.data import Dataset, DataLoader

# Add parent for imports
sys.path.insert(0, str(Path(__file__).resolve().parent))
from encoding import encode_state, legal_mask
from model import TonjPolicy


def state_dim() -> int:
    from game_engine import new_game
    s = new_game()
    return len(encode_state(s))


ACTION_DIM = 256


class TonjDataset(Dataset):
    def __init__(self, path: str, max_samples=None, verbose=True):
        self.samples = []
        print("Loading dataset...", file=sys.stderr, flush=True)
        with open(path) as f:
            for i, line in enumerate(f):
                if max_samples and len(self.samples) >= max_samples:
                    break
                if verbose and len(self.samples) > 0 and len(self.samples) % 500_000 == 0:
                    print(f"  Loaded {len(self.samples):,} samples...", file=sys.stderr, flush=True)
                line = line.strip()
                if not line:
                    continue
                try:
                    obj = json.loads(line)
                except json.JSONDecodeError:
                    continue  # skip corrupted/invalid lines
                mask = obj["legal_mask"]
                if len(mask) < ACTION_DIM:
                    mask = mask + [0.0] * (ACTION_DIM - len(mask))
                else:
                    mask = mask[:ACTION_DIM]
                expert_idx = min(obj["expert_idx"], ACTION_DIM - 1)
                outcome = obj.get("outcome", 0)  # +1 win, -1 loss, 0 draw (from that player's view)
                weight = 2.0 if outcome > 0 else (0.3 if outcome < 0 else 1.0)  # prefer winning moves
                self.samples.append({
                    "state": torch.tensor(obj["state"], dtype=torch.float32),
                    "legal_mask": torch.tensor(mask, dtype=torch.float32),
                    "expert_idx": expert_idx,
                    "weight": weight,
                })
        print(f"Loaded {len(self.samples):,} samples total.", file=sys.stderr, flush=True)

    def __len__(self):
        return len(self.samples)

    def __getitem__(self, idx):
        s = self.samples[idx]
        return s["state"], s["legal_mask"], s["expert_idx"], s["weight"]


def train():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", "-d", type=str, default="data/training.ndjson")
    ap.add_argument("--output", "-o", type=str, default="models/tonj_policy.pt")
    ap.add_argument("--epochs", type=int, default=10)
    ap.add_argument("--batch-size", type=int, default=64)
    ap.add_argument("--lr", type=float, default=1e-3)
    ap.add_argument("--max-samples", type=int, default=None)
    ap.add_argument("--action-dim", type=int, default=ACTION_DIM)
    args = ap.parse_args()

    data_path = Path(args.data)
    if not data_path.exists():
        print(f"Data file not found: {data_path}", file=sys.stderr)
        print("Run: python generate_data.py -n 5000 -o data/training.ndjson", file=sys.stderr)
        sys.exit(1)

    ds = TonjDataset(str(data_path), max_samples=args.max_samples)
    loader = DataLoader(ds, batch_size=args.batch_size, shuffle=True, num_workers=0)

    dim = state_dim()
    action_dim = getattr(args, "action_dim", ACTION_DIM)
    model = TonjPolicy(state_dim=dim, action_dim=action_dim)
    opt = torch.optim.Adam(model.parameters(), lr=args.lr)

    Path(args.output).parent.mkdir(parents=True, exist_ok=True)

    n_batches_per_epoch = len(ds) // args.batch_size
    print(f"Training: {n_batches_per_epoch:,} batches/epoch.", file=sys.stderr, flush=True)

    for epoch in range(args.epochs):
        model.train()
        total_loss = 0.0
        n_batches = 0
        for batch in loader:
            states, masks, expert_idxs, weights = batch
            opt.zero_grad()
            logits = model(states)
            logits = logits.masked_fill(masks < 0.5, -1e9)
            # Outcome-weighted loss: learn more from winning moves, less from losing
            loss_per_sample = F.cross_entropy(logits, expert_idxs.long(), reduction="none")
            loss = (loss_per_sample * weights).mean()
            loss.backward()
            opt.step()
            total_loss += loss.item()
            n_batches += 1
            if n_batches % 10_000 == 0:
                print(f"  Epoch {epoch+1} batch {n_batches:,}/{n_batches_per_epoch:,}", file=sys.stderr, flush=True)
        avg = total_loss / n_batches
        print(f"Epoch {epoch+1}/{args.epochs} loss={avg:.4f}")

    torch.save(model.state_dict(), args.output)
    print(f"Saved to {args.output}")


if __name__ == "__main__":
    train()
