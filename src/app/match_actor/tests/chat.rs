//! PvP chat and quick reactions through the actor, under paused tokio time.

use super::*;
use crate::app::chat::{
    CHAT_BURST, CHAT_HISTORY_LIMIT, CHAT_MAX_CHARS, CHAT_WINDOW, REACTION_COOLDOWN,
};

fn chat(conn_id: u64, user_id: &str, text: &str) -> MatchCommand {
    MatchCommand::ChatMessage {
        conn_id,
        user_id: user_id.to_string(),
        text: text.to_string(),
    }
}

fn react(conn_id: u64, user_id: &str, kind: ReactionKind) -> MatchCommand {
    MatchCommand::Reaction {
        conn_id,
        user_id: user_id.to_string(),
        kind,
    }
}

async fn next(rx: &mut mpsc::Receiver<WsServerMessage>) -> serde_json::Value {
    wire(rx.recv().await.expect("message"))
}

fn assert_quiet(rx: &mut mpsc::Receiver<WsServerMessage>) {
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
}

fn assert_error(message: &serde_json::Value, reason: &str) {
    assert_eq!(message["kind"], "error");
    assert_eq!(message["payload"]["reason"], reason);
}

/// A PvP match with both players connected (conn 1 = seat 0, conn 2 = seat 1).
async fn pvp_pair() -> (
    Harness,
    mpsc::Receiver<WsServerMessage>,
    mpsc::Receiver<WsServerMessage>,
) {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (first, _) = harness.subscribe(1, "u1", 0).await;
    let (second, _) = harness.subscribe(2, "u2", 1).await;
    (harness, first, second)
}

#[tokio::test(start_paused = true)]
async fn pvp_chat_is_cleaned_and_delivered_to_both_players() {
    let (harness, mut sender, mut opponent) = pvp_pair().await;

    harness.send(chat(1, "u1", "  gg\n\twp \u{7}  ")).await;

    let received = next(&mut opponent).await;
    assert_eq!(received["kind"], "chat_message");
    let entry = &received["payload"];
    assert_eq!(entry["text"], "gg wp");
    assert_eq!(entry["sender_seat"], 0);
    assert_eq!(entry["sender_name"], "Player 1");
    assert!(entry["sent_at_ms"].as_u64().unwrap() > 0);
    assert!(uuid::Uuid::parse_str(entry["id"].as_str().unwrap()).is_ok());
    assert_eq!(
        next(&mut sender).await,
        received,
        "sender sees the same entry"
    );
}

#[tokio::test(start_paused = true)]
async fn empty_chat_is_rejected_only_to_the_sender() {
    let (harness, mut sender, mut opponent) = pvp_pair().await;

    harness.send(chat(1, "u1", " \n\t\r ")).await;

    assert_error(&next(&mut sender).await, "message is empty");
    assert_quiet(&mut opponent);
}

#[tokio::test(start_paused = true)]
async fn chat_longer_than_the_limit_is_rejected() {
    let (harness, mut sender, mut opponent) = pvp_pair().await;

    harness
        .send(chat(2, "u2", &"x".repeat(CHAT_MAX_CHARS + 1)))
        .await;
    assert_error(
        &next(&mut opponent).await,
        "message is too long (240 characters max)",
    );
    assert_quiet(&mut sender);

    harness
        .send(chat(2, "u2", &"x".repeat(CHAT_MAX_CHARS)))
        .await;
    assert_eq!(next(&mut sender).await["kind"], "chat_message");
}

#[tokio::test(start_paused = true)]
async fn chat_history_keeps_the_latest_fifty_and_replays_on_subscribe() {
    let users = ["u1", "u2"];
    let harness = start(MatchMode::Pvp, &users, pvp_game()).await;
    let sent = CHAT_HISTORY_LIMIT + 5;
    // Alternate seats and space messages out to stay under the burst limit.
    for index in 0..sent {
        let seat = index % 2;
        let text = format!("msg {index}");
        harness
            .send(chat(10 + seat as u64, users[seat], &text))
            .await;
        tokio::time::sleep(Duration::from_millis(600)).await;
    }

    let (mut late, _) = harness.subscribe(7, "u2", 1).await;

    let history = next(&mut late).await;
    assert_eq!(history["kind"], "chat_history");
    let messages = history["payload"]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), CHAT_HISTORY_LIMIT);
    assert_eq!(messages[0]["text"], "msg 5");
    assert_eq!(messages[CHAT_HISTORY_LIMIT - 1]["text"], "msg 54");
    assert_eq!(messages[0]["sender_name"], "Player 2");
    assert_quiet(&mut late);
}

