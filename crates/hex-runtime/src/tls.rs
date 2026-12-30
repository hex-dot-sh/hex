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
use std::time::Instant;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, Connection, DigitallySignedStruct, RootCertStore};
use rustls::{ServerConfig, SignatureScheme};

use crate::net::{
    classify, connect_to, handle, inner_of, record_wait, release, set_last, str_of, text, wait_for,
    Busy, Socket, END, OTHER, RESET,
};
use crate::object::Header;
use crate::reactor::Wait;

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
    /// The other side closed the connection.
    End,
    Failed(Problem),
}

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
    loop {
        if let Some(step) = flush(conn, stream) {
            return step;
        }
        if !conn.is_handshaking() {
            return Step::Ready(0);
        }
        match receive(conn, stream) {
            Ok(true) => return Step::Failed(Problem::Closed),
            Ok(false) => {}
            Err(step) => return step,
        }
    }
}

/// Reads plain bytes into `out`.
pub(crate) fn read(
    conn: &mut Connection,
    stream: impl Read + Write + Copy,
    out: &mut [u8],
) -> Step {
    loop {
        match conn.reader().read(out) {
            Ok(0) => return Step::End,
            Ok(n) => return Step::Ready(n),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            // Closed without TLS's own end (`close_notify`): an end too, as
            // most servers close that way.
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Step::End,
            Err(e) => return Step::Failed(Problem::Io(e)),
        }
        if let Some(step) = flush(conn, stream) {
            return step;
        }
        if let Err(step) = receive(conn, stream) {
            return step;
        }
    }
}

/// Writes `rest` as plain bytes, taking what it sent off the front.
pub(crate) fn write(
    conn: &mut Connection,
    stream: impl Read + Write + Copy,
    rest: &mut &[u8],
) -> Step {
    loop {
        if !rest.is_empty() {
            match conn.writer().write(rest) {
                Ok(n) => *rest = &rest[n..],
                Err(e) => return Step::Failed(Problem::Io(e)),
            }
        }
        if let Some(step) = flush(conn, stream) {
            return step;
        }
        if rest.is_empty() {
            return Step::Ready(0);
        }
    }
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

/// The system's root certificates, read once, as a blocking call.
fn system_roots() -> Arc<RootCertStore> {
    static ROOTS: OnceLock<Arc<RootCertStore>> = OnceLock::new();
    if let Some(roots) = ROOTS.get() {
        return roots.clone();
    }
    let roots = crate::blocking::blocking(|| {
        let mut store = RootCertStore::empty();
        let found = rustls_native_certs::load_native_certs();
        store.add_parsable_certificates(found.certs);
        Arc::new(store)
    });
    ROOTS.get_or_init(|| roots).clone()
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
    let builder = ClientConfig::builder_with_provider(provider())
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
        let mut roots = RootCertStore::empty();
        for cert in certificates(ca, "~ca")? {
            roots
                .add(cert)
                .map_err(|e| format!("~ca has a certificate that cannot be used: {e}"))?;
        }
        builder.with_root_certificates(roots).with_no_client_auth()
    };
    config.alpn_protocols = alpn;
    Ok(config)
}

/// The texts of an array of strings, as bytes.
unsafe fn byte_strings(array: *const Header) -> Vec<Vec<u8>> {
    use crate::array::{len, object_at};
    (0..len(array))
        .map(|i| crate::string::bytes(&object_at(array, i)).to_vec())
        .collect()
}

/// A TLS connection over a `Net` socket, or the empty one a failed call
/// gives.
pub(crate) struct TlsSocket {
    net: Arc<Socket>,
    conn: Option<Mutex<Connection>>,
}

unsafe extern "C" fn drop_tls(object: *mut Header, mode: u64) {
    release::<TlsSocket>(object, mode);
}

