//! Training loop for Tonj policy + value network.

use crate::ai::encoding::{ACTION_VOCAB_SIZE, STATE_DIM};
use crate::ai::model::PolicyValueNet;
use anyhow::{Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::{loss, optim::ParamsAdamW, Optimizer, VarBuilder, VarMap};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// One training sample: state encoding, action index, outcome (1=win, -1=loss).
#[derive(Clone, serde::Deserialize)]
struct TrainingSample {
    state: Vec<f32>,
    action: usize,
    outcome: f32,
}

/// Load training samples from ndjson file.
/// Skips malformed lines with a warning (e.g. from interrupted generation).
fn load_samples(path: &Path) -> Result<Vec<TrainingSample>> {
    let f = File::open(path).context("open data file")?;
    let reader = BufReader::new(f);
    let mut samples = Vec::new();
    let mut line_num = 0usize;
    for line in reader.lines() {
        line_num += 1;
        let line = line.context("read line")?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let sample: TrainingSample = match serde_json::from_str(line) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(line = line_num, error = %e, "skip malformed ndjson line");
                continue;
            }
        };
        if sample.state.len() != STATE_DIM {
            tracing::warn!(
                line = line_num,
                "skip: invalid state dim (expected {}, got {})",
                STATE_DIM,
                sample.state.len()
            );
            continue;
        }
        if sample.action >= ACTION_VOCAB_SIZE {
            tracing::warn!(
                line = line_num,
                action = sample.action,
                "skip: invalid action index"
            );
            continue;
        }
        samples.push(sample);
    }
    Ok(samples)
}

/// Run the training loop.
pub fn run_training(
    data_path: &Path,
    epochs: usize,
    batch_size: usize,
    lr: f64,
    model_out: &Path,
) -> Result<()> {
    let device = Device::Cpu;
    let samples = load_samples(data_path)?;
    if samples.is_empty() {
        anyhow::bail!("no training samples in {:?}", data_path);
    }
    tracing::info!(
        "loaded {} samples from {:?}",
        samples.len(),
        data_path
    );

    let varmap = VarMap::new();
    let vb = VarBuilder::from_varmap(&varmap, DType::F32, &device);
    let model = PolicyValueNet::new(vb)?;

    let params = ParamsAdamW {
        lr,
        beta1: 0.9,
        beta2: 0.999,
        eps: 1e-8,
        weight_decay: 0.0,
    };
    let vars = varmap.all_vars();
    let mut optimizer = candle_nn::optim::AdamW::new(vars, params)?;

    let n_samples = samples.len();
    let _n_batches = (n_samples + batch_size - 1) / batch_size;

    for epoch in 0..epochs {
        let mut total_loss = 0.0f64;
        let mut n_batches_done = 0;

        for batch_start in (0..n_samples).step_by(batch_size) {
            let batch_end = (batch_start + batch_size).min(n_samples);
            let batch: Vec<_> = samples[batch_start..batch_end].to_vec();

            let b = batch.len();
            let mut state_buf: Vec<f32> = Vec::with_capacity(b * STATE_DIM);
            let mut action_buf = Vec::with_capacity(b);
            let mut outcome_buf = Vec::with_capacity(b);

            for s in &batch {
                state_buf.extend(&s.state);
                action_buf.push(s.action as u32);
                outcome_buf.push(s.outcome);
            }

            let states = Tensor::from_vec(
                state_buf,
                (b, STATE_DIM),
                &device,
            )?;
            let actions = Tensor::from_vec(
                action_buf,
                (b,),
                &device,
            )?;
            let outcomes = Tensor::from_vec(
                outcome_buf,
                (b, 1),
                &device,
            )?;

            let (policy_logits, value) = model.forward(&states)?;

            let policy_loss = loss::cross_entropy(&policy_logits, &actions)?;
            let value_loss = loss::mse(&value, &outcomes)?;
            let loss = (&policy_loss + &value_loss)?;

            optimizer.backward_step(&loss)?;

            total_loss += loss.to_scalar::<f32>()? as f64;
            n_batches_done += 1;
        }

        let avg_loss = total_loss / n_batches_done as f64;
        tracing::info!("epoch {} avg_loss={:.6}", epoch + 1, avg_loss);
    }

    if let Some(parent) = model_out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    varmap.save(model_out)?;
    tracing::info!("saved model to {:?}", model_out);
    Ok(())
}
