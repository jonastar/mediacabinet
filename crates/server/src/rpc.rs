//! JSON-RPC 2.0 over a WebSocket, either side asking the other. Knows nothing
//! about who's connected: plugins use it (`docs/plugins.md`), and remote control
//! of players is meant to.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior};

/// The largest message accepted.
pub const MAX_MESSAGE: usize = 1024 * 1024;
/// How often a connection is pinged, unless told otherwise.
pub const PING: Duration = Duration::from_secs(30);
/// Pings without any sign of life before the connection is given up.
const MISSED_PINGS: u32 = 2;
/// How long one message may take to send before the other side counts as stuck.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// Messages waiting to be sent before the other side counts as stuck.
const QUEUE: usize = 64;

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;

/// Why a connection was closed: a WebSocket close code and a few words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseReason(pub u16, pub &'static str);

const SHUTTING_DOWN: CloseReason = CloseReason(1001, "the server is shutting down");
const TEXT_ONLY: CloseReason = CloseReason(1003, "only text messages are supported");
const TOO_SLOW: CloseReason = CloseReason(1008, "messages aren't being read");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError {
            code,
            message: message.into(),
        }
    }
}

/// Why asking the other side something failed.
#[derive(Debug, PartialEq, Eq)]
pub enum CallError {
    /// It isn't connected, or left before answering.
    Disconnected,
    TimedOut,
    /// It answered with an error.
    Refused(RpcError),
    /// Its answer isn't what the method returns.
    Unreadable(String),
}

type Answer = Result<Value, RpcError>;
type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Answer>>>>;

/// The other side of a connection: for sending it messages, from anywhere.
#[derive(Clone)]
pub struct Peer {
    out: mpsc::Sender<String>,
    pending: Pending,
    next_id: Arc<AtomicU64>,
    closing: Arc<watch::Sender<Option<CloseReason>>>,
}

/// The connection's end of a [`Peer`], for [`serve`].
pub struct Mailbox {
    out: mpsc::Receiver<String>,
    pending: Pending,
    closing: watch::Receiver<Option<CloseReason>>,
}

pub fn peer() -> (Peer, Mailbox) {
    let (out, out_rx) = mpsc::channel(QUEUE);
    let (closing, closing_rx) = watch::channel(None);
    let pending = Pending::default();
    (
        Peer {
            out,
            pending: pending.clone(),
            next_id: Arc::new(AtomicU64::new(1)),
            closing: Arc::new(closing),
        },
        Mailbox {
            out: out_rx,
            pending,
            closing: closing_rx,
        },
    )
}

/// Forgets a question once nobody waits for its answer.
struct Asked<'a> {
    pending: &'a Pending,
    id: u64,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        self.pending.lock().unwrap().remove(&self.id);
    }
}

impl Peer {
    /// Queues a message; a peer that doesn't read them is disconnected.
    fn send(&self, message: Value) -> Result<(), CallError> {
        self.out.try_send(message.to_string()).map_err(|e| {
            if matches!(e, mpsc::error::TrySendError::Full(_)) {
                self.close(TOO_SLOW);
            }
            CallError::Disconnected
        })
    }

    /// Tells the other side something, without an answer.
    pub fn notify(&self, method: &str, params: impl Serialize) -> Result<(), CallError> {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    /// Asks the other side something. Don't wait for this in a [`Handler`] of
    /// the same connection: the answer isn't read until the handler is done.
    pub async fn request<T: DeserializeOwned>(
        &self,
        method: &str,
        params: impl Serialize,
        timeout: Duration,
    ) -> Result<T, CallError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, answer);
        let _asked = Asked {
            pending: &self.pending,
            id,
        };
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let answer = tokio::time::timeout(timeout, answered)
            .await
            .map_err(|_| CallError::TimedOut)?
            .map_err(|_| CallError::Disconnected)?
            .map_err(CallError::Refused)?;
        serde_json::from_value(answer).map_err(|e| CallError::Unreadable(e.to_string()))
    }

    /// Ends the connection. The first reason given is the one sent.
    pub fn close(&self, reason: CloseReason) {
        self.closing.send_if_modified(|current| {
            let first = current.is_none();
            if first {
                *current = Some(reason);
            }
            first
        });
    }
}

