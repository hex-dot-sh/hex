//! TechEmpower-style plaintext and JSON with axum, as bench/http/hex and
//! bench/http/go. The JSON is encoded on every request. Every answer has a
//! Content-Length, which bench/load needs.

use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;

const HELLO: &str = "Hello, World!";
const JSON_BODY: &str = r#"{"message":"Hello, World!"}"#;

async fn plaintext() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CONTENT_LENGTH, "13"),
        ],
        HELLO,
    )
}

async fn json() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CONTENT_LENGTH, "27"),
        ],
        JSON_BODY,
    )
}

#[tokio::main]
async fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "8080".into());
    let app = Router::new()
        .route("/plaintext", get(plaintext))
        .route("/json", get(json));
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .expect("bind");
    axum::serve(listener, app).await.expect("serve");
}
