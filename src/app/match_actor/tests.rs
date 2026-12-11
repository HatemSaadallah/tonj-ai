//! Actor behaviour under paused tokio time, with an in-memory store instead of MongoDB.

use super::*;
use crate::domain::rules::{GameEvent, RulesConfig};
use std::sync::Mutex;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

const MATCH_ID: &str = "m1";

mod chat;
mod elo;

#[derive(Debug, Clone)]
struct SavedProgress {
    status: MatchStatus,
    winner: Option<String>,
    state: GameState,
    elo: Option<EloSettlement>,
}

/// One `record_match_rating` call that reached the store.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RatingWrite {
    user_id: String,
    new_elo: i32,
    won: bool,
}

#[derive(Default)]
struct MemoryStore {
    saves: Mutex<Vec<SavedProgress>>,
    /// Number of upcoming saves that fail, to simulate a database outage.
    failures_left: Mutex<u32>,
    ratings: Mutex<HashMap<String, PlayerRating>>,
    rating_writes: Mutex<Vec<RatingWrite>>,
    /// Number of upcoming rating reads that fail.
    rating_read_failures_left: Mutex<u32>,
    /// Number of upcoming rating writes that fail.
    rating_write_failures_left: Mutex<u32>,
}

/// Spend one simulated failure from `counter`, if any are left.
fn take_failure(counter: &Mutex<u32>) -> Result<(), DbError> {
    let mut left = counter.lock().unwrap();
    if *left > 0 {
        *left -= 1;
        return Err(DbError::Duplicate);
    }
    Ok(())
}

impl MemoryStore {
    fn failing(times: u32) -> Self {
        Self {
            failures_left: Mutex::new(times),
            ..Self::default()
        }
    }

    fn saves(&self) -> Vec<SavedProgress> {
        self.saves.lock().unwrap().clone()
    }

    fn rating_writes(&self) -> Vec<RatingWrite> {
        self.rating_writes.lock().unwrap().clone()
    }

    fn rating(&self, user_id: &str) -> Option<PlayerRating> {
        self.ratings.lock().unwrap().get(user_id).cloned()
    }

    /// Seed a player's stored rating.
    fn with_rating(self, user_id: &str, elo: i32, games_played: u32) -> Self {
        let mut rating = PlayerRating::unrated(user_id, format!("name-{user_id}"));
        rating.elo = elo;
        rating.games_played = games_played;
        self.ratings
            .lock()
            .unwrap()
            .insert(user_id.to_string(), rating);
        self
    }
}

#[async_trait]
impl MatchStore for MemoryStore {
    async fn update_match_progress(
        &self,
        _match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
        elo: Option<&EloSettlement>,
    ) -> Result<(), DbError> {
        take_failure(&self.failures_left)?;
        let saved = SavedProgress {
            status,
            winner: winner.map(str::to_string),
            state: serde_json::from_str(state_json).unwrap(),
            elo: elo.copied(),
        };
        self.saves.lock().unwrap().push(saved);
        Ok(())
    }

    async fn get_rating(&self, user_id: &str) -> Result<PlayerRating, DbError> {
        take_failure(&self.rating_read_failures_left)?;
        let stored = self.rating(user_id);
        Ok(stored.unwrap_or_else(|| PlayerRating::unrated(user_id, format!("name-{user_id}"))))
    }

    async fn record_match_rating(
        &self,
        user_id: &str,
        display_name: &str,
        new_elo: i32,
        won: bool,
    ) -> Result<PlayerRating, DbError> {
        take_failure(&self.rating_write_failures_left)?;
        let mut ratings = self.ratings.lock().unwrap();
        let rating = ratings
            .entry(user_id.to_string())
            .or_insert_with(|| PlayerRating::unrated(user_id, display_name.to_string()));
        rating.elo = new_elo;
        rating.display_name = display_name.to_string();
        rating.games_played += 1;
        if won {
            rating.wins += 1;
        } else {
            rating.losses += 1;
        }
        self.rating_writes.lock().unwrap().push(RatingWrite {
            user_id: user_id.to_string(),
            new_elo,
            won,
        });
        Ok(rating.clone())
    }
}

