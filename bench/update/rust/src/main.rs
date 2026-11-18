//! A handler that reads a JSON record, updates it, and sends it back, as
//! bench/update/hex (T194). The update clones the decoded record and
//! changes the clone: that is the idiomatic Rust shape of Hex's
//! `{...item, count, name}`. Every answer has a Content-Length, which
//! bench/load needs.

use axum::extract::Json;
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize, PartialEq, Debug)]
struct Item {
    id: i64,
    name: String,
    count: i64,
    note: String,
    tags: Vec<String>,
}

fn updated(item: &Item) -> Item {
    let mut next = item.clone();
    next.count += 1;
    next.name.push('!');
    next
}

async fn update(Json(item): Json<Item>) -> Response {
    let body = serde_json::to_vec(&updated(&item)).expect("json");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, body.len())
        .body(axum::body::Body::from(body))
        .expect("response")
}

#[tokio::main]
async fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "8080".into());
    let app = Router::new().route("/update", post(update));
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .expect("bind");
    axum::serve(listener, app).await.expect("serve");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clone_updates_count_and_name_only() {
        let item = Item {
            id: 7,
            name: "widget".into(),
            count: 1,
            note: "kept as it arrived".into(),
            tags: vec!["red".into(), "round".into()],
        };
        let next = updated(&item);
        assert_eq!(next.id, 7);
        assert_eq!(next.name, "widget!");
        assert_eq!(next.count, 2);
        assert_eq!(next.note, item.note);
        assert_eq!(next.tags, item.tags);
        assert_eq!(item.count, 1);
        assert_eq!(item.name, "widget");
    }
}
