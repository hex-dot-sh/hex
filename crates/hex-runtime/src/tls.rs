//! `Tls` (stdlib §5, T122, T123, D83, D95): TLS 1.2 and 1.3 through
//! `rustls` on `aws-lc-rs`, over the sockets of `Net` (`net.rs`), shaped like
//! Node's `tls`.
//!
//! A TLS connection is a `rustls` state machine over a non-blocking socket:
//! [`read`], [`write`] and [`handshake`] move bytes between the two until
//! they would block, and say which way the caller waits before trying
//! again. `Tls.Socket` and HTTPS in `Http.serve` both drive it that way.
//!
//! Calls record how they went as `Net` does ([`crate::net::hex_net_status`]),
//! with five more statuses for TLS; the problem is Node's message, such as
//! `certificate has expired`.

use std::io::{self, ErrorKind, Read, Write};
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, Connection, DigitallySignedStruct, RootCertStore};
use rustls::{ServerConfig, SignatureScheme};

use crate::blocking::with_room;
use crate::net::{
    classify, connect_to, record_wait, set_last, wait_for, Busy, Server, Socket, END, OTHER, RESET,
};
use crate::reactor::{may_go_on, Wait};
use crate::system::Patient;
use crate::value::{abi, blob, holding, text, texts, Array};
use crate::value::{Blob, Call, Func, Holding, Items, Own, Text};

/// The certificate's validity ended.
pub(crate) const EXPIRED: i64 = 11;
/// The certificate is not for the name connected to.
pub(crate) const HOSTNAME: i64 = 12;
/// No trusted authority issued the certificate.
pub(crate) const UNKNOWN_AUTHORITY: i64 = 13;
/// Any other failure of the TLS protocol.
pub(crate) const HANDSHAKE: i64 = 14;
/// A PEM text, certificate or key that cannot be used.
pub(crate) const INVALID: i64 = 15;

/// What a step of a TLS connection came to.
pub(crate) enum Step {
    /// Done, with this many bytes (read, or 0).
    Ready(usize),
    /// Wait for the socket to be readable (`true`) or writable, then try
    /// again.
    Wait(bool),
    /// Try again at once: the step moved on, and is not done. The caller lets
    /// other tasks run in between ([`may_go_on`]), which a step cannot do, as
    /// it runs with a lock or with the thread's read buffer.
    Again,
    /// The other side closed the connection.
    End,
    Failed(Problem),
}

#[derive(Debug)]
pub(crate) enum Problem {
    Io(io::Error),
    Tls(rustls::Error),
    /// The connection closed during the handshake.
    Closed,
}

/// Writes what `conn` has to send.
fn flush(conn: &mut Connection, mut stream: impl Write) -> Option<Step> {
    while conn.wants_write() {
        match conn.write_tls(&mut stream) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Some(Step::Wait(false)),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Some(Step::Failed(Problem::Io(e))),
        }
    }
    None
}

/// Reads what the socket has into `conn`; gives whether it ended.
fn receive(conn: &mut Connection, mut stream: impl Read + Write) -> Result<bool, Step> {
    match conn.read_tls(&mut stream) {
        Ok(0) => Ok(true),
        Ok(_) => match conn.process_new_packets() {
            Ok(_) => Ok(false),
            Err(e) => {
                // The alert that says why, if the socket takes it.
                let _ = conn.write_tls(&mut stream);
                Err(Step::Failed(Problem::Tls(e)))
            }
        },
        Err(e) if e.kind() == ErrorKind::WouldBlock => Err(Step::Wait(true)),
        Err(e) if e.kind() == ErrorKind::Interrupted => Ok(false),
        Err(e) => Err(Step::Failed(Problem::Io(e))),
    }
}

/// Moves the handshake on; `Ready(0)` once it is done.
pub(crate) fn handshake(conn: &mut Connection, stream: impl Read + Write + Copy) -> Step {
    if let Some(step) = flush(conn, stream) {
        return step;
    }
    if !conn.is_handshaking() {
        return Step::Ready(0);
    }
    match receive(conn, stream) {
        Ok(true) => Step::Failed(Problem::Closed),
        Ok(false) => Step::Again,
        Err(step) => step,
    }
}

/// Reads plain bytes into `out`. `Again` after what the socket had, whose
/// records need not hold any, and never a wait until the socket is writable:
/// one task may read while another writes, and only the writer waits to
/// write. Were the reader to wait for it too, both sides could wait for the
/// other to read, and only one of the two tasks would be woken.
pub(crate) fn read(
    conn: &mut Connection,
    stream: impl Read + Write + Copy,
    out: &mut [u8],
) -> Step {
    match conn.reader().read(out) {
        Ok(0) => return Step::End,
        Ok(n) => return Step::Ready(n),
        Err(e) if e.kind() == ErrorKind::WouldBlock => {}
        // Closed without TLS's own end (`close_notify`): an end too, as
        // most servers close that way.
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Step::End,
        Err(e) => return Step::Failed(Problem::Io(e)),
    }
    // What the socket takes now of what TLS itself has to say, such as an
    // answer to new keys. Whether that fails is the writer's to say: what
    // the other side sent before it went away can still be read.
    let _ = flush(conn, stream);
    match receive(conn, stream) {
        Ok(_) => Step::Again,
        Err(step) => step,
    }
}

/// Writes `rest` as plain bytes, taking what it sent off the front.
pub(crate) fn write(
    conn: &mut Connection,
    stream: impl Read + Write + Copy,
    rest: &mut &[u8],
) -> Step {
    if !rest.is_empty() {
        match conn.writer().write(rest) {
            Ok(n) => *rest = &rest[n..],
            Err(e) => return Step::Failed(Problem::Io(e)),
        }
    }
    if let Some(step) = flush(conn, stream) {
        return step;
    }
    match rest.is_empty() {
        true => Step::Ready(0),
        false => Step::Again,
    }
}

/// Counts a step against the running task's budget. One that is not done
/// read or wrote as much as `rustls` takes at a time.
pub(crate) fn charge_step(step: &Step) {
    crate::task::charge_io(match step {
        Step::Ready(n) => *n,
        Step::Again => 4096,
        _ => 0,
    });
}

/// Starts closing: TLS's `close_notify`, written by the next flush.
pub(crate) fn close(conn: &mut Connection, stream: impl Read + Write + Copy) -> Option<Step> {
    conn.send_close_notify();
    flush(conn, stream)
}

