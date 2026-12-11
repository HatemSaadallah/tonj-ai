"""
Tests for the Tonj AI service: engine rule parity, heuristic, profiles, ISMCTS, and
(when the libraries are installed) encoding, model and HTTP API.

Run from the repository root:  python3 -m unittest discover -s ai-service/tests -v
"""

from __future__ import annotations

import copy
import importlib.util
import json
import os
import random
import statistics
import sys
import tempfile
import time
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

SERVICE_DIR = Path(__file__).resolve().parent.parent
# The service is a flat module directory (uvicorn loads `main:app`), and this suite is
# launched from the repo root, so the service directory has to be made importable here.
if str(SERVICE_DIR) not in sys.path:
    sys.path.insert(0, str(SERVICE_DIR))

import game_engine as ge  # noqa: E402
import heuristic  # noqa: E402
import ismcts  # noqa: E402
import moves  # noqa: E402
import profiles  # noqa: E402
from state_json import InvalidStateError, state_from_json  # noqa: E402

HAS_NUMPY = importlib.util.find_spec("numpy") is not None
HAS_TORCH = importlib.util.find_spec("torch") is not None
HAS_FASTAPI = (
    importlib.util.find_spec("fastapi") is not None and importlib.util.find_spec("httpx") is not None
)
REPO_PROFILES_DIR = SERVICE_DIR.parent / "assets" / "ai_profiles"

KING_SUITS = [("Clubs", 0), ("Diamonds", 0), ("Hearts", 0), ("Spades", 0)]
KING_SUITS += [("Clubs", 1), ("Diamonds", 1), ("Hearts", 1), ("Spades", 1)]


def card(suit: str, rank: str, deck: int = 0) -> dict:
    return {"suit": suit, "rank": rank, "deck_id": deck}


def kings(count: int, skip: tuple[str, int] | None = None) -> list[list[dict]]:
    """Single-king houses: kings can only move to an empty house, so they freeze the board."""
    chosen = [k for k in KING_SUITS if k != skip][:count]
    return [[card(suit, "King", deck)] for suit, deck in chosen]


def make_state(houses: list[list[dict]], p0: dict, p1: dict | None = None, turn: int = 0) -> dict:
    def player(index: int, spec: dict) -> dict:
        return {
            "id": f"p{index}",
            "deck_id": index,
            "reserve": list(spec.get("reserve", [])),
            "hand": list(spec.get("hand", [])),
            "staged_hand": spec.get("staged"),
            "waste": list(spec.get("waste", [])),
        }

    # Opponent default: a reserve top that loads onto nothing used in these scenarios.
    opponent = (
        p1
        if p1 is not None
        else {"reserve": [card("Hearts", "Nine", 1)], "hand": [card("Clubs", "Three", 1)]}
    )
    padded = [list(h) for h in houses] + [[] for _ in range(8 - len(houses))]
    return {
        "config": {"reserve_size": 13},
        "status": "InProgress",
        "turn_player": turn,
        "players": [player(0, p0), player(1, opponent)],
        "houses": padded,
        "foundations": [{"suit": None, "cards": []} for _ in range(8)],
        "last_event": None,
        "winner": None,
    }


def play(c: dict, kind: str, value: int) -> dict:
    field = "index" if kind in ("House", "Foundation") else "player"
    return {"Play": {"card": c, "target": {kind: {field: value}}}}


def heuristic_pick(legal: list, state: dict, player: int, recent: set[str] | None = None) -> object:
    index = heuristic.select_move_index(legal, state, player, recent)
    assert index is not None
    return legal[index]


def play_body(move: object) -> dict:
    assert isinstance(move, dict) and "Play" in move, move
    return move["Play"]


def random_policy(rng: random.Random) -> ge.Policy:
    def policy(legal: list, _state: dict, _player: int, _recent: set[str]) -> int:
        return rng.randrange(len(legal))

    return policy


def sample_positions(games: int, min_moves: int, without_foundation: bool) -> list[tuple[dict, list, int]]:
    positions: list[tuple[dict, list, int]] = []

    def grab(state: dict, legal: list, _index: int, player: int) -> None:
        if len(legal) < min_moves:
            return
        if without_foundation and ge.has_foundation_play(state, player):
            return
        positions.append((ge.clone_state(state), list(legal), player))

    for seed in range(games):
        ge.run_game(rng=random.Random(seed), on_step=grab)
    random.Random(7).shuffle(positions)
    return positions


# ---------------------------------------------------------------- engine