fn empty_tls() -> *mut Header {
    handle(
        Arc::new(TlsSocket {
            net: Arc::new(Socket::empty()),
            conn: None,
        }),
        drop_tls,
    )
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
    mut step: impl FnMut(&mut Connection, &mio::net::TcpStream) -> Step,
) -> Step {
    let (Some(stream), Some(registration)) = (&tls.net.stream, &tls.net.registration) else {
        set_last(OTHER, format!("{call} EBADF"));
        return Step::Failed(Problem::Closed);
    };
    loop {
        let done = {
            let Some(mut conn) = tls.lock() else {
                set_last(OTHER, format!("{call} EBADF"));
                return Step::Failed(Problem::Closed);
            };
            step(&mut conn, stream)
        };
        match done {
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

/// A TLS client over `net`, after its handshake; empty with the failure
/// recorded otherwise.
fn secure(net: Arc<Socket>, name: &str, config: ClientConfig) -> *mut Header {
    let server_name = match ServerName::try_from(name.to_string()) {
        Ok(n) => n,
        Err(_) => {
            set_last(INVALID, format!("\"{name}\" is not a host name or address"));
            return empty_tls();
        }
    };
    let conn = match rustls::ClientConnection::new(Arc::new(config), server_name) {
        Ok(c) => Connection::Client(c),
        Err(e) => {
            set_last(HANDSHAKE, e.to_string());
            return empty_tls();
        }
    };
    let tls = TlsSocket {
        net,
        conn: Some(Mutex::new(conn)),
    };
    let deadline = tls.net.deadline();
    match drive(&tls, "connect", deadline, |conn, stream| {
        handshake(conn, stream)
    }) {
        Step::Ready(_) => {
            crate::net::ok();
            handle(Arc::new(tls), drop_tls)
        }
        _ => empty_tls(),
    }
}

/// The settings of a client call, or `None` with the problem recorded.
unsafe fn settings(ca: *const Header, alpn: *const Header, reject: bool) -> Option<ClientConfig> {
    match client_config(str_of(&ca), byte_strings(alpn), reject) {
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
///
/// # Safety
///
/// `host`, `servername` and `ca` must be live strings, `alpn` a live array
/// of strings.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_connect(
    host: *const Header,
    port: i64,
    servername: *const Header,
    ca: *const Header,
    alpn: *const Header,
    reject: bool,
) -> *mut Header {
    let Some(config) = settings(ca, alpn, reject) else {
        return empty_tls();
    };
    let host = str_of(&host);
    let Some(net) = connect_to(host, port, 0) else {
        return empty_tls();
    };
    let name = if str_of(&servername).is_empty() {
        host
    } else {
        str_of(&servername)
    };
    secure(Arc::new(net), name, config)
}

/// `Tls.connect(~socket)`: TLS over the open `Net` socket `socket`, as
/// `hex_tls_connect` otherwise.
///
/// # Safety
///
/// `socket` must be a live `Net` socket, the others as for
/// [`hex_tls_connect`].
#[no_mangle]
pub unsafe extern "C" fn hex_tls_upgrade(
    socket: *const Header,
    host: *const Header,
    servername: *const Header,
    ca: *const Header,
    alpn: *const Header,
    reject: bool,
) -> *mut Header {
    let Some(config) = settings(ca, alpn, reject) else {
        return empty_tls();
    };
    let net = inner_of::<Socket>(socket);
    let name = if str_of(&servername).is_empty() {
        str_of(&host)
    } else {
        str_of(&servername)
    };
    secure(net, name, config)
}

/// Up to 64 KiB of plain bytes from `socket`, waiting for some; empty with
/// the status `END` once the other side ended.
///
/// # Safety
///
/// `socket` must be a live TLS socket.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_read(socket: *const Header) -> *mut Header {
    let tls = inner_of::<TlsSocket>(socket);
    let none = || crate::bytes::hex_bytes_new(std::ptr::null(), 0);
    let Some(_busy) = Busy::take(&tls.net.reading, "read") else {
        return none();
    };
    let mut chunk = vec![0u8; 64 * 1024];
    match drive(&tls, "read", tls.net.deadline(), |conn, stream| {
        read(conn, stream, &mut chunk)
    }) {
        Step::Ready(n) => {
            crate::net::ok();
            crate::bytes::hex_bytes_new(chunk.as_ptr(), n as u64)
        }
        Step::End => {
            set_last(END, String::new());
            none()
        }
        _ => none(),
    }
}

/// Sends all of `data` over `socket`.
///
/// # Safety
///
/// `socket` must be a live TLS socket and `data` live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_write(socket: *const Header, data: *const Header) {
    let tls = inner_of::<TlsSocket>(socket);
    let Some(_busy) = Busy::take(&tls.net.writing, "write") else {
        return;
    };
    let mut rest = crate::bytes::bytes(data);
    if let Step::Ready(_) = drive(&tls, "write", tls.net.deadline(), |conn, stream| {
        write(conn, stream, &mut rest)
    }) {
        crate::net::ok();
    }
}

/// Ends `socket`: TLS's `close_notify`, then the end of the stream.
///
/// # Safety
///
/// `socket` must be a live TLS socket.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_end(socket: *const Header) {
    let tls = inner_of::<TlsSocket>(socket);
    if tls.conn.is_some() {
        let deadline = Some(Instant::now() + std::time::Duration::from_secs(1));
        let mut started = false;
        drive(&tls, "end", deadline, |conn, stream| {
            let step = if started {
                flush(conn, stream)
            } else {
                close(conn, stream)
            };
            started = true;
            step.unwrap_or(Step::Ready(0))
        });
    }
    if let Some(stream) = &tls.net.stream {
        let _ = stream.shutdown(std::net::Shutdown::Write);
    }
}

/// The `Net` socket under `socket`, for its addresses and timeout.
///
/// # Safety
///
/// `socket` must be a live TLS socket.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_net_socket(socket: *const Header) -> *mut Header {
    let tls = inner_of::<TlsSocket>(socket);
    handle(tls.net.clone(), crate::net::drop_socket)
}