/// Node's code-free message and the status for a failure.
pub(crate) fn failure(call: &str, problem: &Problem, peer: &str) -> (i64, String) {
    match problem {
        Problem::Io(e) => {
            let (status, code) = classify(e);
            if peer.is_empty() {
                (status, format!("{call} {code}"))
            } else {
                (status, format!("{call} {code} {peer}"))
            }
        }
        Problem::Closed => (
            RESET,
            "Client network socket disconnected before secure TLS connection was established"
                .to_string(),
        ),
        Problem::Tls(rustls::Error::InvalidCertificate(e)) => certificate_failure(e),
        Problem::Tls(e) => (HANDSHAKE, e.to_string()),
    }
}

fn certificate_failure(e: &CertificateError) -> (i64, String) {
    match e {
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            (EXPIRED, "certificate has expired".to_string())
        }
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            (EXPIRED, "certificate is not yet valid".to_string())
        }
        CertificateError::NotValidForNameContext {
            expected,
            presented,
        } => {
            let host = match expected {
                ServerName::DnsName(name) => name.as_ref().to_string(),
                ServerName::IpAddress(ip) => IpAddr::from(*ip).to_string(),
                _ => String::new(),
            };
            let names: Vec<String> = presented.iter().map(|n| alt_name(n)).collect();
            (
                HOSTNAME,
                format!(
                    "Hostname/IP does not match certificate's altnames: Host: {host}. is not in \
                     the cert's altnames: {}",
                    names.join(", ")
                ),
            )
        }
        CertificateError::NotValidForName => (
            HOSTNAME,
            "Hostname/IP does not match certificate's altnames".to_string(),
        ),
        CertificateError::UnknownIssuer => (
            UNKNOWN_AUTHORITY,
            "unable to verify the first certificate".to_string(),
        ),
        other => (
            HANDSHAKE,
            rustls::Error::InvalidCertificate(other.clone()).to_string(),
        ),
    }
}

/// A name of a certificate as Node shows it: `DNS:localhost`, `IP
/// Address:127.0.0.1`.
fn alt_name(name: &str) -> String {
    // rustls gives them as `DnsName("localhost")` and
    // `IpAddress(127.0.0.1)`.
    let name = name
        .strip_prefix("DnsName(\"")
        .and_then(|n| n.strip_suffix("\")"))
        .or_else(|| {
            name.strip_prefix("IpAddress(")
                .and_then(|n| n.strip_suffix(')'))
        })
        .unwrap_or(name);
    match name.parse::<IpAddr>() {
        Ok(ip) => format!("IP Address:{}", ip_text(ip)),
        Err(_) => format!("DNS:{name}"),
    }
}

/// An address as OpenSSL writes it in a certificate: IPv6 in full, with
/// each group in hex without leading zeros.
fn ip_text(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => v6
            .segments()
            .iter()
            .map(|g| format!("{g:X}"))
            .collect::<Vec<_>>()
            .join(":"),
    }
}

/// Records a failure of `call`.
fn record_failure(call: &str, problem: &Problem, peer: &str) {
    let (status, message) = failure(call, problem, peer);
    set_last(status, message);
}

/// The cryptography of every connection. Its key exchange prefers
/// X25519MLKEM768, which a quantum computer does not break, and offers the
/// classical curves to a peer without it (D465).
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    static PROVIDER: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();
    PROVIDER
        .get_or_init(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .clone()
}

/// The time of day, for the certificates. That of `rustls` panics when it is
/// before 1970, as on a machine whose clock was never set, and ended the
/// program; here no certificate is valid yet by then (D488).
#[derive(Debug)]
struct Clock;

impl Clock {
    fn at(now: SystemTime) -> UnixTime {
        UnixTime::since_unix_epoch(now.duration_since(UNIX_EPOCH).unwrap_or_default())
    }
}

impl rustls::time_provider::TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        Some(Clock::at(SystemTime::now()))
    }
}

static ROOTS: OnceLock<Arc<RootCertStore>> = OnceLock::new();

/// The system's root certificates, read once, as a blocking call; also for
/// a task that is cancelled, which then stops at its next wait. Read again
/// the next time when they could not be read, as by a program that has too
/// many files open at that moment.
fn system_roots() -> Arc<RootCertStore> {
    if let Some(roots) = ROOTS.get() {
        return roots.clone();
    }
    let (roots, failed) = crate::blocking::blocking_always(|| {
        let mut store = RootCertStore::empty();
        let short = crate::system::short_of_descriptors();
        let found = rustls_native_certs::load_native_certs();
        let failed = !found.errors.is_empty()
            && (short || found.certs.is_empty() || crate::system::short_of_descriptors());
        store.add_parsable_certificates(found.certs);
        (Arc::new(store), failed)
    });
    if failed {
        return roots;
    }
    ROOTS.get_or_init(|| roots).clone()
}

/// Whether the system's root certificates have been read.
pub(crate) fn knows_roots() -> bool {
    ROOTS.get().is_some()
}

/// The certificates in a PEM text, or a message.
fn certificates(pem: &str, what: &str) -> Result<Vec<CertificateDer<'static>>, String> {
    let found: Result<Vec<_>, _> = CertificateDer::pem_slice_iter(pem.as_bytes()).collect();
    match found {
        Ok(certs) if !certs.is_empty() => Ok(certs),
        Ok(_) => Err(format!(
            "{what} has no PEM certificate (-----BEGIN CERTIFICATE-----)"
        )),
        Err(e) => Err(format!("{what} is not valid PEM: {e}")),
    }
}

/// Checks the server's certificate against nothing, for
/// `~rejectUnauthorized=false`; the handshake's signatures are still
/// checked.
#[derive(Debug)]
struct Unchecked(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for Unchecked {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// Says once, on standard error, that a connection does not check
/// certificates.
fn warn_unchecked() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        crate::io::write_stderr(
            b"warning: ~rejectUnauthorized=false turns off certificate checks: anyone on the \
              network can read and change these TLS connections\n",
        );
    });
}

/// The client settings for `ca` (the system's roots when empty), `alpn`
/// and `reject`.
pub(crate) fn client_config(
    ca: &str,
    alpn: Vec<Vec<u8>>,
    reject: bool,
) -> Result<ClientConfig, String> {
    let builder = ClientConfig::builder_with_details(provider(), Arc::new(Clock))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?;
    let mut config = if !reject {
        warn_unchecked();
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Unchecked(provider())))
            .with_no_client_auth()
    } else if ca.is_empty() {
        builder
            .with_root_certificates(system_roots())
            .with_no_client_auth()
    } else {
        let roots = roots_of(ca)?;
        builder.with_root_certificates(roots).with_no_client_auth()
    };
    config.alpn_protocols = alpn;
    Ok(config)
}

