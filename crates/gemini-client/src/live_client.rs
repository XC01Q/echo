use crate::protocol::{BidiGenerateContentSetup, ClientMessage, ServerMessage};
use crate::{SecretString, redact_secrets};
use echo_core::{EchoError, GEMINI_LIVE_WS_URL, Result};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_util::sync::CancellationToken;
use tracing::{debug, trace, warn};
use url::Url;

/// Configuration for establishing a Gemini Live WebSocket session.
#[derive(Debug, Clone)]
pub struct LiveClientConfig {
    pub ws_url: String,
    pub api_key: SecretString,
    pub setup: BidiGenerateContentSetup,
    pub connect_timeout: Duration,
    pub setup_timeout: Duration,
    pub ping_interval: Duration,
    pub outbound_buffer: usize,
    pub inbound_buffer: usize,
}

impl LiveClientConfig {
    pub fn new(api_key: impl Into<SecretString>, setup: BidiGenerateContentSetup) -> Self {
        Self {
            ws_url: GEMINI_LIVE_WS_URL.to_string(),
            api_key: api_key.into(),
            setup,
            connect_timeout: Duration::from_secs(15),
            setup_timeout: Duration::from_secs(15),
            ping_interval: Duration::from_secs(15),
            outbound_buffer: 64,
            inbound_buffer: 128,
        }
    }

    pub fn with_ws_url(mut self, ws_url: impl Into<String>) -> Self {
        self.ws_url = ws_url.into();
        self
    }
}

/// Events emitted by the WebSocket reader task to `LiveSessionManager`.
#[derive(Debug, Clone)]
pub enum LiveServerEvent {
    Message(Box<ServerMessage>),
    LatencyRttMs(f32),
    Closed {
        code: Option<u16>,
        reason: String,
        recoverable: bool,
    },
    Error(String),
}

enum OutboundCommand {
    Message(Box<ClientMessage>),
    Close,
}

/// Active Gemini Live WebSocket connection handle.
pub struct LiveConnection {
    outbound_tx: mpsc::Sender<OutboundCommand>,
    cancel: CancellationToken,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

impl LiveConnection {
    /// Enqueue a `ClientMessage` to be sent to the Gemini Live WebSocket.
    pub async fn send(&self, msg: ClientMessage) -> Result<()> {
        self.outbound_tx
            .send(OutboundCommand::Message(Box::new(msg)))
            .await
            .map_err(|_| EchoError::WebSocket {
                message: "Live WebSocket writer channel closed".to_string(),
                recoverable: true,
            })
    }

    /// Try to enqueue a `ClientMessage` without blocking; returns `Err` if full or closed.
    pub fn try_send(&self, msg: ClientMessage) -> Result<()> {
        self.outbound_tx
            .try_send(OutboundCommand::Message(Box::new(msg)))
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => EchoError::WebSocket {
                    message: "Live WebSocket outbound queue full".to_string(),
                    recoverable: true,
                },
                mpsc::error::TrySendError::Closed(_) => EchoError::WebSocket {
                    message: "Live WebSocket writer channel closed".to_string(),
                    recoverable: true,
                },
            })
    }

    /// Gracefully close the WebSocket connection with a normal close frame and join tasks.
    pub async fn close(self) {
        let _ = self.outbound_tx.send(OutboundCommand::Close).await;
        self.cancel.cancel();
        let mut tasks = self.tasks.lock().await;
        for handle in tasks.drain(..) {
            let _ = handle.await;
        }
    }

    /// Cancel background reader/writer tasks immediately.
    pub fn abort(&self) {
        self.cancel.cancel();
    }
}

pub struct LiveClient;

