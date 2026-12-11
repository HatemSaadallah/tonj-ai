"""
AI difficulty profiles (`assets/ai_profiles/*.json`).

Profiles are read from `AI_PROFILES_DIR`, else `<repo>/assets/ai_profiles`. Built-in
copies of the four shipped profiles are used for any name the directory lacks, so the
service still works when the assets directory is not mounted into the container.
"""

from __future__ import annotations

import json
import logging
import os
from dataclasses import dataclass
from pathlib import Path

log = logging.getLogger(__name__)

PROFILES_DIR_ENV = "AI_PROFILES_DIR"
DEFAULT_PROFILES_DIR = Path(__file__).resolve().parent.parent / "assets" / "ai_profiles"
DEFAULT_PROFILE_NAME = "medium"
# Hard cap per move so the backend's 2 s HTTP timeout is never reached.
MAX_MOVE_BUDGET_S = 0.8


@dataclass(frozen=True)
class AiProfile:
    name: str
    max_iterations: int
    exploration_c: float
    rollout_depth: int
    mistake_rate: float
    time_budget_s: float = MAX_MOVE_BUDGET_S


BUILTIN_PROFILES: dict[str, AiProfile] = {
    "easy": AiProfile("easy", 200, 1.0, 10, 0.35, 0.15),
    "medium": AiProfile("medium", 600, 1.3, 18, 0.20, 0.35),
    "hard": AiProfile("hard", 1400, 1.6, 26, 0.08, 0.6),
    "insane": AiProfile("insane", 3000, 2.0, 36, 0.02, MAX_MOVE_BUDGET_S),
}


class ProfileError(ValueError):
    pass


def _number(raw: dict, field: str, default: float) -> float:
    value = raw.get(field, default)
    if isinstance(value, bool) or not isinstance(value, int | float):
        raise ProfileError(f"profile field {field!r} must be a number, got {value!r}")
    return float(value)


def profile_from_json(raw: object, fallback_name: str) -> AiProfile:
    if not isinstance(raw, dict):
        raise ProfileError("profile must be a JSON object")
    name = raw.get("name", fallback_name)
    if not isinstance(name, str) or not name:
        raise ProfileError("profile name must be a non-empty string")
    base = BUILTIN_PROFILES.get(name, BUILTIN_PROFILES[DEFAULT_PROFILE_NAME])
    budget = _number(raw, "time_budget_s", base.time_budget_s)
    return AiProfile(
        name=name,
        max_iterations=max(1, int(_number(raw, "max_iterations", base.max_iterations))),
        exploration_c=max(0.0, _number(raw, "exploration_c", base.exploration_c)),
        rollout_depth=max(0, int(_number(raw, "rollout_depth", base.rollout_depth))),
        mistake_rate=min(1.0, max(0.0, _number(raw, "mistake_rate", base.mistake_rate))),
        time_budget_s=min(MAX_MOVE_BUDGET_S, max(0.01, budget)),
    )


def profiles_dir() -> Path:
    configured = os.environ.get(PROFILES_DIR_ENV)
    return Path(configured) if configured else DEFAULT_PROFILES_DIR


def load_profiles(directory: Path | None = None) -> dict[str, AiProfile]:
    """Profiles from `directory` (or the configured dir), over the built-in defaults."""
    source = directory or profiles_dir()
    profiles = dict(BUILTIN_PROFILES)
    if not source.is_dir():
        log.warning("AI profiles dir %s not found; using built-in profiles", source)
        return profiles
    for path in sorted(source.glob("*.json")):
        try:
            raw = json.loads(path.read_text(encoding="utf-8"))
            profile = profile_from_json(raw, path.stem)
        except (OSError, json.JSONDecodeError, ProfileError) as err:
            log.warning("Skipping AI profile %s: %s", path, err)
            continue
        profiles[profile.name] = profile
        log.info("Loaded AI profile %s from %s", profile.name, path)
    return profiles


def resolve_profile(profiles: dict[str, AiProfile], name: str) -> AiProfile:
    """Profile by (case-insensitive) name; unknown or empty names fall back to medium."""
    key = name.strip().lower()
    if key in profiles:
        return profiles[key]
    log.debug("Unknown AI profile %r; using %s", name, DEFAULT_PROFILE_NAME)
    fallback = profiles.get(DEFAULT_PROFILE_NAME, BUILTIN_PROFILES[DEFAULT_PROFILE_NAME])
    return fallback
