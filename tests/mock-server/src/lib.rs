use futures_util::{SinkExt, StreamExt};

pub mod providers_mock;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio_tungstenite::accept_hdr_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub enum MockWsScenario {
    /// Normal setup -> setupComplete -> streams input/output transcriptions + usageMetadata + turnComplete
    NormalStreaming,
    /// Sends sessionResumptionUpdate("resume-handle-42") + goAway on 1st connection, then streams on 2nd
    GoAwayResumption,
    /// Rejects HTTP upgrade with 429 RESOURCE_EXHAUSTED
    QuotaExhausted429,
    /// Rejects HTTP upgrade with 401 Unauthorized
    AuthFailure401,
    /// Drops 1st WS connection abruptly after setupComplete, succeeds on 2nd
    AbruptDisconnectThenRecover,
    /// Closes with custom WS close code 4029 and no text keywords
    Close4029NoKeywords,
    /// Accepts setup & counts audio frames without closing (for pause/resume & stress tests)
    SinkOnly,
}

#[derive(Debug, Default)]
pub struct MockRecorder {
    pub connection_attempts: usize,
    pub api_keys_seen: Vec<String>,
    pub setups_received: Vec<Value>,
    pub resumption_handles_seen: Vec<Option<String>>,
    pub audio_frames_received: usize,
    pub video_frames_received: usize,
    pub client_contents_received: Vec<Value>,
}

pub struct MockWsServer {
    pub addr: SocketAddr,
    pub recorder: Arc<Mutex<MockRecorder>>,
    cancel: CancellationToken,
    handle: tokio::task::JoinHandle<()>,
}

impl MockWsServer {
    pub async fn start(scenario: MockWsScenario) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock ws server");
        let addr = listener.local_addr().unwrap();
        let recorder = Arc::new(Mutex::new(MockRecorder::default()));
        let rec_clone = Arc::clone(&recorder);
        let cancel = CancellationToken::new();
        let task_cancel = cancel.clone();

