//! `/proxy`, `/proxy2` and `/hub-proxy/*`: requests the web UI cannot make itself
//! because of CORS, sent from here instead.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::Response;
use percent_encoding::percent_decode_str;
use url::Url;

use super::{Shared, json_error};

const HUB_URL: &str = "https://sv.risuai.xyz";

/// Request headers never forwarded: they describe this hop, are set by the HTTP
/// client, or belong to this backend.
const DROPPED_REQUEST_HEADERS: &[&str] = &[
    "host",
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "content-length",
    // reqwest asks for the encodings it can decode and decodes them
    "accept-encoding",
];

/// Request headers of the webview's own request that make no sense upstream. Only
/// relevant when the page did not send an explicit `risu-header`.
const DROPPED_BROWSER_HEADERS: &[&str] = &[
    "cookie",
    "origin",
    "referer",
    "risu-auth",
    "risu-url",
    "risu-header",
    "risu-timeout-ms",
    "risu-location",
    "x-risu-tk",
    "x-risu-node-path",
];

/// Response headers removed before the response reaches the webview.
const DROPPED_RESPONSE_HEADERS: &[&str] = &[
    // Same as the Node server
    "content-security-policy",
    "content-security-policy-report-only",
    "clear-site-data",
    "cache-control",
    // The body is already decoded, so its encoding and length no longer apply
    "content-encoding",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    // Cookies of other sites must not land on this origin, where they could
    // overwrite the session cookie
    "set-cookie",
    "set-cookie2",
];

pub async fn proxy(
    State(shared): State<Arc<Shared>>,
    Query(query): Query<HashMap<String, String>>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let target = match headers.get("risu-url").and_then(|v| v.to_str().ok()) {
        Some(encoded) => percent_decode_str(encoded).decode_utf8_lossy().into_owned(),
        None => match query.get("url") {
            Some(url) => url.clone(),
            None => return json_error(StatusCode::BAD_REQUEST, "URL has no param"),
        },
    };
    let target = match Url::parse(&target) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => url,
        _ => return json_error(StatusCode::BAD_REQUEST, "Invalid URL"),
    };

    let forward_headers = match headers.get("risu-header").and_then(|v| v.to_str().ok()) {
        Some(encoded) => {
            match headers_from_json(&percent_decode_str(encoded).decode_utf8_lossy()) {
                Some(map) => map,
                None => return json_error(StatusCode::BAD_REQUEST, "Invalid risu-header"),
            }
        }
        None => browser_headers(&headers),
    };

    let timeout = headers
        .get("risu-timeout-ms")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0);

    let mut request = shared
        .proxy_client
        .request(method.clone(), target)
        .headers(forward_headers);
    if method != Method::GET && method != Method::HEAD {
        request = request.body(body);
    }
    if let Some(ms) = timeout {
        request = request.timeout(Duration::from_millis(ms));
    }

    match request.send().await {
        Ok(response) => stream_response(response),
        Err(error) if error.is_timeout() => json_error(
            StatusCode::GATEWAY_TIMEOUT,
            format!(
                "Proxy request timed out after {}ms",
                timeout.unwrap_or_default()
            ),
        ),
        Err(error) => {
            log::warn!("[Proxy] {error}");
            json_error(
                StatusCode::BAD_GATEWAY,
                format!("Proxy request failed: {}", describe(&error)),
            )
        }
    }
}