/// The certificates of `ca` as the only ones trusted.
pub(crate) fn roots_of(ca: &str) -> Result<RootCertStore, String> {
    let mut roots = RootCertStore::empty();
    for cert in certificates(ca, "~ca")? {
        roots
            .add(cert)
            .map_err(|e| format!("~ca has a certificate that cannot be used: {e}"))?;
    }
    Ok(roots)
}

/// A TLS connection over a `Net` socket, or the empty one a failed call
/// gives.
pub struct TlsSocket {
    net: Arc<Socket>,
    conn: Option<Mutex<Connection>>,
}

fn empty_tls() -> Own<Holding<TlsSocket>> {
    holding(Arc::new(TlsSocket {
        net: Arc::new(Socket::empty()),
        conn: None,
    }))
}

impl TlsSocket {
    fn lock(&self) -> Option<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .as_ref()
            .map(|c| c.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Runs `step` on `tls` until it is not waiting, waiting for the socket
/// in between until `deadline`; records a failure of `call`.
fn drive(
    tls: &TlsSocket,
    call: &str,
    deadline: Option<Instant>,
    step: impl FnMut(&mut Connection, Patient<'_>) -> Step,
) -> Step {
    drive_with(tls, call, deadline, step, |step| step())
}

/// [`drive`] for the handshake, which checks the other side's certificates
/// with more stack than a task may have left (D429). The connection is
/// locked in there, not around it: a lock is not held across a wait.
fn shake_hands(tls: &TlsSocket, call: &str, deadline: Option<Instant>) -> Step {
    let step = |conn: &mut Connection, stream: Patient<'_>| handshake(conn, stream);
    drive_with(tls, call, deadline, step, |step| with_room(step))
}

fn drive_with(
    tls: &TlsSocket,
    call: &str,
    deadline: Option<Instant>,
    mut step: impl FnMut(&mut Connection, Patient<'_>) -> Step,
    run: impl Fn(&mut dyn FnMut() -> Step) -> Step,
) -> Step {
    let (Some(stream), Some(registration)) = (&tls.net.stream, &tls.net.registration) else {
        set_last(OTHER, format!("{call} EBADF"));
        return Step::Failed(Problem::Closed);
    };
    loop {
        if tls.conn.is_none() {
            set_last(OTHER, format!("{call} EBADF"));
            return Step::Failed(Problem::Closed);
        }
        let done = run(&mut || match tls.lock() {
            Some(mut conn) => step(&mut conn, Patient(stream, registration)),
            None => Step::End,
        });
        charge_step(&done);
        match done {
            Step::Again => match may_go_on(deadline) {
                Wait::Ready => {}
                wait => {
                    record_wait(call, wait, &tls.net.peer_text());
                    return Step::Wait(true);
                }
            },
            Step::Wait(readable) => match wait_for(registration, readable, deadline) {
                Wait::Ready => {}
                wait => {
                    record_wait(call, wait, &tls.net.peer_text());
                    return Step::Wait(readable);
                }
            },
            Step::Failed(problem) => {
                record_failure(call, &problem, &tls.net.peer_text());
                return Step::Failed(problem);
            }
            done => return done,
        }
    }
}

/// Both sides of `net` for a handshake of `call`, or the failure recorded.
/// The handshake reads and writes, and a socket wakes one task for each: a
/// task of the program that does one of them now would wait for good.
fn both_sides<'n>(net: &'n Socket, call: &str) -> Option<(Busy<'n>, Busy<'n>)> {
    let taken = Busy::try_take(&net.reading).zip(Busy::try_take(&net.writing));
    if taken.is_none() {
        let message = "EBUSY: another task is reading from or writing to the socket";
        set_last(OTHER, format!("{call} {message}"));
    }
    taken
}

/// A TLS client over `net`, after its handshake; empty with the failure
/// recorded otherwise.
fn secure(net: &Arc<Socket>, name: &str, config: ClientConfig) -> Own<Holding<TlsSocket>> {
    let Some(_both) = both_sides(net, "connect") else {
        return empty_tls();
    };
    let server_name = match ServerName::try_from(name.to_string()) {
        Ok(n) => n,
        Err(_) => {
            set_last(INVALID, format!("\"{name}\" is not a host name or address"));
            return empty_tls();
        }
    };
    let conn = with_room(|| rustls::ClientConnection::new(Arc::new(config), server_name));
    let conn = match conn {
        Ok(c) => Connection::Client(c),
        Err(e) => {
            set_last(HANDSHAKE, e.to_string());
            return empty_tls();
        }
    };
    let tls = TlsSocket {
        net: net.clone(),
        conn: Some(Mutex::new(conn)),
    };
    let deadline = tls.net.deadline();
    match shake_hands(&tls, "connect", deadline) {
        Step::Ready(_) => {
            crate::net::ok();
            holding(Arc::new(tls))
        }
        _ => empty_tls(),
    }
}

/// The settings of a client call, or `None` with the problem recorded.
fn settings(ca: &str, alpn: Items<'_, Text>, reject: bool) -> Option<ClientConfig> {
    let alpn = alpn.iter().map(|name| name.as_bytes().to_vec()).collect();
    match client_config(ca, alpn, reject) {
        Ok(config) => Some(config),
        Err(message) => {
            set_last(INVALID, message);
            None
        }
    }
}

/// `Tls.connect`: a connection to `host` and `port`, checked against
/// `servername` (`host` when empty), the authorities in `ca` (the system's
/// when empty), offering `alpn`; `reject` false checks no certificate.
#[abi]
pub fn hex_tls_connect(
    host: &str,
    port: i64,
    servername: &str,
    ca: &str,
    alpn: Items<'_, Text>,
    reject: bool,
) -> Own<Holding<TlsSocket>> {
    let Some(config) = settings(ca, alpn, reject) else {
        return empty_tls();
    };
    let Some(net) = connect_to(host, port, 0) else {
        return empty_tls();
    };
    let name = if servername.is_empty() {
        host
    } else {
        servername
    };
    secure(&Arc::new(net), name, config)
}

/// `Tls.connect(~socket)`: TLS over the open `Net` socket `socket`, as
/// `hex_tls_connect` otherwise.
#[abi]
pub fn hex_tls_upgrade(
    socket: &Arc<Socket>,
    host: &str,
    servername: &str,
    ca: &str,
    alpn: Items<'_, Text>,
    reject: bool,
) -> Own<Holding<TlsSocket>> {
    let Some(config) = settings(ca, alpn, reject) else {
        return empty_tls();
    };
    let name = if servername.is_empty() {
        host
    } else {
        servername
    };
    secure(socket, name, config)
}

/// Up to 64 KiB of plain bytes from `socket`, waiting for some; empty with
/// the status `END` once the other side ended.
#[abi]
pub fn hex_tls_read(socket: &Arc<TlsSocket>) -> Own<Blob> {
    let tls = socket;
    let none = || blob(&[]);
    let Some(_busy) = Busy::take(&tls.net.reading, "read") else {
        return none();
    };
    let mut chunk = vec![0u8; 64 * 1024];
    match drive(tls, "read", tls.net.deadline(), |conn, stream| {
        read(conn, stream, &mut chunk)
    }) {
        Step::Ready(n) => {
            crate::net::ok();
            blob(&chunk[..n])
        }
        Step::End => {
            set_last(END, String::new());
            none()
        }
        _ => none(),
    }
}

/// Sends all of `data` over `socket`.
#[abi]
pub fn hex_tls_write(socket: &Arc<TlsSocket>, data: &[u8]) {
    let tls = socket;
    let Some(_busy) = Busy::take(&tls.net.writing, "write") else {
        return;
    };
    let mut rest = data;
    if let Step::Ready(_) = drive(tls, "write", tls.net.deadline(), |conn, stream| {
        write(conn, stream, &mut rest)
    }) {
        crate::net::ok();
    }
}

/// Ends `socket`: TLS's `close_notify`, then the end of the stream.
#[abi]
pub fn hex_tls_end(socket: &Arc<TlsSocket>) {
    let tls = socket;
    if tls.conn.is_some() {
        // While another task writes, that one alone waits to write: this one
        // sends what the socket takes, and the end below ends that write, as
        // the end of a `Net` socket does.
        let alone = Busy::try_take(&tls.net.writing);
        let deadline = Some(Instant::now() + std::time::Duration::from_secs(1));
        let mut started = false;
        drive(tls, "end", deadline, |conn, stream| {
            let step = if started {
                flush(conn, stream)
            } else {
                close(conn, stream)
            };
            started = true;
            step.filter(|_| alone.is_some()).unwrap_or(Step::Ready(0))
        });
    }
    if let Some(stream) = &tls.net.stream {
        let _ = stream.shutdown(std::net::Shutdown::Write);
    }
}

/// The `Net` socket under `socket`, for its addresses and timeout.
#[abi]
pub fn hex_tls_net_socket(socket: &Arc<TlsSocket>) -> Own<Holding<Socket>> {
    let tls = socket;
    holding(tls.net.clone())
}

/// The protocol ALPN chose, or "".
#[abi]
pub fn hex_tls_alpn(socket: &Arc<TlsSocket>) -> Own<Text> {
    let tls = socket;
    let chosen = tls
        .lock()
        .and_then(|c| c.alpn_protocol().map(|p| p.to_vec()))
        .unwrap_or_default();
    text(&String::from_utf8_lossy(&chosen))
}

/// The other side's certificate, DER, or empty bytes.
#[abi]
pub fn hex_tls_peer_certificate(socket: &Arc<TlsSocket>) -> Own<Blob> {
    let tls = socket;
    let der = tls
        .lock()
        .and_then(|c| {
            c.peer_certificates()
                .and_then(|certs| certs.first().map(|c| c.to_vec()))
        })
        .unwrap_or_default();
    blob(&der)
}

/// A field of the DER certificate `der`, as Node's `getPeerCertificate`
/// gives it: 2 the `subjectaltname`; 3 `valid_from`; 4 `valid_to`; 5 the
/// `serialNumber`; 6 `fingerprint256`. Empty when the certificate cannot be
/// read.
#[abi]
pub fn hex_tls_certificate_field(der: &[u8], field: i64) -> Own<Text> {
    let value = if field == 6 {
        fingerprint(der)
    } else {
        x509::Certificate::read(der)
            .map(|c| match field {
                2 => c.alt_names,
                3 => c.valid_from,
                4 => c.valid_to,
                _ => c.serial,
            })
            .unwrap_or_default()
    };
    text(&value)
}

/// The subject (0) or the issuer (1) of the DER certificate `der`: each key
/// with its value after it. Not as one text, as a value may have any
/// character in it: one with a line of its own was taken for another name.
#[abi]
pub fn hex_tls_certificate_name(der: &[u8], of: i64) -> Own<Array<Text>> {
    let name = x509::Certificate::read(der).map(|c| if of == 0 { c.subject } else { c.issuer });
    let pairs = name.iter().flatten();
    texts(pairs.flat_map(|(key, value)| [key.as_str(), value]))
}

/// SHA-256 of `der`, as Node writes `fingerprint256`.
fn fingerprint(der: &[u8]) -> String {
    aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, der)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// What a server answers with: its certificate chain and key.
pub struct Context(pub(crate) Arc<ServerConfig>);

pub(crate) fn server_config(key: &str, cert: &str, ca: &str) -> Result<ServerConfig, String> {
    let mut chain = certificates(cert, "~cert")?;
    if !ca.is_empty() {
        // The authorities that complete the chain, as OpenSSL builds it
        // from `ca` for Node; a self-signed root is left out.
        for extra in certificates(ca, "~ca")? {
            let read = x509::Certificate::read(&extra);
            if read.is_some_and(|c| c.subject == c.issuer) {
                continue;
            }
            chain.push(extra);
        }
    }
    let key = PrivateKeyDer::from_pem_slice(key.as_bytes())
        .map_err(|e| format!("~key is not a PEM private key: {e}"))?;
    ServerConfig::builder_with_details(provider(), Arc::new(Clock))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| format!("~key and ~cert cannot be used together: {e}"))
}

/// `Tls.createSecureContext`: the server settings for the PEM texts `key`,
/// `cert` and `ca` (none when empty); empty with the status `INVALID`
/// when they cannot be used.
#[abi]
pub fn hex_tls_context(key: &str, cert: &str, ca: &str) -> Own<Holding<Context>> {
    let config = match server_config(key, cert, ca) {
        Ok(config) => {
            crate::net::ok();
            config
        }
        Err(message) => {
            set_last(INVALID, message);
            // A context that refuses every handshake: it is never used,
            // since the stdlib gives an `Error`.
            return holding(Arc::new(Context(Arc::new(fallback()))));
        }
    };
    holding(Arc::new(Context(Arc::new(config))))
}

/// Server settings with no certificate, for a context that failed.
fn fallback() -> ServerConfig {
    #[derive(Debug)]
    struct NoCertificate;
    impl rustls::server::ResolvesServerCert for NoCertificate {
        fn resolve(
            &self,
            _hello: rustls::server::ClientHello<'_>,
        ) -> Option<Arc<rustls::sign::CertifiedKey>> {
            None
        }
    }
    ServerConfig::builder_with_details(provider(), Arc::new(Clock))
        .with_safe_default_protocol_versions()
        .expect("the default protocol versions")
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(NoCertificate))
}

/// `Tls.serve`: `Net.serve` where each connection first does the TLS
/// handshake, on its own task, with `context`; a connection whose
/// handshake fails is dropped. Takes over `server`, `context` and
/// `closure`.
#[abi]
pub fn hex_tls_serve(
    server: Own<Holding<Server>>,
    context: Own<Holding<Context>>,
    closure: Own<Func>,
    call: Call,
) -> i64 {
    let config = context.held().0.clone();
    drop(context);
    crate::net::serve_with(server, closure, call, move |socket: Socket| {
        let conn = rustls::ServerConnection::new(config.clone()).ok()?;
        let tls = TlsSocket {
            net: Arc::new(socket),
            conn: Some(Mutex::new(Connection::Server(conn))),
        };
        // A client that never finishes its handshake is dropped.
        let deadline = Some(Instant::now() + std::time::Duration::from_secs(10));
        match shake_hands(&tls, "accept", deadline) {
            Step::Ready(_) => Some(holding(Arc::new(tls))),
            _ => None,
        }
    })
}

/// `Tls.accept`: the server's side of TLS over the open `Net` socket
/// `socket`, after its handshake, within the socket's timeout; empty with
/// the failure recorded otherwise.
#[abi]
pub fn hex_tls_accept(socket: &Arc<Socket>, context: &Arc<Context>) -> Own<Holding<TlsSocket>> {
    let Some(_both) = both_sides(socket, "accept") else {
        return empty_tls();
    };
    let conn = match with_room(|| rustls::ServerConnection::new(context.0.clone())) {
        Ok(conn) => Connection::Server(conn),
        Err(e) => {
            set_last(HANDSHAKE, e.to_string());
            return empty_tls();
        }
    };
    let tls = TlsSocket {
        net: socket.clone(),
        conn: Some(Mutex::new(conn)),
    };
    match shake_hands(&tls, "accept", tls.net.deadline()) {
        Step::Ready(_) => {
            crate::net::ok();
            holding(Arc::new(tls))
        }
        _ => empty_tls(),
    }
}

/// What the handshake of `socket` chose, as Node names it: 0 the protocol
/// (`TLSv1.3`), 1 the cipher as OpenSSL names it and 2 as the standard
/// does. Empty without a connection.
#[abi]
pub fn hex_tls_chosen(socket: &Arc<TlsSocket>, field: i64) -> Own<Text> {
    let (version, suite) = socket.lock().map_or((None, None), |c| {
        (c.protocol_version(), c.negotiated_cipher_suite())
    });
    text(match field {
        0 => match version {
            Some(rustls::ProtocolVersion::TLSv1_2) => "TLSv1.2",
            Some(rustls::ProtocolVersion::TLSv1_3) => "TLSv1.3",
            _ => "",
        },
        _ => {
            let [openssl, standard] = suite.map_or([""; 2], |s| cipher_names(s.suite()));
            if field == 1 {
                openssl
            } else {
                standard
            }
        }
    })
}

/// The names of `suite`: OpenSSL's and the standard's.
fn cipher_names(suite: rustls::CipherSuite) -> [&'static str; 2] {
    use rustls::CipherSuite as C;
    match suite {
        C::TLS13_AES_128_GCM_SHA256 => ["TLS_AES_128_GCM_SHA256"; 2],
        C::TLS13_AES_256_GCM_SHA384 => ["TLS_AES_256_GCM_SHA384"; 2],
        C::TLS13_CHACHA20_POLY1305_SHA256 => ["TLS_CHACHA20_POLY1305_SHA256"; 2],
        C::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256 => [
            "ECDHE-ECDSA-AES128-GCM-SHA256",
            "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
        ],
        C::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384 => [
            "ECDHE-ECDSA-AES256-GCM-SHA384",
            "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
        ],
        C::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256 => [
            "ECDHE-ECDSA-CHACHA20-POLY1305",
            "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256",
        ],
        C::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256 => [
            "ECDHE-RSA-AES128-GCM-SHA256",
            "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
        ],
        C::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384 => [
            "ECDHE-RSA-AES256-GCM-SHA384",
            "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
        ],
        C::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256 => [
            "ECDHE-RSA-CHACHA20-POLY1305",
            "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256",
        ],
        _ => [""; 2],
    }
}

/// Just enough of X.509 (RFC 5280) for `getPeerCertificate`.
mod x509 {
    /// One DER element: its tag and its contents.
    struct Element<'a> {
        tag: u8,
        body: &'a [u8],
    }

