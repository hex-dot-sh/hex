//! SIGTERM shuts a running server down gracefully (D48, T73). In a test
//! binary of its own: the signal goes to the whole process.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use hex_runtime::http::{bind, Limits, Request, Response};
use hex_runtime::sched::run;

#[test]
fn sigterm_shuts_the_server_down() {
    let (port_tx, port_rx) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let port: u16 = port_rx.recv().unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut answer = [0u8; 15];
        s.read_exact(&mut answer).unwrap();
        assert_eq!(&answer, b"HTTP/1.1 200 OK");
        // SAFETY: a signal to this process, whose handler the server set.
        unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
        let start = Instant::now();
        let mut rest = Vec::new();
        let _ = s.read_to_end(&mut rest);
        // The idle connection is closed at once.
        assert!(start.elapsed() < Duration::from_secs(2));
    });
    let start = Instant::now();
    run(2, move || {
        let server = bind(0).unwrap();
        port_tx.send(server.port()).unwrap();
        let handler = std::sync::Arc::new(|_: &Request| Response::text(200, "hi"));
        server.serve(Limits::default(), handler).unwrap();
    })
    .unwrap();
    client.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(5));
}
