//! `/ws/matches/:id`: one socket per player connection, bridged to the match actor.

use crate::app::chat::{
    ChatMessageRequest, ChatTextError, ReactionKind, ReactionRequest, CHAT_MAX_RAW_BYTES,
};
use crate::app::error::AppError;
use crate::app::identity::resolve_identity;
use crate::app::match_manager::{parse_state, MatchCommand, MatchHandle};
use crate::app::state::{AppState, WsClientMessage, WsServerMessage};
use crate::domain::rules::Move;
use crate::infra::models::{MatchDocument, MatchStatus};
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::response::Response;
use axum_extra::extract::cookie::{CookieJar, PrivateCookieJar};
use futures::stream::SplitSink;
use futures::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;

/// Updates buffered per connection before a slow client is dropped.
const OUTBOUND_BUFFER: usize = 64;

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

pub fn router() -> axum::Router<AppState> {
    axum::Router::new().route("/ws/matches/:id", axum::routing::get(ws_handler))
}

/// Who is on this socket and where its messages go.
struct Connection {
    conn_id: u64,
    user_id: String,
    seat: usize,
    match_id: String,
    /// `None` for a finished match: the final state is sent once and nothing more happens.
    handle: Option<MatchHandle>,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(match_id): Path<String>,
    jar: CookieJar,
    private_jar: PrivateCookieJar,
) -> Result<Response, AppError> {
    let identity = resolve_identity(&state, &jar, &private_jar)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let (match_doc, seat) = state
        .matches
        .member_match(&match_id, &identity.user_id)
        .await?;

    // Finished matches need no actor: the socket just shows the final position.
    let (handle, final_state) = if match_doc.status == MatchStatus::Finished {
        (None, Some(final_state_message(&match_doc, seat)?))
    } else {
        (Some(state.matches.handle_for(&match_id).await?), None)
    };
    let connection = Connection {
        conn_id: NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed),
        user_id: identity.user_id,
        seat,
        match_id,
        handle,
    };
    Ok(ws.on_upgrade(move |socket| run_socket(socket, connection, final_state)))
}

fn final_state_message(
    match_doc: &MatchDocument,
    seat: usize,
) -> Result<WsServerMessage, AppError> {
    let game = parse_state(match_doc)?;
    let view = game.to_viewer(
        seat,
        match_doc.mode.as_str(),
        &match_doc.invite_code,
        match_doc.ai_profile.as_deref(),
        match_doc.seat_ratings(),
    );
    Ok(WsServerMessage::MatchState(view))
}

type Sink = SplitSink<WebSocket, Message>;

async fn send_json(sink: &mut Sink, message: &WsServerMessage) -> Result<(), axum::Error> {
    let text = serde_json::to_string(message).map_err(axum::Error::new)?;
    sink.send(Message::Text(text)).await
}

async fn run_socket(
    socket: WebSocket,
    connection: Connection,
    final_state: Option<WsServerMessage>,
) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<WsServerMessage>(OUTBOUND_BUFFER);
    let live = connection.handle.is_some();
    if let Some(handle) = &connection.handle {
        let subscribe = MatchCommand::Subscribe {
            conn_id: connection.conn_id,
            user_id: connection.user_id.clone(),
            viewer_index: connection.seat,
            tx: out_tx,
        };
        if handle.tx.send(subscribe).await.is_err() {
            // The actor stopped between lookup and subscribe; a reconnect respawns it.
            let _ = sink.send(Message::Close(None)).await;
            return;
        }
    }
    if let Some(message) = &final_state {
        if send_json(&mut sink, message).await.is_err() {
            return;
        }
    }
    tracing::info!(match_id = %connection.match_id, conn_id = connection.conn_id, live, "ws connected");

    loop {
        tokio::select! {
            incoming = stream.next() => {
                let keep_open = match incoming {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => false,
                    Some(Ok(Message::Ping(data))) => sink.send(Message::Pong(data)).await.is_ok(),
                    Some(Ok(Message::Text(text))) => match handle_text(&connection, &text).await {
                        Some(reply) => send_json(&mut sink, &reply).await.is_ok(),
                        None => true,
                    },
                    Some(Ok(Message::Binary(_) | Message::Pong(_))) => true,
                };
                if !keep_open {
                    break;
                }
            }
            outgoing = out_rx.recv(), if live => match outgoing {
                Some(message) => {
                    if send_json(&mut sink, &message).await.is_err() {
                        break;
                    }
                }
                // The actor dropped us (stopped, or we fell too far behind): let the client reconnect.
                None => {
                    let _ = sink.send(Message::Close(None)).await;
                    break;
                }
            },
        }
    }
    unsubscribe(&connection).await;
    tracing::info!(match_id = %connection.match_id, conn_id = connection.conn_id, "ws closed");
}

async fn unsubscribe(connection: &Connection) {
    let Some(handle) = &connection.handle else {
        return;
    };
    let command = MatchCommand::Unsubscribe {
        conn_id: connection.conn_id,
    };
    if handle.tx.send(command).await.is_err() {
        tracing::debug!(
            conn_id = connection.conn_id,
            "actor already stopped; nothing to unsubscribe"
        );
    }
}

/// What a client text frame asks for.
#[derive(Debug, PartialEq)]
enum ClientRequest {
    Ping,
    PlayMove(Move),
    Resign,
    Chat(String),
    React(ReactionKind),
}

fn parse_client_text(text: &str) -> Result<ClientRequest, &'static str> {
    let message: WsClientMessage = serde_json::from_str(text).map_err(|_| "malformed message")?;
    match message.kind.as_str() {
        "ping" => Ok(ClientRequest::Ping),
        "resign" => Ok(ClientRequest::Resign),
        "play_move" => serde_json::from_value(message.payload)
            .map(ClientRequest::PlayMove)
            .map_err(|_| "invalid move"),
        "chat_message" => parse_chat(message.payload),
        "reaction" => serde_json::from_value::<ReactionRequest>(message.payload)
            .map(|request| ClientRequest::React(request.kind))
            .map_err(|_| "invalid reaction"),
        _ => Err("unknown message kind"),
    }
}

