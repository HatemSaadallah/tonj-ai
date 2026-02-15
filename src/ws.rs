use crate::match_manager::MatchCommand;
use crate::models::{AppState, WsClientMessage, WsServerMessage};
use crate::rules::{Card, Move, ZoneTarget};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::cookie::CookieJar;
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio::sync::oneshot;
use uuid::Uuid;

pub fn router() -> axum::Router<AppState> {
    axum::Router::new().route("/ws/matches/:id", axum::routing::get(ws_handler))
}

#[derive(serde::Deserialize)]
struct GuestQuery {
    guest_id: Option<String>,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
    Query(query): Query<GuestQuery>,
    jar: CookieJar,
) -> impl IntoResponse {
    let user_id = jar
        .get("tonj_guest")
        .and_then(|cookie| Uuid::parse_str(cookie.value()).ok())
        .or_else(|| query.guest_id.as_ref().and_then(|v| Uuid::parse_str(v).ok()))
        .unwrap_or_else(Uuid::new_v4);

    let handle = match state.matches.handle_for(match_id).await {
        Ok(handle) => handle,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };

    ws.on_upgrade(move |socket| handle_socket(socket, user_id, handle))
}

async fn handle_socket(
    socket: axum::extract::ws::WebSocket,
    user_id: Uuid,
    handle: crate::match_manager::MatchHandle,
) {
    let (mut sender, mut receiver) = socket.split();
    let mut events = handle.events.subscribe();

    let _ = handle
        .tx
        .send(MatchCommand::Join { user_id })
        .await;

    let (state_tx, state_rx) = oneshot::channel();
    let _ = handle
        .tx
        .send(MatchCommand::GetState { reply: state_tx })
        .await;
    if let Ok(state) = state_rx.await {
        let msg = WsServerMessage {
            kind: "match_state".to_string(),
            payload: serde_json::to_value(state).unwrap_or(json!({})),
        };
        let _ = sender
            .send(axum::extract::ws::Message::Text(
                serde_json::to_string(&msg).unwrap_or_default(),
            ))
            .await;
    }

    let join_msg = WsServerMessage {
        kind: "match_event".to_string(),
        payload: json!({ "event": "join_match", "user_id": user_id }),
    };
    let _ = sender
        .send(axum::extract::ws::Message::Text(
            serde_json::to_string(&join_msg).unwrap_or_default(),
        ))
        .await;

    loop {
        tokio::select! {
            Some(msg) = receiver.next() => {
                if let Ok(axum::extract::ws::Message::Text(text)) = msg {
                    if let Ok(client_msg) = serde_json::from_str::<WsClientMessage>(&text) {
                        handle_client_message(user_id, client_msg, &handle).await;
                    }
                } else if msg.is_err() {
                    break;
                }
            }
            Ok(msg) = events.recv() => {
                let payload = serde_json::to_string(&msg).unwrap_or_default();
                if sender.send(axum::extract::ws::Message::Text(payload)).await.is_err() {
                    break;
                }
            }
        }
    }
}

async fn handle_client_message(
    user_id: Uuid,
    msg: WsClientMessage,
    handle: &crate::match_manager::MatchHandle,
) {
    match msg.kind.as_str() {
        "play_move" => {
            if let Ok(mv) = serde_json::from_value::<Move>(msg.payload) {
                let _ = handle
                    .tx
                    .send(MatchCommand::PlayerMove { user_id, mv })
                    .await;
            }
        }
        "request_tonj_interrupt" => {
            if let Ok(card) = serde_json::from_value::<Card>(
                msg.payload.get("card").cloned().unwrap_or(json!({})),
            ) {
                if let Ok(target) = serde_json::from_value::<ZoneTarget>(
                    msg.payload.get("target").cloned().unwrap_or(json!({})),
                ) {
                    let mv = Move::TonjInterrupt { card, target };
                    let _ = handle
                        .tx
                        .send(MatchCommand::PlayerMove { user_id, mv })
                        .await;
                }
            }
        }
        "resign" => {
            let _ = handle
                .tx
                .send(MatchCommand::PlayerMove {
                    user_id,
                    mv: Move::Resign,
                })
                .await;
        }
        "ping" => {}
        _ => {}
    }
}
