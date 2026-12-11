//! Rating settlement when a match finishes, under paused tokio time.

use super::*;
use serde_json::json;

/// Past the provisional period, so K = 24 below 2000.
const SETTLED_GAMES: u32 = 30;

fn resign(conn_id: u64, user_id: &str) -> MatchCommand {
    MatchCommand::Resign {
        conn_id,
        user_id: user_id.to_string(),
    }
}

fn rating_write(user_id: &str, new_elo: i32, won: bool) -> RatingWrite {
    RatingWrite {
        user_id: user_id.to_string(),
        new_elo,
        won,
    }
}

fn settled_pair() -> MemoryStore {
    MemoryStore::default()
        .with_rating("u1", 1200, SETTLED_GAMES)
        .with_rating("u2", 1200, SETTLED_GAMES)
}

/// Seat and rating figures from a `match_state` or `match_update` message.
fn rating_view(message: &serde_json::Value) -> (serde_json::Value, serde_json::Value, [i64; 2]) {
    let state = match message["kind"].as_str() {
        Some("match_update") => &message["payload"]["state"],
        _ => &message["payload"],
    };
    let seat_elo = |seat: usize| state["players"][seat]["elo"].as_i64().unwrap();
    (
        state["elo_delta"].clone(),
        state["new_elo"].clone(),
        [seat_elo(0), seat_elo(1)],
    )
}

async fn wait_until_stopped(harness: Harness) -> Arc<MemoryStore> {
    let store = harness.store.clone();
    tokio::time::timeout(Duration::from_secs(3_600), harness.task)
        .await
        .expect("actor stops on its own")
        .unwrap();
    store
}

#[tokio::test(start_paused = true)]
async fn running_match_shows_ratings_but_no_change() {
    let mut doc = match_doc(MatchMode::Pvp, &["u1", "u2"], &pvp_game());
    doc.player_elos = Some([1350, 1720]);
    let harness = start_from_doc(doc, pvp_game(), MemoryStore::default()).await;

    let (_rx, snapshot) = harness.subscribe(1, "u1", 0).await;

    let (delta, new_elo, elos) = rating_view(&snapshot);
    assert_eq!(elos, [1350, 1720]);
    assert!(delta.is_null() && new_elo.is_null());
    assert_eq!(
        snapshot["payload"]["players"][1]["rank_tier"],
        "Grandmaster"
    );
}

#[tokio::test(start_paused = true)]
async fn pvp_result_shows_each_seat_its_own_rating_change() {
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), settled_pair()).await;
    let (mut loser, _) = harness.subscribe(1, "u1", 0).await;
    let (mut winner, _) = harness.subscribe(2, "u2", 1).await;

    harness.send(resign(1, "u1")).await;

    let loser_view = rating_view(&wire(loser.recv().await.unwrap()));
    let winner_view = rating_view(&wire(winner.recv().await.unwrap()));
    assert_eq!(loser_view, (json!(-12), json!(1188), [1188, 1212]));
    assert_eq!(winner_view, (json!(12), json!(1212), [1188, 1212]));
}

#[tokio::test(start_paused = true)]
async fn pvp_result_is_saved_with_the_match_before_it_is_broadcast() {
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), settled_pair()).await;
    let (mut loser, _) = harness.subscribe(1, "u1", 0).await;

    harness.send(resign(1, "u1")).await;
    loser.recv().await.unwrap();

    let saves = harness.store.saves();
    let last = saves.last().expect("saved before broadcast");
    assert_eq!(last.status, MatchStatus::Finished);
    let settlement = EloSettlement {
        deltas: [-12, 12],
        player_elos: [1188, 1212],
    };
    assert_eq!(last.elo, Some(settlement));
    let expected_writes = vec![
        rating_write("u1", 1188, false),
        rating_write("u2", 1212, true),
    ];
    assert_eq!(harness.store.rating_writes(), expected_writes);
    let winner_record = harness.store.rating("u2").unwrap();
    assert_eq!(
        (
            winner_record.games_played,
            winner_record.wins,
            winner_record.losses
        ),
        (SETTLED_GAMES + 1, 1, 0)
    );
}

#[tokio::test(start_paused = true)]
async fn first_match_of_new_players_uses_the_provisional_k_factor() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (mut winner, _) = harness.subscribe(2, "u2", 1).await;

    harness.send(resign(2, "u1")).await;

    let view = rating_view(&wire(winner.recv().await.unwrap()));
    assert_eq!(view, (json!(20), json!(1220), [1180, 1220]));
    let newcomer = harness
        .store
        .rating("u1")
        .expect("rating created on first match");
    assert_eq!((newcomer.elo, newcomer.games_played), (1180, 1));
}

