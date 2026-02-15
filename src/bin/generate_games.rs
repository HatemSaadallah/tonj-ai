//! Generate training data: self-play or vs HeuristicBot games.
//! Usage: cargo run --bin generate_games -- --count 10000 --out data/games.ndjson

use anyhow::Result;
use clap::Parser;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use tonj::ai::bots::{HeuristicBot, IsmctsBot};
use tonj::ai::encoding::{encode_state, move_to_action_index};
use tonj::ai::bots::AiProfile;
use tonj::domain::rules::{GameEvent, GameState, GameStatus, RulesConfig};

#[derive(Parser)]
#[command(name = "generate_games")]
struct Args {
    #[arg(long, default_value_t = 10000)]
    count: usize,

    #[arg(long, default_value = "data/games.ndjson")]
    out: PathBuf,

    /// Use IsmctsBot for expert (slower but stronger). Default: HeuristicBot.
    #[arg(long)]
    use_ismcts: bool,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let args = Args::parse();

    if let Some(parent) = args.out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let f = File::create(&args.out)?;
    let mut w = BufWriter::new(f);

    let expert: Box<dyn tonj::ai::bots::Bot> = if args.use_ismcts {
        Box::new(IsmctsBot {
            profile: AiProfile::medium(),
        })
    } else {
        Box::new(HeuristicBot)
    };

    let mut total_samples = 0usize;

    const MAX_MOVES_PER_GAME: usize = 500;

    for game_id in 0..args.count {
        let mut state = GameState::new("p1", "p2", RulesConfig::default());
        let mut trajectory: Vec<(Vec<f32>, usize, usize)> = Vec::new();
        let mut moves_this_game = 0;

        while state.status == GameStatus::InProgress && moves_this_game < MAX_MOVES_PER_GAME {
            let player = state.turn_player;
            let legal = state.legal_moves(player);
            if legal.is_empty() {
                break;
            }

            let mv = expert.select_move(&state, player).unwrap_or_else(|| legal[0].clone());
            let action_idx = move_to_action_index(&mv).unwrap_or(0);
            let state_vec = encode_state(&state);
            trajectory.push((state_vec, action_idx, player));

            state.apply_move(player, mv)?;
            moves_this_game += 1;
        }

        let winner = match &state.last_event {
            Some(GameEvent::GameEnd { winner: w }) => Some(*w),
            _ => None,
        };

        for (state_vec, action_idx, player) in trajectory {
            let outcome = match winner {
                Some(w) if w == player => 1.0f32,
                Some(_) => -1.0f32,
                None => 0.0f32,
            };
            let line = serde_json::json!({
                "state": state_vec,
                "action": action_idx,
                "outcome": outcome,
            });
            serde_json::to_writer(&mut w, &line)?;
            w.write_all(b"\n")?;
            total_samples += 1;
        }

        if game_id > 0 && game_id % 100 == 0 {
            tracing::info!("game {} done, total samples: {}", game_id, total_samples);
            w.flush()?;
        }
    }

    w.flush()?;
    tracing::info!("generated {} samples to {:?}", total_samples, args.out);
    Ok(())
}