/// Chat text, refusing huge payloads here so they never reach the match actor.
fn parse_chat(payload: serde_json::Value) -> Result<ClientRequest, &'static str> {
    let request: ChatMessageRequest =
        serde_json::from_value(payload).map_err(|_| "invalid chat message")?;
    if request.text.len() > CHAT_MAX_RAW_BYTES {
        return Err(ChatTextError::TooLong.reason());
    }
    Ok(ClientRequest::Chat(request.text))
}

/// Handle one client frame; returns a reply meant only for this client.
async fn handle_text(connection: &Connection, text: &str) -> Option<WsServerMessage> {
    let request = match parse_client_text(text) {
        Ok(request) => request,
        Err(reason) => return Some(WsServerMessage::error(reason)),
    };
    let command = match request {
        ClientRequest::Ping => return Some(WsServerMessage::Pong {}),
        ClientRequest::PlayMove(mv) => MatchCommand::PlayerMove {
            conn_id: connection.conn_id,
            user_id: connection.user_id.clone(),
            mv,
        },
        ClientRequest::Resign => MatchCommand::Resign {
            conn_id: connection.conn_id,
            user_id: connection.user_id.clone(),
        },
        ClientRequest::Chat(text) => MatchCommand::ChatMessage {
            conn_id: connection.conn_id,
            user_id: connection.user_id.clone(),
            text,
        },
        ClientRequest::React(kind) => MatchCommand::Reaction {
            conn_id: connection.conn_id,
            user_id: connection.user_id.clone(),
            kind,
        },
    };
    let Some(handle) = &connection.handle else {
        return Some(WsServerMessage::error("match is finished"));
    };
    if handle.tx.send(command).await.is_err() {
        return Some(WsServerMessage::error("match is no longer active"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_parses_with_or_without_payload() {
        assert_eq!(
            parse_client_text(r#"{"kind":"ping","payload":{}}"#),
            Ok(ClientRequest::Ping)
        );
        assert_eq!(
            parse_client_text(r#"{"kind":"ping"}"#),
            Ok(ClientRequest::Ping)
        );
    }

    #[test]
    fn resign_parses() {
        assert_eq!(
            parse_client_text(r#"{"kind":"resign","payload":{}}"#),
            Ok(ClientRequest::Resign)
        );
    }

    #[test]
    fn play_move_parses_serde_tagged_moves() {
        let draw = parse_client_text(r#"{"kind":"play_move","payload":"DrawFromHand"}"#);
        assert_eq!(draw, Ok(ClientRequest::PlayMove(Move::DrawFromHand)));
        let play = r#"{"kind":"play_move","payload":{"Play":{"card":{"suit":"Hearts","rank":"Ace","deck_id":0},"target":{"Foundation":{"index":2}}}}}"#;
        assert!(matches!(
            parse_client_text(play),
            Ok(ClientRequest::PlayMove(Move::Play { .. }))
        ));
    }

    #[test]
    fn chat_message_parses_its_text() {
        assert_eq!(
            parse_client_text(r#"{"kind":"chat_message","payload":{"text":" gg "}}"#),
            Ok(ClientRequest::Chat(" gg ".to_string()))
        );
        assert_eq!(
            parse_client_text(r#"{"kind":"chat_message","payload":{}}"#),
            Err("invalid chat message")
        );
    }

    #[test]
    fn huge_chat_payload_is_refused_before_reaching_the_actor() {
        let text = "a ".repeat(CHAT_MAX_RAW_BYTES);
        let frame = serde_json::json!({ "kind": "chat_message", "payload": { "text": text } });
        assert_eq!(
            parse_client_text(&frame.to_string()),
            Err("message is too long (240 characters max)")
        );
    }

    #[test]
    fn reaction_parses_known_kinds_only() {
        assert_eq!(
            parse_client_text(r#"{"kind":"reaction","payload":{"kind":"good_luck"}}"#),
            Ok(ClientRequest::React(ReactionKind::GoodLuck))
        );
        assert_eq!(
            parse_client_text(r#"{"kind":"reaction","payload":{"kind":"tonj_taunt"}}"#),
            Ok(ClientRequest::React(ReactionKind::TonjTaunt))
        );
        assert_eq!(
            parse_client_text(r#"{"kind":"reaction","payload":{"kind":"wave"}}"#),
            Err("invalid reaction")
        );
    }

    #[test]
    fn bad_frames_are_reported_not_ignored() {
        assert_eq!(parse_client_text("not json"), Err("malformed message"));
        assert_eq!(
            parse_client_text(r#"{"kind":"play_move","payload":{"Fly":{}}}"#),
            Err("invalid move")
        );
        assert_eq!(
            parse_client_text(r#"{"kind":"teleport","payload":{}}"#),
            Err("unknown message kind")
        );
    }

    #[tokio::test]
    async fn moves_on_a_finished_match_get_an_error_reply() {
        let connection = Connection {
            conn_id: 1,
            user_id: "u1".into(),
            seat: 0,
            match_id: "m1".into(),
            handle: None,
        };
        let reply = handle_text(&connection, r#"{"kind":"resign","payload":{}}"#)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            serde_json::json!({ "kind": "error", "payload": { "reason": "match is finished" } })
        );
        let pong = handle_text(&connection, r#"{"kind":"ping","payload":{}}"#)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(pong).unwrap(),
            serde_json::json!({ "kind": "pong", "payload": {} })
        );
    }
}