class EngineRuleTests(unittest.TestCase):
    def test_new_game_deals_rust_layout(self) -> None:
        state = ge.new_game(rng=random.Random(1))
        self.assertEqual(ge.count_cards(state), ge.TOTAL_CARDS)
        for p in state["players"]:
            self.assertEqual(len(p["reserve"]), 13)
            self.assertEqual(len(p["hand"]), 35)
        self.assertEqual([len(h) for h in state["houses"]], [1] * 8)

    def test_random_games_conserve_cards_and_every_legal_move_applies(self) -> None:
        rng = random.Random(3)
        for _ in range(12):
            state = ge.new_game(rng=rng)
            for _ in range(400):
                if state["status"] != ge.IN_PROGRESS:
                    break
                player = state["turn_player"]
                legal = ge.legal_moves(state, player)
                self.assertEqual(ge.has_legal_move(state, player), bool(legal))
                if not legal:
                    ge.force_end_turn(state)
                    continue
                for mv in legal:
                    self.assertTrue(ge.apply_move(ge.clone_state(state), player, mv), mv)
                self.assertTrue(ge.apply_move(state, player, rng.choice(legal)))
                self.assertEqual(ge.count_cards(state), ge.TOTAL_CARDS)

    def test_unit_moves_use_serde_strings(self) -> None:
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Five")], "hand": [card("Clubs", "Two")]})
        self.assertEqual(ge.legal_moves(state, 0), ["DrawFromHand"])

    def test_apply_move_accepts_legacy_dict_unit_moves(self) -> None:
        p0 = {"reserve": [card("Diamonds", "Five")], "waste": [card("Clubs", "Two"), card("Clubs", "Four")]}
        state = make_state(kings(8), p0)
        self.assertTrue(ge.apply_move(state, 0, {"FlipWasteIntoHand": None}))
        self.assertEqual(state["players"][0]["hand"], [card("Clubs", "Four"), card("Clubs", "Two")])
        self.assertTrue(ge.apply_move(state, 0, {"DrawFromHand": None}))
        self.assertEqual(state["players"][0]["staged_hand"], card("Clubs", "Two"))

    def test_out_of_range_and_own_seat_targets_are_rejected_without_mutation(self) -> None:
        state = ge.new_game(rng=random.Random(5))
        player = state["turn_player"]
        top = state["players"][player]["reserve"][-1]
        before = copy.deepcopy(state)
        bad_moves = [
            play(top, "House", 8),
            play(top, "Foundation", 8),
            play(top, "Foundation", -1),
            play(top, "OpponentReserve", player),
            play(top, "OpponentWaste", player),
            play(top, "OpponentReserve", 7),
            {"Play": {"card": top}},
            "NotAMove",
        ]
        for mv in bad_moves:
            self.assertFalse(ge.apply_move(state, player, mv), mv)
        self.assertEqual(state, before)

    def test_out_of_range_seats_return_nothing(self) -> None:
        state = ge.new_game(rng=random.Random(5))
        for seat in (-1, 2, 7):
            self.assertEqual(ge.legal_moves(state, seat), [])
            self.assertFalse(ge.apply_move(state, seat, "DrawFromHand"))

    def test_staged_card_is_the_only_playable_card(self) -> None:
        houses = [[card("Hearts", "Five")], [card("Diamonds", "Jack")], [card("Spades", "Queen")]]
        houses += kings(5, skip=("Spades", 0))
        state = make_state(houses, {"reserve": [card("Diamonds", "Two")], "staged": card("Spades", "Four")})
        jack_move = play(card("Diamonds", "Jack"), "House", 2)
        self.assertFalse(ge.apply_move(state, 0, jack_move))
        legal = ge.legal_moves(state, 0)
        self.assertTrue(legal)
        staged = card("Spades", "Four")
        self.assertTrue(
            all(
                (play_body(m)["card"] == staged)
                if isinstance(m, dict) and "Play" in m
                else (isinstance(m, dict) and m.get("DiscardToWaste", {}).get("card") == staged)
                for m in legal
            )
        )

    def test_reserve_with_a_play_blocks_draw_and_flip(self) -> None:
        houses = kings(8)
        playable_reserve = [card("Hearts", "Queen")]
        drawing = make_state(houses, {"reserve": playable_reserve, "hand": [card("Clubs", "Three")]})
        self.assertNotIn("DrawFromHand", ge.legal_moves(drawing, 0))
        self.assertFalse(ge.apply_move(drawing, 0, "DrawFromHand"))
        flipping = make_state(houses, {"reserve": playable_reserve, "waste": [card("Clubs", "Three")]})
        self.assertNotIn("FlipWasteIntoHand", ge.legal_moves(flipping, 0))
        self.assertFalse(ge.apply_move(flipping, 0, "FlipWasteIntoHand"))

    def test_unplayable_reserve_allows_drawing(self) -> None:
        state = make_state(
            kings(8), {"reserve": [card("Diamonds", "Five")], "hand": [card("Clubs", "Three")]}
        )
        self.assertTrue(ge.apply_move(state, 0, "DrawFromHand"))
        self.assertEqual(state["players"][0]["staged_hand"], card("Clubs", "Three"))

    def test_discarding_a_foundation_playable_staged_card_triggers_tonj(self) -> None:
        ace = card("Clubs", "Ace")
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Five")], "staged": ace})
        discard = {"DiscardToWaste": {"card": ace}}
        self.assertIn(discard, ge.legal_moves(state, 0))
        self.assertTrue(ge.apply_move(state, 0, discard))
        self.assertIsNone(state["players"][0]["staged_hand"])
        self.assertEqual(state["players"][0]["waste"][-1], ace)
        self.assertEqual(state["turn_player"], 1)
        self.assertEqual(state["last_event"], {"Tonj": {"player": 1, "missed_card": ace}})

    def test_discarding_a_house_playable_staged_card_ends_turn_without_tonj(self) -> None:
        staged = card("Hearts", "Queen")
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Five")], "staged": staged})
        discard = {"DiscardToWaste": {"card": staged}}
        self.assertIn(discard, ge.legal_moves(state, 0))
        self.assertTrue(ge.apply_move(state, 0, discard))
        self.assertIsNone(state["players"][0]["staged_hand"])
        self.assertEqual(state["players"][0]["waste"][-1], staged)
        self.assertEqual(state["turn_player"], 1)
        self.assertIn("Discarded", state["last_event"])

    def test_discarding_an_unplayable_staged_card_ends_the_turn(self) -> None:
        staged = card("Diamonds", "Five")
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Seven")], "staged": staged})
        discard = {"DiscardToWaste": {"card": staged}}
        self.assertEqual(ge.legal_moves(state, 0), [discard])
        self.assertTrue(ge.apply_move(state, 0, discard))
        self.assertEqual(state["turn_player"], 1)
        self.assertEqual(state["players"][0]["waste"][-1], staged)
        self.assertIn("Discarded", state["last_event"])

    def _house_state(self) -> dict:
        houses = [[card("Spades", "King"), card("Hearts", "Queen")], [card("Clubs", "Jack")], []]
        houses += kings(5, skip=("Spades", 0))
        return make_state(houses, {"reserve": [card("Diamonds", "Five")], "hand": [card("Clubs", "Two")]})

    def test_playing_a_card_back_onto_its_own_house_is_rejected(self) -> None:
        state = self._house_state()
        mv = play(card("Hearts", "Queen"), "House", 0)
        self.assertNotIn(mv, ge.legal_moves(state, 0))
        self.assertFalse(ge.apply_move(state, 0, mv))

    def test_moving_a_lone_house_card_to_an_empty_house_is_rejected(self) -> None:
        state = self._house_state()
        mv = play(card("Clubs", "Jack"), "House", 2)
        self.assertNotIn(mv, ge.legal_moves(state, 0))
        self.assertFalse(ge.apply_move(state, 0, mv))

    def test_moving_the_top_of_a_stacked_house_to_an_empty_house_is_allowed(self) -> None:
        state = self._house_state()
        mv = play(card("Hearts", "Queen"), "House", 2)
        self.assertIn(mv, ge.legal_moves(state, 0))
        self.assertTrue(ge.apply_move(state, 0, mv))

    def test_skipping_a_foundation_play_with_the_played_card_triggers_tonj(self) -> None:
        ace = card("Hearts", "Ace")
        state = make_state(kings(7) + [[]], {"reserve": [ace], "hand": [card("Clubs", "Five")]})
        self.assertTrue(ge.apply_move(state, 0, play(ace, "House", 7)))
        self.assertEqual(state["turn_player"], 1)
        self.assertEqual(state["last_event"], {"Tonj": {"player": 1, "missed_card": ace}})

    def test_no_tonj_when_only_another_card_fits_a_foundation(self) -> None:
        houses = [[card("Diamonds", "Ace")], [card("Hearts", "Three")]] + kings(6)
        two = card("Clubs", "Two")
        state = make_state(
            houses, {"reserve": [card("Spades", "Nine"), two], "hand": [card("Clubs", "Five")]}
        )
        self.assertTrue(ge.apply_move(state, 0, play(two, "House", 1)))
        self.assertEqual(state["turn_player"], 0)
        self.assertIn("CardPlayed", state["last_event"])

    def test_tonj_on_draw_leaves_the_hand_untouched(self) -> None:
        houses = [[card("Diamonds", "Ace")]] + kings(7)
        hand = [card("Clubs", "Five"), card("Clubs", "Six")]
        state = make_state(houses, {"reserve": [card("Spades", "Nine")], "hand": hand})
        self.assertTrue(ge.apply_move(state, 0, "DrawFromHand"))
        me = state["players"][0]
        self.assertEqual(state["turn_player"], 1)
        self.assertIsNone(me["staged_hand"])
        self.assertEqual(me["hand"], hand)
        self.assertEqual(state["last_event"], {"Tonj": {"player": 1, "missed_card": card("Diamonds", "Ace")}})

    def test_winning_move_ends_the_game_before_tonj(self) -> None:
        ace = card("Hearts", "Ace")
        opponent = {"reserve": [card("Hearts", "Two", 1)], "hand": [card("Clubs", "Three", 1)]}
        state = make_state(kings(7) + [[]], {"reserve": [ace]}, opponent)
        self.assertTrue(ge.apply_move(state, 0, play(ace, "OpponentReserve", 1)))
        self.assertEqual(state["status"], ge.FINISHED)
        self.assertEqual(state["winner"], 0)
        self.assertEqual(state["last_event"], {"GameEnd": {"winner": 0}})
        self.assertEqual(state["turn_player"], 0)

    def test_player_left_without_moves_passes_the_turn(self) -> None:
        ace = card("Clubs", "Ace")
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Five"), ace]})
        self.assertTrue(ge.apply_move(state, 0, play(ace, "Foundation", 0)))
        self.assertEqual(state["status"], ge.IN_PROGRESS)
        self.assertEqual(state["turn_player"], 1)
        self.assertEqual(state["last_event"], {"TurnPassed": {"next_player": 1}})

    def test_force_end_turn_does_nothing_once_finished(self) -> None:
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Five")]})
        state["status"] = ge.FINISHED
        ge.force_end_turn(state)
        self.assertEqual(state["turn_player"], 0)

    def test_loop_fingerprint_matches_rust_debug_format(self) -> None:
        state = make_state([[card("Hearts", "Ace", 1)]], {"reserve": [card("Diamonds", "Five")]})
        state["foundations"][0]["cards"] = [card("Clubs", "Ace")]
        expected = "(Hearts, Ace, 1)" + "E" * 7 + "(Clubs, Ace)" + "E" * 7
        self.assertEqual(ge.loop_fingerprint(state), expected)

    def test_run_game_respects_max_moves(self) -> None:
        result = ge.run_game(
            select_move_fn=random_policy(random.Random(1)), max_moves=25, rng=random.Random(2)
        )
        self.assertLessEqual(result.moves, 25)
        self.assertTrue(result.capped)
        self.assertEqual(ge.count_cards(result.final_state), ge.TOTAL_CARDS)


