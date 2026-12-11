//! Elo ratings: expected scores, K-factors, rating changes and rank tiers.
//! Pure functions only; persistence lives in `infra::db`.

/// Rating every player starts with.
pub const DEFAULT_ELO: i32 = 1200;
/// No rating ever drops below this floor.
pub const MIN_ELO: i32 = 100;

/// Games below which a player is provisional and moves faster (K = 40).
const PROVISIONAL_GAMES: u32 = 15;
/// Ratings at or above this settle down to K = 16.
const ELITE_ELO: i32 = 2000;
/// Weight of a game against the computer relative to a human opponent.
const PVAI_WEIGHT: f64 = 0.5;
/// Rating used for an AI profile this module does not know.
const UNKNOWN_AI_ELO: i32 = 1150;

/// Named band shown next to a rating.
pub fn rank_tier(elo: i32) -> &'static str {
    match elo {
        i32::MIN..=1099 => "Novice",
        1100..=1299 => "Apprentice",
        1300..=1499 => "Tactician",
        1500..=1699 => "Master",
        1700..=1899 => "Grandmaster",
        _ => "Sultan",
    }
}

/// Fixed rating of each AI difficulty; unknown or missing means medium.
pub fn ai_elo(difficulty: Option<&str>) -> i32 {
    match difficulty {
        Some("easy") => 900,
        Some("medium") => 1150,
        Some("hard") => 1400,
        Some("insane") => 1650,
        _ => UNKNOWN_AI_ELO,
    }
}

/// How far one game can move a rating.
pub fn k_factor(elo: i32, games_played: u32) -> f64 {
    if games_played < PROVISIONAL_GAMES {
        40.0
    } else if elo >= ELITE_ELO {
        16.0
    } else {
        24.0
    }
}

/// Probability that a player rated `rating_a` beats one rated `rating_b`.
pub fn expected_score(rating_a: i32, rating_b: i32) -> f64 {
    let gap = f64::from(rating_b - rating_a);
    1.0 / (1.0 + 10f64.powf(gap / 400.0))
}

/// Rating change for player A (`rating_a`, `games_a` games so far) after a game
/// against `rating_b`, scaled by `weight`. The result never takes A below [`MIN_ELO`].
pub fn compute_delta(rating_a: i32, games_a: u32, rating_b: i32, won: bool, weight: f64) -> i32 {
    let score = if won { 1.0 } else { 0.0 };
    let surprise = score - expected_score(rating_a, rating_b);
    let raw = (k_factor(rating_a, games_a) * weight * surprise).round() as i32;
    let new_rating = (rating_a + raw).max(MIN_ELO);
    new_rating - rating_a
}

/// Rating changes `(delta_a, delta_b)` after a game between two humans, each given
/// as `(elo, games_played)`. `winner` is the winning seat: 0 for A, 1 for B.
pub fn update_pvp(a: (i32, u32), b: (i32, u32), winner: usize) -> (i32, i32) {
    debug_assert!(winner < 2, "winner must be seat 0 or 1, got {winner}");
    let a_won = winner == 0;
    let delta_a = compute_delta(a.0, a.1, b.0, a_won, 1.0);
    let delta_b = compute_delta(b.0, b.1, a.0, !a_won, 1.0);
    (delta_a, delta_b)
}

