//! What the runtime asks of Windows (D398): x86-64 only, with the mingw
//! ABI, for programs built with `hex build --target x86_64-windows`. The
//! modules that differ there call this one or, for whole parts, take a file
//! of this folder (`task::arch`, `unwind::arch`).

use std::ffi::c_void;
use std::io;

pub mod stack;

#[repr(C)]
struct MemoryStatus {
    length: u32,
    load: u32,
    physical: u64,
    rest: [u64; 6],
}

unsafe extern "system" {
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
    fn GetTimeZoneInformation(zone: *mut ZoneInformation) -> u32;
}

/// The bytes of physical memory, or `None`.
pub fn memory() -> Option<usize> {
    let mut status = MemoryStatus {
        length: size_of::<MemoryStatus>() as u32,
        load: 0,
        physical: 0,
        rest: [0; 6],
    };
    // SAFETY: a struct of the length it says, which the call fills.
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) } != 0;
    (ok && status.physical > 0).then_some(status.physical as usize)
}

/// Calls `stop` when the user presses Ctrl-C or closes the console. When it
/// gives `false`, the program ends as it does by default.
pub fn on_console_end(stop: fn() -> bool) {
    static STOP: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();
    /// Closing, logging off and shutting down: the program is ended as soon
    /// as the handler returns.
    const CLOSE: u32 = 2;
    extern "system" fn handler(event: u32) -> i32 {
        let stopping = STOP.get().is_some_and(|stop| stop());
        if stopping && event >= CLOSE {
            // The servers finish meanwhile and `main` ends the program;
            // Windows ends it itself after a few seconds.
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        stopping as i32
    }
    if STOP.set(stop).is_ok() {
        // SAFETY: the handler runs on a thread of its own and only calls
        // Rust code.
        unsafe { SetConsoleCtrlHandler(handler, 1) };
    }
}

/// An error with the meaning of the C code `code` (`libc::EISDIR`), and the
/// text other systems give for it: Windows has other numbers.
pub fn error(code: i32) -> io::Error {
    use io::ErrorKind::*;
    let (kind, text) = match code {
        libc::EISDIR => (IsADirectory, "Is a directory"),
        libc::ENOTDIR => (NotADirectory, "Not a directory"),
        libc::EEXIST => (AlreadyExists, "File exists"),
        libc::EINVAL => (InvalidInput, "Invalid argument"),
        libc::ENOENT => (NotFound, "No such file or directory"),
        libc::EFBIG => (FileTooLarge, "File too large"),
        libc::EBADF => (Other, "Bad file descriptor"),
        _ => (Other, "Input/output error"),
    };
    io::Error::new(kind, text)
}

/// The C code of the socket error `code` of Windows, which [`io::Error`]
/// carries.
pub fn socket_code(code: i32) -> i32 {
    match code {
        10013 => libc::EACCES,
        10024 => libc::EMFILE,
        10040 => libc::EMSGSIZE,
        10047 => libc::EAFNOSUPPORT,
        10048 => libc::EADDRINUSE,
        10049 => libc::EADDRNOTAVAIL,
        10051 => libc::ENETUNREACH,
        10053 => libc::ECONNABORTED,
        10054 => libc::ECONNRESET,
        10057 => libc::ENOTCONN,
        10058 => libc::EPIPE,
        10060 => libc::ETIMEDOUT,
        10061 => libc::ECONNREFUSED,
        10065 => libc::EHOSTUNREACH,
        // Not a socket's error: a code of its own, so that a number of
        // Windows is never read as one of C.
        _ => -1,
    }
}

/// Sockets, for what neither `std` nor `mio` sets.
pub mod socket {
    use super::*;
    use std::os::windows::io::{FromRawSocket, RawSocket};

    #[link(name = "ws2_32")]
    unsafe extern "system" {
        fn socket(family: i32, kind: i32, protocol: i32) -> RawSocket;
        fn setsockopt(s: RawSocket, level: i32, name: i32, value: *const c_void, len: i32) -> i32;
        fn getsockopt(
            s: RawSocket,
            level: i32,
            name: i32,
            value: *mut c_void,
            len: *mut i32,
        ) -> i32;
        fn bind(s: RawSocket, address: *const c_void, len: i32) -> i32;
        fn listen(s: RawSocket, backlog: i32) -> i32;
    }

    const INVALID: RawSocket = !0;
    const AF_INET6: i32 = 23;
    const SOCK_STREAM: i32 = 1;
    const IPPROTO_TCP: i32 = 6;
    const IPPROTO_IPV6: i32 = 41;
    const IPV6_V6ONLY: i32 = 27;
    const SOL_SOCKET: i32 = 0xffff;
    const SO_KEEPALIVE: i32 = 8;
    const SO_LINGER: i32 = 0x80;
    const SO_CONNECT_TIME: i32 = 0x700c;
    const TCP_KEEPIDLE: i32 = 3;

    fn set(s: RawSocket, level: i32, name: i32, value: i32) -> io::Result<()> {
        // SAFETY: an int option, read during the call.
        let failed = unsafe { setsockopt(s, level, name, (&raw const value).cast(), 4) } != 0;
        match failed {
            true => Err(io::Error::last_os_error()),
            false => Ok(()),
        }
    }

    /// A listener on `[::]` that takes IPv4 too. Without `SO_REUSEADDR`,
    /// which on Windows lets two programs listen on one port.
    pub fn listen_v6(port: u16) -> io::Result<std::net::TcpListener> {
        /// `sockaddr_in6`.
        #[repr(C)]
        struct Address {
            family: u16,
            port: u16,
            flow: u32,
            address: [u8; 16],
            scope: u32,
        }
        // `std` starts Winsock with its first socket.
        drop(std::net::UdpSocket::bind("127.0.0.1:0"));
        // SAFETY: plain socket calls on a socket this function owns until
        // it hands it to `TcpListener`.
        unsafe {
            let s = socket(AF_INET6, SOCK_STREAM, 0);
            if s == INVALID {
                return Err(io::Error::last_os_error());
            }
            let listener = std::net::TcpListener::from_raw_socket(s);
            set(s, IPPROTO_IPV6, IPV6_V6ONLY, 0)?;
            let address = Address {
                family: AF_INET6 as u16,
                port: port.to_be(),
                flow: 0,
                address: [0; 16],
                scope: 0,
            };
            let len = size_of::<Address>() as i32;
            if bind(s, (&raw const address).cast(), len) != 0 || listen(s, 1024) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(listener)
        }
    }

    /// Whether `s` is connected. Its peer's address does not tell, as it
    /// does elsewhere: Windows gives it while the socket still connects.
    pub fn connected(s: RawSocket) -> bool {
        // The seconds since it connected, or all ones.
        let mut seconds = u32::MAX;
        let mut len = 4;
        // SAFETY: an int option, written during the call.
        let failed = unsafe {
            getsockopt(
                s,
                SOL_SOCKET,
                SO_CONNECT_TIME,
                (&raw mut seconds).cast(),
                &mut len,
            )
        } != 0;
        !failed && seconds != u32::MAX
    }

    /// Closing `s` breaks its connection.
    pub fn reset_when_closed(s: RawSocket) {
        // A `linger`: two numbers of 16 bits, on, and the seconds.
        let _ = set(s, SOL_SOCKET, SO_LINGER, 1);
    }

    /// Keep-alive probes on `s`, the first after `seconds` idle if given.
    pub fn keep_alive(s: RawSocket, on: bool, seconds: Option<i32>) {
        let _ = set(s, SOL_SOCKET, SO_KEEPALIVE, on as i32);
        if let Some(seconds) = seconds {
            let _ = set(s, IPPROTO_TCP, TCP_KEEPIDLE, seconds);
        }
    }
}

/// `SYSTEMTIME`. In a zone: with `year` 0, the `day`-th (5: the last)
/// `weekday` of `month`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SystemTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}

/// `TIME_ZONE_INFORMATION`. Biases are minutes, west positive.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ZoneInformation {
    bias: i32,
    standard_name: [u16; 32],
    standard: SystemTime,
    standard_bias: i32,
    daylight_name: [u16; 32],
    daylight: SystemTime,
    daylight_bias: i32,
}