impl LiveClient {
    /// Connect to Gemini Live API, send `setup`, wait for `setupComplete`,
    /// and spawn split reader/writer tasks.
    pub async fn connect(
        config: LiveClientConfig,
        parent_cancel: CancellationToken,
    ) -> Result<(LiveConnection, mpsc::Receiver<LiveServerEvent>)> {
        crate::ensure_rustls_provider();
        if config.api_key.is_empty() {
            return Err(EchoError::Authentication {
                message: "API key is empty".to_string(),
            });
        }

        // Case-insensitive URL query check rejecting `?key=...` / `?KEY=...`.
        let parsed_url = Url::parse(&config.ws_url).map_err(|e| EchoError::Configuration {
            message: format!(
                "Invalid WebSocket URL: {}",
                redact_secrets(&e.to_string(), Some(config.api_key.expose()))
            ),
        })?;
        if parsed_url
            .query_pairs()
            .any(|(k, _)| k.eq_ignore_ascii_case("key"))
        {
            return Err(EchoError::Configuration {
                message:
                    "API key must be passed in x-goog-api-key header, never in URL query string"
                        .to_string(),
            });
        }

        let mut request =
            config
                .ws_url
                .as_str()
                .into_client_request()
                .map_err(|e| EchoError::Configuration {
                    message: format!(
                        "Invalid WebSocket URL: {}",
                        redact_secrets(&e.to_string(), Some(config.api_key.expose()))
                    ),
                })?;

        let header_val = HeaderValue::from_str(config.api_key.expose()).map_err(|_| {
            EchoError::Configuration {
                message: "API key contains invalid HTTP header characters".to_string(),
            }
        })?;
        request.headers_mut().insert("x-goog-api-key", header_val);

        let (ws_stream, _response) =
            tokio::time::timeout(config.connect_timeout, connect_async(request))
                .await
                .map_err(|_| EchoError::Network {
                    message: "Timed out connecting to Gemini Live WebSocket".to_string(),
                    recoverable: true,
                })?
                .map_err(|err| classify_ws_error(err, Some(config.api_key.expose())))?;

        let (mut sink, mut stream) = ws_stream.split();

        // Send initial `setup` frame and wait for `setupComplete`.
        let setup_msg = ClientMessage::Setup(config.setup);
        let setup_json = serde_json::to_string(&setup_msg).map_err(|e| EchoError::Protocol {
            message: format!("Failed to serialize setup payload: {e}"),
        })?;

        sink.send(Message::Text(setup_json.into()))
            .await
            .map_err(|e| classify_ws_error(e, Some(config.api_key.expose())))?;

        let setup_deadline = Instant::now() + config.setup_timeout;
        loop {
            let remaining = setup_deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(EchoError::WebSocket {
                    message: "Timed out waiting for Gemini Live setupComplete".to_string(),
                    recoverable: true,
                });
            }

            let next_frame = tokio::select! {
                _ = parent_cancel.cancelled() => {
                    let _ = sink.send(Message::Close(Some(CloseFrame {
                        code: CloseCode::Normal,
                        reason: "cancelled_during_setup".into(),
                    }))).await;
                    return Err(EchoError::WebSocket {
                        message: "Connection cancelled during setup".to_string(),
                        recoverable: false,
                    });
                }
                res = tokio::time::timeout(remaining, stream.next()) => res,
            };

            match next_frame {
                Err(_) => {
                    return Err(EchoError::WebSocket {
                        message: "Timed out waiting for setupComplete".to_string(),
                        recoverable: true,
                    });
                }
                Ok(None) => {
                    return Err(EchoError::WebSocket {
                        message: "WebSocket closed before setupComplete".to_string(),
                        recoverable: true,
                    });
                }
                Ok(Some(Err(e))) => {
                    return Err(classify_ws_error(e, Some(config.api_key.expose())));
                }
                Ok(Some(Ok(Message::Text(txt)))) => {
                    let parsed: ServerMessage =
                        serde_json::from_str(&txt).map_err(|e| EchoError::Protocol {
                            message: format!("Invalid JSON during setup: {e}"),
                        })?;
                    if parsed.setup_complete.is_some() {
                        debug!("Gemini Live setupComplete received");
                        break;
                    }
                }
                Ok(Some(Ok(Message::Binary(bin)))) => {
                    let parsed: ServerMessage =
                        serde_json::from_slice(&bin).map_err(|e| EchoError::Protocol {
                            message: format!("Invalid binary JSON during setup: {e}"),
                        })?;
                    if parsed.setup_complete.is_some() {
                        debug!("Gemini Live setupComplete received");
                        break;
                    }
                }
                Ok(Some(Ok(Message::Close(frame)))) => {
                    return Err(classify_close_frame(frame.as_ref()));
                }
                Ok(Some(Ok(Message::Ping(data)))) => {
                    let _ = sink.send(Message::Pong(data)).await;
                }
                Ok(Some(Ok(_))) => {}
            }
        }