    /// The elements of `input`, one after another.
    struct Elements<'a>(&'a [u8]);

    impl<'a> Iterator for Elements<'a> {
        type Item = Element<'a>;

        fn next(&mut self) -> Option<Element<'a>> {
            let (&tag, rest) = self.0.split_first()?;
            let (&first, rest) = rest.split_first()?;
            let (len, rest) = if first < 0x80 {
                (first as usize, rest)
            } else {
                let count = (first & 0x7f) as usize;
                if count == 0 || count > 4 || rest.len() < count {
                    return None;
                }
                let len = rest[..count]
                    .iter()
                    .fold(0usize, |n, b| n << 8 | *b as usize);
                (len, &rest[count..])
            };
            if rest.len() < len {
                self.0 = &[];
                return None;
            }
            let (body, after) = rest.split_at(len);
            self.0 = after;
            Some(Element { tag, body })
        }
    }

    pub(super) struct Certificate {
        pub subject: Vec<(String, String)>,
        pub issuer: Vec<(String, String)>,
        pub alt_names: String,
        pub valid_from: String,
        pub valid_to: String,
        pub serial: String,
    }

    impl Certificate {
        pub fn read(der: &[u8]) -> Option<Certificate> {
            let certificate = Elements(der).next().filter(|e| e.tag == 0x30)?;
            let tbs = Elements(certificate.body)
                .next()
                .filter(|e| e.tag == 0x30)?;
            let mut fields = Elements(tbs.body).peekable();
            if fields.peek()?.tag == 0xa0 {
                fields.next();
            }
            let serial = fields.next().filter(|e| e.tag == 0x02)?;
            let _algorithm = fields.next()?;
            let issuer = fields.next().filter(|e| e.tag == 0x30)?;
            let validity = fields.next().filter(|e| e.tag == 0x30)?;
            let subject = fields.next().filter(|e| e.tag == 0x30)?;
            let _key = fields.next()?;
            let mut alt_names = String::new();
            for field in fields {
                if field.tag == 0xa3 {
                    alt_names = extensions(field.body).unwrap_or_default();
                }
            }
            let mut times = Elements(validity.body);
            Some(Certificate {
                subject: name(subject.body),
                issuer: name(issuer.body),
                alt_names,
                valid_from: time(times.next()?)?,
                valid_to: time(times.next()?)?,
                serial: serial_text(serial.body),
            })
        }
    }

    /// What OpenSSL, and so Node, calls the parts of a name.
    const NAMES: [(&str, &str); 31] = [
        ("2.5.4.3", "CN"),
        ("2.5.4.4", "SN"),
        ("2.5.4.5", "serialNumber"),
        ("2.5.4.6", "C"),
        ("2.5.4.7", "L"),
        ("2.5.4.8", "ST"),
        ("2.5.4.9", "street"),
        ("2.5.4.10", "O"),
        ("2.5.4.11", "OU"),
        ("2.5.4.12", "title"),
        ("2.5.4.13", "description"),
        ("2.5.4.15", "businessCategory"),
        ("2.5.4.16", "postalAddress"),
        ("2.5.4.17", "postalCode"),
        ("2.5.4.18", "postOfficeBox"),
        ("2.5.4.20", "telephoneNumber"),
        ("2.5.4.41", "name"),
        ("2.5.4.42", "GN"),
        ("2.5.4.43", "initials"),
        ("2.5.4.44", "generationQualifier"),
        ("2.5.4.46", "dnQualifier"),
        ("2.5.4.65", "pseudonym"),
        ("2.5.4.97", "organizationIdentifier"),
        ("0.9.2342.19200300.100.1.1", "UID"),
        ("0.9.2342.19200300.100.1.25", "DC"),
        ("1.2.840.113549.1.9.1", "emailAddress"),
        ("1.2.840.113549.1.9.2", "unstructuredName"),
        ("1.2.840.113549.1.9.8", "unstructuredAddress"),
        ("1.3.6.1.4.1.311.60.2.1.1", "jurisdictionL"),
        ("1.3.6.1.4.1.311.60.2.1.2", "jurisdictionST"),
        ("1.3.6.1.4.1.311.60.2.1.3", "jurisdictionC"),
    ];

    /// The keys and values of a name, in order.
    pub(super) fn name(body: &[u8]) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        for set in Elements(body) {
            for pair in Elements(set.body) {
                let mut parts = Elements(pair.body);
                let (Some(oid), Some(value)) = (parts.next(), parts.next()) else {
                    continue;
                };
                let oid = oid_text(oid.body);
                let known = NAMES.iter().find(|(known, _)| *known == oid);
                let key = known.map_or(oid, |(_, name)| name.to_string());
                let value = match value.tag {
                    // T61String, which OpenSSL reads as Latin-1.
                    0x14 => value.body.iter().map(|b| char::from(*b)).collect(),
                    // UniversalString: UTF-32BE.
                    0x1c => (value.body.chunks(4))
                        .map(|c| c.iter().fold(0, |n, b| n << 8 | u32::from(*b)))
                        .map(|c| char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER))
                        .collect(),
                    // BMPString: UTF-16BE.
                    0x1e => {
                        let units = value.body.chunks(2);
                        let units =
                            units.map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]));
                        String::from_utf16_lossy(&units.collect::<Vec<u16>>())
                    }
                    _ => String::from_utf8_lossy(value.body).into_owned(),
                };
                pairs.push((key, value));
            }
        }
        pairs
    }

    /// One of the other names as OpenSSL prints it, and as Node does where
    /// it has a character that may make another name of it, or of the list
    /// (CVE-2021-44532): then it is a string of JSON.
    fn alt_name(kind: &str, name: &[u8]) -> String {
        let odd = |b: &u8| !matches!(b, b' '..=b'~') || b"\"\\,'".contains(b);
        let mut shown = format!("{kind}:");
        if !name.iter().any(odd) {
            shown.push_str(&String::from_utf8_lossy(name));
            return shown;
        }
        shown.push('"');
        for byte in name {
            match byte {
                b'"' | b'\\' => shown.extend(['\\', char::from(*byte)]),
                b' '..=b'~' if *byte != b',' => shown.push(char::from(*byte)),
                // Each is one of the first characters of Unicode.
                _ => shown.push_str(&format!("\\u{byte:04x}")),
            }
        }
        shown.push('"');
        shown
    }

    /// An OID in dotted form.
    fn oid_text(body: &[u8]) -> String {
        let mut parts = Vec::new();
        let mut value = 0u64;
        for (i, b) in body.iter().enumerate() {
            value = value << 7 | (b & 0x7f) as u64;
            if b & 0x80 == 0 {
                if parts.is_empty() && i < body.len() {
                    let first = (value / 40).min(2);
                    parts.push(first);
                    parts.push(value - first * 40);
                } else {
                    parts.push(value);
                }
                value = 0;
            }
        }
        parts
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }

    /// The subject's other names, from the extensions.
    fn extensions(body: &[u8]) -> Option<String> {
        let list = Elements(body).next()?;
        for extension in Elements(list.body) {
            let mut parts = Elements(extension.body);
            let oid = parts.next()?;
            if oid.body != [0x55, 0x1d, 0x11] {
                continue;
            }
            let value = parts.find(|p| p.tag == 0x04)?;
            let names = Elements(value.body).next()?;
            let shown: Vec<String> = Elements(names.body)
                .filter_map(|n| match n.tag {
                    0x82 => Some(alt_name("DNS", n.body)),
                    0x81 => Some(alt_name("email", n.body)),
                    0x86 => Some(alt_name("URI", n.body)),
                    0x87 => {
                        let ip = match n.body.len() {
                            4 => <[u8; 4]>::try_from(n.body).ok().map(std::net::IpAddr::from),
                            16 => <[u8; 16]>::try_from(n.body)
                                .ok()
                                .map(std::net::IpAddr::from),
                            _ => None,
                        }?;
                        Some(format!("IP Address:{}", super::ip_text(ip)))
                    }
                    _ => None,
                })
                .collect();
            return Some(shown.join(", "));
        }
        None
    }

    /// A time as OpenSSL writes it: `Jan  1 00:00:00 2020 GMT`.
    fn time(element: Element<'_>) -> Option<String> {
        let text = std::str::from_utf8(element.body).ok()?;
        let digits = text.strip_suffix('Z')?;
        let (year, rest) = match element.tag {
            0x17 => {
                let yy: u32 = digits.get(..2)?.parse().ok()?;
                (
                    if yy >= 50 { 1900 + yy } else { 2000 + yy },
                    digits.get(2..)?,
                )
            }
            0x18 => (digits.get(..4)?.parse().ok()?, digits.get(4..)?),
            _ => return None,
        };
        let field = |at: usize| rest.get(at..at + 2)?.parse::<u32>().ok();
        let month = field(0)?;
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        Some(format!(
            "{} {:>2} {:02}:{:02}:{:02} {year} GMT",
            MONTHS.get(month.checked_sub(1)? as usize)?,
            field(2)?,
            field(4)?,
            field(6)?,
            field(8)?,
        ))
    }

    /// A serial number as Node writes it: uppercase hex, without the sign
    /// byte.
    pub(super) fn serial_text(body: &[u8]) -> String {
        let text = |bytes: &[u8]| -> String {
            let zeros = bytes.iter().take_while(|b| **b == 0).count();
            let from = zeros.min(bytes.len().saturating_sub(1));
            bytes[from..].iter().map(|b| format!("{b:02X}")).collect()
        };
        if body.first().is_none_or(|first| *first < 0x80) {
            return text(body);
        }
        // Below zero, which the standard does not allow.
        let mut bytes: Vec<u8> = body.iter().map(|b| !b).collect();
        for byte in bytes.iter_mut().rev() {
            let (sum, over) = byte.overflowing_add(1);
            *byte = sum;
            if !over {
                break;
            }
        }
        format!("-{}", text(&bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certificates_read_as_node_shows_them() {
        let pem = include_str!("../../hex-cli/tests/tls/server.pem");
        let der = CertificateDer::from_pem_slice(pem.as_bytes()).unwrap();
        let cert = x509::Certificate::read(&der).unwrap();
        let name = |cn: &str| [("O", "Hex"), ("CN", cn)].map(|(k, v)| (k.into(), v.into()));
        assert_eq!(cert.subject, name("localhost"));
        assert_eq!(cert.issuer, name("Hex Test CA"));
        assert_eq!(
            cert.alt_names,
            "DNS:localhost, IP Address:127.0.0.1, IP Address:0:0:0:0:0:0:0:1"
        );
        assert_eq!(cert.valid_from, "Jan  1 00:00:00 2020 GMT");
        assert_eq!(cert.valid_to, "Jan  1 00:00:00 2126 GMT");
        assert_eq!(cert.serial, "1001");
        assert_eq!(
            fingerprint(&der),
            "65:0F:A1:5E:6F:A5:E5:4A:EB:B9:79:9D:E8:6F:3A:9A:B1:4C:84:C6:13:34:1F:C6:41:89:5D:67:25:70:ED:DB"
        );
    }

    /// An element of DER with `parts` in it.
    fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
        let body = parts.concat();
        let size = u16::try_from(body.len()).unwrap().to_be_bytes();
        [&[tag, 0x82][..], &size, &body].concat()
    }

    #[test]
    fn a_name_in_a_certificate_makes_no_other_name() {
        // Attack round 47: the parts of a name came as lines and the other
        // names as one text, both as they were. An authority that signs any
        // text gave a server a name that it does not have.
        let part = |oid: u8, value: &str| {
            let oid = der(6, &[&[0x55, 4, oid]]);
            der(0x31, &[&der(0x30, &[&oid, &der(12, &[value.as_bytes()])])])
        };
        let o = "Evil\nCN=bank.example";
        let name = der(0x30, &[&part(3, "localhost"), &part(10, o)]);
        let alt = [
            der(0x82, &[b"a.example"]),
            der(0x82, &[b"evil.example, DNS:bank.example"]),
            der(0x81, &[b"\"a\\\xe9\n"]),
            der(0x86, &[b"https://a.example/?b=c"]),
        ];
        let alt = der(0x30, &[&alt.concat()]);
        let extension = der(0x30, &[&der(6, &[&[0x55, 0x1d, 0x11]]), &der(4, &[&alt])]);
        let times = [
            der(0x17, &[b"200101000000Z"]),
            der(0x17, &[b"300101000000Z"]),
        ];
        let tbs = [
            der(2, &[&[1]]),
            der(0x30, &[]),
            name.clone(),
            der(0x30, &[&times.concat()]),
            name,
            der(0x30, &[]),
            der(0xa3, &[&der(0x30, &[&extension])]),
        ];
        let whole = der(0x30, &[&der(0x30, &[&tbs.concat()])]);
        let cert = x509::Certificate::read(&whole).unwrap();
        let pairs = [("CN", "localhost"), ("O", o)].map(|(k, v)| (k.into(), v.into()));
        assert_eq!(cert.subject, pairs);
        assert_eq!(cert.issuer, pairs);
        assert_eq!(
            cert.alt_names,
            r#"DNS:a.example, DNS:"evil.example\u002c DNS:bank.example", email:"\"a\\\u00e9\u000a", URI:https://a.example/?b=c"#
        );
    }

    #[test]
    fn parts_of_a_name_are_called_as_in_node() {
        let part = |oid: &[u8], tag: u8, value: &[u8]| {
            let pair = der(0x30, &[&der(6, &[oid]), &der(tag, &[value])]);
            der(0x31, &[&pair])
        };
        let dc = [0x09, 0x92, 0x26, 0x89, 0x93, 0xf2, 0x2c, 0x64, 1, 25];
        let country = [0x2b, 6, 1, 4, 1, 0x82, 0x37, 60, 2, 1, 3];
        let name = [
            part(&dc, 0x16, b"example"),
            part(&[0x55, 4, 15], 12, b"Private Organization"),
            part(&country, 0x13, b"ID"),
            part(&[0x55, 4, 10], 0x14, b"Caf\xe9"),
            part(&[0x55, 4, 11], 0x1c, b"\0\x01\xf6\0\0\0\0a"),
            part(&[0x55, 4, 3], 0x1e, b"\0\xe9"),
            part(&[0x55, 4, 99], 12, b"x"),
        ];
        let seen = [
            ("DC", "example"),
            ("businessCategory", "Private Organization"),
            ("jurisdictionC", "ID"),
            ("O", "Café"),
            ("OU", "\u{1f600}a"),
            ("CN", "é"),
            ("2.5.4.99", "x"),
        ];
        assert_eq!(
            x509::name(&name.concat()),
            seen.map(|(k, v)| (k.into(), v.into()))
        );
        let serials: [(&[u8], &str); 6] = [
            (&[0], "00"),
            (&[0, 0x80], "80"),
            (&[0x01, 0x02], "0102"),
            (&[0xfb], "-05"),
            (&[0xff, 0x00], "-0100"),
            (&[0x80], "-80"),
        ];
        for (body, text) in serials {
            assert_eq!(x509::serial_text(body), text);
        }
    }

    #[test]
    fn contexts_check_their_pem() {
        let key = include_str!("../../hex-cli/tests/tls/server-key.pem");
        let cert = include_str!("../../hex-cli/tests/tls/server.pem");
        assert!(server_config(key, cert, "").is_ok());
        assert!(server_config(key, "nothing", "")
            .unwrap_err()
            .contains("~cert has no PEM certificate"));
        assert!(server_config("nothing", cert, "")
            .unwrap_err()
            .starts_with("~key is not a PEM private key"));
        let other = include_str!("../../hex-cli/tests/tls/other-ca.pem");
        assert!(server_config(key, other, "")
            .unwrap_err()
            .starts_with("~key and ~cert cannot be used together"));
    }

    #[test]
    fn a_socket_another_task_uses_is_not_upgraded() {
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let net = Arc::new(connect_to("127.0.0.1", i64::from(port), 0).unwrap());
            // Nobody answers the handshake.
            crate::net::hex_net_set_timeout(&net, 5_000_000_000);
            let ca = include_str!("../../hex-cli/tests/tls/ca.pem");
            let upgrade = || {
                let config = client_config(ca, Vec::new(), true).unwrap();
                drop(secure(&net, "localhost", config));
                crate::net::last().1
            };
            for used in [&net.reading, &net.writing] {
                let _busy = Busy::try_take(used).unwrap();
                assert!(upgrade().starts_with("connect EBUSY"));
            }
            crate::net::hex_net_set_timeout(&net, 1_000_000);
            assert!(upgrade().starts_with("connect ETIMEDOUT"));
            // Also while the system has no network memory for the first of
            // it: it tried again for good (D487).
            #[cfg(target_vendor = "apple")]
            {
                let _short = crate::system::no_memory::to(port);
                let net = Arc::new(connect_to("127.0.0.1", i64::from(port), 0).unwrap());
                crate::net::hex_net_set_timeout(&net, 50_000_000);
                let config = client_config(ca, Vec::new(), true).unwrap();
                drop(secure(&net, "localhost", config));
                assert!(crate::net::last().1.starts_with("connect ETIMEDOUT"));
            }
        })
        .unwrap();
    }

    #[test]
    fn a_clock_before_1970_is_a_time_like_others() {
        use std::time::Duration;
        let day = Duration::from_secs(86_400);
        assert_eq!(Clock::at(UNIX_EPOCH + day).as_secs(), 86_400);
        assert_eq!(Clock::at(UNIX_EPOCH).as_secs(), 0);
        assert_eq!(Clock::at(UNIX_EPOCH - day).as_secs(), 0);
    }

    #[test]
    fn names_read_as_node_writes_them() {
        assert_eq!(alt_name("localhost"), "DNS:localhost");
        assert_eq!(alt_name("::1"), "IP Address:0:0:0:0:0:0:0:1");
        assert_eq!(alt_name("10.0.0.1"), "IP Address:10.0.0.1");
        assert_eq!(alt_name("DnsName(\"a.test\")"), "DNS:a.test");
        assert_eq!(alt_name("IpAddress(0::1)"), "IP Address:0:0:0:0:0:0:0:1");
    }
}

