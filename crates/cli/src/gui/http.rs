//! Minimal loopback HTTP/1.1 + SSE server for the Melissa desktop GUI.
//! Enforces strict Host, Origin, and constant-time session token checks.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::broadcast;

const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub(crate) struct SseEvent {
    pub event: &'static str,
    pub data: String,
}

pub(crate) struct Request {
    pub method: String,
    pub path: String,
    pub query: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    pub fn query_param(&self, name: &str) -> Option<&str> {
        self.query.get(name).map(String::as_str)
    }

    pub fn json_body(&self) -> Result<Value, Response> {
        if self.body.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_slice(&self.body)
            .map_err(|_| Response::error(400, "usage", "İstek JSON gövdesi geçersiz."))
    }
}

pub(crate) struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub extra_headers: Vec<(&'static str, &'static str)>,
}

impl Response {
    pub fn html(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: body.into(),
            extra_headers: vec![
                (
                    "Content-Security-Policy",
                    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; font-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
                ),
                ("X-Frame-Options", "DENY"),
                ("Referrer-Policy", "no-referrer"),
                ("X-Content-Type-Options", "nosniff"),
                ("Cache-Control", "no-store"),
            ],
        }
    }

    pub fn static_asset(content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            content_type,
            body: body.into(),
            extra_headers: vec![
                ("X-Content-Type-Options", "nosniff"),
                ("Referrer-Policy", "no-referrer"),
                ("Cache-Control", "no-store"),
            ],
        }
    }

    pub fn json(status: u16, value: &Value) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body,
            extra_headers: vec![
                ("X-Content-Type-Options", "nosniff"),
                ("Referrer-Policy", "no-referrer"),
                ("Cache-Control", "no-store"),
            ],
        }
    }

    pub fn ok(value: Value) -> Self {
        Self::json(200, &json!({ "ok": true, "data": value }))
    }

    pub fn error(status: u16, kind: &str, message: impl AsRef<str>) -> Self {
        Self::json(
            status,
            &json!({
                "ok": false,
                "kind": kind,
                "error": message.as_ref(),
            }),
        )
    }

    pub fn from_cli_error(err: crate::Error) -> Self {
        let status = match &err {
            crate::Error::Usage(_) => 400,
            crate::Error::Denied(_) => 403,
            crate::Error::Conflict(_) => 409,
            crate::Error::Unavailable(_) => 503,
            crate::Error::Reconciliation(_) => 409,
            crate::Error::Verification(_) => 422,
            crate::Error::Model(_) => 502,
            crate::Error::Store | crate::Error::Repository | crate::Error::Io => 500,
        };
        let diag = crate::diagnostics::explain(&err);
        Self::json(
            status,
            &json!({
                "ok": false,
                "kind": err.kind(),
                "error": err.to_string(),
                "diagnosis": diag,
            }),
        )
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn validate_host_and_origin(req: &Request, port: u16) -> Result<(), Response> {
    let allowed_ip = format!("127.0.0.1:{port}");
    let allowed_localhost = format!("localhost:{port}");
    let host = req.header("host").unwrap_or_default().trim();
    if !host.eq_ignore_ascii_case(&allowed_ip) && !host.eq_ignore_ascii_case(&allowed_localhost) {
        return Err(Response::error(
            403,
            "denied",
            "Host başlığı yerel loopback adresiyle uyuşmuyor.",
        ));
    }
    if let Some(origin) = req.header("origin") {
        let origin = origin.trim();
        let allowed_origin_ip = format!("http://{allowed_ip}");
        let allowed_origin_local = format!("http://{allowed_localhost}");
        if !origin.eq_ignore_ascii_case(&allowed_origin_ip)
            && !origin.eq_ignore_ascii_case(&allowed_origin_local)
        {
            return Err(Response::error(
                403,
                "denied",
                "Origin başlığı bu yerel oturuma ait değil.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn validate_token(
    req: &Request,
    expected_token: &str,
    allow_query: bool,
) -> Result<(), Response> {
    let provided = req.header("x-melissa-token").or_else(|| {
        if allow_query {
            req.query_param("token")
        } else {
            None
        }
    });
    match provided {
        Some(token) if constant_time_eq(token.as_bytes(), expected_token.as_bytes()) => Ok(()),
        _ => Err(Response::error(
            401,
            "denied",
            "Oturum anahtarı eksik veya geçersiz.",
        )),
    }
}

pub(crate) async fn read_request(stream: &mut TcpStream) -> Result<Option<Request>, Response> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if buf.len() > MAX_HEADER_BYTES {
            return Err(Response::error(413, "usage", "HTTP başlığı çok büyük."));
        }
        let n = match tokio::time::timeout(READ_TIMEOUT, stream.read(&mut chunk)).await {
            Ok(Ok(0)) => {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(Response::error(400, "usage", "Eksik HTTP isteği."));
            }
            Ok(Ok(n)) => n,
            Ok(Err(_)) => return Ok(None),
            Err(_) => return Err(Response::error(400, "usage", "İstek zaman aşımına uğradı.")),
        };
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
    };

    let header_bytes = &buf[..header_end];
    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|_| Response::error(400, "usage", "HTTP başlığı UTF-8 değil."))?;
    let mut lines = header_str.split(
        "
",
    );
    let request_line = lines
        .next()
        .ok_or_else(|| Response::error(400, "usage", "Boş HTTP istek satırı."))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| Response::error(400, "usage", "HTTP metodu eksik."))?
        .to_ascii_uppercase();
    let target = parts
        .next()
        .ok_or_else(|| Response::error(400, "usage", "HTTP hedefi eksik."))?;

    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    let content_length = headers
        .get("content-length")
        .map(|s| {
            s.parse::<usize>()
                .map_err(|_| Response::error(400, "usage", "Content-Length geçersiz."))
        })
        .transpose()?
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return Err(Response::error(
            413,
            "usage",
            "İstek gövdesi 2 MiB sınırını aşıyor.",
        ));
    }

    let body_start = header_end + 4;
    let mut body = Vec::with_capacity(content_length);
    if buf.len() > body_start {
        let take = (buf.len() - body_start).min(content_length);
        body.extend_from_slice(&buf[body_start..body_start + take]);
    }
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let to_read = remaining.min(chunk.len());
        let n = match tokio::time::timeout(READ_TIMEOUT, stream.read(&mut chunk[..to_read])).await {
            Ok(Ok(0)) => {
                return Err(Response::error(400, "usage", "İstek gövdesi tamamlanmadı."));
            }
            Ok(Ok(n)) => n,
            Ok(Err(_)) | Err(_) => {
                return Err(Response::error(400, "usage", "İstek gövdesi okunamadı."));
            }
        };
        body.extend_from_slice(&chunk[..n]);
    }

    let (raw_path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    let path = percent_decode(raw_path);
    let query = parse_query(raw_query);

    Ok(Some(Request {
        method,
        path,
        query,
        headers,
        body,
    }))
}

