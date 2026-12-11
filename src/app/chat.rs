//! PvP chat and quick reactions: wire types, text cleanup and per-seat throttles.
//! The match actor owns one [`ChatThrottle`] and the bounded history.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::Instant;

/// Longest chat message, counted in characters after cleanup.
pub const CHAT_MAX_CHARS: usize = 240;
/// Raw text larger than this cannot clean up to a valid message unless it is
/// mostly padding, so it is refused before any copying or queueing.
pub const CHAT_MAX_RAW_BYTES: usize = 4 * 1024;
/// Chat messages a match remembers and replays to new connections.
pub const CHAT_HISTORY_LIMIT: usize = 50;
/// Messages one seat may send within [`CHAT_WINDOW`].
pub const CHAT_BURST: usize = 5;
pub const CHAT_WINDOW: Duration = Duration::from_secs(5);
/// Minimum gap between two reactions from the same seat.
pub const REACTION_COOLDOWN: Duration = Duration::from_millis(1_200);

pub const CHAT_PVP_ONLY: &str = "chat is only available in PvP matches";
pub const CHAT_RATE_LIMITED: &str = "slow down — too many messages";
pub const REACTION_ON_COOLDOWN: &str = "reaction cooldown";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionKind {
    Applause,
    Fire,
    Laugh,
    Shock,
    Crown,
    Coffee,
    GoodLuck,
    TonjTaunt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatEntry {
    pub id: String,
    pub sender_seat: usize,
    pub sender_name: String,
    pub text: String,
    pub sent_at_ms: u64,
}

impl ChatEntry {
    pub fn new(sender_seat: usize, sender_name: String, text: String, sent_at_ms: u64) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            sender_seat,
            sender_name,
            text,
            sent_at_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionEvent {
    pub id: String,
    pub sender_seat: usize,
    pub sender_name: String,
    pub kind: ReactionKind,
    pub sent_at_ms: u64,
}

impl ReactionEvent {
    pub fn new(
        sender_seat: usize,
        sender_name: String,
        kind: ReactionKind,
        sent_at_ms: u64,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            sender_seat,
            sender_name,
            kind,
            sent_at_ms,
        }
    }
}

/// Payload of a client `chat_message` frame.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChatMessageRequest {
    pub text: String,
}

/// Payload of a client `reaction` frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ReactionRequest {
    pub kind: ReactionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatTextError {
    Empty,
    TooLong,
}

impl ChatTextError {
    pub fn reason(self) -> &'static str {
        match self {
            ChatTextError::Empty => "message is empty",
            // Must state CHAT_MAX_CHARS; a test keeps the two in step.
            ChatTextError::TooLong => "message is too long (240 characters max)",
        }
    }
}

/// Single-line text fit to show the opponent: newlines and tabs become spaces,
/// other control characters are dropped, and runs of whitespace collapse to one.
pub fn sanitize_chat_text(raw: &str) -> Result<String, ChatTextError> {
    if raw.len() > CHAT_MAX_RAW_BYTES {
        return Err(ChatTextError::TooLong);
    }
    let printable: String = raw
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    let words: Vec<&str> = printable.split_whitespace().collect();
    let text = words.join(" ");
    if text.is_empty() {
        return Err(ChatTextError::Empty);
    }
    if text.chars().count() > CHAT_MAX_CHARS {
        return Err(ChatTextError::TooLong);
    }
    Ok(text)
}

/// Per-seat anti-spam state. Uses tokio's clock so paused-time tests are exact.
#[derive(Debug, Default)]
pub struct ChatThrottle {
    recent_chats: [VecDeque<Instant>; 2],
    last_reaction: [Option<Instant>; 2],
}

impl ChatThrottle {
    /// Record a chat message from `seat` at `now` if the seat is under its burst limit.
    pub fn allow_chat(&mut self, seat: usize, now: Instant) -> bool {
        let Some(sent) = self.recent_chats.get_mut(seat) else {
            return false;
        };
        while sent
            .front()
            .is_some_and(|&at| now.saturating_duration_since(at) >= CHAT_WINDOW)
        {
            sent.pop_front();
        }
        if sent.len() >= CHAT_BURST {
            return false;
        }
        sent.push_back(now);
        true
    }