        let handle = tokio::spawn(async move {
            loop {
                let accept_res = tokio::select! {
                    _ = task_cancel.cancelled() => break,
                    res = listener.accept() => res,
                };
                let Ok((stream, _)) = accept_res else {
                    break;
                };

                let rec = Arc::clone(&rec_clone);
                let scen = scenario.clone();
                let conn_cancel = task_cancel.child_token();

                tokio::spawn(async move {
                    let attempt_num = {
                        let mut g = rec.lock().await;
                        g.connection_attempts += 1;
                        g.connection_attempts
                    };

                    let mut captured_key: Option<String> = None;
                    #[allow(clippy::result_large_err)]
                    let ws_res = accept_hdr_async(stream, |req: &Request, resp: Response| {
                        if let Some(val) = req.headers().get("x-goog-api-key")
                            && let Ok(s) = val.to_str()
                        {
                            captured_key = Some(s.to_string());
                        }

                        match scen {
                            MockWsScenario::QuotaExhausted429 => {
                                let err_resp: ErrorResponse = Response::builder()
                                    .status(StatusCode::TOO_MANY_REQUESTS)
                                    .body(Some(
                                        "RESOURCE_EXHAUSTED: Free tier quota exceeded".into(),
                                    ))
                                    .unwrap();
                                Err(err_resp)
                            }
                            MockWsScenario::AuthFailure401 => {
                                let err_resp: ErrorResponse = Response::builder()
                                    .status(StatusCode::UNAUTHORIZED)
                                    .body(Some("API_KEY_INVALID".into()))
                                    .unwrap();
                                Err(err_resp)
                            }
                            _ => Ok(resp),
                        }
                    })
                    .await;

                    if let Some(k) = captured_key {
                        rec.lock().await.api_keys_seen.push(k);
                    }

                    let Ok(ws_stream) = ws_res else {
                        return;
                    };

                    let (mut sink, mut source) = ws_stream.split();

                    // Expect initial `setup` frame
                    let Some(Ok(Message::Text(setup_txt))) = source.next().await else {
                        return;
                    };
                    if let Ok(val) = serde_json::from_str::<Value>(&setup_txt) {
                        let handle = val
                            .get("setup")
                            .and_then(|s| s.get("sessionResumption"))
                            .and_then(|sr| sr.get("handle"))
                            .and_then(|h| h.as_str())
                            .map(|s| s.to_string());
                        let mut g = rec.lock().await;
                        g.setups_received.push(val);
                        g.resumption_handles_seen.push(handle);
                    }

                    // Send setupComplete
                    let _ = sink
                        .send(Message::Text(
                            json!({ "setupComplete": {} }).to_string().into(),
                        ))
                        .await;

                    match scen {
                        MockWsScenario::AbruptDisconnectThenRecover if attempt_num == 1 => {
                            // Drop TCP/WS abruptly without close frame
                            drop(sink);
                            return;
                        }
                        MockWsScenario::Close4029NoKeywords => {
                            let _ = sink
                                .send(Message::Close(Some(CloseFrame {
                                    code: CloseCode::from(4029),
                                    reason: "limit_hit".into(),
                                })))
                                .await;
                            return;
                        }
                        MockWsScenario::GoAwayResumption if attempt_num == 1 => {
                            let _ = sink
                                .send(Message::Text(
                                    json!({
                                        "sessionResumptionUpdate": {
                                            "newHandle": "resume-handle-42",
                                            "resumable": true
                                        }
                                    })
                                    .to_string()
                                    .into(),
                                ))
                                .await;
                            let _ = sink
                                .send(Message::Text(
                                    json!({
                                        "goAway": { "timeLeft": "5s" }
                                    })
                                    .to_string()
                                    .into(),
                                ))
                                .await;
                        }
                        MockWsScenario::NormalStreaming => {
                            let _ = sink
                                .send(Message::Text(
                                    json!({
                                        "serverContent": {
                                            "inputTranscription": { "text": "What is Rust ownership?", "finished": true }
                                        }
                                    })
                                    .to_string()
                                    .into(),
                                ))
                                .await;
                            let _ = sink
                                .send(Message::Text(
                                    json!({
                                        "serverContent": {
                                            "outputTranscription": { "text": "Rust ownership " }
                                        }
                                    })
                                    .to_string()
                                    .into(),
                                ))
                                .await;
                            let _ = sink
                                .send(Message::Text(
                                    json!({
                                        "serverContent": {
                                            "outputTranscription": { "text": "ensures memory safety." },
                                            "turnComplete": true
                                        },
                                        "usageMetadata": {
                                            "promptTokenCount": 40,
                                            "responseTokenCount": 12,
                                            "totalTokenCount": 52
                                        }
                                    })
                                    .to_string()
                                    .into(),
                                ))
                                .await;
                        }
                        _ => {}
                    }

                    // Read incoming frames until closed or cancelled
                    loop {
                        tokio::select! {
                            _ = conn_cancel.cancelled() => break,
                            msg = source.next() => {
                                match msg {
                                    Some(Ok(Message::Text(txt))) => {
                                        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                                            let mut g = rec.lock().await;
                                            if let Some(ri) = val.get("realtimeInput") {
                                                if ri.get("audio").is_some() {
                                                    g.audio_frames_received += 1;
                                                }
                                                if ri.get("video").is_some() {
                                                    g.video_frames_received += 1;
                                                }
                                            }
                                            if let Some(cc) = val.get("clientContent") {
                                                g.client_contents_received.push(cc.clone());
                                            }
                                        }
                                    }
                                    Some(Ok(Message::Ping(p))) => {
                                        let _ = sink.send(Message::Pong(p)).await;
                                    }
                                    Some(Ok(Message::Close(_))) | None => break,
                                    _ => {}
                                }
                            }
                        }
                    }
                });
            }
        });

        Self {
            addr,
            recorder,
            cancel,
            handle,
        }
    }

    pub fn ws_url(&self) -> String {
        format!("ws://{}", self.addr)
    }

    pub async fn shutdown(self) {
        self.cancel.cancel();
        let _ = self.handle.await;
    }
}