# ---------------------------------------------------------------- heuristic


class HeuristicTests(unittest.TestCase):
    def test_heuristic_games_finish_well_below_the_move_cap(self) -> None:
        results = [ge.run_game(max_moves=2000, rng=random.Random(seed)) for seed in range(40)]
        finished = sum(r.winner is not None for r in results)
        average_moves = statistics.mean(r.moves for r in results)
        self.assertGreaterEqual(finished / len(results), 0.9, f"{finished}/40 finished")
        self.assertLess(average_moves, 1000)
        for r in results:
            self.assertEqual(ge.count_cards(r.final_state), ge.TOTAL_CARDS)

    def test_reserve_to_foundation_beats_house_to_foundation(self) -> None:
        houses = [[card("Diamonds", "Ace")]] + kings(7)
        state = make_state(houses, {"reserve": [card("Spades", "Ace")]})
        legal = ge.legal_moves(state, 0)
        chosen = play_body(heuristic_pick(legal, state, 0))
        self.assertEqual(chosen["card"], card("Spades", "Ace"))
        self.assertIn("Foundation", chosen["target"])

    def test_unit_moves_in_string_and_dict_form(self) -> None:
        state = make_state(kings(8), {"reserve": [card("Diamonds", "Five")], "hand": [card("Clubs", "Two")]})
        for draw in ("DrawFromHand", {"DrawFromHand": None}):
            self.assertEqual(heuristic.base_priority(state, 0, draw)[0], heuristic.Priority.DRAW_FROM_HAND)
        for flip in ("FlipWasteIntoHand", {"FlipWasteIntoHand": None}):
            self.assertEqual(heuristic.base_priority(state, 0, flip)[0], heuristic.Priority.FLIP_WASTE)

    def test_pointless_house_move_loses_to_drawing(self) -> None:
        houses = [[card("Spades", "King"), card("Hearts", "Queen")]] + kings(7, skip=("Spades", 0))
        state = make_state(houses, {"reserve": [card("Diamonds", "Five")], "hand": [card("Clubs", "Two")]})
        legal = ge.legal_moves(state, 0)
        self.assertGreater(len(legal), 1)
        self.assertEqual(heuristic_pick(legal, state, 0), "DrawFromHand")

    def _buried_ace_state(self) -> dict:
        houses = [[card("Hearts", "Ace"), card("Clubs", "Queen")]] + kings(7)
        return make_state(houses, {"reserve": [card("Diamonds", "Five")], "hand": [card("Clubs", "Two")]})

    def test_house_move_that_uncovers_a_foundation_play_is_chosen(self) -> None:
        state = self._buried_ace_state()
        legal = ge.legal_moves(state, 0)
        self.assertEqual(play_body(heuristic_pick(legal, state, 0))["card"], card("Clubs", "Queen"))

    def test_house_move_into_a_recent_position_is_avoided(self) -> None:
        state = self._buried_ace_state()
        legal = ge.legal_moves(state, 0)
        recent = set()
        for mv in legal:
            after = ge.clone_state(state)
            ge.apply_move(after, 0, mv)
            if mv != "DrawFromHand":
                recent.add(ge.loop_fingerprint(after))
        self.assertEqual(heuristic_pick(legal, state, 0, recent), "DrawFromHand")

    def test_only_pointless_house_moves_left_still_returns_a_legal_move(self) -> None:
        houses = [[card("Spades", "King"), card("Hearts", "Queen")]] + kings(7, skip=("Spades", 0))
        state = make_state(houses, {"reserve": [card("Diamonds", "Five")]})
        legal = ge.legal_moves(state, 0)
        self.assertTrue(legal)
        self.assertTrue(all(heuristic.is_house_to_house(state, 0, m) for m in legal))
        recent = set()
        for mv in legal:
            after = ge.clone_state(state)
            ge.apply_move(after, 0, mv)
            recent.add(ge.loop_fingerprint(after))
        self.assertIn(heuristic_pick(legal, state, 0, recent), legal)

    def test_turn_tracker_flags_a_repeated_position(self) -> None:
        houses = [[card("Spades", "King"), card("Hearts", "Queen")]] + kings(7, skip=("Spades", 0))
        state = make_state(houses, {"reserve": [card("Diamonds", "Five")]})
        tracker = ge.TurnTracker()
        self.assertFalse(tracker.observe(state))
        queen = card("Hearts", "Queen")
        target = next(i for i, h in enumerate(state["houses"]) if h[-1]["suit"] == "Clubs")
        self.assertTrue(ge.apply_move(state, 0, play(queen, "House", target)))
        self.assertFalse(tracker.observe(state))
        self.assertTrue(ge.apply_move(state, 0, play(queen, "House", 0)))
        self.assertTrue(tracker.observe(state))

    def test_no_moves_gives_none(self) -> None:
        self.assertIsNone(heuristic.select_move_index([], make_state(kings(8), {}), 0))


