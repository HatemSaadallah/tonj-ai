use crate::app::match_manager::MatchCommand;
use crate::app::state::{AppState, WsClientMessage, WsServerMessage};
use crate::domain::rules::{Card, Move, ZoneTarget};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum_extra::extract::cookie::CookieJar;
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio::sync::oneshot;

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
    Path(match_id): Path<String>,
    Query(query): Query<GuestQuery>,
    jar: CookieJar,
) -> impl IntoResponse {
    let user_id = jar
        .get("tonj_guest")
        .map(|cookie| cookie.value().to_string())
        .or_else(|| query.guest_id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    tracing::info!(match_id = %match_id, user_id = %user_id, "ws upgrade request");

    let handle = match state.matches.handle_for(match_id.clone()).await {
        Ok(handle) => handle,
        Err(e) => {
            tracing::warn!(match_id = %match_id, error = %e, "ws handle_for failed");
            return StatusCode::NOT_FOUND.into_response();
        }
    };

    tracing::info!(match_id = %match_id, "ws upgrading");
    ws.on_upgrade(move |socket| handle_socket(socket, user_id, handle, match_id))
}

async fn handle_socket(
    socket: axum::extract::ws::WebSocket,
    user_id: String,
    handle: crate::app::match_manager::MatchHandle,
    match_id: String,
) {
    tracing::info!(match_id = %match_id, user_id = %user_id, "ws handle_socket started");
    let (mut sender, mut receiver) = socket.split();
    let mut events = handle.events.subscribe();

    let _ = handle
        .tx
        .send(MatchCommand::Join {
            user_id: user_id.clone(),
        })
        .await;

    let (state_tx, state_rx) = oneshot::channel();
    let _ = handle
        .tx
        .send(MatchCommand::GetState { reply: state_tx })
        .await;
    if let Ok(state) = state_rx.await {
        tracing::info!(match_id = %match_id, "ws sending initial match_state");
        let msg = WsServerMessage {
            kind: "match_state".to_string(),
            payload: serde_json::to_value(state).unwrap_or(json!({})),
        };
        let _ = sender
            .send(axum::extract::ws::Message::Text(
                serde_json::to_string(&msg).unwrap_or_default(),
            ))
            .await;
    } else {
        tracing::warn!(match_id = %match_id, "ws GetState failed");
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
                        handle_client_message(user_id.clone(), client_msg, &handle).await;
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
    user_id: String,
    msg: WsClientMessage,
    handle: &crate::app::match_manager::MatchHandle,
) {
    tracing::info!(kind = %msg.kind, payload = %msg.payload, "ws client message");
    match msg.kind.as_str() {
        "play_move" => {
            tracing::info!(user_id = %user_id, raw_payload = %msg.payload, "ws play_move raw");
            match serde_json::from_value::<Move>(msg.payload) {
                Ok(mv) => {
                    tracing::info!(user_id = %user_id, mv = ?mv, "ws play_move parsed ok");
                    let _ = handle
                        .tx
                        .send(MatchCommand::PlayerMove { user_id, mv })
                        .await;
                }
                Err(e) => tracing::warn!(user_id = %user_id, error = %e, "ws play_move parse FAILED"),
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