struct Harness {
    commands: mpsc::Sender<MatchCommand>,
    store: Arc<MemoryStore>,
    registry: Registry,
    task: JoinHandle<()>,
}

async fn start(mode: MatchMode, players: &[&str], state: GameState) -> Harness {
    start_with_store(mode, players, state, MemoryStore::default()).await
}

async fn start_with_store(
    mode: MatchMode,
    players: &[&str],
    state: GameState,
    store: MemoryStore,
) -> Harness {
    let match_doc = match_doc(mode, players, &state);
    start_from_doc(match_doc, state, store).await
}

/// The stored document of a fresh match: no ratings recorded on it yet.
fn match_doc(mode: MatchMode, players: &[&str], state: &GameState) -> MatchDocument {
    MatchDocument {
        _id: MATCH_ID.to_string(),
        status: status_for(state),
        players: players.iter().map(|p| p.to_string()).collect(),
        invite_code: "ABC123".to_string(),
        state_json: String::new(),
        updated_at: chrono::Utc::now(),
        winner: None,
        mode,
        ai_profile: None,
        elo_applied: false,
        elo_deltas: None,
        player_elos: None,
    }
}

async fn start_from_doc(match_doc: MatchDocument, state: GameState, store: MemoryStore) -> Harness {
    let (commands, rx) = mpsc::channel(16);
    let registry: Registry = Arc::new(RwLock::new(HashMap::new()));
    registry.write().await.insert(
        MATCH_ID.to_string(),
        crate::app::match_manager::MatchHandle {
            tx: commands.clone(),
        },
    );
    let store = Arc::new(store);
    let actor = MatchActor::new(match_doc, state, rx, store.clone(), registry.clone(), None);
    Harness {
        commands,
        store,
        registry,
        task: tokio::spawn(actor.run()),
    }
}

fn pvp_game() -> GameState {
    GameState::new("u1", "u2", RulesConfig::default())
}

impl Harness {
    /// Subscribe and consume the initial `match_state` snapshot.
    async fn subscribe(
        &self,
        conn_id: u64,
        user_id: &str,
        seat: usize,
    ) -> (mpsc::Receiver<WsServerMessage>, serde_json::Value) {
        let (tx, mut rx) = mpsc::channel(16);
        let command = MatchCommand::Subscribe {
            conn_id,
            user_id: user_id.to_string(),
            viewer_index: seat,
            tx,
        };
        self.commands.send(command).await.unwrap();
        let snapshot = wire(rx.recv().await.expect("snapshot"));
        assert_eq!(snapshot["kind"], "match_state");
        (rx, snapshot)
    }

    async fn send(&self, command: MatchCommand) {
        self.commands.send(command).await.unwrap();
    }
}

/// The message as the client sees it on the socket.
fn wire(message: WsServerMessage) -> serde_json::Value {
    serde_json::to_value(message).unwrap()
}

fn play_move(conn_id: u64, user_id: &str, mv: Move) -> MatchCommand {
    MatchCommand::PlayerMove {
        conn_id,
        user_id: user_id.to_string(),
        mv,
    }
}

#[tokio::test(start_paused = true)]
async fn subscriber_receives_a_view_for_its_own_seat() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (_rx, snapshot) = harness.subscribe(1, "u2", 1).await;

    assert_eq!(snapshot["payload"]["viewer_index"], 1);
    assert_eq!(snapshot["payload"]["players"][0]["name"], "Player 1");
    let raw = snapshot["payload"].to_string();
    assert!(!raw.contains("\"u1\"") && !raw.contains("\"u2\""));
    assert!(snapshot["payload"]["players"][0].get("hand").is_none());
}