#[tokio::test(start_paused = true)]
async fn pvai_result_rates_only_the_human_at_half_weight() {
    let game = GameState::new("u1", "AI Dune", RulesConfig::default());
    let mut doc = match_doc(MatchMode::Pvai, &["u1", "AI Dune"], &game);
    doc.ai_profile = Some("medium".to_string());
    doc.player_elos = Some([1150, 1150]);
    let store = MemoryStore::default().with_rating("u1", 1150, SETTLED_GAMES);
    let harness = start_from_doc(doc, game, store).await;
    let (mut human, _) = harness.subscribe(1, "u1", 0).await;

    harness.send(resign(1, "u1")).await;

    let view = rating_view(&wire(human.recv().await.unwrap()));
    assert_eq!(view, (json!(-6), json!(1144), [1144, 1150]));
    assert_eq!(
        harness.store.rating_writes(),
        vec![rating_write("u1", 1144, false)]
    );
    let saved = harness.store.saves().last().cloned().unwrap();
    assert_eq!(saved.elo.map(|settlement| settlement.deltas), Some([-6, 0]));
}

#[tokio::test(start_paused = true)]
async fn a_second_resign_does_not_rate_the_match_again() {
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), settled_pair()).await;
    let (mut first, _) = harness.subscribe(1, "u1", 0).await;
    let (mut second, _) = harness.subscribe(2, "u2", 1).await;
    harness.send(resign(1, "u1")).await;
    first.recv().await.unwrap();
    second.recv().await.unwrap();

    harness.send(resign(2, "u2")).await;

    assert_eq!(wire(second.recv().await.unwrap())["kind"], "error");
    let store = wait_until_stopped(harness).await;
    assert_eq!(store.rating_writes().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn failed_match_saves_are_retried_without_rating_twice() {
    let store = settled_pair();
    *store.failures_left.lock().unwrap() = 3;
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), store).await;
    let (mut loser, _) = harness.subscribe(1, "u1", 0).await;

    harness.send(resign(1, "u1")).await;
    loser.recv().await.unwrap();
    assert!(
        harness.store.rating_writes().is_empty(),
        "ratings wait until the match itself is saved"
    );
    drop(loser);
    let store = wait_until_stopped(harness).await;

    let expected_writes = vec![
        rating_write("u1", 1188, false),
        rating_write("u2", 1212, true),
    ];
    assert_eq!(store.rating_writes(), expected_writes);
    let saves = store.saves();
    assert_eq!(saves.len(), 1);
    assert_eq!(
        saves[0].elo.map(|settlement| settlement.deltas),
        Some([-12, 12])
    );
}

#[tokio::test(start_paused = true)]
async fn failed_rating_write_is_retried_for_that_player_only() {
    let store = settled_pair();
    *store.rating_write_failures_left.lock().unwrap() = 1;
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), store).await;
    let (mut loser, _) = harness.subscribe(1, "u1", 0).await;

    harness.send(resign(1, "u1")).await;
    loser.recv().await.unwrap();
    drop(loser);
    let store = wait_until_stopped(harness).await;

    let expected_writes = vec![
        rating_write("u1", 1188, false),
        rating_write("u2", 1212, true),
    ];
    assert_eq!(store.rating_writes(), expected_writes);
    for user_id in ["u1", "u2"] {
        let record = store.rating(user_id).unwrap();
        assert_eq!(record.games_played, SETTLED_GAMES + 1, "{user_id}");
    }
}

#[tokio::test(start_paused = true)]
async fn rating_change_is_broadcast_once_a_retry_manages_to_rate_the_match() {
    let store = settled_pair();
    *store.rating_read_failures_left.lock().unwrap() = 1;
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), store).await;
    let (mut winner, _) = harness.subscribe(2, "u2", 1).await;

    harness.send(resign(2, "u1")).await;
    let unrated = wire(winner.recv().await.unwrap());
    assert_eq!(unrated["payload"]["state"]["status"], "Finished");
    assert!(rating_view(&unrated).0.is_null());

    let rated = wire(winner.recv().await.unwrap());

    assert_eq!(rated["kind"], "match_update");
    assert_eq!(rating_view(&rated), (json!(12), json!(1212), [1188, 1212]));
    assert_eq!(harness.store.rating_writes().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn reconnecting_to_a_rated_match_shows_the_change_without_rating_again() {
    let mut game = pvp_game();
    game.resign(0).unwrap();
    let mut doc = match_doc(MatchMode::Pvp, &["u1", "u2"], &game);
    doc.elo_applied = true;
    doc.elo_deltas = Some([-12, 12]);
    doc.player_elos = Some([1188, 1212]);
    let harness = start_from_doc(doc, game, settled_pair()).await;

    let (_rx, snapshot) = harness.subscribe(1, "u1", 0).await;

    assert_eq!(
        rating_view(&snapshot),
        (json!(-12), json!(1188), [1188, 1212])
    );
    let store = wait_until_stopped(harness).await;
    assert!(store.rating_writes().is_empty());
    assert!(store.saves().is_empty());
}

#[tokio::test(start_paused = true)]
async fn abandoned_match_is_rated_as_a_forfeit() {
    let harness = start_with_store(MatchMode::Pvp, &["u1", "u2"], pvp_game(), settled_pair()).await;

    let store = wait_until_stopped(harness).await;

    let writes = store.rating_writes();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes.iter().filter(|write| write.won).count(), 1);
}
