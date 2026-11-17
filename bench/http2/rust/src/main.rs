//! TechEmpower-style plaintext and JSON over HTTP/2 and TLS 1.3, as
//! bench/http2/hex. ALPN offers `h2` then `http/1.1`. This process only
//! completes connections that negotiated `h2`. The JSON is a fixed body
//! with Content-Length, encoded the same way on every request.

use std::convert::Infallible;
use std::fs::File;
use std::io::BufReader;
use std::sync::Arc;

use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http2;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls::ServerConfig;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

const HELLO: &str = "Hello, World!";
const JSON_BODY: &str = r#"{"message":"Hello, World!"}"#;

fn load_config(cert_path: &str, key_path: &str) -> Arc<ServerConfig> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut certs = BufReader::new(File::open(cert_path).expect("certificate"));
    let certs = rustls_pemfile::certs(&mut certs)
        .collect::<Result<Vec<_>, _>>()
        .expect("parse certificate");
    let mut key = BufReader::new(File::open(key_path).expect("key"));
    let key = rustls_pemfile::private_key(&mut key)
        .expect("parse key")
        .expect("a private key");
    let mut config = ServerConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .expect("tls config");
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Arc::new(config)
}

async fn handle(req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let (status, content_type, body) = match req.uri().path() {
        "/plaintext" => (200, "text/plain; charset=utf-8", HELLO),
        "/json" => (200, "application/json", JSON_BODY),
        _ => (404, "text/plain; charset=utf-8", ""),
    };
    Ok(Response::builder()
        .status(status)
        .header("content-type", content_type)
        .header("content-length", body.len())
        .body(Full::new(Bytes::from_static(body.as_bytes())))
        .expect("response"))
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let port = args.next().unwrap_or_else(|| "8443".into());
    let cert = args.next().expect("certificate path");
    let key = args.next().expect("key path");
    let acceptor = TlsAcceptor::from(load_config(&cert, &key));
    let listener = TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .expect("bind");
    loop {
        let Ok((tcp, _)) = listener.accept().await else {
            continue;
        };
        let acceptor = acceptor.clone();
        tokio::spawn(async move {
            let Ok(tls) = acceptor.accept(tcp).await else {
                return;
            };
            if tls.get_ref().1.alpn_protocol() != Some(b"h2".as_slice()) {
                return;
            }
            let io = TokioIo::new(tls);
            let conn =
                http2::Builder::new(TokioExecutor::new()).serve_connection(io, service_fn(handle));
            let _ = conn.await;
        });
    }
}
