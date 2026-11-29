use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Scenarios supported by [`MockProviderServer`].
#[derive(Debug, Clone)]
pub enum MockProviderScenario {
    /// OpenAI-compatible `/v1/models` and `/v1/chat/completions` (chunked SSE + JSON).
    OpenAiNormal,
    /// OpenAI-compatible `/v1/chat/completions` SSE with multi-byte UTF-8 split across TCP chunks.
    OpenAiSplitUtf8,
    /// OpenRouter `/v1/models` (both `:free` and paid models) + `/v1/chat/completions` SSE.
    OpenRouterDiscovery,
    /// Anthropic `/v1/models` and `/v1/messages` SSE + JSON.
    AnthropicNormal,
    /// Returns `401 Unauthorized` on all requests.
    AuthFailure401,
    /// Returns `429 Too Many Requests` with a `Retry-After` header.
    RateLimit429 { retry_after_secs: u64 },
    /// Streams one SSE chunk then stalls, allowing cancellation tests to abort mid-stream.
    SlowStream,
    /// Returns `302 Found` with `Location: <target>` to verify redirects are blocked.
    Redirect302 { location: String },
    /// Whisper loopback `POST /inference` multipart STT endpoint returning `{"text": transcript}`.
    WhisperInference { transcript: String },
}

/// Recorded HTTP request observed by [`MockProviderServer`].
#[derive(Debug, Clone)]
pub struct RecordedHttpRequest {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

impl RecordedHttpRequest {
    /// Returns a header value using case-insensitive lookup.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Returns `true` if the `Content-Type` header indicates `multipart/form-data`.
    pub fn is_multipart(&self) -> bool {
        self.header("content-type")
            .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("multipart/form-data"))
    }

    /// Extracts `filename="..."` values from `Content-Disposition` headers in a multipart body.
    pub fn multipart_filenames(&self) -> Vec<String> {
        let mut filenames = Vec::new();
        for line in self.body.split("\r\n") {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("content-disposition:")
                && let Some(idx) = lower.find("filename=\"")
            {
                let rest = &line[idx + "filename=\"".len()..];
                if let Some(end) = rest.find('"') {
                    filenames.push(rest[..end].to_string());
                }
            }
        }
        filenames
    }

    /// Extracts `Content-Type:` values from multipart part headers in the body.
    pub fn multipart_part_content_types(&self) -> Vec<String> {
        let mut types = Vec::new();
        for line in self.body.split("\r\n") {
            let lower = line.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("content-type:") {
                let original_rest = &line[line.len() - rest.len()..];
                let trimmed = original_rest.trim();
                if !trimmed.is_empty() {
                    types.push(trimmed.to_string());
                }
            }
        }
        types
    }

    /// Returns `true` if the recorded body contains a RIFF/WAVE header.
    pub fn contains_wav_header(&self) -> bool {
        self.body.contains("RIFF") && self.body.contains("WAVE")
    }
}

/// Recorder capturing all requests received by [`MockProviderServer`].
#[derive(Debug, Default)]
pub struct ProviderMockRecorder {
    pub request_count: usize,
    pub requests: Vec<RecordedHttpRequest>,
}

/// Lightweight loopback HTTP mock server for OpenAI-compatible, OpenRouter, and Anthropic APIs.
pub struct MockProviderServer {
    pub addr: SocketAddr,
    pub recorder: Arc<Mutex<ProviderMockRecorder>>,
    cancel: CancellationToken,
    handle: tokio::task::JoinHandle<()>,
}

impl MockProviderServer {
    /// Starts the mock server bound to `127.0.0.1:0` with the given scenario.
    pub async fn start(scenario: MockProviderScenario) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider server");
        let addr = listener.local_addr().expect("mock provider local_addr");
        let recorder = Arc::new(Mutex::new(ProviderMockRecorder::default()));
        let rec_clone = Arc::clone(&recorder);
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

                let rec = Arc::clone(&rec_clone);
                let scen = scenario.clone();
                let conn_cancel = task_cancel.child_token();

