//! A local backend that speaks the HTTP API of `server/node/server.cjs`.
//!
//! The web UI is served from here with `globalThis.__NODE__ = true`, so it runs in its
//! Node-server mode: data goes through `/api/*` into files under the save folder, and
//! requests to AI providers go through `/proxy2`, which avoids CORS.
//!
//! The server only listens on 127.0.0.1 and only answers the webview of this process:
//! the webview first opens a one-time launch link, which sets an HttpOnly session cookie,
//! and every API route requires that cookie. The Host header is checked as well, so a
//! web page cannot reach the API through DNS rebinding.

mod proxy;
mod storage;

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use axum::Router;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use serde::Deserialize;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

/// Largest request body accepted, the same as the Node server.
pub const BODY_LIMIT: usize = 100 * 1024 * 1024;

const SESSION_COOKIE: &str = "risu_gpui_session";
const LAUNCH_PATH: &str = "/__risu_gpui/launch";
const TICKET_LIFETIME: Duration = Duration::from_secs(120);

pub struct BackendOptions {
    pub dist_dir: Option<PathBuf>,
    pub save_dir: PathBuf,
    /// Port that must be used; binding fails if it is taken.
    pub port: Option<u16>,
    /// Port to try first; another one is picked if it is taken.
    pub preferred_port: Option<u16>,
    /// Value of `globalThis.__RISU_LEGAL_CONFIGURED__`, as the Node server reads it
    /// from `VITE_RISU_LEGAL_CONFIGURED`.
    pub legal_configured: bool,
}

/// A running backend.
#[derive(Clone)]
pub struct Backend {
    shared: Arc<Shared>,
}

pub(crate) struct Shared {
    port: u16,
    dist_dir: Option<PathBuf>,
    save_dir: PathBuf,
    legal_configured: bool,
    session_token: String,
    tickets: Mutex<HashMap<String, Instant>>,
    /// Client for `/proxy` and `/proxy2`. Follows redirects like `fetch` does.
    proxy_client: reqwest::Client,
    /// Client for `/hub-proxy`, which handles redirects itself.
    hub_client: reqwest::Client,
}

impl Backend {
    /// Binds the listening socket. Call [`Backend::serve`] on the returned listener
    /// inside a Tokio runtime to start answering requests.
    pub async fn bind(options: BackendOptions) -> Result<(Self, TcpListener)> {
        let listener = match (options.port, options.preferred_port) {
            (Some(port), _) => TcpListener::bind((Ipv4Addr::LOCALHOST, port))
                .await
                .with_context(|| format!("Could not listen on 127.0.0.1:{port}"))?,
            (None, Some(port)) => match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
                Ok(listener) => listener,
                Err(error) => {
                    log::warn!(
                        "Port {port} is not available ({error}); using another one. \
                         Data the page kept in browser storage will not be visible this time."
                    );
                    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?
                }
            },
            (None, None) => TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?,
        };
        let port = listener.local_addr()?.port();
        storage::remove_stale_temp_files(&options.save_dir);

        let user_agent = format!("Risuai-GPUI/{}", env!("CARGO_PKG_VERSION"));
        let proxy_client = reqwest::Client::builder()
            .user_agent(user_agent.clone())
            .build()
            .context("Could not create the HTTP client")?;
        let hub_client = reqwest::Client::builder()
            .user_agent(user_agent)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .context("Could not create the HTTP client")?;

        let shared = Arc::new(Shared {
            port,
            dist_dir: options.dist_dir,
            save_dir: options.save_dir,
            legal_configured: options.legal_configured,
            session_token: random_token(),
            tickets: Mutex::new(HashMap::new()),
            proxy_client,
            hub_client,
        });
        Ok((Self { shared }, listener))
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.shared.port)
    }

    /// A link that signs a browser in to this backend once. It stops working after it
    /// has been opened or after two minutes.
    pub fn launch_url(&self) -> String {
        let ticket = random_token();
        let mut tickets = self.shared.tickets.lock().unwrap();
        let now = Instant::now();
        tickets.retain(|_, created| now.duration_since(*created) < TICKET_LIFETIME);
        tickets.insert(ticket.clone(), now);
        format!("{}{LAUNCH_PATH}?ticket={ticket}", self.origin())
    }

    pub fn router(&self) -> Router {
        let shared = self.shared.clone();
        let mut router = Router::new()
            .route("/", get(index))
            .route("/index.html", get(index))
            .route(LAUNCH_PATH, get(launch))
            .route("/api/test_auth", get(storage::test_auth))
            .route("/api/login", post(storage::login))
            .route("/api/set_password", post(storage::set_password))
            .route("/api/crypto", post(storage::crypto))
            .route("/api/read", get(storage::read))
            .route("/api/remove", get(storage::remove))
            .route("/api/list", get(storage::list))
            .route("/api/write", post(storage::write))
            .route("/proxy", any(proxy::proxy))
            .route("/proxy2", any(proxy::proxy))
            .route("/hub-proxy/{*path}", any(proxy::hub_proxy))
            .route("/proxy-stream-jobs", any(proxy::stream_jobs_unsupported))
            .route(
                "/proxy-stream-jobs/{*rest}",
                any(proxy::stream_jobs_unsupported),
            );
        if let Some(dist) = &shared.dist_dir {
            router = router
                .fallback_service(ServeDir::new(dist).append_index_html_on_directories(false));
        }
        router
            .layer(DefaultBodyLimit::max(BODY_LIMIT))
            .layer(middleware::from_fn_with_state(shared.clone(), guard))
            .with_state(shared)
    }

    pub async fn serve(self, listener: TcpListener) -> std::io::Result<()> {
        axum::serve(listener, self.router()).await
    }
}