#[tokio::test(start_paused = true)]
async fn pvp_subscriber_gets_no_history_when_nobody_has_chatted() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (mut watcher, _) = harness.subscribe(1, "u1", 0).await;
    assert_quiet(&mut watcher);
}

#[tokio::test(start_paused = true)]
async fn chat_burst_over_the_limit_is_refused_until_the_window_passes() {
    let (harness, mut sender, mut opponent) = pvp_pair().await;
    for index in 0..CHAT_BURST {
        harness.send(chat(1, "u1", &format!("spam {index}"))).await;
        assert_eq!(next(&mut sender).await["kind"], "chat_message");
        assert_eq!(next(&mut opponent).await["kind"], "chat_message");
    }

    harness.send(chat(1, "u1", "one too many")).await;
    assert_error(&next(&mut sender).await, "slow down — too many messages");
    assert_quiet(&mut opponent);

    harness.send(chat(2, "u2", "my turn to talk")).await;
    assert_eq!(next(&mut sender).await["payload"]["sender_seat"], 1);
    assert_eq!(next(&mut opponent).await["payload"]["sender_seat"], 1);

    tokio::time::sleep(CHAT_WINDOW).await;
    harness.send(chat(1, "u1", "back again")).await;
    assert_eq!(next(&mut opponent).await["payload"]["text"], "back again");
}

#[tokio::test(start_paused = true)]
async fn reactions_are_delivered_and_cooled_down_per_seat() {
    let (harness, mut sender, mut opponent) = pvp_pair().await;

    harness.send(react(1, "u1", ReactionKind::GoodLuck)).await;
    let received = next(&mut opponent).await;
    assert_eq!(received["kind"], "reaction");
    assert_eq!(received["payload"]["kind"], "good_luck");
    assert_eq!(received["payload"]["sender_seat"], 0);
    assert_eq!(received["payload"]["sender_name"], "Player 1");
    assert!(received["payload"]["sent_at_ms"].as_u64().unwrap() > 0);
    assert_eq!(next(&mut sender).await, received);

    harness.send(react(1, "u1", ReactionKind::Fire)).await;
    assert_error(&next(&mut sender).await, "reaction cooldown");
    assert_quiet(&mut opponent);

    harness.send(react(2, "u2", ReactionKind::TonjTaunt)).await;
    assert_eq!(next(&mut sender).await["payload"]["kind"], "tonj_taunt");
    assert_eq!(next(&mut opponent).await["payload"]["kind"], "tonj_taunt");

    tokio::time::sleep(REACTION_COOLDOWN).await;
    harness.send(react(1, "u1", ReactionKind::Crown)).await;
    assert_eq!(next(&mut opponent).await["payload"]["kind"], "crown");
}

#[tokio::test(start_paused = true)]
async fn pvai_rejects_chat_and_reactions_only_to_the_sender() {
    let mut game = GameState::new("u1", "AI Dune", RulesConfig::default());
    game.turn_player = 0;
    let harness = start(MatchMode::Pvai, &["u1", "AI Dune"], game).await;
    let (mut offender, _) = harness.subscribe(1, "u1", 0).await;
    let (mut other_tab, _) = harness.subscribe(2, "u1", 0).await;

    harness.send(chat(1, "u1", "hello bot")).await;
    assert_error(
        &next(&mut offender).await,
        "chat is only available in PvP matches",
    );
    harness.send(react(1, "u1", ReactionKind::Laugh)).await;
    assert_error(
        &next(&mut offender).await,
        "chat is only available in PvP matches",
    );

    assert_quiet(&mut other_tab);
    let (mut late, _) = harness.subscribe(3, "u1", 0).await;
    assert_quiet(&mut late);
}

#[tokio::test(start_paused = true)]
async fn non_members_cannot_chat_or_react() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (mut player, _) = harness.subscribe(1, "u1", 0).await;
    let (mut intruder, _) = harness.subscribe(5, "intruder", 0).await;

    harness.send(chat(5, "intruder", "hi")).await;
    assert_error(&next(&mut intruder).await, "not a player in this match");
    harness
        .send(react(5, "intruder", ReactionKind::Shock))
        .await;
    assert_error(&next(&mut intruder).await, "not a player in this match");

    assert_quiet(&mut player);
}