#[tokio::test(start_paused = true)]
async fn errors_reach_only_the_offending_connection() {
    let game = pvp_game();
    let idle_seat = 1 - game.turn_player;
    let users = ["u1", "u2"];
    let harness = start(MatchMode::Pvp, &users, game).await;
    let (mut offender, _) = harness.subscribe(10, users[idle_seat], idle_seat).await;
    let (mut bystander, _) = harness
        .subscribe(11, users[1 - idle_seat], 1 - idle_seat)
        .await;

    harness
        .send(play_move(10, users[idle_seat], Move::DrawFromHand))
        .await;

    let error = wire(offender.recv().await.unwrap());
    assert_eq!(error["kind"], "error");
    assert_eq!(error["payload"]["reason"], "not your turn");
    assert!(matches!(bystander.try_recv(), Err(TryRecvError::Empty)));
    assert!(harness.store.saves().is_empty());
}

#[tokio::test(start_paused = true)]
async fn non_members_cannot_move() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (mut intruder, _) = harness.subscribe(5, "intruder", 0).await;

    harness
        .send(play_move(5, "intruder", Move::DrawFromHand))
        .await;

    let error = wire(intruder.recv().await.unwrap());
    assert_eq!(error["payload"]["reason"], "not a player in this match");
}

#[tokio::test(start_paused = true)]
async fn pvai_human_cannot_move_for_the_ai() {
    let mut game = GameState::new("u1", "AI Dune", RulesConfig::default());
    game.turn_player = 1;
    let ai_move = game.legal_moves(1)[0].clone();
    let harness = start(MatchMode::Pvai, &["u1", "AI Dune"], game).await;
    let (mut human, _) = harness.subscribe(1, "u1", 0).await;

    harness.send(play_move(1, "u1", ai_move)).await;

    let error = wire(human.recv().await.unwrap());
    assert_eq!(error["payload"]["reason"], "not your turn");
}

#[tokio::test(start_paused = true)]
async fn resign_persists_finished_status_and_winner_before_broadcasting() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (mut loser, _) = harness.subscribe(1, "u1", 0).await;
    let (mut opponent, _) = harness.subscribe(2, "u2", 1).await;

    harness
        .send(MatchCommand::Resign {
            conn_id: 1,
            user_id: "u1".to_string(),
        })
        .await;

    let update = wire(opponent.recv().await.unwrap());
    assert_eq!(update["kind"], "match_update");
    assert_eq!(update["payload"]["state"]["winner"], 1);
    assert_eq!(
        update["payload"]["state"]["last_event"],
        serde_json::json!({ "Resigned": { "player": 0, "winner": 1 } })
    );
    assert_eq!(wire(loser.recv().await.unwrap())["kind"], "match_update");
    let saves = harness.store.saves();
    let last = saves.last().expect("persisted before broadcast");
    assert_eq!(last.status, MatchStatus::Finished);
    assert_eq!(last.winner.as_deref(), Some("u2"));
}

#[tokio::test(start_paused = true)]
async fn waiting_match_runs_no_turn_timer() {
    let game = GameState::new_waiting("u1", RulesConfig::default());
    let harness = start(MatchMode::Pvp, &["u1"], game).await;
    let (mut host, _) = harness.subscribe(1, "u1", 0).await;

    tokio::time::sleep(Duration::from_secs(3_600)).await;

    assert!(harness.store.saves().is_empty());
    assert!(matches!(host.try_recv(), Err(TryRecvError::Empty)));
}

#[tokio::test(start_paused = true)]
async fn joining_player_starts_the_waiting_game() {
    let mut game = GameState::new_waiting("u1", RulesConfig::default());
    let harness = start(MatchMode::Pvp, &["u1"], game.clone()).await;
    let (mut host, _) = harness.subscribe(1, "u1", 0).await;
    game.start_waiting_game("u2").unwrap();

    harness
        .send(MatchCommand::PlayerJoined {
            players: vec!["u1".to_string(), "u2".to_string()],
            state: Box::new(game),
            player_elos: [1300, 1250],
        })
        .await;

    let update = wire(host.recv().await.unwrap());
    assert_eq!(update["payload"]["state"]["status"], "InProgress");
    assert_eq!(update["payload"]["state"]["players"][1]["name"], "Player 2");
    assert_eq!(update["payload"]["state"]["players"][1]["elo"], 1250);
    assert_eq!(
        update["payload"]["state"]["players"][1]["rank_tier"],
        "Apprentice"
    );
}