pub(crate) async fn write_response(stream: &mut TcpStream, resp: Response) {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        resp.status,
        status_text(resp.status),
        resp.content_type,
        resp.body.len()
    );
    for (k, v) in resp.extra_headers {
        head.push_str(k);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(&resp.body).await;
    let _ = stream.flush().await;
}

pub(crate) async fn serve_sse(
    stream: &mut TcpStream,
    mut rx: broadcast::Receiver<SseEvent>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let headers = concat!(
        "HTTP/1.1 200 OK\r\n",
        "Content-Type: text/event-stream; charset=utf-8\r\n",
        "Cache-Control: no-cache, no-store\r\n",
        "Connection: keep-alive\r\n",
        "X-Content-Type-Options: nosniff\r\n",
        "X-Accel-Buffering: no\r\n\r\n",
        "event: ready\ndata: {\"ok\":true}\n\n"
    );
    if stream.write_all(headers.as_bytes()).await.is_err() || stream.flush().await.is_err() {
        return;
    }
    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    heartbeat.tick().await;
    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
            _ = heartbeat.tick() => {
                if stream.write_all(b": heartbeat\n\n").await.is_err() || stream.flush().await.is_err() {
                    break;
                }
            }
            evt = rx.recv() => {
                match evt {
                    Ok(ev) => {
                        let mut frame = format!("event: {}\n", ev.event);
                        for line in ev.data.lines() {
                            frame.push_str("data: ");
                            frame.push_str(line);
                            frame.push('\n');
                        }
                        if ev.data.is_empty() {
                            frame.push_str("data: \n");
                        }
                        frame.push('\n');
                        if stream.write_all(frame.as_bytes()).await.is_err() || stream.flush().await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let frame = "event: state_changed\ndata: {\"reason\":\"lagged\"}\n\n";
                        if stream.write_all(frame.as_bytes()).await.is_err() || stream.flush().await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_query(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if raw.is_empty() {
        return map;
    }
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
