//! Connected plugins: the handshake, and reaching one from a request.
//! Design: `docs/plugins.md`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::WebSocket;
use cabinet_core::plugins::protocol::{PROTOCOL, PluginHello, PluginState};
use cabinet_core::plugins::{self, Identity, PluginError};
use serde_json::Value;
use sqlx::SqlitePool;
use tokio::sync::watch;

use crate::rpc::{self, CloseReason, Handler, Peer, RpcError};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a new connection has to say hello.
const HELLO_WITHIN: Duration = Duration::from_secs(10);

/// The plugin speaks a version of the protocol this server doesn't.
const UNSUPPORTED_PROTOCOL: i64 = 4;

const NO_HELLO: CloseReason = CloseReason(4000, "it didn't say hello in time");
const REPLACED: CloseReason = CloseReason(4001, "the plugin connected again");
/// Its token was replaced, or the plugin removed.
pub const TOKEN_REVOKED: CloseReason = CloseReason(4003, "the token no longer works");

struct Open {
    /// Tells this connection from one that replaced it.
    connection: u64,
    peer: Peer,
}

/// The plugins that are connected and have said hello, one connection each.
#[derive(Clone, Default)]
pub struct Plugins(Arc<Inner>);

#[derive(Default)]
struct Inner {
    open: Mutex<HashMap<i64, Open>>,
    connections: AtomicU64,
    /// Held while telling a plugin its state, so that the last one it hears is
    /// the newest.
    telling: tokio::sync::Mutex<()>,
}

impl Plugins {
    pub fn is_connected(&self, id: i64) -> bool {
        self.0.open.lock().unwrap().contains_key(&id)
    }

    pub fn peer(&self, id: i64) -> Option<Peer> {
        let open = self.0.open.lock().unwrap();
        open.get(&id).map(|o| o.peer.clone())
    }

    pub fn close(&self, id: i64, reason: CloseReason) {
        if let Some(open) = self.0.open.lock().unwrap().remove(&id) {
            open.peer.close(reason);
        }
    }

    /// Tells a plugin what it has now, if it's connected.
    pub async fn tell_state(&self, db: &SqlitePool, id: i64) -> Result<(), PluginError> {
        let _telling = self.0.telling.lock().await;
        let Some(peer) = self.peer(id) else {
            return Ok(());
        };
        let state = plugins::state(db, id, VERSION).await?;
        // One that left hears it in the answer to its next hello.
        let _ = peer.notify("plugin.updated", state);
        Ok(())
    }

    /// Makes this the plugin's connection, ending the one it had.
    fn open(&self, id: i64, connection: u64, peer: Peer) {
        let had = self
            .0
            .open
            .lock()
            .unwrap()
            .insert(id, Open { connection, peer });
        if let Some(had) = had {
            had.peer.close(REPLACED);
        }
    }

    /// Forgets a connection that ended, unless another replaced it.
    fn ended(&self, id: i64, connection: u64) {
        let mut open = self.0.open.lock().unwrap();
        if open.get(&id).is_some_and(|o| o.connection == connection) {
            open.remove(&id);
        }
    }

    /// Runs a plugin's connection until it ends.
    pub async fn serve(
        &self,
        socket: WebSocket,
        db: SqlitePool,
        plugin: Identity,
        shutdown: watch::Receiver<bool>,
    ) {
        let id = plugin.id;
        let connection = self.0.connections.fetch_add(1, Ordering::Relaxed);
        let (peer, mailbox) = rpc::peer();
        let greeted = Arc::new(AtomicBool::new(false));
        let session = Session {
            plugins: self.clone(),
            db,
            plugin,
            connection,
            peer: peer.clone(),
            greeted: greeted.clone(),
        };
        let hello_due = async {
            tokio::time::sleep(HELLO_WITHIN).await;
            if !greeted.load(Ordering::Relaxed) {
                peer.close(NO_HELLO);
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            () = rpc::serve(socket, mailbox, session, rpc::PING, shutdown) => {}
            () = hello_due => {}
        }
        self.ended(id, connection);
        tracing::info!(plugin = id, "plugin disconnected");
    }
}

struct Session {
    plugins: Plugins,
    db: SqlitePool,
    plugin: Identity,
    connection: u64,
    peer: Peer,
    greeted: Arc<AtomicBool>,
}

impl Session {
    async fn hello(&mut self, params: Value) -> Result<PluginState, RpcError> {
        // Before anything else, as another version may look different.
        let protocol = params["protocol"].as_i64();
        if protocol.is_some_and(|p| p != PROTOCOL) {
            tracing::warn!(
                plugin = self.plugin.id,
                ?protocol,
                "unsupported plugin protocol"
            );
            return Err(RpcError::new(
                UNSUPPORTED_PROTOCOL,
                format!("this server speaks protocol {PROTOCOL}; update the plugin or the server"),
            ));
        }
        let hello: PluginHello = serde_json::from_value(params)
            .map_err(|e| RpcError::new(rpc::INVALID_PARAMS, e.to_string()))?;
        plugins::check_hello(&hello).map_err(|e| RpcError::new(rpc::INVALID_PARAMS, e))?;

        let failed = |e: String| {
            tracing::error!(error = e, "plugin handshake failed");
            RpcError::new(rpc::INTERNAL_ERROR, "internal error")
        };
        // Open before recording and reading the state: a change or a new token
        // from here on reaches this connection, so none is missed.
        self.plugins
            .open(self.plugin.id, self.connection, self.peer.clone());
        self.greeted.store(true, Ordering::Relaxed);
        let recorded = plugins::record_hello(&self.db, &self.plugin, &hello)
            .await
            .map_err(|e| failed(e.to_string()))?;
        if !recorded {
            self.plugins.ended(self.plugin.id, self.connection);
            self.peer.close(TOKEN_REVOKED);
            return Err(RpcError::new(
                rpc::INVALID_REQUEST,
                "the token no longer works",
            ));
        }
        tracing::info!(
            plugin = self.plugin.id,
            name = hello.name,
            version = hello.version,
            "plugin connected"
        );
        plugins::state(&self.db, self.plugin.id, VERSION)
            .await
            .map_err(|e| failed(e.to_string()))
    }
}

impl Handler for Session {
    async fn request(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        let greeted = self.greeted.load(Ordering::Relaxed);
        match method {
            "hello" if greeted => Err(RpcError::new(
                rpc::INVALID_REQUEST,
                "hello was already said; connect again to change it",
            )),
            "hello" => {
                let state = self.hello(params).await?;
                Ok(serde_json::to_value(state).expect("the state serialises"))
            }
            _ if !greeted => Err(RpcError::new(
                rpc::INVALID_REQUEST,
                "the first message has to be hello",
            )),
            _ => Err(RpcError::new(
                rpc::METHOD_NOT_FOUND,
                format!("there's no method {method}"),
            )),
        }
    }
}