#[tokio::test(start_paused = true)]
async fn abandoned_match_is_forfeited_then_evicted() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;

    tokio::time::timeout(Duration::from_secs(3_600), harness.task)
        .await
        .expect("actor stops on its own")
        .unwrap();

    let last = harness
        .store
        .saves()
        .last()
        .cloned()
        .expect("progress saved");
    assert_eq!(last.status, MatchStatus::Finished);
    let winner = last.winner.expect("winner recorded");
    assert!(winner == "u1" || winner == "u2");
    assert!(matches!(
        last.state.last_event,
        Some(GameEvent::Resigned { .. })
    ));
    assert!(!harness.registry.read().await.contains_key(MATCH_ID));
}

#[tokio::test(start_paused = true)]
async fn ai_seat_plays_on_its_own_clock() {
    let mut game = GameState::new("u1", "AI Dune", RulesConfig::default());
    game.turn_player = 1;
    let harness = start(MatchMode::Pvai, &["u1", "AI Dune"], game).await;
    let (mut human, _) = harness.subscribe(1, "u1", 0).await;

    let update = wire(human.recv().await.unwrap());

    assert_eq!(update["kind"], "match_update");
    let saved = harness.store.saves();
    assert!(!saved.is_empty(), "AI move persisted");
    assert_eq!(saved[0].status, MatchStatus::Active);
}

#[tokio::test(start_paused = true)]
async fn finished_match_closes_subscriptions_after_the_grace_period() {
    let mut game = pvp_game();
    game.resign(0).unwrap();
    let harness = start(MatchMode::Pvp, &["u1", "u2"], game).await;
    let (mut watcher, _) = harness.subscribe(1, "u1", 0).await;

    assert!(
        watcher.recv().await.is_none(),
        "channel closes when the actor stops"
    );
    assert!(!harness.registry.read().await.contains_key(MATCH_ID));
}

#[tokio::test(start_paused = true)]
async fn unsubscribed_connection_stops_receiving() {
    let harness = start(MatchMode::Pvp, &["u1", "u2"], pvp_game()).await;
    let (mut gone, _) = harness.subscribe(1, "u1", 0).await;

    harness.send(MatchCommand::Unsubscribe { conn_id: 1 }).await;

    assert!(gone.recv().await.is_none());
}

#[tokio::test(start_paused = true)]
async fn failed_save_is_retried_before_the_match_is_evicted() {
    let harness = start_with_store(
        MatchMode::Pvp,
        &["u1", "u2"],
        pvp_game(),
        MemoryStore::failing(20),
    )
    .await;
    let (mut loser, _) = harness.subscribe(1, "u1", 0).await;

    harness
        .send(MatchCommand::Resign {
            conn_id: 1,
            user_id: "u1".to_string(),
        })
        .await;
    assert_eq!(wire(loser.recv().await.unwrap())["kind"], "match_update");
    drop(loser);

    tokio::time::timeout(Duration::from_secs(3_600), harness.task)
        .await
        .expect("actor stops once saved")
        .unwrap();
    let saves = harness.store.saves();
    assert_eq!(saves.len(), 1, "saved once, after 100 s of failures");
    assert_eq!(saves[0].status, MatchStatus::Finished);
    assert_eq!(saves[0].winner.as_deref(), Some("u2"));
}

#[tokio::test(start_paused = true)]
async fn player_move_is_saved_and_broadcast() {
    let game = pvp_game();
    let seat = game.turn_player;
    let users = ["u1", "u2"];
    let first_move = game.legal_moves(seat)[0].clone();
    let harness = start(MatchMode::Pvp, &users, game).await;
    let (mut player, _) = harness.subscribe(1, users[seat], seat).await;

    harness.send(play_move(1, users[seat], first_move)).await;
    let update = wire(player.recv().await.unwrap());

    assert_eq!(update["kind"], "match_update");
    assert_eq!(harness.store.saves().len(), 1);
}