/// Answers what the other side asks.
pub trait Handler: Send {
    fn request(&mut self, method: &str, params: Value) -> impl Future<Output = Answer> + Send;
}

fn error_answer(id: Value, error: RpcError) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": error.code, "message": error.message },
    })
    .to_string()
}

/// Handles one message, and returns what to answer.
async fn receive(text: &str, pending: &Pending, handler: &mut impl Handler) -> Option<String> {
    let Ok(message) = serde_json::from_str::<Value>(text) else {
        return Some(error_answer(
            Value::Null,
            RpcError::new(PARSE_ERROR, "that isn't JSON"),
        ));
    };
    let refuse = |why: &str| {
        Some(error_answer(
            Value::Null,
            RpcError::new(INVALID_REQUEST, why),
        ))
    };
    let Value::Object(mut message) = message else {
        return refuse("a message is one JSON object; batches aren't supported");
    };
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return refuse("\"jsonrpc\" must be \"2.0\"");
    }
    let id = message.remove("id");
    if let Some(method) = message.get("method") {
        let Some(method) = method.as_str().map(str::to_string) else {
            return refuse("\"method\" must be text");
        };
        if !matches!(
            id,
            None | Some(Value::Null | Value::String(_) | Value::Number(_))
        ) {
            return refuse("\"id\" must be text or a number");
        }
        let params = message.remove("params").unwrap_or(Value::Null);
        let answer = handler.request(&method, params).await;
        // Without an ID it's a notification, which gets no answer.
        let id = id?;
        return Some(match answer {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
            Err(e) => error_answer(id, e),
        });
    }
    // An answer. One nobody waits for any more came too late.
    let waiting = pending.lock().unwrap().remove(&id?.as_u64()?)?;
    let answer = match message.remove("error") {
        Some(error) => Err(RpcError {
            code: error["code"].as_i64().unwrap_or(INTERNAL_ERROR),
            message: error["message"].as_str().unwrap_or_default().to_string(),
        }),
        None => Ok(message.remove("result").unwrap_or(Value::Null)),
    };
    let _ = waiting.send(answer);
    None
}

/// Sends a message; false if the other side is gone or stuck.
async fn deliver(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        tokio::time::timeout(SEND_TIMEOUT, socket.send(message)).await,
        Ok(Ok(()))
    )
}

/// Resolves with the reason once this side wants the connection closed.
async fn asked_to_close(closing: &mut watch::Receiver<Option<CloseReason>>) -> Option<CloseReason> {
    *closing.wait_for(Option::is_some).await.ok()?
}