pub async fn hub_proxy(
    State(shared): State<Arc<Shared>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path_and_query = uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or_default()
        .strip_prefix("/hub-proxy")
        .unwrap_or_default();
    let hub = Url::parse(HUB_URL).expect("valid hub URL");
    let target = match Url::parse(&format!("{HUB_URL}{path_and_query}")) {
        Ok(url) if url.origin() == hub.origin() => url,
        _ => return json_error(StatusCode::BAD_REQUEST, "Invalid hub path"),
    };

    let mut forward = HeaderMap::new();
    for (name, value) in &headers {
        let lower = name.as_str();
        if DROPPED_REQUEST_HEADERS.contains(&lower)
            || DROPPED_BROWSER_HEADERS.contains(&lower)
            || lower.starts_with("sec-")
        {
            continue;
        }
        forward.append(name.clone(), value.clone());
    }
    forward.insert(header::ORIGIN, HeaderValue::from_static(HUB_URL));

    let send = |url: Url| {
        let mut request = shared
            .hub_client
            .request(method.clone(), url)
            .headers(forward.clone());
        if method != Method::GET && method != Method::HEAD {
            request = request.body(body.clone());
        }
        request.send()
    };

    let result = async {
        let response = send(target.clone()).await?;
        if !response.status().is_redirection() {
            return Ok(Ok(response));
        }
        let Some(location) = response
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|location| target.join(location).ok())
        else {
            return Ok(Ok(response));
        };
        if location.origin() != hub.origin() {
            return Ok(Err(json_error(
                StatusCode::BAD_GATEWAY,
                "Hub redirected to a different origin",
            )));
        }
        // One same-origin redirect is followed, like the Node server
        send(location).await.map(Ok)
    }
    .await;

    match result {
        Ok(Ok(response)) => stream_response(response),
        Ok(Err(response)) => response,
        Err(error) => {
            log::warn!("[Hub Proxy] {error}");
            json_error(
                StatusCode::BAD_GATEWAY,
                format!("Proxy request failed: {}", describe(&error)),
            )
        }
    }
}

/// The Node server relays streaming requests to local-network endpoints through a job
/// and a WebSocket. The web UI falls back to `/proxy2` when this fails, and `/proxy2`
/// streams fine here, so the job API is not implemented.
pub async fn stream_jobs_unsupported() -> Response {
    json_error(
        StatusCode::NOT_IMPLEMENTED,
        "Proxy stream jobs are not supported by the desktop app",
    )
}

/// Passes an upstream response to the webview as it arrives, so server-sent events
/// stream through.
fn stream_response(response: reqwest::Response) -> Response {
    let status = response.status();
    let mut headers = HeaderMap::new();
    for (name, value) in response.headers() {
        if !DROPPED_RESPONSE_HEADERS.contains(&name.as_str()) {
            headers.append(name.clone(), value.clone());
        }
    }
    let mut out = Response::new(Body::from_stream(response.bytes_stream()));
    *out.status_mut() = status;
    *out.headers_mut() = headers;
    out
}

/// Headers the page asked for in `risu-header`: a URI-encoded JSON object.
pub(super) fn headers_from_json(json: &str) -> Option<HeaderMap> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let object = value.as_object()?;
    let mut headers = HeaderMap::new();
    for (name, value) in object {
        let value = match value {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            serde_json::Value::Bool(b) => b.to_string(),
            _ => continue,
        };
        let Ok(name) = HeaderName::from_bytes(name.trim().as_bytes()) else {
            log::debug!("[Proxy] Skipping header with an invalid name: {name:?}");
            continue;
        };
        if DROPPED_REQUEST_HEADERS.contains(&name.as_str()) {
            continue;
        }
        match HeaderValue::from_str(value.trim()) {
            Ok(value) => {
                headers.append(name, value);
            }
            Err(_) => log::debug!("[Proxy] Skipping header {name} with an invalid value"),
        }
    }
    Some(headers)
}

/// The webview's own request headers, minus those that only make sense here.
fn browser_headers(incoming: &HeaderMap) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in incoming {
        let lower = name.as_str();
        if DROPPED_REQUEST_HEADERS.contains(&lower)
            || DROPPED_BROWSER_HEADERS.contains(&lower)
            || lower.starts_with("sec-")
        {
            continue;
        }
        headers.append(name.clone(), value.clone());
    }
    headers
}

/// The error and its causes on one line, as reqwest's own message is often just
/// "error sending request".
fn describe(error: &reqwest::Error) -> String {
    let mut message = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}