# ---------------------------------------------------------------- profiles


class ProfileTests(unittest.TestCase):
    def test_shipped_profiles_load_from_assets(self) -> None:
        if not REPO_PROFILES_DIR.is_dir():
            self.skipTest("assets/ai_profiles not present")
        loaded = profiles.load_profiles(REPO_PROFILES_DIR)
        for path in REPO_PROFILES_DIR.glob("*.json"):
            raw = json.loads(path.read_text())
            profile = loaded[raw["name"]]
            self.assertEqual(profile.max_iterations, raw["max_iterations"])
            self.assertEqual(profile.mistake_rate, raw["mistake_rate"])
            self.assertEqual(profile.rollout_depth, raw["rollout_depth"])
            self.assertLessEqual(profile.time_budget_s, profiles.MAX_MOVE_BUDGET_S)

    def test_missing_directory_falls_back_to_builtins(self) -> None:
        with (
            tempfile.TemporaryDirectory() as tmp,
            mock.patch.dict(os.environ, {"AI_PROFILES_DIR": f"{tmp}/none"}),
        ):
            loaded = profiles.load_profiles()
        self.assertEqual(sorted(loaded), ["easy", "hard", "insane", "medium"])

    def test_bad_profile_file_is_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            Path(tmp, "hard.json").write_text('{"name": "hard", "mistake_rate": "lots"}')
            loaded = profiles.load_profiles(Path(tmp))
        self.assertEqual(loaded["hard"], profiles.BUILTIN_PROFILES["hard"])

    def test_time_budget_is_capped(self) -> None:
        profile = profiles.profile_from_json({"name": "slow", "time_budget_s": 5}, "slow")
        self.assertEqual(profile.time_budget_s, profiles.MAX_MOVE_BUDGET_S)

    def test_unknown_profile_resolves_to_medium(self) -> None:
        loaded = dict(profiles.BUILTIN_PROFILES)
        self.assertEqual(profiles.resolve_profile(loaded, "").name, "medium")
        self.assertEqual(profiles.resolve_profile(loaded, "HARD").name, "hard")

    def test_profiles_are_distinct_in_strength(self) -> None:
        names = ["easy", "medium", "hard", "insane"]
        ordered = [profiles.BUILTIN_PROFILES[n] for n in names]
        self.assertEqual(
            [p.mistake_rate for p in ordered], sorted((p.mistake_rate for p in ordered), reverse=True)
        )
        self.assertEqual([p.max_iterations for p in ordered], sorted(p.max_iterations for p in ordered))