/// Runs a connection until either side ends it, then fails what was still
/// waiting for an answer. One message is handled at a time, in order.
pub async fn serve(
    mut socket: WebSocket,
    mailbox: Mailbox,
    mut handler: impl Handler,
    ping: Duration,
    shutdown: watch::Receiver<bool>,
) {
    let Mailbox {
        mut out,
        pending,
        mut closing,
    } = mailbox;
    let shutdown = crate::shutting_down(shutdown);
    tokio::pin!(shutdown);
    let mut pings = tokio::time::interval_at(Instant::now() + ping, ping);
    pings.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut quiet = 0;

    let reason = loop {
        let send = tokio::select! {
            () = &mut shutdown => break Some(SHUTTING_DOWN),
            reason = asked_to_close(&mut closing) => break reason,
            _ = pings.tick() => {
                if quiet >= MISSED_PINGS {
                    break None;
                }
                quiet += 1;
                Message::Ping(Default::default())
            }
            Some(message) = out.recv() => Message::Text(message.into()),
            message = socket.recv() => {
                quiet = 0;
                match message {
                    Some(Ok(Message::Text(text))) => {
                        match receive(text.as_str(), &pending, &mut handler).await {
                            Some(answer) => Message::Text(answer.into()),
                            None => continue,
                        }
                    }
                    Some(Ok(Message::Binary(_))) => break Some(TEXT_ONLY),
                    // Pings are answered by the socket itself.
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break None,
                }
            }
        };
        if !deliver(&mut socket, send).await {
            break None;
        }
    };

    // Closed first, so that a question asked now fails instead of waiting.
    out.close();
    drop(out);
    pending.lock().unwrap().clear();
    if let Some(CloseReason(code, reason)) = reason {
        let frame = CloseFrame {
            code,
            reason: reason.into(),
        };
        deliver(&mut socket, Message::Close(Some(frame))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::WebSocketUpgrade;
    use axum::routing::get;
    use futures::{SinkExt, StreamExt};
    use tokio::net::TcpStream;
    use tokio_tungstenite::tungstenite::Message as ClientMessage;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

    type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;
    const SOON: Duration = Duration::from_secs(5);

    struct Echo;

    impl Handler for Echo {
        async fn request(&mut self, method: &str, params: Value) -> Answer {
            match method {
                "echo" => Ok(params),
                _ => Err(RpcError::new(METHOD_NOT_FOUND, "no such method")),
            }
        }
    }

    /// A connected client, the server's peer for it, and the shutdown switch.
    async fn connect(ping: Duration) -> (Client, Peer, watch::Sender<bool>) {
        let (peers, mut connected) = mpsc::channel(1);
        let (stop, shutdown) = watch::channel(false);
        let app = Router::new().route(
            "/",
            get(move |upgrade: WebSocketUpgrade| async move {
                upgrade.on_upgrade(move |socket| async move {
                    let (peer, mailbox) = peer();
                    peers.send(peer).await.unwrap();
                    serve(socket, mailbox, Echo, ping, shutdown).await;
                })
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let (client, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        (client, connected.recv().await.unwrap(), stop)
    }

    async fn say(client: &mut Client, text: &str) {
        client.send(ClientMessage::text(text)).await.unwrap();
    }

    async fn hear(client: &mut Client) -> Value {
        loop {
            let message = tokio::time::timeout(SOON, client.next()).await.unwrap();
            if let ClientMessage::Text(text) = message.unwrap().unwrap() {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    async fn close_code(client: &mut Client) -> u16 {
        loop {
            let message = tokio::time::timeout(SOON, client.next()).await.unwrap();
            if let ClientMessage::Close(frame) = message.unwrap().unwrap() {
                return frame.unwrap().code.into();
            }
        }
    }

    #[tokio::test]
    async fn answers_requests_and_refuses_what_it_cant_read() {
        let (mut client, _peer, _stop) = connect(PING).await;
        for (sent, id, code) in [
            (
                r#"{"jsonrpc":"2.0","id":"a","method":"nope"}"#,
                json!("a"),
                METHOD_NOT_FOUND,
            ),
            ("{", Value::Null, PARSE_ERROR),
            ("[]", Value::Null, INVALID_REQUEST),
            (r#"{"id":1,"method":"echo"}"#, Value::Null, INVALID_REQUEST),
            (
                r#"{"jsonrpc":"2.0","id":1,"method":2}"#,
                Value::Null,
                INVALID_REQUEST,
            ),
        ] {
            say(&mut client, sent).await;
            let answer = hear(&mut client).await;
            assert_eq!(answer["id"], id, "{sent}");
            assert_eq!(answer["error"]["code"], code, "{sent}");
        }
        // A notification gets no answer, so the next one heard is the request's.
        say(
            &mut client,
            r#"{"jsonrpc":"2.0","method":"echo","params":1}"#,
        )
        .await;
        say(
            &mut client,
            r#"{"jsonrpc":"2.0","id":7,"method":"echo","params":{"x":2}}"#,
        )
        .await;
        assert_eq!(
            hear(&mut client).await,
            json!({ "jsonrpc": "2.0", "id": 7, "result": { "x": 2 } })
        );
    }

    #[tokio::test]
    async fn asks_and_matches_answers_in_any_order() {
        let (mut client, peer, _stop) = connect(PING).await;
        let answers = tokio::spawn(async move {
            tokio::join!(
                peer.request::<i64>("a", json!({}), SOON),
                peer.request::<i64>("b", json!({}), SOON),
                peer.request::<i64>("c", json!({}), SOON),
            )
        });
        let mut asked = Vec::new();
        for _ in 0..3 {
            asked.push(hear(&mut client).await);
        }
        for q in asked.iter().rev() {
            let answer = match q["method"].as_str().unwrap() {
                "a" => json!({ "jsonrpc": "2.0", "id": q["id"], "result": 1 }),
                "b" => json!({ "jsonrpc": "2.0", "id": q["id"], "result": "text" }),
                _ => json!({ "jsonrpc": "2.0", "id": q["id"],
                    "error": { "code": 3, "message": "no disk" } }),
            };
            say(&mut client, &answer.to_string()).await;
        }
        let (a, b, c) = answers.await.unwrap();
        assert_eq!(a, Ok(1));
        assert!(matches!(b, Err(CallError::Unreadable(_))));
        assert_eq!(c, Err(CallError::Refused(RpcError::new(3, "no disk"))));
    }

    #[tokio::test]
    async fn a_late_answer_is_dropped() {
        let (mut client, peer, _stop) = connect(PING).await;
        let answer = peer
            .request::<i64>("slow", json!({}), Duration::from_millis(20))
            .await;
        assert_eq!(answer, Err(CallError::TimedOut));
        assert!(peer.pending.lock().unwrap().is_empty());
        let asked = hear(&mut client).await;
        say(
            &mut client,
            &json!({ "jsonrpc": "2.0", "id": asked["id"], "result": 1 }).to_string(),
        )
        .await;
        say(
            &mut client,
            r#"{"jsonrpc":"2.0","id":1,"method":"echo","params":5}"#,
        )
        .await;
        assert_eq!(hear(&mut client).await["result"], 5);
    }

    #[tokio::test]
    async fn leaving_fails_what_was_asked() {
        let (mut client, peer, _stop) = connect(PING).await;
        let asking = tokio::spawn({
            let peer = peer.clone();
            async move { peer.request::<i64>("a", json!({}), SOON).await }
        });
        hear(&mut client).await;
        client.close(None).await.unwrap();
        assert_eq!(asking.await.unwrap(), Err(CallError::Disconnected));
        assert_eq!(
            peer.request::<i64>("a", json!({}), SOON).await,
            Err(CallError::Disconnected)
        );
    }

    #[tokio::test]
    async fn closes_with_the_first_reason_and_on_shutdown() {
        let (mut client, peer, _stop) = connect(PING).await;
        peer.close(CloseReason(4001, "one"));
        peer.close(CloseReason(4002, "two"));
        assert_eq!(close_code(&mut client).await, 4001);

        let (mut client, _peer, stop) = connect(PING).await;
        stop.send(true).unwrap();
        assert_eq!(close_code(&mut client).await, 1001);

        let (mut client, _peer, _stop) = connect(PING).await;
        client
            .send(ClientMessage::binary(vec![1, 2]))
            .await
            .unwrap();
        assert_eq!(close_code(&mut client).await, 1003);
    }

    #[tokio::test]
    async fn pings_keep_a_connection_that_answers_and_drop_one_that_doesnt() {
        let ping = Duration::from_millis(50);
        let (mut client, peer, _stop) = connect(ping).await;
        // Reading answers pings.
        for _ in 0..6 {
            let message = tokio::time::timeout(SOON, client.next()).await.unwrap();
            assert!(message.unwrap().unwrap().is_ping());
        }
        assert!(!peer.out.is_closed());

        let (client, peer, _stop) = connect(ping).await;
        // Not reading doesn't.
        tokio::time::timeout(SOON, peer.out.closed()).await.unwrap();
        drop(client);
    }
}
