//! Training binary for Tonj AI policy + value network.
//! Usage: cargo run --bin train -- --data data/games.ndjson --epochs 50 --batch-size 64

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "train")]
struct Args {
    #[arg(long, default_value = "data/games.ndjson")]
    data: PathBuf,

    #[arg(long, default_value_t = 50)]
    epochs: usize,

    #[arg(long, default_value_t = 64)]
    batch_size: usize,

    #[arg(long, default_value_t = 0.001)]
    lr: f64,

    #[arg(long, default_value = "assets/models/tonj_policy.safetensors")]
    model_out: PathBuf,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let args = Args::parse();
    tonj::ai::training::run_training(
        &args.data,
        args.epochs,
        args.batch_size,
        args.lr,
        &args.model_out,
    )
}
