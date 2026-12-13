//! The Unix socket transport of the sidecar (Dokumentasi.md section 5.6).
//!
//! One request is in flight per connection. The client keeps a small pool of idle
//! connections and takes one for every call.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::Mutex;

use crate::{
    AuthError, ChainSnapshot, DEFAULT_TIMEOUT, MAX_LINE_BYTES, PROTOCOL_VERSION, Ping,
    SetWeightsOk, Sidecar, SidecarError, SyncRequest,
};

/// One request of the protocol.
#[derive(Debug, Serialize, Deserialize)]
struct RequestFrame {
    /// The version of the envelope.
    v: u8,
    /// The number of the request.
    id: u64,
    /// The name of the command.
    cmd: String,
    /// The arguments of the command.
    args: Value,
}

/// The answer of the sidecar.
#[derive(Debug, Serialize, Deserialize)]
struct ResponseFrame {
    /// The version of the envelope.
    v: u8,
    /// The number of the request.
    id: u64,
    /// Whether the command succeeded.
    ok: bool,
    /// The result of the command.
    #[serde(default)]
    result: Option<Value>,
    /// The failure of the command.
    #[serde(default)]
    error: Option<ErrorFrame>,
}

/// The failure of a command.
#[derive(Debug, Serialize, Deserialize)]
struct ErrorFrame {
    /// The code of the failure.
    code: String,
    /// What happened, in words.
    message: String,
}

/// One connection to the sidecar.
struct Connection {
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
}

impl Connection {
    /// Open a connection to the socket of the sidecar.
    async fn connect(path: &Path) -> Result<Self, SidecarError> {
        let stream = UnixStream::connect(path)
            .await
            .map_err(|error| SidecarError::Transport(error.to_string()))?;
        let (reader, writer) = stream.into_split();
        Ok(Self {
            reader: BufReader::new(reader),
            writer,
        })
    }

    /// Send one request and read the answer.
    async fn call(
        &mut self,
        request: &RequestFrame,
        timeout: Duration,
    ) -> Result<ResponseFrame, SidecarError> {
        let mut line = serde_json::to_vec(request)
            .map_err(|error| SidecarError::Protocol(error.to_string()))?;
        line.push(b'\n');
        tokio::time::timeout(timeout, async {
            self.writer
                .write_all(&line)
                .await
                .map_err(|error| SidecarError::Transport(error.to_string()))?;
            self.writer
                .flush()
                .await
                .map_err(|error| SidecarError::Transport(error.to_string()))?;
            let mut buffer = Vec::new();
            let read = self
                .reader
                .read_until(b'\n', &mut buffer)
                .await
                .map_err(|error| SidecarError::Transport(error.to_string()))?;
            if read == 0 {
                return Err(SidecarError::Transport(
                    "the sidecar closed the connection".to_string(),
                ));
            }
            if buffer.len() > MAX_LINE_BYTES {
                return Err(SidecarError::Protocol(
                    "the answer is longer than the line limit".to_string(),
                ));
            }
            serde_json::from_slice::<ResponseFrame>(&buffer)
                .map_err(|error| SidecarError::Protocol(error.to_string()))
        })
        .await
        .map_err(|_| SidecarError::Timeout(timeout))?
    }
}

/// The client of a running sidecar.
pub struct UdsSidecar {
    socket_path: PathBuf,
    pool: Mutex<Vec<Connection>>,
    next_id: AtomicU64,
    timeout: Duration,
    weights_timeout: Duration,
}

impl UdsSidecar {
    /// The client of the sidecar that listens on one socket.
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
            pool: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            timeout: DEFAULT_TIMEOUT,
            weights_timeout: crate::SET_WEIGHTS_TIMEOUT,
        }
    }

    /// The path of the socket.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Send one command and return the result of the command.
    async fn call(&self, cmd: &str, args: Value, timeout: Duration) -> Result<Value, SidecarError> {
        let request = RequestFrame {
            v: PROTOCOL_VERSION,
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            cmd: cmd.to_string(),
            args,
        };
        let mut connection = self.take().await?;
        let answer = match connection.call(&request, timeout).await {
            Ok(answer) => {
                self.give(connection).await;
                Ok(answer)
            }
            Err(SidecarError::Transport(_)) => {
                // The pooled connection may be closed by the sidecar; a new one answers.
                drop(connection);
                let mut fresh = Connection::connect(&self.socket_path).await?;
                let answer = fresh.call(&request, timeout).await;
                self.give(fresh).await;
                answer
            }
            Err(other) => {
                self.give(connection).await;
                Err(other)
            }
        };
        let answer = answer?;
        if answer.v != PROTOCOL_VERSION {
            return Err(SidecarError::Protocol(format!(
                "the answer is version {}",
                answer.v
            )));
        }
        match (answer.ok, answer.result, answer.error) {
            (true, Some(result), _) => Ok(result),
            (false, _, Some(error)) => Err(SidecarError::Failed(error.code, error.message)),
            _ => Err(SidecarError::Protocol(
                "the answer carries neither a result nor a failure".to_string(),
            )),
        }
    }

    /// Take an idle connection from the pool, or open a new one.
    async fn take(&self) -> Result<Connection, SidecarError> {
        if let Some(connection) = self.pool.lock().await.pop() {
            return Ok(connection);
        }
        Connection::connect(&self.socket_path).await
    }

    /// Give a connection back to the pool.
    async fn give(&self, connection: Connection) {
        let mut pool = self.pool.lock().await;
        if pool.len() < 4 {
            pool.push(connection);
        }
    }
}