                tokio::spawn(async move {
                    let Some(req) = read_http_request(&mut socket).await else {
                        return;
                    };

                    {
                        let mut guard = rec.lock().await;
                        guard.request_count += 1;
                        guard.requests.push(req.clone());
                    }

                    handle_scenario(&mut socket, &req, &scen, conn_cancel).await;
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

    /// Returns the base URL without a trailing `/v1` (e.g. `http://127.0.0.1:12345`).
    pub fn root_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Returns the `/v1` base URL (e.g. `http://127.0.0.1:12345/v1`).
    pub fn v1_base_url(&self) -> String {
        format!("http://{}/v1", self.addr)
    }

    /// Shuts down the mock server and awaits its listener task.
    pub async fn shutdown(self) {
        self.cancel.cancel();
        let _ = self.handle.await;
    }
}

async fn read_http_request(socket: &mut TcpStream) -> Option<RecordedHttpRequest> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];

    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        let n = socket.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 2 * 1024 * 1024 {
            return None;
        }
    };

    let header_bytes = &buf[..header_end];
    let header_str = String::from_utf8_lossy(header_bytes);
    let mut lines = header_str.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = socket.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }

    let body_end = (body_start + content_length).min(buf.len());
    let body = String::from_utf8_lossy(&buf[body_start..body_end]).into_owned();

    Some(RecordedHttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn is_streaming_request(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("stream").and_then(|s| s.as_bool()))
        .unwrap_or(false)
}

async fn write_http_response(
    socket: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &str,
) {
    let mut resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        resp.push_str(&format!("{k}: {v}\r\n"));
    }
    resp.push_str("\r\n");
    resp.push_str(body);
    let _ = socket.write_all(resp.as_bytes()).await;
    let _ = socket.flush().await;
}

async fn write_chunked_sse_headers(socket: &mut TcpStream) {
    let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
    let _ = socket.write_all(headers.as_bytes()).await;
    let _ = socket.flush().await;
}

async fn write_http_chunk(socket: &mut TcpStream, data: &[u8]) -> bool {
    let header = format!("{:x}\r\n", data.len());
    if socket.write_all(header.as_bytes()).await.is_err() {
        return false;
    }
    if socket.write_all(data).await.is_err() {
        return false;
    }
    if socket.write_all(b"\r\n").await.is_err() {
        return false;
    }
    socket.flush().await.is_ok()
}

async fn finish_chunked(socket: &mut TcpStream) {
    let _ = socket.write_all(b"0\r\n\r\n").await;
    let _ = socket.flush().await;
}

