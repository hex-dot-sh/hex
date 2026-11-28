//! WebSockets in Rust (bench/ws): tokio with tokio-tungstenite. `/echo`
//! sends each message back; `/room` sends each message to every connection
//! through a `tokio::sync::broadcast` channel.

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::Message;

// tungstenite's handshake callback returns its own large error type.
#[allow(clippy::result_large_err)]
async fn serve(stream: TcpStream, room: broadcast::Sender<Message>) {
    let _ = stream.set_nodelay(true);
    let mut path = String::new();
    let callback = |req: &Request, res: Response| {
        path = req.uri().path().to_string();
        Ok(res)
    };
    let Ok(ws) = tokio_tungstenite::accept_hdr_async(stream, callback).await else {
        return;
    };
    let (mut write, mut read) = ws.split();
    if path == "/room" {
        let mut heard = room.subscribe();
        loop {
            tokio::select! {
                said = read.next() => match said {
                    Some(Ok(m)) if m.is_text() || m.is_binary() => {
                        let _ = room.send(m);
                    }
                    Some(Ok(_)) => {}
                    _ => return,
                },
                heard = heard.recv() => match heard {
                    Ok(m) => {
                        if write.send(m).await.is_err() {
                            return;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return,
                },
            }
        }
    }
    while let Some(Ok(m)) = read.next().await {
        if (m.is_text() || m.is_binary()) && write.send(m).await.is_err() {
            return;
        }
    }
}

#[tokio::main]
async fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "8080".into());
    let listener = TcpListener::bind(format!("0.0.0.0:{port}")).await.unwrap();
    let (room, _) = broadcast::channel(1024);
    loop {
        if let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(serve(stream, room.clone()));
        }
    }
}
