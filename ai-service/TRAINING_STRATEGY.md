# Tonj AI Training Strategy

Recommendations for training a strong AI for Tonj based on the game rules.

## Game Characteristics

- **2-player card game**, 104 cards (2 decks)
- **Imperfect information**: opponent’s hand and reserve are mostly hidden
- **Large action space**: Draw, Play (card + target), Discard, Resign
- **Structured rules**: Houses (descending, alternating colors), Foundations (Ace→King), Tonj interrupts
- **Long games** with many moves
- **Win condition**: empty reserve + hand + waste

## Recommended Approach

### Phase 1: Supervised Learning (Behavioral Cloning)

Use an expert to generate data and learn a policy that imitates it.

1. **Implement a Python game engine**  
   Port or reuse the Tonj rules in Python so you can:
   - Encode state as a fixed-size vector
   - Generate legal moves and apply moves
   - Run games from start to finish

2. **Define state encoding** (~400–500 dims)  
   - 8 foundations: top card (or empty) per pile
   - 8 houses: top card per pile
   - Current player: reserve top, staged hand, waste
   - Opponent: visible reserve top, waste
   - Any other useful features (e.g. turn, hand size)

3. **Define action encoding** (~2000 actions)  
   - Draw, Resign
   - Discard for each card
   - Play for each (card, target) pair  
   Use a legal-move mask and only predict over legal actions.

4. **Generate training data**  
   - Run 50k–500k games with a strong heuristic or ISMCTS
   - Save (state, legal moves, chosen move, outcome) per position
   - Store as NDJSON for fast iteration

5. **Train a policy network**  
   - Input: state vector  
   - Output: logits over actions (with masking)  
   - Loss: cross-entropy against the expert move

Result: a policy that plays like the expert, useful as a baseline.

---

### Phase 2: Reinforcement Learning (Self-Play)

Improve beyond the expert via self-play.

1. **Self-play loop**  
   - Policy vs policy (or vs heuristic)
   - Record trajectories: (state, action, reward, …)

2. **Reward design**  
   - **Sparse**: +1 win, -1 loss
   - **Optional shaping**: e.g. small bonuses for foundation progress, emptying reserve (use carefully to avoid bad habits)

3. **Algorithm**  
   - PPO or A2C work well for this kind of game
   - Actor-critic: policy + value head

4. **Training details**  
   - Batches of full games or long segments
   - Value target: actual game outcome
   - Update policy to increase probability of winning actions

Result: a policy that often beats the initial expert.

---

### Phase 3: MCTS (Optional)

Use search at inference to improve decisions.

1. **Value network**  
   - Input: state  
   - Output: scalar win probability  
   - Train on game outcomes (or bootstrapped returns)

2. **ISMCTS (Information Set MCTS)**  
   - Handles imperfect information
   - Use policy network for move priors
   - Use value network to evaluate leaf nodes

3. **Inference**  
   - Run ISMCTS for a fixed time (e.g. 1–3 seconds)
   - Play the move with highest visit count

Result: stronger play when compute allows for search.

---

## Alternative: Pure Heuristic / Rule-Based

For fast iteration and interpretability:

- **Rules-based ordering**: foundation plays > house plays > load opponent > discard > draw
- **ISMCTS only**: strong heuristic + rollout evaluation, no neural net
- Good for debugging and as a baseline before adding learning.

---

## Implementation Notes

1. **Port game logic to Python**  
   Needed for state encoding, legal moves, and simulation. Reuse the Rust domain types via JSON or implement a small Python rules engine.

2. **ISMCTS in Python**  
   - Run many rollouts from the current information set
   - Aggregate statistics over the tree
   - Use a rollout policy (random or heuristic) for speed

3. **Training stack**  
   - PyTorch or JAX for networks
   - Existing frameworks (RLlib, CleanRL, etc.) or custom loops
   - Log training metrics and periodically evaluate vs heuristic

4. **Evaluation**  
   - Win rate vs heuristic and vs previous checkpoints
   - Test across different seeds and difficulty settings

---

## Summary

| Phase   | Method             | Data            | Outcome                     |
|---------|--------------------|------------------|-----------------------------|
| 1       | Behavioral cloning | Expert games     | Baseline policy             |
| 2       | RL self-play       | Self-generated   | Stronger than expert        |
| 3       | MCTS + value net   | Same as above    | Best play with search       |

Recommended order: Phase 1 → Phase 2. Phase 3 is for squeezing more strength when latency is acceptable.