#[async_trait::async_trait]
impl Sidecar for UdsSidecar {
    async fn ping(&self) -> Result<Ping, SidecarError> {
        let result = self
            .call("ping", Value::Object(Map::new()), self.timeout)
            .await?;
        serde_json::from_value(result).map_err(|error| SidecarError::Protocol(error.to_string()))
    }

    async fn sign_request(
        &self,
        method: &str,
        target: &str,
        body: &[u8],
        receiver_ss58: &str,
    ) -> Result<HeaderMap, SidecarError> {
        let mut args = Map::new();
        args.insert("method".to_string(), Value::String(method.to_string()));
        args.insert("target".to_string(), Value::String(target.to_string()));
        args.insert("body_b64".to_string(), Value::String(BASE64.encode(body)));
        args.insert(
            "receiver_ss58".to_string(),
            Value::String(receiver_ss58.to_string()),
        );
        let result = self
            .call("sign_request", Value::Object(args), self.timeout)
            .await?;
        let headers = result
            .get("headers")
            .and_then(Value::as_object)
            .ok_or_else(|| SidecarError::Protocol("the answer has no headers".to_string()))?;
        let entries: Vec<(String, String)> = headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_string(),
                    value.as_str().unwrap_or_default().to_string(),
                )
            })
            .collect();
        let mut map = HeaderMap::new();
        for (name, value) in entries {
            let header = http::HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| SidecarError::Protocol("a header name is not a name".to_string()))?;
            map.append(
                header,
                value
                    .parse()
                    .map_err(|_| SidecarError::Protocol("a header is not a value".to_string()))?,
            );
        }
        Ok(map)
    }

    async fn verify_request(
        &self,
        method: &str,
        target: &str,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<String, AuthError> {
        let mut plain = Map::new();
        for (name, value) in headers {
            plain.insert(
                name.as_str().to_string(),
                Value::String(value.to_str().unwrap_or_default().to_string()),
            );
        }
        let mut args = Map::new();
        args.insert("method".to_string(), Value::String(method.to_string()));
        args.insert("target".to_string(), Value::String(target.to_string()));
        args.insert("headers".to_string(), Value::Object(plain));
        args.insert("body_b64".to_string(), Value::String(BASE64.encode(body)));
        match self
            .call("verify_request", Value::Object(args), self.timeout)
            .await
        {
            Ok(result) => result
                .get("hotkey_ss58")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| AuthError::Unknown("the answer has no hotkey".to_string())),
            Err(SidecarError::Failed(code, _)) => Err(AuthError::from_code(&code)),
            Err(other) => Err(AuthError::Unknown(other.to_string())),
        }
    }

    async fn sync_chain(&self, req: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        let mut args = Map::new();
        args.insert("netuid".to_string(), Value::from(req.netuid));
        args.insert(
            "block_hashes".to_string(),
            Value::Array(
                req.block_hashes
                    .iter()
                    .map(|block| Value::from(*block))
                    .collect(),
            ),
        );
        args.insert(
            "trust_metagraph_senders".to_string(),
            Value::Bool(req.trust_metagraph_senders),
        );
        let result = self
            .call("sync_chain", Value::Object(args), self.timeout)
            .await?;
        serde_json::from_value(result).map_err(|error| SidecarError::Protocol(error.to_string()))
    }

    async fn set_weights(
        &self,
        netuid: u16,
        uids: &[u16],
        weights: &[f64],
        version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        let mut args = Map::new();
        args.insert("netuid".to_string(), Value::from(netuid));
        args.insert(
            "uids".to_string(),
            Value::Array(uids.iter().map(|uid| Value::from(*uid)).collect()),
        );
        args.insert(
            "weights".to_string(),
            Value::Array(weights.iter().map(|weight| Value::from(*weight)).collect()),
        );
        args.insert("version_key".to_string(), Value::from(version_key));
        let result = self
            .call("set_weights", Value::Object(args), self.weights_timeout)
            .await?;
        serde_json::from_value(result).map_err(|error| SidecarError::Protocol(error.to_string()))
    }
}
