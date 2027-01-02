//! The HTTP/1.1 server over raw sockets (D38, D48, D59, T73): keep-alive,
//! pipelining, bodies, the cases request smuggling relies on, limits,
//! timeouts and shutdown.

use std::io::{Read, Write};
use std::net::{Shutdown as Half, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use hex_runtime::http::{bind, Handler, Limits, Request, Response};
use hex_runtime::sched::run;

/// Answers with what it got: `METHOD target`, the body, and `x-seen`, the
/// number of requests so far.
fn echo(seen: Arc<AtomicUsize>) -> Handler {
    Arc::new(move |request: Request| {
        let n = seen.fetch_add(1, Ordering::AcqRel) + 1;
        let mut body = format!("{} {}", request.method, request.target).into_bytes();
        if !request.body.is_empty() {
            body.push(b' ');
            body.extend_from_slice(&request.body);
        }
        Response {
            status: 200,
            headers: vec![("x-seen".into(), n.to_string())],
            body,
        }
    })
}

/// Runs a server with `handler` and `limits`, and `client` with its port
/// on a thread of its own; then shuts the server down.
fn serve(limits: Limits, handler: Handler, client: impl FnOnce(u16) + Send + 'static) {
    let (done, result) = mpsc::channel();
    run(4, move || {
        let server = bind(0).unwrap();
        let port = server.port();
        let stop = server.shutdown_handle();
        std::thread::spawn(move || {
            let outcome = catch_unwind(AssertUnwindSafe(|| client(port)));
            stop.shutdown();
            done.send(outcome).unwrap();
        });
        server.serve(limits, handler).unwrap();
    })
    .unwrap();
    if let Err(panic) = result.recv().unwrap() {
        std::panic::resume_unwind(panic);
    }
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

/// One answer: its head, with the date as `<date>`, and its body.
fn answer(stream: &mut TcpStream) -> (String, String) {
    let mut head = Vec::new();
    let mut byte = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        let n = stream.read(&mut byte).unwrap();
        assert_eq!(
            n,
            1,
            "closed in a head: {:?}",
            String::from_utf8_lossy(&head)
        );
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "))
        .map_or(0, |n| n.parse().unwrap());
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).unwrap();
    let head = head
        .lines()
        .map(|l| {
            if l.starts_with("date: ") {
                "date: <date>"
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    (
        head.trim_end().to_string(),
        String::from_utf8(body).unwrap(),
    )
}

/// Whether the server has closed the connection: no more bytes come.
fn closed(stream: &mut TcpStream) -> bool {
    let mut rest = Vec::new();
    match stream.read_to_end(&mut rest) {
        Ok(_) => rest.is_empty(),
        Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
    }
}

const GET: &[u8] = b"GET /a HTTP/1.1\r\nHost: x\r\n\r\n";

#[test]
fn keep_alive_and_pipelining() {
    let seen = Arc::new(AtomicUsize::new(0));
    serve(Limits::default(), echo(seen), |port| {
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        assert_eq!(
            answer(&mut s),
            (
                "HTTP/1.1 200 OK\r\nx-seen: 1\r\ndate: <date>\r\ncontent-length: 6"
                    .replace("\r\n", "\n"),
                "GET /a".into()
            )
        );
        s.write_all(b"GET /b?c=d HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        assert_eq!(answer(&mut s).1, "GET /b?c=d");
        // Three at once, answered in order.
        s.write_all(b"GET /1 HTTP/1.1\r\nHost: x\r\n\r\nGET /2 HTTP/1.1\r\nHost: x\r\n\r\nGET /3 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
        assert_eq!(answer(&mut s).1, "GET /1");
        assert_eq!(answer(&mut s).1, "GET /2");
        let (head, body) = answer(&mut s);
        assert_eq!(body, "GET /3");
        assert!(head.ends_with("connection: close"), "{head}");
        assert!(closed(&mut s));
        // HTTP/1.0 closes unless asked to keep the connection.
        let mut s = connect(port);
        s.write_all(b"GET /old HTTP/1.0\r\n\r\n").unwrap();
        assert!(answer(&mut s).0.ends_with("connection: close"));
        assert!(closed(&mut s));
    });
}

/// After a read that took all there was, the server waits for the reactor
/// before it reads again: what comes with that read, right after it or in
/// pieces must still be seen, and so must the end.
#[test]
fn no_byte_and_no_end_is_missed_after_a_short_read() {
    let seen = Arc::new(AtomicUsize::new(0));
    serve(Limits::default(), echo(seen), |port| {
        let started = Instant::now();
        for round in 0..300 {
            let mut stream = connect(port);
            stream.write_all(GET).unwrap();
            if round % 2 == 0 {
                // The end comes with the request, or just after it.
                stream.shutdown(Half::Write).unwrap();
            }
            assert_eq!(answer(&mut stream).1, "GET /a");
            if round % 2 == 1 {
                let cut = 1 + round % (GET.len() - 1);
                stream.write_all(&GET[..cut]).unwrap();
                if round % 3 == 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
                stream.write_all(&GET[cut..]).unwrap();
                assert_eq!(answer(&mut stream).1, "GET /a");
                stream.shutdown(Half::Write).unwrap();
            }
            assert!(closed(&mut stream));
        }
        // A missed end would wait for the idle time, 60 seconds each.
        assert!(started.elapsed() < Duration::from_secs(30));
    });
}

#[test]
fn bodies_by_length_chunked_and_after_100_continue() {
    let seen = Arc::new(AtomicUsize::new(0));
    serve(Limits::default(), echo(seen), |port| {
        let mut s = connect(port);
        s.write_all(b"POST /p HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhe")
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        s.write_all(b"llo").unwrap();
        assert_eq!(answer(&mut s).1, "POST /p hello");
        s.write_all(
            b"POST /c HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n3;a=b\r\nabc\r\n",
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        s.write_all(b"2\r\nde\r\n0\r\nX-Trailer: 1\r\n\r\n")
            .unwrap();
        assert_eq!(answer(&mut s).1, "POST /c abcde");
        s.write_all(
            b"PUT /e HTTP/1.1\r\nHost: x\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n",
        )
        .unwrap();
        let mut first = [0u8; 25];
        s.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"HTTP/1.1 100 Continue\r\n\r\n");
        s.write_all(b"ok").unwrap();
        assert_eq!(answer(&mut s).1, "PUT /e ok");
        // HEAD: the length, no body.
        s.write_all(b"HEAD /h HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8];
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
        assert!(String::from_utf8_lossy(&head).contains("content-length: 7\r\n"));
        s.write_all(GET).unwrap();
        assert_eq!(answer(&mut s).1, "GET /a");
    });
}

#[test]
fn ambiguous_framing_is_refused_and_closes() {
    // Request smuggling hides a second request where a server and a proxy
    // disagree on where the first one ends (D59.2): each is a 400, the
    // connection closes, and the hidden request never runs.
    let seen = Arc::new(AtomicUsize::new(0));
    let count = seen.clone();
    serve(Limits::default(), echo(seen), move |port| {
        let hidden = "GET /admin HTTP/1.1\r\nHost: x\r\n\r\n";
        for attack in [
            format!("POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 6\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nContent-Length: 40\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nContent-Length: 34\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: xchunked\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked, identity\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding : chunked\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nX: a\r\n Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.0\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n0x0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nab\r\n0\r\n\r\n{hidden}"),
            format!("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n0\n\n{hidden}"),
            format!("GET / HTTP/1.1\r\n\r\n{hidden}"),
        ] {
            let mut s = connect(port);
            s.write_all(attack.as_bytes()).unwrap();
            let (head, body) = answer(&mut s);
            assert!(head.starts_with("HTTP/1.1 400 Bad Request\n"), "{attack:?}: {head}");
            assert!(head.ends_with("connection: close"), "{head}");
            assert_eq!(body, "bad request");
            assert!(closed(&mut s), "{attack:?}");
        }
        assert_eq!(count.load(Ordering::Acquire), 0, "a hidden request ran");
        // A head cut short: no answer, and the server goes on.
        let mut s = connect(port);
        s.write_all(b"GET /cut HTTP/1.1\r\nHo").unwrap();
        s.shutdown(Half::Write).unwrap();
        assert!(closed(&mut s));
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        assert_eq!(answer(&mut s).1, "GET /a");
    });
}

#[test]
fn sizes_over_the_limits() {
    let seen = Arc::new(AtomicUsize::new(0));
    let limits = Limits {
        header_bytes: 1024,
        body_bytes: 100,
        ..Limits::default()
    };
    serve(limits, echo(seen), |port| {
        let refused = |request: Vec<u8>| {
            let mut s = connect(port);
            s.write_all(&request).unwrap();
            let answer = answer(&mut s);
            assert!(closed(&mut s));
            answer
        };
        let big = format!(
            "GET / HTTP/1.1\r\nHost: x\r\nX: {}\r\n\r\n",
            "y".repeat(2000)
        );
        assert_eq!(
            refused(big.into_bytes()).1,
            "request header fields too large"
        );
        let endless = format!("GET / HTTP/1.1\r\nHost: x\r\nX: {}", "y".repeat(2000));
        let (head, _) = refused(endless.into_bytes());
        assert!(
            head.starts_with("HTTP/1.1 431 Request Header Fields Too Large\n"),
            "{head}"
        );
        let long = b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 101\r\n\r\n".to_vec();
        let (head, body) = refused(long);
        assert!(
            head.starts_with("HTTP/1.1 413 Content Too Large\n"),
            "{head}"
        );
        assert_eq!(body, "payload too large");
        let chunks = format!(
            "POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n32\r\n{}\r\n33\r\n",
            "a".repeat(50)
        );
        assert_eq!(refused(chunks.into_bytes()).1, "payload too large");
        // Exactly at the limit is fine.
        let mut s = connect(port);
        let request = format!(
            "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n{}",
            "b".repeat(100)
        );
        s.write_all(request.as_bytes()).unwrap();
        assert_eq!(answer(&mut s).1.len(), "POST / ".len() + 100);
    });
}

#[test]
fn slow_and_idle_clients_time_out() {
    let seen = Arc::new(AtomicUsize::new(0));
    let limits = Limits {
        header_time: Duration::from_millis(200),
        body_time: Duration::from_millis(200),
        idle_time: Duration::from_millis(300),
        ..Limits::default()
    };
    serve(limits, echo(seen), |port| {
        let mut s = connect(port);
        s.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
        let start = Instant::now();
        let (head, body) = answer(&mut s);
        assert!(head.starts_with("HTTP/1.1 408 Request Timeout\n"), "{head}");
        assert_eq!(body, "request timeout");
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(closed(&mut s));
        let mut s = connect(port);
        s.write_all(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 10\r\n\r\nabc")
            .unwrap();
        assert!(answer(&mut s).0.starts_with("HTTP/1.1 408 "));
        // An idle connection is closed without an answer, after its
        // request or before any.
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        answer(&mut s);
        let start = Instant::now();
        assert!(closed(&mut s));
        let took = start.elapsed();
        assert!(
            took >= Duration::from_millis(250) && took < Duration::from_secs(2),
            "{took:?}"
        );
        let mut s = connect(port);
        assert!(closed(&mut s));
    });
}

#[test]
fn answers_the_handler_cannot_write_become_500() {
    let handler: Handler = Arc::new(|request: Request| Response {
        status: if request.target == "/status" { 99 } else { 200 },
        headers: vec![("x".into(), "a\r\nset-cookie: evil=1".into())],
        body: b"hidden".to_vec(),
    });
    serve(Limits::default(), handler, |port| {
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        let (head, body) = answer(&mut s);
        assert!(
            head.starts_with("HTTP/1.1 500 Internal Server Error\n"),
            "{head}"
        );
        assert!(!head.contains("evil"));
        assert_eq!(body, "internal server error");
        s.write_all(b"GET /status HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        assert!(answer(&mut s).0.starts_with("HTTP/1.1 500 "));
    });
}

#[test]
fn a_client_that_never_reads_is_dropped() {
    let handler: Handler = Arc::new(|_: Request| Response {
        status: 200,
        headers: Vec::new(),
        body: vec![b'x'; 64 * 1024 * 1024],
    });
    let limits = Limits {
        write_time: Duration::from_millis(300),
        ..Limits::default()
    };
    serve(limits, handler, |port| {
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        // Read nothing for a while: the server gives up writing.
        std::thread::sleep(Duration::from_millis(1000));
        let mut total = 0;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => total += n,
            }
        }
        assert!(total < 64 * 1024 * 1024, "the whole answer was written");
    });
}

#[test]
fn both_address_families() {
    let seen = Arc::new(AtomicUsize::new(0));
    serve(Limits::default(), echo(seen), |port| {
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        assert_eq!(answer(&mut s).1, "GET /a");
        // Where the machine has IPv6, the same port takes it too.
        if let Ok(mut s) = TcpStream::connect(("::1", port)) {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s.write_all(GET).unwrap();
            assert_eq!(answer(&mut s).1, "GET /a");
        }
    });
}

/// Runs a server and `client` as [`serve`] does, but gives `client` the
/// shutdown handle; gives how long `serve` took to return after the
/// shutdown began.
fn serve_until_shutdown(
    limits: Limits,
    handler: Handler,
    client: impl FnOnce(u16, &dyn Fn()) + Send + 'static,
) -> Duration {
    let (done, result) = mpsc::channel();
    let began: Arc<std::sync::Mutex<Option<Instant>>> = Arc::default();
    let ended = began.clone();
    let returned: Arc<std::sync::Mutex<Option<Instant>>> = Arc::default();
    let returned_out = returned.clone();
    run(4, move || {
        let server = bind(0).unwrap();
        let port = server.port();
        let stop = server.shutdown_handle();
        std::thread::spawn(move || {
            let shutdown = || {
                ended.lock().unwrap().get_or_insert(Instant::now());
                stop.shutdown();
            };
            let outcome = catch_unwind(AssertUnwindSafe(|| client(port, &shutdown)));
            shutdown();
            done.send(outcome).unwrap();
        });
        server.serve(limits, handler).unwrap();
        *returned_out.lock().unwrap() = Some(Instant::now());
    })
    .unwrap();
    if let Err(panic) = result.recv().unwrap() {
        std::panic::resume_unwind(panic);
    }
    let returned = returned.lock().unwrap().unwrap();
    let began = began.lock().unwrap().unwrap();
    returned.saturating_duration_since(began)
}

#[test]
fn shutdown_finishes_requests_and_closes_idle_connections() {
    // A slow request in progress finishes, with `connection: close`; an
    // idle connection is closed; no new connection is taken.
    let handler: Handler = Arc::new(|request: Request| {
        if request.target == "/slow" {
            hex_runtime::reactor::sleep(Duration::from_millis(300));
        }
        Response::text(200, "done")
    });
    serve_until_shutdown(Limits::default(), handler, |port, shutdown| {
        let mut idle = connect(port);
        idle.write_all(GET).unwrap();
        assert_eq!(answer(&mut idle).1, "done");
        let mut slow = connect(port);
        slow.write_all(b"GET /slow HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        shutdown();
        assert!(closed(&mut idle));
        let (head, body) = answer(&mut slow);
        assert_eq!(body, "done");
        assert!(head.ends_with("connection: close"), "{head}");
        assert!(closed(&mut slow));
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "still accepting"
        );
    });
}

#[test]
fn shutdown_waits_only_the_grace_time() {
    // A request that never ends holds the shutdown up for the grace time,
    // then is cancelled (T69).
    let cancelled = Arc::new(AtomicUsize::new(0));
    let count = cancelled.clone();
    let started = Arc::new(AtomicUsize::new(0));
    let begun = started.clone();
    let handler: Handler = Arc::new(move |_: Request| {
        begun.fetch_add(1, Ordering::AcqRel);
        while !hex_runtime::reactor::sleep_unless_cancelled(Duration::from_millis(20), true) {}
        count.fetch_add(1, Ordering::AcqRel);
        Response::text(200, "stopped")
    });
    let limits = Limits {
        grace_time: Duration::from_millis(300),
        ..Limits::default()
    };
    let took = serve_until_shutdown(limits, handler, move |port, shutdown| {
        let mut s = connect(port);
        s.write_all(GET).unwrap();
        // Once the request runs, not after a fixed time, which an emulated
        // machine may not reach.
        let waited = Instant::now();
        while started.load(Ordering::Acquire) == 0 {
            assert!(waited.elapsed() < Duration::from_secs(10), "never started");
            std::thread::sleep(Duration::from_millis(5));
        }
        shutdown();
        let mut rest = Vec::new();
        let _ = s.read_to_end(&mut rest);
    });
    assert!(
        took >= Duration::from_millis(250) && took < Duration::from_secs(2),
        "{took:?}"
    );
    assert_eq!(cancelled.load(Ordering::Acquire), 1);
}

/// Writes `/whole` and `/cut` in three parts as it goes (T129); `/cut`
/// stops without ending its body.
fn streaming() -> Handler {
    Arc::new(|request: Request| {
        let Some(slot) = hex_runtime::http::stream_slot() else {
            return Response::text(200, "whole");
        };
        let headers = vec![("x-part".to_string(), "yes".to_string())];
        slot.with(|stream| {
            for part in ["aa", "bbb", "c"] {
                assert!(stream.write(200, &headers, part.as_bytes()));
            }
            if request.target == "/whole" {
                assert!(stream.finish());
            }
        });
        Response::text(500, "not sent")
    })
}

#[test]
fn answers_stream_in_chunks() {
    // T129 (D104): a handler that writes as it goes sends chunks, and the
    // connection stays open after a body that ended; one cut short closes
    // it, with no last chunk. HTTP/1.0 has no chunks: the parts come as
    // they are, up to the end of the connection (D490).
    serve(Limits::default(), streaming(), |port| {
        let mut stream = connect(port);
        stream
            .write_all(
                b"GET /whole HTTP/1.1\r\nhost: x\r\n\r\nGET /cut HTTP/1.1\r\nhost: x\r\n\r\n",
            )
            .unwrap();
        let mut got = Vec::new();
        let _ = stream.read_to_end(&mut got);
        let text = String::from_utf8(got).unwrap();
        let answers: Vec<&str> = text.split("HTTP/1.1 ").skip(1).collect();
        assert_eq!(answers.len(), 2, "{text}");
        for answer in &answers {
            assert!(
                answer.starts_with("200 OK\r\nx-part: yes\r\ndate: "),
                "{answer}"
            );
            assert!(answer
                .contains("transfer-encoding: chunked\r\n\r\n2\r\naa\r\n3\r\nbbb\r\n1\r\nc\r\n"));
        }
        assert!(
            answers[0].ends_with("1\r\nc\r\n0\r\n\r\n"),
            "{}",
            answers[0]
        );
        assert!(answers[1].ends_with("1\r\nc\r\n"), "{}", answers[1]);
        let mut old = connect(port);
        old.write_all(b"GET /whole HTTP/1.0\r\n\r\n").unwrap();
        let mut got = String::new();
        old.read_to_string(&mut got).unwrap();
        let (head, body) = got.split_once("\r\n\r\n").unwrap();
        assert!(head.contains("connection: close"), "{head}");
        assert!(!head.contains("transfer-encoding"), "{head}");
        assert_eq!(body, "aabbbc");
        // Nothing in the answer says that it was cut, so the connection
        // does: it is reset.
        let mut old = connect(port);
        old.write_all(b"GET /cut HTTP/1.0\r\n\r\n").unwrap();
        let cut = old.read_to_end(&mut Vec::new()).unwrap_err();
        assert_eq!(cut.kind(), std::io::ErrorKind::ConnectionReset);
    });
}

#[test]
fn a_client_of_http_1_0_always_hears_that_an_answer_was_cut() {
    // Attack round 35 (D492): macOS at times forgets a reset that leaves
    // while bytes are still on their way. The client then got neither an end
    // nor an error, and waited for good.
    const PART: usize = 65_536;
    let handler: Handler = Arc::new(|_| {
        let slot = hex_runtime::http::stream_slot().unwrap();
        slot.with(|stream| {
            for _ in 0..3 {
                assert!(stream.write(200, &[], &[b'x'; PART]));
            }
        });
        Response::text(500, "not sent")
    });
    serve(Limits::default(), handler, |port| {
        for i in 0..400 {
            let mut client = connect(port);
            client.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
            // Attack round 36 (D494): one that asks for nothing more says so,
            // and was taken for one that is gone.
            if i % 2 == 1 {
                // It may have been cut already, which is fine too.
                let _ = client.shutdown(std::net::Shutdown::Write);
            }
            let mut got = Vec::new();
            let cut = client.read_to_end(&mut got).unwrap_err();
            assert_eq!(cut.kind(), std::io::ErrorKind::ConnectionReset, "{i}");
            // And it has all that was made before that.
            assert!(got.len() > 3 * PART, "{i}: {}", got.len());
        }
        // One that does not read holds the connection only for a while.
        let mut slow = connect(port);
        slow.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(slow.read_to_end(&mut Vec::new()).is_err());
    });
}

#[test]
fn a_server_that_stops_waits_for_no_client_that_reads_little_by_little() {
    // Attack round 37 (D497): a client of HTTP/1.0 whose answer was cut was
    // waited for as long as it took something, also after the server's grace
    // time was over. `serve` came back, but the program went on for minutes.
    let handler: Handler = Arc::new(|_| {
        let slot = hex_runtime::http::stream_slot().unwrap();
        // Until the client takes no more: the server cuts the rest.
        slot.with(|stream| while stream.write(200, &[], &[b'x'; 65_536]) {});
        Response::text(500, "not sent")
    });
    for ends_its_side in [false, true] {
        let limits = Limits {
            grace_time: Duration::from_millis(200),
            write_time: Duration::from_secs(60),
            ..Limits::default()
        };
        let handler = handler.clone();
        let (stopped, when) = mpsc::channel();
        run(4, move || {
            let server = bind(0).unwrap();
            let (port, stop) = (server.port(), server.shutdown_handle());
            std::thread::spawn(move || {
                let mut slow = connect(port);
                slow.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
                if ends_its_side {
                    slow.shutdown(Half::Write).unwrap();
                }
                std::thread::sleep(Duration::from_millis(300));
                stop.shutdown();
                let start = Instant::now();
                stopped.send(start).unwrap();
                let mut part = [0; 4_096];
                while start.elapsed() < Duration::from_secs(8) && slow.read(&mut part).is_ok() {
                    std::thread::sleep(Duration::from_millis(20));
                }
            });
            server.serve(limits, handler).unwrap();
        })
        .unwrap();
        // All tasks have ended, also those of the connections.
        let took = when.recv().unwrap().elapsed();
        assert!(took < Duration::from_secs(3), "{took:?}");
    }
}

#[test]
fn large_bodies_are_handed_on_whole() {
    // R17: a large body alone in the connection's buffer is the request's
    // as it is, and a large answer is written after its head, not copied
    // behind it; both arrive whole and in order, also when the client
    // reads slowly and the writes come in parts, and when another request
    // follows the body in the same bytes.
    let text = |n: usize| -> String { (0..n).map(|i| (b'a' + (i % 26) as u8) as char).collect() };
    let seen = Arc::new(AtomicUsize::new(0));
    serve(Limits::default(), echo(seen), move |port| {
        let mut s = connect(port);
        let big = text(900_000);
        s.write_all(
            format!(
                "POST /p HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
                big.len()
            )
            .as_bytes(),
        )
        .unwrap();
        s.write_all(big.as_bytes()).unwrap();
        // The answer waits in the socket for a while: 900 kB do not fit.
        std::thread::sleep(Duration::from_millis(300));
        let (head, body) = answer(&mut s);
        assert!(head.contains("content-length: 900008"), "{head}");
        assert!(
            body == format!("POST /p {big}"),
            "the body came back changed"
        );
        // A body with the next request right behind it, then one that
        // comes in two parts.
        let small = text(10_000);
        let mut both = format!(
            "POST /q HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{small}",
            small.len()
        )
        .into_bytes();
        both.extend_from_slice(GET);
        s.write_all(&both).unwrap();
        assert!(answer(&mut s).1 == format!("POST /q {small}"));
        assert_eq!(answer(&mut s).1, "GET /a");
        s.write_all(
            format!(
                "POST /r HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
                small.len()
            )
            .as_bytes(),
        )
        .unwrap();
        s.write_all(&small.as_bytes()[..4_000]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        s.write_all(&small.as_bytes()[4_000..]).unwrap();
        assert!(answer(&mut s).1 == format!("POST /r {small}"));
        s.write_all(GET).unwrap();
        assert_eq!(answer(&mut s).1, "GET /a");
    });
}

/// Every answer goes to the connection that asked, with the body it sent,
/// when many requests arrive at the same moment and their tasks move
/// between threads (R27). In a build without optimization nothing is
/// inlined and this passed before the fix too: run it with `--release`.
#[test]
fn requests_at_once_keep_their_own_bodies() {
    const CLIENTS: usize = 32;
    const TICK: u64 = 2_000;
    let start = Instant::now();
    // Answers all requests of a tick together, so the next ones come
    // together as well.
    let handler: Handler = Arc::new(move |request: Request| {
        let now = start.elapsed().as_micros() as u64;
        hex_runtime::reactor::sleep(Duration::from_micros(TICK - now % TICK));
        Response {
            status: 200,
            headers: vec![],
            body: request.body.to_vec(),
        }
    });
    serve(Limits::default(), handler, |port| {
        let clients: Vec<_> = (0..CLIENTS)
            .map(|client| {
                std::thread::spawn(move || {
                    let mut s = connect(port);
                    let end = Instant::now() + Duration::from_secs(3);
                    let mut n = 0;
                    while Instant::now() < end {
                        let length = 20 + (n * 997 + client * 131) % 6_000;
                        let mut body = format!("<{client}:{n}>");
                        body.extend(std::iter::repeat_n(
                            char::from(b'a' + (client % 26) as u8),
                            length,
                        ));
                        let head = format!(
                            "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
                            body.len()
                        );
                        s.write_all((head + &body).as_bytes()).unwrap();
                        let (head, got) = answer(&mut s);
                        assert!(head.starts_with("HTTP/1.1 200"), "{client}:{n}: {head}");
                        assert!(
                            got == body,
                            "{client}:{n} got {:?}",
                            got.chars().take(20).collect::<String>()
                        );
                        n += 1;
                    }
                    n
                })
            })
            .collect();
        let asked: usize = clients.into_iter().map(|c| c.join().unwrap()).sum();
        assert!(asked > CLIENTS * 10, "only {asked} requests");
    });
}