/// The protocol ALPN chose, or "".
///
/// # Safety
///
/// `socket` must be a live TLS socket.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_alpn(socket: *const Header) -> *mut Header {
    let tls = inner_of::<TlsSocket>(socket);
    let chosen = tls
        .lock()
        .and_then(|c| c.alpn_protocol().map(|p| p.to_vec()))
        .unwrap_or_default();
    crate::string::string_of(&chosen)
}

/// The other side's certificate, DER, or empty bytes.
///
/// # Safety
///
/// `socket` must be a live TLS socket.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_peer_certificate(socket: *const Header) -> *mut Header {
    let tls = inner_of::<TlsSocket>(socket);
    let der = tls
        .lock()
        .and_then(|c| {
            c.peer_certificates()
                .and_then(|certs| certs.first().map(|c| c.to_vec()))
        })
        .unwrap_or_default();
    crate::codec::filled(&der)
}

/// A field of the DER certificate `der`, as Node's `getPeerCertificate`
/// gives it: 0 the subject and 1 the issuer, as `key=value` lines; 2 the
/// `subjectaltname`; 3 `valid_from`; 4 `valid_to`; 5 the `serialNumber`;
/// 6 `fingerprint256`. Empty when the certificate cannot be read.
///
/// # Safety
///
/// `der` must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_certificate_field(der: *const Header, field: i64) -> *mut Header {
    let der = crate::bytes::bytes(der);
    let value = if field == 6 {
        fingerprint(der)
    } else {
        x509::Certificate::read(der)
            .map(|c| match field {
                0 => c.subject,
                1 => c.issuer,
                2 => c.alt_names,
                3 => c.valid_from,
                4 => c.valid_to,
                _ => c.serial,
            })
            .unwrap_or_default()
    };
    text(&value)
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

unsafe extern "C" fn drop_context(object: *mut Header, mode: u64) {
    release::<Context>(object, mode);
}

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
    ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| format!("~key and ~cert cannot be used together: {e}"))
}

/// `Tls.createSecureContext`: the server settings for the PEM texts `key`,
/// `cert` and `ca` (none when empty); empty with the status `INVALID`
/// when they cannot be used.
///
/// # Safety
///
/// All three must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_context(
    key: *const Header,
    cert: *const Header,
    ca: *const Header,
) -> *mut Header {
    let config = match server_config(str_of(&key), str_of(&cert), str_of(&ca)) {
        Ok(config) => {
            crate::net::ok();
            config
        }
        Err(message) => {
            set_last(INVALID, message);
            // A context that refuses every handshake: it is never used,
            // since the stdlib gives an `Error`.
            return handle(Arc::new(Context(Arc::new(fallback()))), drop_context);
        }
    };
    handle(Arc::new(Context(Arc::new(config))), drop_context)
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
    ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("the default protocol versions")
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(NoCertificate))
}