impl Shared {
    fn host_allowed(&self, host: &str) -> bool {
        let port = self.port.to_string();
        match host.rsplit_once(':') {
            Some((name, host_port)) => {
                host_port == port && matches!(name, "127.0.0.1" | "localhost")
            }
            None => false,
        }
    }

    fn has_session(&self, headers: &HeaderMap) -> bool {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| {
                name == SESSION_COOKIE
                    && constant_time_eq(value.as_bytes(), self.session_token.as_bytes())
            })
    }

    fn take_ticket(&self, ticket: &str) -> bool {
        let mut tickets = self.tickets.lock().unwrap();
        match tickets.remove(ticket) {
            Some(created) => created.elapsed() < TICKET_LIFETIME,
            None => false,
        }
    }

    fn session_cookie(&self) -> HeaderValue {
        HeaderValue::from_str(&format!(
            "{SESSION_COOKIE}={}; Path=/; HttpOnly; SameSite=Strict",
            self.session_token
        ))
        .expect("the token is hex")
    }
}

/// Routes that read or change data or send requests on the user's behalf.
fn is_protected(path: &str) -> bool {
    path == "/"
        || path == "/index.html"
        || path.starts_with("/api/")
        || path == "/proxy"
        || path == "/proxy2"
        || path.starts_with("/hub-proxy/")
        || path.starts_with("/proxy-stream-jobs")
}

/// True when the browser says the request comes from another site. The session cookie
/// is SameSite=Strict, but "site" ignores the port, so a page served by some other
/// program on 127.0.0.1 would still get it attached. Fetch metadata and Origin catch that.
fn is_cross_origin(headers: &HeaderMap, own_origins: &[String]) -> bool {
    let foreign_site = headers
        .get_all("sec-fetch-site")
        .iter()
        .any(|site| !matches!(site.to_str(), Ok("same-origin" | "none")));
    let foreign_origin = headers.get_all(header::ORIGIN).iter().any(|origin| {
        !own_origins
            .iter()
            .any(|own| origin.as_bytes() == own.as_bytes())
    });
    foreign_site || foreign_origin
}

async fn guard(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !shared.host_allowed(host) {
        return (StatusCode::FORBIDDEN, "Unknown host").into_response();
    }

    let path = request.uri().path();
    if is_protected(path) {
        let own_origins = [
            format!("http://127.0.0.1:{}", shared.port),
            format!("http://localhost:{}", shared.port),
        ];
        if is_cross_origin(request.headers(), &own_origins) {
            return json_error(
                StatusCode::FORBIDDEN,
                "Cross-origin requests are not allowed",
            );
        }
        if !shared.has_session(request.headers()) {
            if path == "/" || path == "/index.html" {
                return signed_out_page();
            }
            return json_error(
                StatusCode::UNAUTHORIZED,
                "Not signed in. Open Risuai from the desktop app.",
            );
        }
    }
    next.run(request).await
}

#[derive(Deserialize)]
struct LaunchQuery {
    #[serde(default)]
    ticket: String,
}

async fn launch(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Query(query): Query<LaunchQuery>,
) -> Response {
    if !shared.take_ticket(&query.ticket) && !shared.has_session(&headers) {
        return signed_out_page();
    }
    let mut response = StatusCode::SEE_OTHER.into_response();
    response
        .headers_mut()
        .insert(header::LOCATION, HeaderValue::from_static("/"));
    response
        .headers_mut()
        .insert(header::SET_COOKIE, shared.session_cookie());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// `index.html` with the globals the Node server injects, plus one that says the page
/// runs inside this wrapper.
async fn index(State(shared): State<Arc<Shared>>) -> Response {
    let Some(dist) = &shared.dist_dir else {
        return (StatusCode::NOT_FOUND, "The web UI has not been built.").into_response();
    };
    let html = match tokio::fs::read_to_string(dist.join("index.html")).await {
        Ok(html) => html,
        Err(error) => {
            log::error!("Could not read index.html: {error}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not read index.html",
            )
                .into_response();
        }
    };
    let script = format!(
        "<script>globalThis.__NODE__ = true;globalThis.__RISU_LEGAL_CONFIGURED__ = {};globalThis.__RISU_GPUI__ = true</script>",
        shared.legal_configured
    );
    let html = inject_into_head(&html, &script);
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        html,
    )
        .into_response()
}

/// Inserts `snippet` as the first child of `<head>`, or at the start of the document
/// if it has none.
fn inject_into_head(html: &str, snippet: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut search = 0;
    while let Some(found) = lower[search..].find("<head") {
        let start = search + found;
        let after = lower.as_bytes().get(start + 5).copied();
        // `<header>` is not `<head>`
        if matches!(
            after,
            Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')
        ) && let Some(end) = lower[start..].find('>')
        {
            let insert_at = start + end + 1;
            return format!("{}{snippet}{}", &html[..insert_at], &html[insert_at..]);
        }
        search = start + 5;
    }
    format!("{snippet}{html}")
}

fn signed_out_page() -> Response {
    let body = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Risuai</title>\
        <style>body{background:#282a36;color:#f8f8f2;font-family:system-ui,sans-serif;\
        display:flex;align-items:center;justify-content:center;height:100vh;margin:0}\
        p{color:#94a3b8}</style></head><body><div><h2>This link is no longer valid</h2>\
        <p>Open Risuai from the desktop app.</p></div></body></html>";
    (
        StatusCode::UNAUTHORIZED,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

pub(crate) fn json_error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        axum::Json(serde_json::json!({ "error": message.into() })),
    )
        .into_response()
}

pub(crate) fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the OS random number generator is available");
    hex::encode(bytes)
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests;