async fn handle_scenario(
    socket: &mut TcpStream,
    req: &RecordedHttpRequest,
    scenario: &MockProviderScenario,
    conn_cancel: CancellationToken,
) {
    match scenario {
        MockProviderScenario::AuthFailure401 => {
            let body = json!({
                "error": {
                    "message": "Invalid API key provided",
                    "type": "invalid_request_error",
                    "code": "invalid_api_key"
                }
            })
            .to_string();
            write_http_response(socket, "401 Unauthorized", "application/json", &[], &body).await;
        }
        MockProviderScenario::RateLimit429 { retry_after_secs } => {
            let retry_str = retry_after_secs.to_string();
            let body = json!({
                "error": {
                    "message": "Rate limit exceeded",
                    "type": "rate_limit_error"
                }
            })
            .to_string();
            write_http_response(
                socket,
                "429 Too Many Requests",
                "application/json",
                &[("Retry-After", &retry_str)],
                &body,
            )
            .await;
        }
        MockProviderScenario::Redirect302 { location } => {
            write_http_response(
                socket,
                "302 Found",
                "text/plain",
                &[("Location", location.as_str())],
                "",
            )
            .await;
        }
        MockProviderScenario::OpenAiNormal => {
            if req.method == "GET" && req.path.ends_with("/models") {
                let body = json!({
                    "object": "list",
                    "data": [
                        { "id": "gpt-4o", "object": "model", "owned_by": "openai" },
                        { "id": "gpt-4o-mini", "object": "model", "owned_by": "openai" }
                    ]
                })
                .to_string();
                write_http_response(socket, "200 OK", "application/json", &[], &body).await;
            } else if req.method == "POST" && req.path.ends_with("/chat/completions") {
                if is_streaming_request(&req.body) {
                    write_chunked_sse_headers(socket).await;
                    let events = [
                        format!(
                            "data: {}\n\n",
                            json!({
                                "id": "chatcmpl-mock-1",
                                "object": "chat.completion.chunk",
                                "choices": [{"index": 0, "delta": {"role": "assistant", "content": "Hello "}, "finish_reason": null}]
                            })
                        ),
                        format!(
                            "data: {}\n\n",
                            json!({
                                "id": "chatcmpl-mock-1",
                                "object": "chat.completion.chunk",
                                "choices": [{"index": 0, "delta": {"content": "world!"}, "finish_reason": "stop"}]
                            })
                        ),
                        format!(
                            "data: {}\n\n",
                            json!({
                                "id": "chatcmpl-mock-1",
                                "object": "chat.completion.chunk",
                                "choices": [],
                                "usage": {"prompt_tokens": 15, "completion_tokens": 8, "total_tokens": 23}
                            })
                        ),
                        "data: [DONE]\n\n".to_string(),
                    ];
                    for ev in &events {
                        if !write_http_chunk(socket, ev.as_bytes()).await {
                            return;
                        }
                    }
                    finish_chunked(socket).await;
                } else {
                    let body = json!({
                        "id": "chatcmpl-mock-1",
                        "object": "chat.completion",
                        "choices": [{
                            "index": 0,
                            "message": {"role": "assistant", "content": "Hello world!"},
                            "finish_reason": "stop"
                        }],
                        "usage": {"prompt_tokens": 15, "completion_tokens": 8, "total_tokens": 23}
                    })
                    .to_string();
                    write_http_response(socket, "200 OK", "application/json", &[], &body).await;
                }
            } else {
                write_http_response(socket, "404 Not Found", "application/json", &[], "{}").await;
            }
        }
        MockProviderScenario::OpenAiSplitUtf8 => {
            if req.method == "POST" && req.path.ends_with("/chat/completions") {
                let sse = format!(
                    "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                    json!({
                        "id": "chatcmpl-utf8",
                        "object": "chat.completion.chunk",
                        "choices": [{"index": 0, "delta": {"content": "Привіт, світе! 🚀"}, "finish_reason": "stop"}]
                    }),
                    json!({
                        "id": "chatcmpl-utf8",
                        "object": "chat.completion.chunk",
                        "choices": [],
                        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
                    })
                );
                let bytes = sse.as_bytes();
                // Split inside the first multi-byte UTF-8 character (`П` = 0xD0 0x9F)
                let split_at = bytes.iter().position(|&b| b >= 0x80).unwrap_or(10) + 1;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&bytes[..split_at]).await;
                let _ = socket.flush().await;
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                let _ = socket.write_all(&bytes[split_at..]).await;
                let _ = socket.flush().await;
            } else {
                write_http_response(socket, "404 Not Found", "application/json", &[], "{}").await;
            }
        }
        MockProviderScenario::OpenRouterDiscovery => {
            if req.method == "GET" && req.path.ends_with("/models") {
                let body = json!({
                    "data": [
                        {
                            "id": "meta-llama/llama-3.3-70b-instruct:free",
                            "name": "Llama 3.3 70B Instruct (free)",
                            "context_length": 131072
                        },
                        {
                            "id": "openai/gpt-4o",
                            "name": "OpenAI GPT-4o",
                            "context_length": 128000
                        }
                    ]
                })
                .to_string();
                write_http_response(socket, "200 OK", "application/json", &[], &body).await;
            } else if req.method == "POST" && req.path.ends_with("/chat/completions") {
                write_chunked_sse_headers(socket).await;
                let ev1 = format!(
                    "data: {}\n\n",
                    json!({
                        "id": "or-1",
                        "object": "chat.completion.chunk",
                        "choices": [{"index": 0, "delta": {"content": "OpenRouter OK"}, "finish_reason": "stop"}],
                        "usage": {"prompt_tokens": 5, "completion_tokens": 3, "total_tokens": 8}
                    })
                );
                let _ = write_http_chunk(socket, ev1.as_bytes()).await;
                let _ = write_http_chunk(socket, b"data: [DONE]\n\n").await;
                finish_chunked(socket).await;
            } else {
                write_http_response(socket, "404 Not Found", "application/json", &[], "{}").await;
            }
        }
        MockProviderScenario::AnthropicNormal => {
            if req.method == "GET" && req.path.ends_with("/models") {
                let body = json!({
                    "data": [
                        {
                            "id": "claude-3-7-sonnet-20250219",
                            "display_name": "Claude 3.7 Sonnet",
                            "type": "model"
                        }
                    ]
                })
                .to_string();
                write_http_response(socket, "200 OK", "application/json", &[], &body).await;
            } else if req.method == "POST" && req.path.ends_with("/messages") {
                if is_streaming_request(&req.body) {
                    write_chunked_sse_headers(socket).await;
                    let events = [
                        format!(
                            "event: message_start\ndata: {}\n\n",
                            json!({
                                "type": "message_start",
                                "message": {
                                    "id": "msg_mock_1",
                                    "type": "message",
                                    "role": "assistant",
                                    "model": "claude-3-7-sonnet-20250219",
                                    "usage": {"input_tokens": 25, "output_tokens": 0}
                                }
                            })
                        ),
                        format!(
                            "event: content_block_start\ndata: {}\n\n",
                            json!({
                                "type": "content_block_start",
                                "index": 0,
                                "content_block": {"type": "text", "text": ""}
                            })
                        ),
                        format!(
                            "event: content_block_delta\ndata: {}\n\n",
                            json!({
                                "type": "content_block_delta",
                                "index": 0,
                                "delta": {"type": "text_delta", "text": "Hello from "}
                            })
                        ),
                        format!(
                            "event: content_block_delta\ndata: {}\n\n",
                            json!({
                                "type": "content_block_delta",
                                "index": 0,
                                "delta": {"type": "text_delta", "text": "Claude!"}
                            })
                        ),
                        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n".to_string(),
                        format!(
                            "event: message_delta\ndata: {}\n\n",
                            json!({
                                "type": "message_delta",
                                "delta": {"stop_reason": "end_turn"},
                                "usage": {"output_tokens": 14}
                            })
                        ),
                        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".to_string(),
                    ];
                    for ev in &events {
                        if !write_http_chunk(socket, ev.as_bytes()).await {
                            return;
                        }
                    }
                    finish_chunked(socket).await;
                } else {
                    let body = json!({
                        "id": "msg_mock_1",
                        "type": "message",
                        "role": "assistant",
                        "content": [{"type": "text", "text": "Hello from Claude!"}],
                        "model": "claude-3-7-sonnet-20250219",
                        "stop_reason": "end_turn",
                        "usage": {"input_tokens": 25, "output_tokens": 14}
                    })
                    .to_string();
                    write_http_response(socket, "200 OK", "application/json", &[], &body).await;
                }
            } else {
                write_http_response(socket, "404 Not Found", "application/json", &[], "{}").await;
            }
        }
        MockProviderScenario::SlowStream => {
            write_chunked_sse_headers(socket).await;
            let first = format!(
                "data: {}\n\n",
                json!({
                    "id": "slow-1",
                    "object": "chat.completion.chunk",
                    "choices": [{"index": 0, "delta": {"content": "First chunk..."}, "finish_reason": null}]
                })
            );
            if !write_http_chunk(socket, first.as_bytes()).await {
                return;
            }
            // Hold stream open until client disconnects or server shuts down
            for _ in 0..300 {
                tokio::select! {
                    _ = conn_cancel.cancelled() => break,
                    _ = tokio::time::sleep(std::time::Duration::from_millis(50)) => {}
                }
            }
            finish_chunked(socket).await;
        }
        MockProviderScenario::WhisperInference { transcript } => {
            if req.method == "GET" && req.path.ends_with("/health") {
                let body = json!({ "status": "ok" }).to_string();
                write_http_response(socket, "200 OK", "application/json", &[], &body).await;
            } else if req.method == "POST" && req.path.ends_with("/inference") {
                let body = json!({ "text": transcript }).to_string();
                write_http_response(socket, "200 OK", "application/json", &[], &body).await;
            } else {
                write_http_response(socket, "404 Not Found", "application/json", &[], "{}").await;
            }
        }
    }
}