# ---------------------------------------------------------------- ISMCTS


class IsmctsTests(unittest.TestCase):
    positions: list[tuple[dict, list, int]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.positions = sample_positions(games=3, min_moves=3, without_foundation=True)

    def _no_mistakes(self, name: str, **changes: float) -> profiles.AiProfile:
        return replace(profiles.BUILTIN_PROFILES[name], mistake_rate=0.0, **changes)

    def test_every_profile_returns_a_valid_index_within_its_budget(self) -> None:
        self.assertGreaterEqual(len(self.positions), 3)
        for name in ("easy", "medium", "hard", "insane"):
            profile = profiles.BUILTIN_PROFILES[name]
            for state, legal, player in self.positions[:3]:
                started = time.perf_counter()
                choice = ismcts.choose_move(state, player, legal, profile, rng=random.Random(0))
                elapsed = time.perf_counter() - started
                self.assertTrue(0 <= choice.move_index < len(legal))
                # The whole call (validation, ranking, search) stays inside the profile budget.
                self.assertLess(elapsed, profile.time_budget_s + 0.05, f"{name} took {elapsed:.3f}s")

    def test_search_runs_iterations_when_there_is_a_real_choice(self) -> None:
        profile = self._no_mistakes("easy")
        sources = set()
        for state, legal, player in self.positions[:6]:
            choice = ismcts.choose_move(state, player, legal, profile, rng=random.Random(1))
            sources.add(choice.source)
            if choice.source == ismcts.SearchSource.ISMCTS:
                self.assertGreater(choice.iterations, 0)
        self.assertIn(ismcts.SearchSource.ISMCTS, sources)

    def test_mistake_rate_one_deviates_from_the_best_move(self) -> None:
        profile = replace(profiles.BUILTIN_PROFILES["easy"], mistake_rate=1.0)
        mistakes = 0
        for state, legal, player in self.positions[:8]:
            choice = ismcts.choose_move(state, player, legal, profile, rng=random.Random(2))
            if choice.source == ismcts.SearchSource.MISTAKE:
                mistakes += 1
                self.assertNotEqual(choice.move_index, heuristic.select_move_index(legal, state, player))
        self.assertGreater(mistakes, 0)

    def test_mistake_rate_zero_never_blunders(self) -> None:
        profile = self._no_mistakes("easy")
        for state, legal, player in self.positions[:8]:
            choice = ismcts.choose_move(state, player, legal, profile, rng=random.Random(3))
            self.assertNotEqual(choice.source, ismcts.SearchSource.MISTAKE)

    def test_foundation_play_is_never_skipped_even_when_blundering(self) -> None:
        profile = replace(profiles.BUILTIN_PROFILES["easy"], mistake_rate=1.0)
        houses = [[card("Diamonds", "Ace")], [card("Spades", "Ten")]] + kings(6)
        state = make_state(houses, {"reserve": [card("Hearts", "Nine")], "hand": [card("Clubs", "Two")]})
        legal = ge.legal_moves(state, 0)
        choice = ismcts.choose_move(state, 0, legal, profile, rng=random.Random(4))
        self.assertIn("Foundation", play_body(legal[choice.move_index])["target"])

    def test_moves_the_engine_rejects_are_never_chosen(self) -> None:
        bogus = play(card("Clubs", "Jack", 1), "House", 3)
        for mistake_rate in (0.0, 1.0):
            profile = replace(profiles.BUILTIN_PROFILES["easy"], mistake_rate=mistake_rate)
            for state, legal, player in self.positions[:4]:
                request = [bogus, *legal]
                choice = ismcts.choose_move(state, player, request, profile, rng=random.Random(5))
                self.assertNotEqual(choice.move_index, 0)

    def test_determinization_keeps_visible_information(self) -> None:
        state, _, _ = self.positions[0]
        all_cards = sorted(map(moves.card_key, _every_card(state)))
        arrangements = set()
        for seed in range(5):
            det = ismcts.determinize(state, random.Random(seed))
            self.assertEqual(det["houses"], state["houses"])
            self.assertEqual(det["foundations"], state["foundations"])
            for real, sampled in zip(state["players"], det["players"], strict=True):
                for pile in ("reserve", "hand", "waste"):
                    self.assertEqual(len(sampled[pile]), len(real[pile]))
                self.assertEqual(sampled["reserve"][-1:], real["reserve"][-1:])
                self.assertEqual(sampled["waste"][-1:], real["waste"][-1:])
                self.assertEqual(sampled["staged_hand"], real["staged_hand"])
                for pile in ("reserve", "hand", "waste"):
                    real_decks = [c["deck_id"] for c in real[pile]]
                    self.assertEqual([c["deck_id"] for c in sampled[pile]], real_decks)
            self.assertEqual(sorted(map(moves.card_key, _every_card(det))), all_cards)
            arrangements.add(json.dumps(det["players"][1]["hand"]))
        self.assertGreater(len(arrangements), 1)

    def test_search_cannot_see_where_hidden_cards_are(self) -> None:
        profile = self._no_mistakes("easy", max_iterations=40, time_budget_s=0.8)
        searched = 0
        for state, legal, player in self.positions[:6]:
            swapped = _permute_hidden_faces(state, random.Random(11))
            self.assertNotEqual(swapped["players"], state["players"])
            first = ismcts.choose_move(state, player, legal, profile, rng=random.Random(6))
            second = ismcts.choose_move(swapped, player, legal, profile, rng=random.Random(6))
            self.assertEqual((first.move_index, first.iterations), (second.move_index, second.iterations))
            searched += first.source == ismcts.SearchSource.ISMCTS
        self.assertGreater(searched, 0)

    def test_invalid_state_is_rejected(self) -> None:
        with self.assertRaises(InvalidStateError):
            ismcts.choose_move({"players": []}, 0, ["DrawFromHand"], profiles.BUILTIN_PROFILES["easy"])

    def test_malformed_cards_and_float_seats_are_invalid_not_crashes(self) -> None:
        state, _, _ = self.positions[0]
        bad_card = copy.deepcopy(state)
        bad_card["houses"][0].append({"suit": [], "rank": {}, "deck_id": 0})
        float_seat = copy.deepcopy(state)
        float_seat["turn_player"] = float(state["turn_player"])
        for raw in (bad_card, float_seat):
            with self.assertRaises(InvalidStateError):
                state_from_json(raw)
        self.assertIsNone(moves.parse_move({"Play": {"card": {"suit": [], "rank": "Ace", "deck_id": 0}}}))

    def test_rust_extras_in_state_json_are_accepted(self) -> None:
        state, _, _ = self.positions[0]
        raw = copy.deepcopy(state)
        raw["turn_deadline_ms"] = 123
        raw["last_event"] = {"Tonj": {"player": 1, "missed_card": None}}
        normalised = state_from_json(raw)
        self.assertEqual(normalised["houses"], state["houses"])
        self.assertNotIn("turn_deadline_ms", normalised)


def _permute_hidden_faces(state: dict, rng: random.Random) -> dict:
    """Same information set: hidden faces moved between hidden slots of the same deck."""
    swapped = ge.clone_state(state)
    slots = []
    for p in swapped["players"]:
        for pile, hidden in ((p["reserve"], len(p["reserve"]) - 1), (p["hand"], len(p["hand"]))):
            slots += [(pile, i) for i in range(max(0, hidden))]
        slots += [(p["waste"], i) for i in range(max(0, len(p["waste"]) - 1))]
    for deck in (0, 1):
        deck_slots = [(pile, i) for pile, i in slots if pile[i]["deck_id"] == deck]
        faces = [pile[i] for pile, i in deck_slots]
        rng.shuffle(faces)
        for (pile, i), face in zip(deck_slots, faces, strict=True):
            pile[i] = face
    return swapped


def _every_card(state: dict) -> list[dict]:
    cards = [c for h in state["houses"] for c in h] + [c for f in state["foundations"] for c in f["cards"]]
    for p in state["players"]:
        cards += p["reserve"] + p["hand"] + p["waste"]
        if p["staged_hand"] is not None:
            cards.append(p["staged_hand"])
    return cards


# ---------------------------------------------------------------- encoding / model / service


@unittest.skipUnless(HAS_NUMPY, "numpy not installed")
class EncodingTests(unittest.TestCase):
    def test_state_encoding_is_canonical_per_seat(self) -> None:
        import encoding

        state = ge.new_game(rng=random.Random(4))
        mirrored = ge.clone_state(state)
        mirrored["players"] = mirrored["players"][::-1]
        mirrored["turn_player"] = 1 - state["turn_player"]
        for seat in (0, 1):
            vec = encoding.encode_state(state, seat)
            self.assertEqual(vec.shape, (encoding.STATE_DIM,))
            self.assertTrue((vec == encoding.encode_state(mirrored, 1 - seat)).all())

    def test_move_encoding_marks_type_source_and_destination(self) -> None:
        import encoding

        ace = card("Spades", "Ace")
        state = make_state(kings(8), {"reserve": [ace]})
        vec = encoding.encode_move(play(ace, "Foundation", 3), state, 0)
        types = len(encoding.MOVE_TYPES)
        self.assertEqual(vec.shape, (encoding.MOVE_DIM,))
        self.assertEqual(vec[0], 1.0)
        self.assertEqual(vec[types + encoding.SOURCE_RESERVE], 1.0)
        self.assertEqual(vec[types + encoding.SOURCE_DIM + 3], 1.0)
        draw = encoding.encode_move("DrawFromHand", state, 0)
        self.assertEqual(draw[:types].tolist(), [0.0, 1.0, 0.0, 0.0])
        self.assertEqual(draw[types:].sum(), 0.0)


@unittest.skipUnless(HAS_TORCH and HAS_NUMPY, "torch not installed")
class ModelTests(unittest.TestCase):
    def test_move_scores_do_not_depend_on_list_order(self) -> None:
        import torch

        import encoding
        import model

        torch.manual_seed(0)
        net = model.TonjActorCritic(hidden_dim=32).eval()
        state, legal, player = sample_positions(1, 3, without_foundation=False)[0]
        moves = torch.from_numpy(encoding.encode_moves(legal, state, player))
        state_vec = torch.from_numpy(encoding.encode_state(state, player))
        with torch.no_grad():
            logits, _ = net.score_moves(state_vec, moves)
            reversed_logits, _ = net.score_moves(state_vec, moves.flip(0))
        self.assertTrue(torch.allclose(logits, reversed_logits.flip(0), atol=1e-6))

    def test_checkpoint_round_trip_and_legacy_rejection(self) -> None:
        import torch

        import model

        net = model.TonjActorCritic(hidden_dim=32)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "v2.pt")
            model.save_checkpoint(net, path, {"trainer": "test"})
            loaded = model.load_checkpoint(path)
            self.assertEqual(loaded.hidden_dim, 32)
            legacy = Path(tmp, "legacy.pt")
            torch.save(net.state_dict(), legacy)
            with self.assertRaises(model.IncompatibleCheckpointError):
                model.load_checkpoint(legacy)
            mismatched = Path(tmp, "wrong_dims.pt")
            model.save_checkpoint(model.TonjActorCritic(state_dim=10, hidden_dim=8), mismatched, {})
            with self.assertRaises(model.IncompatibleCheckpointError):
                model.load_checkpoint(mismatched)

    def test_ppo_log_probs_match_the_sampling_distribution(self) -> None:
        import argparse

        import torch

        import model
        import train_selfplay

        torch.manual_seed(0)
        net = model.TonjActorCritic(hidden_dim=32)
        args = argparse.Namespace(games=1, temperature=0.7, max_moves=120)
        buffer = train_selfplay.collect(net, args, seed=3, torch_rng=torch.Generator().manual_seed(1))
        self.assertGreater(len({b.shape[0] for b in buffer.move_blocks}), 1, "need ragged move lists")
        batch = train_selfplay.to_batch(buffer, net, torch.device("cpu"))
        with torch.no_grad():
            logits, _ = net(batch.states, batch.moves, batch.mask)
            log_probs = torch.log_softmax(logits / args.temperature, dim=1)
            recomputed = log_probs.gather(1, batch.actions.unsqueeze(1)).squeeze(1)
        self.assertTrue(torch.allclose(recomputed, batch.old_log_probs, atol=1e-5))
        self.assertFalse(torch.isnan(batch.advantages).any())


