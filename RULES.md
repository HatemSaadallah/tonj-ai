# Tonj Rules Specification

This document specifies the exact 2-player **Tonj** (Russian Bank / Crapette) ruleset enforced by the authoritative Rust engine (`src/domain/rules.rs`) and mirrored by the Python AI engine (`ai-service/game_engine.py`) and frontend hints (`frontend/src/legal-moves.ts`).

---

## 1. Equipment & Deal

- **Two standard 52-card decks** (104 cards total), one per player (`deck_id: 0` and `deck_id: 1`).
- Each player's shuffled 52-card deck is dealt into:
  - **Reserve (13 cards):** 12 face-down + 1 face-up top card (`reserve.last()`).
  - **Houses (4 cards per player → 8 shared tableau piles):** 1 face-up card dealt to each of the 8 shared houses (`0..3` from Player 0, `4..7` from Player 1).
  - **Hand / Stock (35 cards):** Face-down draw pile.
  - **Waste (0 cards initially):** Face-up discard pile.
- **Foundations (8 shared center piles):** Initially empty; each builds ascending by suit from **Ace → King**.

### First Player
- Compare the top card of each player's reserve pile (`Ace = 1` low, `2..King` ascending).
- The player with the lower rank starts (ties go to Player 0).

---

## 2. Zones & Legal Moves

On your turn, you may make as many legal plays as you want until your turn ends.

### Available Cards
- **If you have a `staged_hand` card** (just drawn from your hand): **only that staged card** may be played or discarded.
- **Otherwise:** the top card of any of the **8 shared houses** and the top card of **your own reserve** are available.

### Target Zones
1. **Foundation (`0..7`):**
   - Empty foundation accepts any **Ace**.
   - Non-empty foundation accepts the **same suit, rank + 1** (`Ace → 2 → ... → King`).
2. **House (`0..7`):**
   - Empty house accepts any available card, **except** moving a lone (1-card) house card into another empty house.
   - Non-empty house accepts **alternating color, rank − 1** (e.g., Red 6 onto Black 7).
   - A card may never be played onto its own source house.
3. **Opponent's Reserve:**
   - Must be non-empty.
   - Accepts **same suit, adjacent rank** (`rank ± 1`, e.g., 7♥ or 9♥ onto 8♥).
4. **Opponent's Waste:**
   - Must be non-empty.
   - Accepts **same suit, adjacent rank** (`rank ± 1`).

### Hand, Waste & Reserve Priority
- **Reserve priority:** If the top card of your reserve has **any** legal play, you **must not** draw from hand or flip your waste pile.
- **FlipWasteIntoHand:** Allowed when `staged_hand` is empty, `hand` is empty, `waste` is non-empty, and reserve top has no legal play. Reverses `waste` into `hand` without revealing a card.
- **DrawFromHand:** Allowed when `staged_hand` is empty, `hand` is non-empty, and reserve top has no legal play. Reveals the top card of `hand` as `staged_hand`.
- **DiscardToWaste:** Allowed whenever `staged_hand` is present. Moves `staged_hand` onto your waste pile and ends your turn. If the discarded card could have been played to a foundation, **Tonj** triggers.

---

## 3. Auto-Tonj (Mandatory Foundation Rule)

- **On `Play`:** If you play a card to a non-foundation target when **that same card** could have been played to a foundation, **Tonj** triggers automatically: your turn ends immediately and passes to your opponent (unless that play just won the game).
- **On `DiscardToWaste`:** If you discard a `staged_hand` card to your waste pile when that card could have been played to a foundation, the card lands on your waste pile and **Tonj** triggers automatically.
- **On `DrawFromHand`:** If you draw from your hand while **any** available card on your turn could be played to a foundation, **Tonj** triggers automatically: the card is **not** drawn/stranded, and your turn passes immediately to your opponent.

---

## 4. Turn End, Timers & Win Condition

- **Turn ends on:**
  - `DiscardToWaste`
  - Auto-`Tonj`
  - Having zero legal moves remaining after a play (automatic turn pass)
  - Resignation
- **Turn timer:** Each turn has a **20-second** timer (AI moves pace at 3 seconds). When a human's timer expires, the server auto-plays a legal move; repeated consecutive timeouts forfeit an abandoned match.
- **Win condition:** The first player to empty **all** of their private piles (`reserve`, `hand`, `waste`, and `staged_hand`) wins immediately (`status = Finished`).

---

## 5. Hidden Information & Fair Play

- Players only ever receive their **viewer projection** (`ViewerGameState`): visible board cards (`houses`, `foundations`), visible top cards (`reserve_top`, `waste_top`, `staged_hand`), and integer counts (`reserve_count`, `hand_count`, `waste_count`).
- Buried reserve cards and face-down hand cards are never transmitted to clients.