/// Rating change for a human `(elo, games_played)` after a game against the AI.
/// Counts half as much as a game against a person.
pub fn update_pvai(human: (i32, u32), ai_difficulty: Option<&str>, human_won: bool) -> i32 {
    let opponent = ai_elo(ai_difficulty);
    compute_delta(human.0, human.1, opponent, human_won, PVAI_WEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTLED: u32 = 30;
    const NEW: u32 = 0;

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-9
    }

    #[test]
    fn equal_ratings_expect_an_even_game() {
        assert!(close(expected_score(1200, 1200), 0.5));
        assert!(close(expected_score(1850, 1850), 0.5));
    }

    #[test]
    fn a_400_point_gap_means_ten_to_one_odds() {
        assert!(close(expected_score(1600, 1200), 10.0 / 11.0));
        assert!(close(expected_score(1200, 1600), 1.0 / 11.0));
    }

    #[test]
    fn expected_scores_of_both_sides_sum_to_one() {
        for (a, b) in [(1200, 1350), (900, 1650), (2100, 1400), (100, 3000)] {
            assert!(close(expected_score(a, b) + expected_score(b, a), 1.0));
        }
    }

    #[test]
    fn equal_settled_players_trade_twelve_points() {
        assert_eq!(update_pvp((1200, SETTLED), (1200, SETTLED), 0), (12, -12));
        assert_eq!(update_pvp((1200, SETTLED), (1200, SETTLED), 1), (-12, 12));
    }

    #[test]
    fn underdog_win_pays_more_than_a_favourite_win() {
        let (upset_gain, favourite_loss) = update_pvp((1200, SETTLED), (1600, SETTLED), 0);
        assert_eq!((upset_gain, favourite_loss), (22, -22));
        let (expected_gain, underdog_loss) = update_pvp((1600, SETTLED), (1200, SETTLED), 0);
        assert_eq!((expected_gain, underdog_loss), (2, -2));
    }

    #[test]
    fn provisional_players_use_k_40() {
        assert!(close(k_factor(1200, 0), 40.0));
        assert!(close(k_factor(2400, 14), 40.0));
        assert_eq!(compute_delta(1200, NEW, 1200, true, 1.0), 20);
    }

    #[test]
    fn settled_players_use_k_24_below_2000() {
        assert!(close(k_factor(1200, 15), 24.0));
        assert!(close(k_factor(1999, 100), 24.0));
        assert_eq!(compute_delta(1200, 15, 1200, true, 1.0), 12);
    }

    #[test]
    fn settled_players_at_2000_or_more_use_k_16() {
        assert!(close(k_factor(2000, 15), 16.0));
        assert!(close(k_factor(2500, 400), 16.0));
        assert_eq!(compute_delta(2000, SETTLED, 2000, true, 1.0), 8);
    }

    #[test]
    fn provisional_and_settled_players_move_by_different_amounts() {
        assert_eq!(update_pvp((1200, NEW), (1200, SETTLED), 0), (20, -12));
    }

    #[test]
    fn ratings_never_drop_below_the_floor() {
        assert_eq!(compute_delta(110, SETTLED, 110, false, 1.0), -10);
        assert_eq!(compute_delta(MIN_ELO, SETTLED, MIN_ELO, false, 1.0), 0);
        assert_eq!(update_pvp((105, SETTLED), (105, SETTLED), 1), (-5, 12));
    }

    #[test]
    fn floor_does_not_limit_gains() {
        assert_eq!(compute_delta(MIN_ELO, SETTLED, MIN_ELO, true, 1.0), 12);
    }

    #[test]
    fn games_against_the_ai_count_half() {
        assert_eq!(update_pvai((1150, SETTLED), Some("medium"), true), 6);
        assert_eq!(update_pvai((1150, SETTLED), Some("medium"), false), -6);
        assert_eq!(update_pvai((1150, NEW), Some("medium"), true), 10);
        let human_game = compute_delta(1150, SETTLED, 1400, true, 1.0);
        let ai_game = update_pvai((1150, SETTLED), Some("hard"), true);
        assert_eq!(human_game, 19);
        assert_eq!(ai_game, 10);
    }

    #[test]
    fn beating_easy_ai_barely_moves_a_strong_player() {
        assert_eq!(update_pvai((1600, SETTLED), Some("easy"), true), 0);
        assert_eq!(update_pvai((1600, SETTLED), Some("easy"), false), -12);
    }

    #[test]
    fn ai_ratings_follow_difficulty() {
        assert_eq!(ai_elo(Some("easy")), 900);
        assert_eq!(ai_elo(Some("medium")), 1150);
        assert_eq!(ai_elo(Some("hard")), 1400);
        assert_eq!(ai_elo(Some("insane")), 1650);
        assert_eq!(ai_elo(Some("godlike")), 1150);
        assert_eq!(ai_elo(None), 1150);
    }

    #[test]
    fn rank_tiers_cover_every_band_boundary() {
        let cases = [
            (MIN_ELO, "Novice"),
            (1099, "Novice"),
            (1100, "Apprentice"),
            (DEFAULT_ELO, "Apprentice"),
            (1299, "Apprentice"),
            (1300, "Tactician"),
            (1499, "Tactician"),
            (1500, "Master"),
            (1699, "Master"),
            (1700, "Grandmaster"),
            (1899, "Grandmaster"),
            (1900, "Sultan"),
            (3000, "Sultan"),
        ];
        for (elo, tier) in cases {
            assert_eq!(rank_tier(elo), tier, "elo {elo}");
        }
    }
}
