//! Neural network bot that uses a trained policy+value model for inference.

use crate::ai::encoding::{action_index_to_move, encode_state, legal_move_mask, STATE_DIM};
use crate::ai::model::PolicyValueNet;
use crate::domain::rules::{GameState, Move};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use std::path::Path;

/// Neural network bot. Loads model from safetensors; falls back to None if not available.
pub fn load_nn_bot(path: impl AsRef<Path>) -> anyhow::Result<Option<NnBot>> {
    let path = path.as_ref();
    if !path.exists() {
        tracing::debug!("NN model not found at {:?}, skipping NnBot", path);
        return Ok(None);
    }
    let data = std::fs::read(path)?;
    let device = Device::Cpu;
    let vb = VarBuilder::from_buffered_safetensors(data, DType::F32, &device)?;
    let model = PolicyValueNet::new(vb)?;
    Ok(Some(NnBot {
        model,
        temperature: 0.5,
    }))
}

#[derive(Clone)]
pub struct NnBot {
    model: PolicyValueNet,
    temperature: f32,
}

impl NnBot {
    pub fn with_temperature(mut self, temp: f32) -> Self {
        self.temperature = temp;
        self
    }

    pub fn select_move(&self, state: &GameState, player: usize) -> Option<Move> {
        let legal = state.legal_moves(player);
        if legal.is_empty() {
            return None;
        }

        let state_vec = encode_state(state);
        let mask = legal_move_mask(state);

        let device = Device::Cpu;
        let input = match Tensor::from_vec(
            state_vec,
            (1, STATE_DIM),
            &device,
        ) {
            Ok(t) => t,
            Err(_) => return legal.first().cloned(),
        };

        let (policy, _value) = match self.model.forward(&input) {
            Ok(x) => x,
            Err(_) => return legal.first().cloned(),
        };

        let logits_vec: Vec<f32> = match policy.flatten_all() {
            Ok(t) => t.to_vec1().unwrap_or_default(),
            Err(_) => return legal.first().cloned(),
        };

        let best_idx = (0..mask.len())
            .filter(|&i| mask[i])
            .max_by(|&a, &b| {
                let va = logits_vec.get(a).copied().unwrap_or(f32::NEG_INFINITY) / self.temperature;
                let vb = logits_vec.get(b).copied().unwrap_or(f32::NEG_INFINITY) / self.temperature;
                va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal)
            })?;

        action_index_to_move(best_idx, state)
    }
}
