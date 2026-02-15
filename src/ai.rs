use crate::rules::{GameState, Move};
use rand::seq::SliceRandom;
use rand::thread_rng;
use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiProfile {
    pub name: String,
    pub max_iterations: usize,
    pub exploration_c: f64,
    pub rollout_depth: usize,
    pub mistake_rate: f64,
}

impl AiProfile {
    pub fn easy() -> Self {
        Self {
            name: "easy".to_string(),
            max_iterations: 200,
            exploration_c: 1.0,
            rollout_depth: 10,
            mistake_rate: 0.35,
        }
    }

    pub fn medium() -> Self {
        Self {
            name: "medium".to_string(),
            max_iterations: 600,
            exploration_c: 1.3,
            rollout_depth: 18,
            mistake_rate: 0.2,
        }
    }

    pub fn hard() -> Self {
        Self {
            name: "hard".to_string(),
            max_iterations: 1400,
            exploration_c: 1.6,
            rollout_depth: 26,
            mistake_rate: 0.08,
        }
    }

    pub fn insane() -> Self {
        Self {
            name: "insane".to_string(),
            max_iterations: 3000,
            exploration_c: 2.0,
            rollout_depth: 36,
            mistake_rate: 0.02,
        }
    }
}

pub trait Bot {
    fn select_move(&self, state: &GameState, player: usize) -> Option<Move>;
}

pub struct HeuristicBot;

impl Bot for HeuristicBot {
    fn select_move(&self, state: &GameState, player: usize) -> Option<Move> {
        let mut moves = state.legal_moves(player);
        if moves.is_empty() {
            return None;
        }
        moves.sort_by_key(|mv| match mv {
            Move::Play { target, .. } => match target {
                crate::rules::ZoneTarget::Foundation { .. } => 3,
                crate::rules::ZoneTarget::House { .. } => 2,
                _ => 1,
            },
            Move::DiscardToFire { .. } => 1,
            Move::Draw => 0,
            Move::TonjInterrupt { .. } => 4,
            Move::Resign => -1,
        });
        moves.last().cloned()
    }
}

pub struct IsmctsBot {
    pub profile: AiProfile,
}

impl Bot for IsmctsBot {
    fn select_move(&self, state: &GameState, player: usize) -> Option<Move> {
        let mut rng = thread_rng();
        let legal = state.legal_moves(player);
        if legal.is_empty() {
            return None;
        }
        if rng.gen::<f64>() < self.profile.mistake_rate {
            return legal.choose(&mut rng).cloned();
        }
        let mut best_move = legal[0].clone();
        let mut best_score = f64::MIN;
        for mv in legal {
            let mut score = 0.0;
            for _ in 0..self.profile.max_iterations {
                let mut sim = state.clone();
                if sim.apply_move(player, mv.clone()).is_ok() {
                    score += rollout(&mut sim, player, self.profile.rollout_depth);
                }
            }
            if score > best_score {
                best_score = score;
                best_move = mv;
            }
        }
        Some(best_move)
    }
}

fn rollout(state: &mut GameState, player: usize, depth: usize) -> f64 {
    let mut rng = thread_rng();
    for _ in 0..depth {
        let current = state.turn_player;
        let legal = state.legal_moves(current);
        if legal.is_empty() {
            break;
        }
        let mv = legal.choose(&mut rng).cloned();
        if let Some(mv) = mv {
            let _ = state.apply_move(current, mv);
        }
    }
    evaluate_state(state, player)
}

fn evaluate_state(state: &GameState, player: usize) -> f64 {
    let me = &state.players[player];
    let opp = &state.players[1 - player];
    let me_score = me.houses.iter().map(|h| h.len()).sum::<usize>() as f64
        + state
            .foundations
            .iter()
            .map(|f| f.cards.len())
            .sum::<usize>() as f64
        - me.fire.len() as f64;
    let opp_score = opp.houses.iter().map(|h| h.len()).sum::<usize>() as f64
        - opp.fire.len() as f64;
    me_score - opp_score
}