/// The server settings of a context object.
///
/// # Safety
///
/// `context` must be a live context.
pub(crate) unsafe fn config_of(context: *const Header) -> Arc<ServerConfig> {
    inner_of::<Context>(context).0.clone()
}

/// `Tls.serve`: `Net.serve` where each connection first does the TLS
/// handshake, on its own task, with `context`; a connection whose
/// handshake fails is dropped. Takes over `server`, `context` and
/// `closure`.
///
/// # Safety
///
/// As for [`crate::net::hex_net_serve`]; `context` must be a live context.
#[no_mangle]
pub unsafe extern "C" fn hex_tls_serve(
    server: *mut Header,
    context: *mut Header,
    closure: *mut Header,
    call: u64,
) -> i64 {
    let config = config_of(context);
    crate::object::hex_dec(context);
    crate::net::serve_with(server, closure, call, move |socket: Socket| {
        let conn = rustls::ServerConnection::new(config.clone()).ok()?;
        let tls = TlsSocket {
            net: Arc::new(socket),
            conn: Some(Mutex::new(Connection::Server(conn))),
        };
        // A client that never finishes its handshake is dropped.
        let deadline = Some(Instant::now() + std::time::Duration::from_secs(10));
        match drive(&tls, "accept", deadline, |conn, stream| {
            handshake(conn, stream)
        }) {
            Step::Ready(_) => Some(handle(Arc::new(tls), drop_tls)),
            _ => None,
        }
    })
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
        pub subject: String,
        pub issuer: String,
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

    /// A name as `key=value` lines, in order.
    fn name(body: &[u8]) -> String {
        let mut lines = Vec::new();
        for set in Elements(body) {
            for pair in Elements(set.body) {
                let mut parts = Elements(pair.body);
                let (Some(oid), Some(value)) = (parts.next(), parts.next()) else {
                    continue;
                };
                let key = match oid.body {
                    [0x55, 0x04, 0x03] => "CN".to_string(),
                    [0x55, 0x04, 0x06] => "C".to_string(),
                    [0x55, 0x04, 0x07] => "L".to_string(),
                    [0x55, 0x04, 0x08] => "ST".to_string(),
                    [0x55, 0x04, 0x0a] => "O".to_string(),
                    [0x55, 0x04, 0x0b] => "OU".to_string(),
                    [0x55, 0x04, 0x05] => "serialNumber".to_string(),
                    [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x01] => {
                        "emailAddress".to_string()
                    }
                    other => oid_text(other),
                };
                let value = if value.tag == 0x1e {
                    // BMPString: UTF-16BE.
                    let units: Vec<u16> = value
                        .body
                        .chunks(2)
                        .map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]))
                        .collect();
                    String::from_utf16_lossy(&units)
                } else {
                    String::from_utf8_lossy(value.body).into_owned()
                };
                lines.push(format!("{key}={value}"));
            }
        }
        lines.join("\n")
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
                    0x82 => Some(format!("DNS:{}", String::from_utf8_lossy(n.body))),
                    0x81 => Some(format!("email:{}", String::from_utf8_lossy(n.body))),
                    0x86 => Some(format!("URI:{}", String::from_utf8_lossy(n.body))),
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
    fn serial_text(body: &[u8]) -> String {
        let trimmed = match body {
            [0, rest @ ..] if !rest.is_empty() => rest,
            _ => body,
        };
        trimmed.iter().map(|b| format!("{b:02X}")).collect()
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
        assert_eq!(cert.subject, "O=Hex\nCN=localhost");
        assert_eq!(cert.issuer, "O=Hex\nCN=Hex Test CA");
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
        let mut roots = RootCertStore::empty();
        for cert in certificates(CA, "~ca").unwrap() {
            roots.add(cert).unwrap();
        }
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
