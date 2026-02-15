//! Policy + value network for Tonj game AI.

use crate::ai::encoding::{ACTION_VOCAB_SIZE, STATE_DIM};
use candle_core::{Result, Tensor};
use candle_nn::{linear, Linear, Module, VarBuilder};

/// Policy + value MLP for imitation/RL learning.
/// Input (batch, STATE_DIM) -> policy logits (batch, ACTION_VOCAB_SIZE) + value (batch, 1).
#[derive(Clone)]
pub struct PolicyValueNet {
    layer1: Linear,
    layer2: Linear,
    layer3: Linear,
    policy_head: Linear,
    value_head: Linear,
}

impl PolicyValueNet {
    pub fn new(vb: VarBuilder) -> Result<Self> {
        let vb1 = vb.pp("layer1");
        let vb2 = vb.pp("layer2");
        let vb3 = vb.pp("layer3");
        let vb_policy = vb.pp("policy_head");
        let vb_value = vb.pp("value_head");

        Ok(Self {
            layer1: linear(STATE_DIM, 256, vb1)?,
            layer2: linear(256, 256, vb2)?,
            layer3: linear(256, 128, vb3)?,
            policy_head: linear(128, ACTION_VOCAB_SIZE, vb_policy)?,
            value_head: linear(128, 1, vb_value)?,
        })
    }

    /// Forward pass. Returns (policy_logits, value).
    /// xs: (batch, STATE_DIM)
    pub fn forward(&self, xs: &Tensor) -> Result<(Tensor, Tensor)> {
        let mut x = xs.clone();
        x = self.layer1.forward(&x)?;
        x = x.relu()?;
        x = self.layer2.forward(&x)?;
        x = x.relu()?;
        x = self.layer3.forward(&x)?;
        x = x.relu()?;

        let policy = self.policy_head.forward(&x)?;
        let value = self.value_head.forward(&x)?;
        let value = value.tanh()?;
        Ok((policy, value))
    }
}