        let conn_cancel = parent_cancel.child_token();
        let (outbound_tx, mut outbound_rx) =
            mpsc::channel::<OutboundCommand>(config.outbound_buffer);
        let (event_tx, event_rx) = mpsc::channel::<LiveServerEvent>(config.inbound_buffer);

        let last_ping_sent: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let last_ping_writer = Arc::clone(&last_ping_sent);
        let last_ping_reader = Arc::clone(&last_ping_sent);

        let writer_cancel = conn_cancel.clone();
        let ping_interval = config.ping_interval;

        let writer_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(ping_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            ticker.tick().await;

            loop {
                tokio::select! {
                    _ = writer_cancel.cancelled() => {
                        let _ = sink.send(Message::Close(Some(CloseFrame {
                            code: CloseCode::Normal,
                            reason: "client_shutdown".into(),
                        }))).await;
                        let _ = sink.close().await;
                        break;
                    }
                    _ = ticker.tick() => {
                        {
                            let mut guard = last_ping_writer.lock().await;
                            *guard = Some(Instant::now());
                        }
                        if let Err(e) = sink.send(Message::Ping(b"echo-ping".to_vec().into())).await {
                            warn!("WebSocket ping failed: {}", redact_secrets(&e.to_string(), None));
                            break;
                        }
                    }
                    cmd = outbound_rx.recv() => {
                        match cmd {
                            Some(OutboundCommand::Message(msg)) => {
                                match serde_json::to_string(&msg) {
                                    Ok(json) => {
                                        if let Err(e) = sink.send(Message::Text(json.into())).await {
                                            warn!("WebSocket send failed: {}", redact_secrets(&e.to_string(), None));
                                            break;
                                        }
                                    }
                                    Err(e) => {
                                        warn!("Failed to serialize ClientMessage: {e}");
                                    }
                                }
                            }
                            Some(OutboundCommand::Close) | None => {
                                let _ = sink.send(Message::Close(Some(CloseFrame {
                                    code: CloseCode::Normal,
                                    reason: "client_close".into(),
                                }))).await;
                                let _ = sink.close().await;
                                break;
                            }
                        }
                    }
                }
            }
            writer_cancel.cancel();
            trace!("Live WebSocket writer task exited");
        });

        let reader_cancel = conn_cancel.clone();

        let reader_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = reader_cancel.cancelled() => {
                        break;
                    }
                    item = stream.next() => {
                        match item {
                            None => {
                                let _ = event_tx.send(LiveServerEvent::Closed {
                                    code: None,
                                    reason: "WebSocket stream ended".to_string(),
                                    recoverable: true,
                                }).await;
                                break;
                            }
                            Some(Err(e)) => {
                                let classified = classify_ws_error(e, None);
                                let _ = event_tx.send(LiveServerEvent::Error(classified.to_string())).await;
                                let _ = event_tx.send(LiveServerEvent::Closed {
                                    code: None,
                                    reason: classified.to_string(),
                                    recoverable: classified.recoverable(),
                                }).await;
                                break;
                            }
                            Some(Ok(Message::Text(txt))) => {
                                match serde_json::from_str::<ServerMessage>(&txt) {
                                    Ok(msg) => {
                                        if event_tx.send(LiveServerEvent::Message(Box::new(msg))).await.is_err() {
                                            break;
                                        }
                                    }
                                    Err(e) => {
                                        warn!("Failed to parse ServerMessage: {e}");
                                    }
                                }
                            }
                            Some(Ok(Message::Binary(bin))) => {
                                match serde_json::from_slice::<ServerMessage>(&bin) {
                                    Ok(msg) => {
                                        if event_tx.send(LiveServerEvent::Message(Box::new(msg))).await.is_err() {
                                            break;
                                        }
                                    }
                                    Err(e) => {
                                        warn!("Failed to parse binary ServerMessage: {e}");
                                    }
                                }
                            }
                            Some(Ok(Message::Pong(_))) => {
                                let sent_at = last_ping_reader.lock().await.take();
                                if let Some(t0) = sent_at {
                                    let rtt_ms = t0.elapsed().as_secs_f32() * 1000.0;
                                    let _ = event_tx.send(LiveServerEvent::LatencyRttMs(rtt_ms)).await;
                                }
                            }
                            Some(Ok(Message::Close(frame))) => {
                                let code = frame.as_ref().map(|f| u16::from(f.code));
                                let reason = frame
                                    .as_ref()
                                    .map(|f| redact_secrets(&f.reason, None))
                                    .unwrap_or_else(|| "server_closed".to_string());
                                let err = classify_close_frame(frame.as_ref());
                                let _ = event_tx.send(LiveServerEvent::Closed {
                                    code,
                                    reason,
                                    recoverable: err.recoverable(),
                                }).await;
                                break;
                            }
                            Some(Ok(Message::Ping(_))) | Some(Ok(Message::Frame(_))) => {}
                        }
                    }
                }
            }
            reader_cancel.cancel();
            trace!("Live WebSocket reader task exited");
        });

        let conn = LiveConnection {
            outbound_tx,
            cancel: conn_cancel,
            tasks: Mutex::new(vec![writer_task, reader_task]),
        };

        Ok((conn, event_rx))
    }
}