/// The system's time zone as a POSIX rule (`<S>8<D>7,M3.2.0/2:0,M11.1.0/2:0`),
/// with the clock changes of this year's rules for every year.
pub fn time_zone() -> Option<String> {
    let mut zone = ZoneInformation::default();
    // SAFETY: a struct the call fills.
    let known = unsafe { GetTimeZoneInformation(&mut zone) };
    (known != u32::MAX).then(|| posix_zone(&zone))
}

fn posix_zone(zone: &ZoneInformation) -> String {
    let offset = |minutes: i32| {
        let sign = if minutes < 0 { "-" } else { "" };
        format!("{sign}{}:{:02}", minutes.abs() / 60, minutes.abs() % 60)
    };
    let change = |at: &SystemTime| {
        format!(
            "M{}.{}.{}/{}:{:02}",
            at.month, at.day, at.weekday, at.hour, at.minute
        )
    };
    let standard = format!("<STD>{}", offset(zone.bias + zone.standard_bias));
    // A date with a year is of that year alone, and no rule.
    if zone.daylight.month == 0 || zone.standard.month == 0 || zone.daylight.year != 0 {
        return standard;
    }
    format!(
        "{standard}<DST>{},{},{}",
        offset(zone.bias + zone.daylight_bias),
        change(&zone.daylight),
        change(&zone.standard)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_is_a_posix_rule() {
        let at = |month, day| SystemTime {
            month,
            day,
            hour: 2,
            ..SystemTime::default()
        };
        let mut zone = ZoneInformation {
            bias: 480,
            standard: at(11, 1),
            daylight: at(3, 2),
            daylight_bias: -60,
            ..ZoneInformation::default()
        };
        let rule = posix_zone(&zone);
        assert_eq!(rule, "<STD>8:00<DST>7:00,M3.2.0/2:00,M11.1.0/2:00");
        assert!(tz::TimeZone::from_posix_tz(&rule).is_ok());
        zone = ZoneInformation {
            bias: -420,
            ..ZoneInformation::default()
        };
        assert_eq!(posix_zone(&zone), "<STD>-7:00");
        assert!(memory().unwrap() > 1 << 30);
    }
}
