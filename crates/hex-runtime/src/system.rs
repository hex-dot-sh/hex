//! The calls to the operating system that Rust's standard library has no
//! safe form of, for the server and `Net` (D422).

use std::io;

use mio::net::{TcpListener, TcpStream};

/// Writing to a socket the peer closed must give `EPIPE`, not end the
/// program, as in Node. Windows has no such signal.
pub(crate) fn ignore_sigpipe() {
    #[cfg(unix)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: setting a signal's disposition to ignore.
        ONCE.call_once(|| unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        });
    }
}

/// Writes `bytes` to the descriptor `fd`, as far as it takes them; a signal
/// handler may call it.
#[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
pub(crate) fn write_all(fd: libc::c_int, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: `bytes` is readable for its length.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        match usize::try_from(n) {
            Ok(n) if n > 0 => bytes = &bytes[n.min(bytes.len())..],
            _ if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => {}
            _ => return,
        }
    }
}

/// Turns TCP keep-alive probes of `stream` on or off, the first after
/// `seconds` idle.
#[cfg(windows)]
pub(crate) fn keep_alive(stream: &TcpStream, on: bool, seconds: Option<i32>) {
    use std::os::windows::io::AsRawSocket;
    crate::windows::socket::keep_alive(stream.as_raw_socket(), on, seconds);
}

/// Turns TCP keep-alive probes of `stream` on or off, the first after
/// `seconds` idle.
#[cfg(unix)]
pub(crate) fn keep_alive(stream: &TcpStream, on: bool, seconds: Option<i32>) {
    use std::os::fd::AsRawFd;
    let fd = stream.as_raw_fd();
    let set = |level: libc::c_int, name: libc::c_int, value: libc::c_int| {
        // SAFETY: an int option on the socket of a live stream.
        unsafe {
            libc::setsockopt(
                fd,
                level,
                name,
                (&raw const value).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
    };
    set(libc::SOL_SOCKET, libc::SO_KEEPALIVE, on as libc::c_int);
    if let Some(seconds) = seconds {
        #[cfg(target_os = "macos")]
        set(libc::IPPROTO_TCP, libc::TCP_KEEPALIVE, seconds);
        #[cfg(not(target_os = "macos"))]
        set(libc::IPPROTO_TCP, libc::TCP_KEEPIDLE, seconds);
    }
}

/// The soft limit of open descriptors.
#[cfg(unix)]
pub(crate) fn descriptor_limit() -> libc::rlim_t {
    let mut rlimit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: a plain call that fills `rlimit`.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlimit) } == 0 {
        rlimit.rlim_cur
    } else {
        1024
    }
}

/// A listener on `[::]` that takes IPv4 too.
#[cfg(windows)]
pub(crate) fn listen_v6(port: u16) -> io::Result<TcpListener> {
    let listener = crate::windows::socket::listen_v6(port)?;
    listener.set_nonblocking(true)?;
    Ok(TcpListener::from_std(listener))
}

/// A listener on `[::]` that takes IPv4 too.
#[cfg(unix)]
pub(crate) fn listen_v6(port: u16) -> io::Result<TcpListener> {
    use std::net::Ipv6Addr;
    use std::os::fd::FromRawFd;
    // SAFETY: plain socket calls on a socket this function owns until it
    // hands it to `TcpListener`.
    unsafe {
        let fd = libc::socket(libc::AF_INET6, libc::SOCK_STREAM, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let listener = std::net::TcpListener::from_raw_fd(fd);
        let set = |option, value: libc::c_int| {
            let ok = libc::setsockopt(
                fd,
                if option == libc::IPV6_V6ONLY {
                    libc::IPPROTO_IPV6
                } else {
                    libc::SOL_SOCKET
                },
                option,
                (&raw const value).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
            if ok < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        set(libc::IPV6_V6ONLY, 0)?;
        set(libc::SO_REUSEADDR, 1)?;
        let mut address: libc::sockaddr_in6 = std::mem::zeroed();
        address.sin6_family = libc::AF_INET6 as libc::sa_family_t;
        address.sin6_port = port.to_be();
        address.sin6_addr.s6_addr = Ipv6Addr::UNSPECIFIED.octets();
        let size = std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t;
        if libc::bind(fd, (&raw const address).cast(), size) < 0 || libc::listen(fd, 1024) < 0 {
            return Err(io::Error::last_os_error());
        }
        listener.set_nonblocking(true)?;
        Ok(TcpListener::from_std(listener))
    }
}