fn classify_ws_error(err: WsError, api_key: Option<&str>) -> EchoError {
    match err {
        WsError::Http(resp) => {
            let status = resp.status();
            let body_str = resp
                .body()
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).to_string())
                .unwrap_or_default();
            let clean_body = redact_secrets(&body_str, api_key);

            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                EchoError::Authentication {
                    message: format!("WebSocket upgrade rejected ({status}): {clean_body}"),
                }
            } else if status == StatusCode::TOO_MANY_REQUESTS {
                if clean_body.contains("RESOURCE_EXHAUSTED")
                    || clean_body.to_lowercase().contains("quota")
                {
                    EchoError::QuotaExhausted {
                        message: format!("429 RESOURCE_EXHAUSTED: {clean_body}"),
                    }
                } else {
                    EchoError::RateLimited {
                        message: format!("HTTP 429 rate limited: {clean_body}"),
                        retry_after_ms: None,
                    }
                }
            } else {
                EchoError::WebSocket {
                    message: format!("HTTP {status} during WebSocket handshake: {clean_body}"),
                    recoverable: status.is_server_error(),
                }
            }
        }
        other => {
            let msg = redact_secrets(&other.to_string(), api_key);
            EchoError::WebSocket {
                message: msg,
                recoverable: true,
            }
        }
    }
}

fn classify_close_frame(frame: Option<&CloseFrame>) -> EchoError {
    let Some(frame) = frame else {
        return EchoError::WebSocket {
            message: "WebSocket closed without close frame".to_string(),
            recoverable: true,
        };
    };

    let code = u16::from(frame.code);
    let reason = redact_secrets(&frame.reason, None);
    let upper = reason.to_uppercase();

    if upper.contains("RESOURCE_EXHAUSTED") || upper.contains("QUOTA") || code == 4029 {
        return EchoError::QuotaExhausted {
            message: format!("Live session closed ({code}): {reason}"),
        };
    }
    if upper.contains("API_KEY")
        || upper.contains("UNAUTHENTICATED")
        || upper.contains("PERMISSION_DENIED")
        || code == 4001
        || code == 4003
    {
        return EchoError::Authentication {
            message: format!("Live session auth error ({code}): {reason}"),
        };
    }
    if code == 1007 || code == 1008 {
        return EchoError::Protocol {
            message: format!("Live protocol/policy error ({code}): {reason}"),
        };
    }

    EchoError::WebSocket {
        message: format!("Live WebSocket closed ({code}): {reason}"),
        recoverable: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::ClientMessage;

    #[tokio::test]
    async fn rejects_case_insensitive_key_query_param_in_ws_url() {
        let ClientMessage::Setup(setup) =
            ClientMessage::setup_for_model("gemini-3.8-live", None, None, None).unwrap()
        else {
            unreachable!();
        };

        let cfg = LiveClientConfig::new("AIzaTestKey1234567890", setup)
            .with_ws_url("wss://example.com/ws?KEY=AIzaLeaked");
        let err = LiveClient::connect(cfg, CancellationToken::new())
            .await
            .err()
            .expect("must reject ?KEY=");
        assert!(matches!(err, EchoError::Configuration { .. }));
    }
}
