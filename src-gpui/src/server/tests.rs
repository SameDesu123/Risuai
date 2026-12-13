use super::*;

use axum::body::{Body, to_bytes};
use axum::http::Request as HttpRequest;
use axum::routing::post;
use tower::ServiceExt as _;

struct Fixture {
    backend: Backend,
    router: Router,
    save: tempfile::TempDir,
    _dist: tempfile::TempDir,
    cookie: String,
}

impl Fixture {
    async fn new() -> Self {
        let dist = tempfile::tempdir().unwrap();
        std::fs::write(
            dist.path().join("index.html"),
            "<!doctype html><html><head><title>t</title></head><body><header>x</header></body></html>",
        )
        .unwrap();
        std::fs::write(dist.path().join("app.js"), "console.log(1)").unwrap();
        let save = tempfile::tempdir().unwrap();
        let (backend, _listener) = Backend::bind(BackendOptions {
            dist_dir: Some(dist.path().to_path_buf()),
            save_dir: save.path().to_path_buf(),
            port: None,
            preferred_port: None,
            legal_configured: false,
        })
        .await
        .unwrap();
        let router = backend.router();

        // Sign in the way the webview does
        let launch = backend.launch_url();
        let path = launch.strip_prefix(&backend.origin()).unwrap().to_string();
        let response = router
            .clone()
            .oneshot(backend.get(&path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers()[header::LOCATION], "/");
        let set_cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_string();
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Strict"));
        let cookie = set_cookie.split(';').next().unwrap().to_string();

        Self {
            backend,
            router,
            save,
            _dist: dist,
            cookie,
        }
    }

    async fn send(&self, request: HttpRequest<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        (status, headers, body)
    }

    fn authed(&self, method: &str, path: &str) -> axum::http::request::Builder {
        self.backend
            .get(path)
            .method(method)
            .header(header::COOKIE, &self.cookie)
            .header("sec-fetch-site", "same-origin")
    }
}

impl Backend {
    fn get(&self, path: &str) -> axum::http::request::Builder {
        HttpRequest::builder()
            .uri(path)
            .header(header::HOST, format!("127.0.0.1:{}", self.port()))
    }
}

fn key_header(key: &str) -> String {
    hex::encode(key.as_bytes())
}

#[tokio::test]
async fn launch_ticket_works_once() {
    let fixture = Fixture::new().await;
    let launch = fixture.backend.launch_url();
    let path = launch.strip_prefix(&fixture.backend.origin()).unwrap();

    let first = fixture
        .send(fixture.backend.get(path).body(Body::empty()).unwrap())
        .await;
    assert_eq!(first.0, StatusCode::SEE_OTHER);
    let second = fixture
        .send(fixture.backend.get(path).body(Body::empty()).unwrap())
        .await;
    assert_eq!(second.0, StatusCode::UNAUTHORIZED);

    let forged = fixture
        .send(
            fixture
                .backend
                .get(&format!("{LAUNCH_PATH}?ticket=abc"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(forged.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rejects_requests_without_session_or_from_elsewhere() {
    let fixture = Fixture::new().await;

    let (status, _, _) = fixture
        .send(
            fixture
                .backend
                .get("/api/list")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = fixture
        .send(
            fixture
                .backend
                .get("/api/list")
                .header(header::COOKIE, "risu_gpui_session=0000")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // DNS rebinding: right port, wrong name
    let request = HttpRequest::builder()
        .uri("/api/list")
        .header(
            header::HOST,
            format!("evil.example:{}", fixture.backend.port()),
        )
        .header(header::COOKIE, &fixture.cookie)
        .body(Body::empty())
        .unwrap();
    assert_eq!(fixture.send(request).await.0, StatusCode::FORBIDDEN);

    // Another program's page on the same machine
    let request = fixture
        .backend
        .get("/api/list")
        .header(header::COOKIE, &fixture.cookie)
        .header("sec-fetch-site", "same-site")
        .body(Body::empty())
        .unwrap();
    assert_eq!(fixture.send(request).await.0, StatusCode::FORBIDDEN);
    // A second, conflicting value does not get through either
    let request = fixture
        .authed("GET", "/api/list")
        .header("sec-fetch-site", "cross-site")
        .body(Body::empty())
        .unwrap();
    assert_eq!(fixture.send(request).await.0, StatusCode::FORBIDDEN);
    let request = fixture
        .backend
        .get("/api/list")
        .header(header::COOKIE, &fixture.cookie)
        .header(header::ORIGIN, "http://127.0.0.1:1")
        .body(Body::empty())
        .unwrap();
    assert_eq!(fixture.send(request).await.0, StatusCode::FORBIDDEN);

    // The index without a session explains what to do instead of loading the app
    let (status, _, body) = fixture
        .send(fixture.backend.get("/").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!String::from_utf8(body).unwrap().contains("__NODE__"));

    // Static files of the build are public
    let (status, _, body) = fixture
        .send(fixture.backend.get("/app.js").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"console.log(1)");
}

#[tokio::test]
async fn index_runs_the_app_in_node_mode() {
    let fixture = Fixture::new().await;
    let (status, headers, body) = fixture
        .send(fixture.authed("GET", "/").body(Body::empty()).unwrap())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
    let html = String::from_utf8(body).unwrap();
    assert!(html.starts_with(
        "<!doctype html><html><head><script>globalThis.__NODE__ = true;globalThis.__RISU_LEGAL_CONFIGURED__ = false;"
    ));
    assert!(html.contains("<header>x</header>"));
}

#[tokio::test]
async fn storage_round_trip() {
    let fixture = Fixture::new().await;
    let key = "database/database.bin";

    let (status, _, body) = fixture
        .send(
            fixture
                .authed("GET", "/api/test_auth")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, br#"{"status":"success"}"#);

    // Missing keys read as an empty body
    let (status, _, body) = fixture
        .send(
            fixture
                .authed("GET", "/api/read")
                .header("file-path", key_header(key))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());

    for (key, value) in [
        (key, &b"\x00\x01binary"[..]),
        ("assets/a.png", b"png"),
        ("assets/b.png", b"png2"),
    ] {
        let (status, _, body) = fixture
            .send(
                fixture
                    .authed("POST", "/api/write")
                    .header("content-type", "application/octet-stream")
                    .header("file-path", key_header(key))
                    .body(Body::from(value.to_vec()))
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    }
    // Stored in the Node server's layout
    assert_eq!(
        std::fs::read(fixture.save.path().join(key_header(key))).unwrap(),
        b"\x00\x01binary"
    );

    let (_, _, body) = fixture
        .send(
            fixture
                .authed("GET", "/api/read")
                .header("file-path", key_header(key))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(body, b"\x00\x01binary");

    // A stray file that is not a key is not listed
    std::fs::write(fixture.save.path().join("__password"), "x").unwrap();
    let (_, _, body) = fixture
        .send(
            fixture
                .authed("GET", "/api/list")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    let listed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let mut keys: Vec<String> = listed["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    keys.sort();
    assert_eq!(listed["success"], true);
    assert_eq!(
        keys,
        vec!["assets/a.png", "assets/b.png", "database/database.bin"]
    );

    // Several keys at once, the way the client joins them
    let (status, _, _) = fixture
        .send(
            fixture
                .authed("GET", "/api/remove")
                .header(
                    "file-path",
                    key_header("assets/a.png$$assets/b.png$$assets/missing.png"),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !fixture
            .save
            .path()
            .join(key_header("assets/a.png"))
            .exists()
    );
    assert!(
        !fixture
            .save
            .path()
            .join(key_header("assets/b.png"))
            .exists()
    );
    assert!(fixture.save.path().join(key_header(key)).exists());

    // Path traversal is not hex
    let (status, _, _) = fixture
        .send(
            fixture
                .authed("GET", "/api/read")
                .header("file-path", "../../etc/passwd")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn crypto_hashes_like_node() {
    let fixture = Fixture::new().await;
    let (status, _, body) = fixture
        .send(
            fixture
                .authed("POST", "/api/crypto")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"data":"hello"}"#))
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
}

#[tokio::test]
async fn proxy_forwards_and_streams() {
    // A stand-in for an AI provider
    let upstream = Router::new().route(
        "/v1/chat",
        post(|headers: HeaderMap, body: String| async move {
            let stream = futures::stream::iter(
                ["data: one\n\n", "data: two\n\n"]
                    .into_iter()
                    .map(|chunk| Ok::<_, std::io::Error>(chunk.to_string())),
            );
            let mut response = Response::new(Body::from_stream(stream));
            let echo = serde_json::json!({
                "authorization": headers.get("authorization").map(|v| v.to_str().unwrap().to_string()),
                "cookie": headers.get("cookie").is_some(),
                "risu_auth": headers.get("risu-auth").is_some(),
                "body": body,
            });
            response.headers_mut().insert("x-echo", HeaderValue::from_str(&echo.to_string()).unwrap());
            response.headers_mut().insert("content-type", HeaderValue::from_static("text/event-stream"));
            response.headers_mut().insert("set-cookie", HeaderValue::from_static("risu_gpui_session=evil"));
            response.headers_mut().insert("content-security-policy", HeaderValue::from_static("default-src 'none'"));
            response
        }),
    );
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let upstream_port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });

    let fixture = Fixture::new().await;
    let target = format!("http://127.0.0.1:{upstream_port}/v1/chat");
    let risu_header = serde_json::json!({
        "Authorization": "Bearer sk-test",
        "Content-Type": "application/json",
        "Content-Length": "999",
    })
    .to_string();
    let encode = |s: &str| {
        percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
    };
    let (status, headers, body) = fixture
        .send(
            fixture
                .authed("POST", "/proxy2")
                .header("risu-url", encode(&target))
                .header("risu-header", encode(&risu_header))
                .header("risu-auth", "jwt")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"stream":true}"#))
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "data: one\n\ndata: two\n\n"
    );
    assert_eq!(headers["content-type"], "text/event-stream");
    assert!(headers.get("set-cookie").is_none());
    assert!(headers.get("content-security-policy").is_none());
    let echo: serde_json::Value =
        serde_json::from_str(headers["x-echo"].to_str().unwrap()).unwrap();
    assert_eq!(echo["authorization"], "Bearer sk-test");
    assert_eq!(echo["cookie"], false);
    assert_eq!(echo["risu_auth"], false);
    assert_eq!(echo["body"], r#"{"stream":true}"#);

    // Unreachable upstream
    let (status, _, body) = fixture
        .send(
            fixture
                .authed("POST", "/proxy2")
                .header("risu-url", encode("http://127.0.0.1:1/"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(
        String::from_utf8(body)
            .unwrap()
            .contains("Proxy request failed")
    );

    // Only http and https
    let (status, _, _) = fixture
        .send(
            fixture
                .authed("GET", "/proxy2")
                .header("risu-url", encode("file:///etc/passwd"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn head_injection() {
    assert_eq!(
        inject_into_head("<html><header></header><HEAD lang=x><title>", "S"),
        "<html><header></header><HEAD lang=x>S<title>"
    );
    assert_eq!(inject_into_head("<p>no head</p>", "S"), "S<p>no head</p>");
}

#[test]
fn risu_header_parsing() {
    let headers = proxy::headers_from_json(
        r#"{"Authorization":"Bearer x","x-n":5,"bad name":"v","content-length":"1","host":"h","obj":{}}"#,
    )
    .unwrap();
    assert_eq!(headers["authorization"], "Bearer x");
    assert_eq!(headers["x-n"], "5");
    assert_eq!(headers.len(), 2);
    assert!(proxy::headers_from_json("[1]").is_none());
}