#[cfg(test)]
mod key_exchange {
    use super::*;
    use rustls::NamedGroup;

    const CA: &str = include_str!("../../hex-cli/tests/tls/ca.pem");
    const CERT: &str = include_str!("../../hex-cli/tests/tls/server.pem");
    const KEY: &str = include_str!("../../hex-cli/tests/tls/server-key.pem");

    /// The cryptography with only the classical curves, as a peer from before
    /// ML-KEM.
    fn classical() -> Arc<rustls::crypto::CryptoProvider> {
        let mut provider = (*provider()).clone();
        provider
            .kx_groups
            .retain(|g| g.name() != NamedGroup::X25519MLKEM768);
        Arc::new(provider)
    }

    /// The group the two agree on, after a handshake in memory.
    fn agreed(client: ClientConfig, server: ServerConfig) -> NamedGroup {
        let name = ServerName::try_from("localhost").unwrap();
        let mut client = rustls::ClientConnection::new(Arc::new(client), name).unwrap();
        let mut server = rustls::ServerConnection::new(Arc::new(server)).unwrap();
        for _ in 0..10 {
            let mut wire = Vec::new();
            while client.wants_write() {
                client.write_tls(&mut wire).unwrap();
            }
            let mut wire = wire.as_slice();
            while !wire.is_empty() {
                server.read_tls(&mut wire).unwrap();
                server.process_new_packets().unwrap();
            }
            let mut wire = Vec::new();
            while server.wants_write() {
                server.write_tls(&mut wire).unwrap();
            }
            let mut wire = wire.as_slice();
            while !wire.is_empty() {
                client.read_tls(&mut wire).unwrap();
                client.process_new_packets().unwrap();
            }
        }
        assert!(!client.is_handshaking() && !server.is_handshaking());
        let group = client.negotiated_key_exchange_group().unwrap().name();
        assert_eq!(
            server.negotiated_key_exchange_group().unwrap().name(),
            group
        );
        group
    }

    fn client() -> ClientConfig {
        client_config(CA, Vec::new(), true).unwrap()
    }

    fn server() -> ServerConfig {
        server_config(KEY, CERT, "").unwrap()
    }

    #[test]
    fn is_post_quantum_between_hex_programs() {
        assert_eq!(agreed(client(), server()), NamedGroup::X25519MLKEM768);
    }

    #[test]
    fn falls_back_for_a_classical_client() {
        let roots = roots_of(CA).unwrap();
        let old = ClientConfig::builder_with_provider(classical())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        assert_ne!(agreed(old, server()), NamedGroup::X25519MLKEM768);
    }

    #[test]
    fn falls_back_for_a_classical_server() {
        let old = ServerConfig::builder_with_provider(classical())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                certificates(CERT, "~cert").unwrap(),
                PrivateKeyDer::from_pem_slice(KEY.as_bytes()).unwrap(),
            )
            .unwrap();
        assert_ne!(agreed(client(), old), NamedGroup::X25519MLKEM768);
    }
}