/// Lightweight local HTTP mock server for `GeminiRestClient` endpoints.
pub struct MockRestServer {
    pub addr: SocketAddr,
    cancel: CancellationToken,
    handle: tokio::task::JoinHandle<()>,
}

impl MockRestServer {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock rest server");
        let addr = listener.local_addr().unwrap();
        let cancel = CancellationToken::new();
        let task_cancel = cancel.clone();

        let handle = tokio::spawn(async move {
            loop {
                let accept_res = tokio::select! {
                    _ = task_cancel.cancelled() => break,
                    res = listener.accept() => res,
                };
                let Ok((mut socket, _)) = accept_res else {
                    break;
                };

                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16384];
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req_str = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req_str.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("");

                    let has_key = req_str
                        .lines()
                        .any(|l| l.to_ascii_lowercase().starts_with("x-goog-api-key:"));

                    if method == "POST" && path.contains("split-utf8:streamGenerateContent") {
                        let sse = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Привіт, світе!\"}]}}]}\n\n";
                        let sse_bytes = sse.as_bytes();
                        // Split right inside a 2-byte Cyrillic UTF-8 character
                        let split_at = sse_bytes.iter().position(|&b| b >= 0x80).unwrap_or(10) + 1;
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            sse_bytes.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(&sse_bytes[..split_at]).await;
                        let _ = socket.flush().await;
                        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                        let _ = socket.write_all(&sse_bytes[split_at..]).await;
                        let _ = socket.flush().await;
                        return;
                    }

                    let (status, content_type, body) = if !has_key {
                        (
                            "401 Unauthorized",
                            "application/json",
                            r#"{"error":{"message":"Missing x-goog-api-key"}}"#.to_string(),
                        )
                    } else if method == "GET" && path.starts_with("/v1beta/models") {
                        (
                            "200 OK",
                            "application/json",
                            json!({
                                "models": [
                                    { "name": "models/gemini-3.8-live", "displayName": "Gemini 3.8 Live", "supportedGenerationMethods": ["bidiGenerateContent"] },
                                    { "name": "models/gemini-3.8-flash", "displayName": "Gemini 3.8 Flash", "supportedGenerationMethods": ["generateContent"] }
                                ]
                            }).to_string(),
                        )
                    } else if method == "POST" && path.contains(":streamGenerateContent") {
                        let sse = concat!(
                            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hello \"}]}}]}\n\n",
                            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"world!\"}]}}]}\n\n"
                        );
                        ("200 OK", "text/event-stream", sse.to_string())
                    } else if method == "POST" && path == "/upload/v1beta/files" {
                        (
                            "200 OK",
                            "application/json",
                            json!({
                                "file": {
                                    "name": "files/mock-123",
                                    "uri": "https://generativelanguage.googleapis.com/v1beta/files/mock-123",
                                    "mimeType": "text/plain",
                                    "displayName": "notes.txt"
                                }
                            }).to_string(),
                        )
                    } else if method == "DELETE" && path.starts_with("/v1beta/files/") {
                        ("200 OK", "application/json", "{}".to_string())
                    } else {
                        ("404 Not Found", "application/json", "{}".to_string())
                    };

                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                });
            }
        });

        Self {
            addr,
            cancel,
            handle,
        }
    }

    pub fn base_url(&self) -> String {
        format!("http://{}/v1beta", self.addr)
    }

    pub fn upload_base_url(&self) -> String {
        format!("http://{}/upload/v1beta", self.addr)
    }

    pub async fn shutdown(self) {
        self.cancel.cancel();
        let _ = self.handle.await;
    }
}