@unittest.skipUnless(HAS_NUMPY, "numpy not installed")
class DataGenerationTests(unittest.TestCase):
    def test_play_one_forwards_max_moves(self) -> None:
        import generate_data

        job = generate_data.GameJob(game_id=4, seed=4, max_moves=7, keep_forced=True)
        outcome = generate_data.play_one(job)
        self.assertLessEqual(outcome.moves, 7)
        self.assertTrue(outcome.capped)
        self.assertEqual(len(outcome.arrays), outcome.moves)
        self.assertTrue((outcome.arrays.outcome == 0).all())

    def test_shard_writer_refuses_to_mix_with_old_shards(self) -> None:
        import dataset

        with tempfile.TemporaryDirectory() as tmp:
            Path(tmp, "shard_00003.npz").write_bytes(b"old")
            with self.assertRaises(FileExistsError):
                dataset.ShardWriter(Path(tmp), 10)
            dataset.ShardWriter(Path(tmp), 10, overwrite=True)
            self.assertEqual(list(Path(tmp).glob("shard_*.npz")), [])


@unittest.skipUnless(HAS_FASTAPI and HAS_NUMPY, "fastapi/httpx not installed")
class ServiceTests(unittest.TestCase):
    def test_health_and_move_endpoints(self) -> None:
        from fastapi.testclient import TestClient

        import main

        state, legal, player = sample_positions(1, 3, without_foundation=True)[0]
        env = {"TONJ_MODEL_PATH": "/nonexistent/model.pt"}
        with mock.patch.dict(os.environ, env), TestClient(main.app) as client:
            health = client.get("/healthz").json()
            self.assertEqual(health["ok"], True)
            self.assertFalse(health["model_loaded"])
            self.assertIn("insane", health["profiles"])
            body = {"state": state, "player": player, "ai_profile": "easy", "legal_moves": legal}
            reply = client.post("/move", json=body)
            self.assertEqual(reply.status_code, 200)
            self.assertTrue(0 <= reply.json()["move_index"] < len(legal))
            self.assertIn("source", reply.json())
            self.assertEqual(client.post("/move", json={**body, "player": 2}).status_code, 422)
            self.assertEqual(client.post("/move", json={**body, "legal_moves": []}).status_code, 422)
            self.assertEqual(client.post("/move", json={**body, "state": {"players": []}}).status_code, 422)


if __name__ == "__main__":
    unittest.main()