    /// Record a reaction from `seat` at `now` unless its cooldown is still running.
    pub fn allow_reaction(&mut self, seat: usize, now: Instant) -> bool {
        let Some(last) = self.last_reaction.get_mut(seat) else {
            return false;
        };
        let cooling = last.is_some_and(|at| now.saturating_duration_since(at) < REACTION_COOLDOWN);
        if cooling {
            return false;
        }
        *last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaction_kinds_use_snake_case_names() {
        let names: Vec<String> = [
            ReactionKind::Applause,
            ReactionKind::Fire,
            ReactionKind::Laugh,
            ReactionKind::Shock,
            ReactionKind::Crown,
            ReactionKind::Coffee,
            ReactionKind::GoodLuck,
            ReactionKind::TonjTaunt,
        ]
        .iter()
        .map(|kind| {
            serde_json::to_value(kind)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
        assert_eq!(
            names,
            [
                "applause",
                "fire",
                "laugh",
                "shock",
                "crown",
                "coffee",
                "good_luck",
                "tonj_taunt"
            ]
        );
    }

    #[test]
    fn unknown_reaction_kind_is_rejected() {
        let parsed = serde_json::from_str::<ReactionRequest>(r#"{"kind":"GoodLuck"}"#);
        assert!(parsed.is_err());
    }

    #[test]
    fn chat_text_is_trimmed_and_newlines_and_tabs_become_single_spaces() {
        let cleaned = sanitize_chat_text("  hello\n\n\tthere \r\n friend  ").unwrap();
        assert_eq!(cleaned, "hello there friend");
    }

    #[test]
    fn chat_text_drops_other_control_characters() {
        let cleaned = sanitize_chat_text("gg\u{0}\u{1b}[31m wp\u{7f}").unwrap();
        assert_eq!(cleaned, "gg[31m wp");
    }

    #[test]
    fn blank_or_control_only_chat_text_is_empty() {
        for raw in ["", "   ", "\n\t\r", "\u{0}\u{7}"] {
            assert_eq!(
                sanitize_chat_text(raw),
                Err(ChatTextError::Empty),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn chat_length_limit_counts_characters_not_bytes() {
        let at_limit = "é".repeat(CHAT_MAX_CHARS);
        assert_eq!(sanitize_chat_text(&at_limit).unwrap(), at_limit);
        let over = "é".repeat(CHAT_MAX_CHARS + 1);
        assert_eq!(sanitize_chat_text(&over), Err(ChatTextError::TooLong));
    }

    #[test]
    fn too_long_reason_states_the_current_limit() {
        let limit = format!("({CHAT_MAX_CHARS} characters max)");
        assert!(ChatTextError::TooLong.reason().contains(&limit));
    }

    #[test]
    fn oversized_raw_text_is_too_long_even_if_it_is_mostly_spaces() {
        let padded = format!("hi{}", " ".repeat(CHAT_MAX_RAW_BYTES));
        assert_eq!(sanitize_chat_text(&padded), Err(ChatTextError::TooLong));
        let modest_padding = format!("hi{}there", " ".repeat(1_000));
        assert_eq!(sanitize_chat_text(&modest_padding).unwrap(), "hi there");
    }

    #[test]
    fn chat_burst_limit_slides_with_the_window() {
        let mut throttle = ChatThrottle::default();
        let start = Instant::now();
        for _ in 0..CHAT_BURST {
            assert!(throttle.allow_chat(0, start));
        }
        assert!(!throttle.allow_chat(0, start + Duration::from_millis(4_999)));
        assert!(
            throttle.allow_chat(1, start),
            "seats are limited separately"
        );
        assert!(throttle.allow_chat(0, start + CHAT_WINDOW));
    }

    #[test]
    fn reaction_cooldown_is_per_seat() {
        let mut throttle = ChatThrottle::default();
        let start = Instant::now();
        assert!(throttle.allow_reaction(0, start));
        assert!(!throttle.allow_reaction(0, start + Duration::from_millis(1_199)));
        assert!(throttle.allow_reaction(1, start));
        assert!(throttle.allow_reaction(0, start + REACTION_COOLDOWN));
    }

    #[test]
    fn unknown_seats_are_never_allowed() {
        let mut throttle = ChatThrottle::default();
        assert!(!throttle.allow_chat(2, Instant::now()));
        assert!(!throttle.allow_reaction(2, Instant::now()));
    }
}
