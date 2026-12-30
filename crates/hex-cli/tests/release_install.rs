//! The public installer, `site/web/public/install.sh`
//! (`https://hex.sh/install.sh`). A local release list stands in for
//! hex.sh. Every run sets `HOME` and `HEX_HOME`, so the real home
//! directory is left alone.

use flate2::write::GzEncoder;
use flate2::Compression;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

struct Server {
    port: u16,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    fn bind() -> (TcpListener, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        (listener, port)
    }

    fn serve(
        listener: TcpListener,
        port: u16,
        files: Vec<(String, Vec<u8>)>,
        cut: &[&str],
    ) -> Server {
        let cut: HashSet<String> = cut.iter().map(|path| (*path).to_string()).collect();
        let (stop, stopped) = mpsc::channel();
        listener.set_nonblocking(true).unwrap();
        let thread = thread::spawn(move || loop {
            if stopped.try_recv().is_ok() {
                break;
            }
            match listener.accept() {
                Ok((sock, _)) => answer(sock, &files, &cut),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        });
        Server {
            port,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn answer(mut sock: TcpStream, files: &[(String, Vec<u8>)], cut: &HashSet<String>) {
    // On macOS the socket takes nonblocking from the listener, and a request
    // that came a moment later was read as empty and answered 404.
    let _ = sock.set_nonblocking(false);
    let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
    let mut got = Vec::new();
    let mut buf = [0; 1024];
    loop {
        match sock.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                got.extend_from_slice(&buf[..n]);
                if got.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
        }
    }
    let head = String::from_utf8_lossy(&got);
    let path = head
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .unwrap_or("/");
    let path = path.split('?').next().unwrap_or(path);
    let Some((_, body)) = files.iter().find(|(name, _)| name == path) else {
        let _ = sock
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let declared = if cut.contains(path) {
        body.len() + 8000
    } else {
        body.len()
    };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n"
    );
    let _ = sock.write_all(response.as_bytes());
    let _ = sock.write_all(body);
}

fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../site/web/public/install.sh")
}

fn workdir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("hex-release-install-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const WINDOWS_RUNTIME: &str = "runtimes/x86_64-windows/libhex_runtime.a";

/// The folder of an installed version.
fn version_dir(home: &Path, version: &str) -> PathBuf {
    home.join(".hex/versions").join(version)
}

/// Writes a file that can run.
fn program(file: &Path, body: &str) {
    std::fs::write(file, body).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(file, mode).unwrap();
}

/// The `hex` under test at `file`: a second name for it, as it is large.
fn own_hex(file: &Path) {
    let _ = std::fs::remove_file(file);
    let hex = env!("CARGO_BIN_EXE_hex");
    std::fs::hard_link(hex, file)
        .or_else(|_| std::fs::copy(hex, file).map(|_| ()))
        .unwrap();
}

/// A `.tar.gz` with `bin/hex`, the runtime, a file of `hex-ffi` that names
/// the release, `VERSION` and `LICENSE-MIT`.
fn archive(dir: &Path, name: &str, hex_body: &str) -> Vec<u8> {
    let root = dir.join(name);
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    program(&bin.join("hex"), hex_body);
    std::fs::write(bin.join("libhex_runtime.a"), b"runtime-bytes").unwrap();
    std::fs::create_dir_all(bin.join("hex-ffi/src")).unwrap();
    std::fs::write(bin.join("hex-ffi/src/lib.rs"), hex_body).unwrap();
    std::fs::write(bin.join("hex-ffi").join(name), b"").unwrap();
    // The first release had no runtime for another target (D407).
    if name != "first" {
        std::fs::create_dir_all(bin.join("runtimes/x86_64-windows")).unwrap();
        std::fs::write(bin.join(WINDOWS_RUNTIME), hex_body).unwrap();
    }
    std::fs::write(bin.join("VERSION"), b"commit abc\ndate 2026-12-13\n").unwrap();
    std::fs::write(root.join("LICENSE-MIT"), b"license\n").unwrap();
    pack(
        dir,
        &root,
        &["bin", "LICENSE-MIT"],
        &format!("{name}.tar.gz"),
    )
}

/// An archive whose `bin/hex` is a symlink.
fn symlink_archive(dir: &Path) -> Vec<u8> {
    let root = dir.join("linked");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink("/tmp/not-hex", bin.join("hex")).unwrap();
    std::fs::write(bin.join("libhex_runtime.a"), b"runtime-bytes").unwrap();
    pack(dir, &root, &["bin"], "linked.tar.gz")
}

fn bare_archive(dir: &Path) -> Vec<u8> {
    let root = dir.join("bare");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("readme"), b"no bin\n").unwrap();
    pack(dir, &root, &["readme"], "bare.tar.gz")
}

fn pack(dir: &Path, root: &Path, names: &[&str], file: &str) -> Vec<u8> {
    let out = dir.join(file);
    let mut command = Command::new("tar");
    command.args(["-czf", out.to_str().unwrap(), "-C", root.to_str().unwrap()]);
    command.args(names);
    assert!(command.status().unwrap().success(), "tar {file}");
    std::fs::read(&out).unwrap()
}

/// A gzip of a ustar whose only member is `../evil`.
fn escape_archive() -> Vec<u8> {
    let mut header = vec![0u8; 512];
    let name = b"../evil";
    header[..name.len()].copy_from_slice(name);
    put_octal(&mut header[100..108], 0o644);
    put_octal(&mut header[108..116], 0);
    put_octal(&mut header[116..124], 0);
    let body = b"pwned\n";
    put_octal(&mut header[124..136], body.len() as u64);
    put_octal(&mut header[136..148], 0);
    for byte in &mut header[148..156] {
        *byte = b' ';
    }
    header[156] = b'0';
    header[257..262].copy_from_slice(b"ustar");
    header[263] = b'0';
    header[264] = b'0';
    let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
    let digits = format!("{sum:06o}");
    header[148..154].copy_from_slice(digits.as_bytes());
    header[154] = 0;
    header[155] = b' ';
    let mut raw = header;
    raw.extend_from_slice(body);
    let pad = (512 - (body.len() % 512)) % 512;
    raw.extend(std::iter::repeat_n(0, pad));
    raw.extend(std::iter::repeat_n(0, 1024));
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&raw).unwrap();
    gzip.finish().unwrap()
}

fn put_octal(dst: &mut [u8], value: u64) {
    let text = format!("{:0width$o}", value, width = dst.len() - 1);
    dst[..text.len()].copy_from_slice(text.as_bytes());
    dst[dst.len() - 1] = 0;
}

fn sha256(bytes: &[u8]) -> String {
    // The tests run side by side, and two of them can read the same time.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let file = std::env::temp_dir().join(format!(
        "hex-release-install-sum-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&file, bytes).unwrap();
    let output = Command::new("shasum")
        .args(["-a", "256", file.to_str().unwrap()])
        .output()
        .or_else(|_| Command::new("sha256sum").arg(&file).output())
        .unwrap();
    let _ = std::fs::remove_file(&file);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

/// `version` plus one line `<target> <sha256> <url>` for each target.
fn release_list(version: &str, rows: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut text = format!("version {version}\n");
    for (target, sum, url) in rows {
        text.push_str(&format!("{target} {sum} {url}\n"));
    }
    text.into_bytes()
}

struct Host {
    dir: PathBuf,
    server: Server,
}

impl Host {
    /// `files` is called with the base url, after the port is known.
    fn start(name: &str, cut: &[&str], files: impl FnOnce(&str) -> Vec<(String, Vec<u8>)>) -> Host {
        let dir = workdir(name);
        let (listener, port) = Server::bind();
        let base = format!("http://127.0.0.1:{port}");
        let files = files(&base);
        Host {
            dir,
            server: Server::serve(listener, port, files, cut),
        }
    }

    fn base(&self) -> String {
        self.server.base()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn run(home: &Path, releases: &str, args: &[&str]) -> Output {
    command(home, releases, args, None, "Darwin", "arm64")
}

fn run_os(home: &Path, releases: &str, os: &str, arch: &str) -> Output {
    command(home, releases, &[], None, os, arch)
}

fn command(
    home: &Path,
    releases: &str,
    args: &[&str],
    path: Option<&str>,
    os: &str,
    arch: &str,
) -> Output {
    // Absolute, so a test can replace PATH and still start the script.
    let mut command = Command::new("/bin/sh");
    command.arg(script()).args(args);
    command.env("HOME", home);
    command.env("HEX_HOME", home.join(".hex"));
    command.env("HEX_RELEASES_URL", releases);
    command.env("HEX_INSTALL_OS", os);
    command.env("HEX_INSTALL_ARCH", arch);
    command.env("HEX_INSTALL_LIBC", "glibc 2.36");
    if let Some(path) = path {
        command.env("PATH", path);
    }
    command.output().unwrap()
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn installed(home: &Path) -> String {
    std::fs::read_to_string(home.join(".hex/bin/hex")).unwrap_or_default()
}

fn home_of(dir: &Path, name: &str) -> PathBuf {
    let home = dir.join(name);
    std::fs::create_dir_all(&home).unwrap();
    home
}

#[test]
fn release_install_installs_checks_and_replaces() {
    let host = Host::start("ok", &[], |base| {
        let dir = workdir("ok-files");
        let first = archive(&dir, "first", "echo hex-first\n");
        let second = archive(&dir, "second", "echo hex-second\n");
        let first_sum = sha256(&first);
        let second_sum = sha256(&second);
        let latest = release_list(
            "0.1.0",
            &[("aarch64-macos", &first_sum, &format!("{base}/first.tar.gz"))],
        );
        let next = release_list(
            "0.2.0",
            &[(
                "aarch64-macos",
                &second_sum,
                &format!("{base}/second.tar.gz"),
            )],
        );
        // The archives were written under a directory this closure owns.
        // Keep the bytes; the directory is removed with the host only if
        // we nest it. Remove it once the bytes are in the file map.
        let _ = std::fs::remove_dir_all(&dir);
        vec![
            ("/latest".to_string(), latest.clone()),
            ("/0.1.0".to_string(), latest),
            ("/0.2.0".to_string(), next),
            ("/first.tar.gz".to_string(), first),
            ("/second.tar.gz".to_string(), second),
        ]
    });
    let home = home_of(&host.dir, "home");
    let output = run(&home, &host.base(), &[]);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("installed hex 0.1.0"), "{stdout}");
    assert!(
        stdout.contains("export PATH=\"$HOME/.hex/bin:$PATH\""),
        "{stdout}"
    );
    assert_eq!(installed(&home), "echo hex-first\n");
    assert_eq!(
        std::fs::read_to_string(home.join(".hex/version")).unwrap(),
        "0.1.0\n"
    );
    // The runtime is beside the `hex` of its version, not the one on PATH.
    let first = version_dir(&home, "0.1.0");
    assert_eq!(
        std::fs::read(first.join("bin/libhex_runtime.a")).unwrap(),
        b"runtime-bytes"
    );
    assert!(!home.join(".hex/bin/libhex_runtime.a").exists());
    assert!(std::fs::read_to_string(first.join("bin/VERSION"))
        .unwrap()
        .contains("commit abc"));
    assert_eq!(
        std::fs::read_to_string(first.join("LICENSE-MIT")).unwrap(),
        "license\n"
    );
    let mode = std::fs::metadata(home.join(".hex/bin/hex"))
        .unwrap()
        .permissions();
    assert!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o111 != 0,
        "hex is not executable"
    );

    let output = run(&home, &host.base(), &["--version", "0.2.0"]);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("installed hex 0.2.0"), "{stdout}");
    assert_eq!(installed(&home), "echo hex-second\n");
    // Each version has its own crate for `[native]` packages (D386) and its
    // own runtime for Windows (D407); the one before is still there.
    let second = version_dir(&home, "0.2.0");
    assert!(second.join("bin/hex-ffi/second").exists());
    assert!(!second.join("bin/hex-ffi/first").exists());
    assert!(second.join("bin").join(WINDOWS_RUNTIME).exists());
    assert!(first.join("bin/hex").exists());
    assert!(!first.join("bin").join(WINDOWS_RUNTIME).exists());

    // Installing a version again puts back what was in its folder.
    std::fs::write(first.join("bin/hex"), "broken").unwrap();
    std::fs::write(first.join("stray"), "").unwrap();
    let output = run(&home, &host.base(), &["--version", "0.1.0"]);
    assert!(output.status.success(), "{:?}", text(&output));
    assert_eq!(installed(&home), "echo hex-first\n");
    assert!(!first.join("stray").exists());
    assert_eq!(names(&home.join(".hex/versions")), ["0.1.0", "0.2.0"]);
    assert_eq!(names(&home.join(".hex")), ["bin", "version", "versions"]);

    let older = home_of(&host.dir, "older");
    let output = run(&older, &host.base(), &["--version", "0.1.0"]);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert_eq!(installed(&older), "echo hex-first\n");
}

#[test]
fn release_install_rejects_a_bad_checksum_and_keeps_the_old_one() {
    let host = Host::start("sum", &[], |base| {
        let dir = workdir("sum-files");
        let good = archive(&dir, "good", "echo hex-good\n");
        let evil = archive(&dir, "evil", "echo hex-evil\n");
        let good_sum = sha256(&good);
        let latest = release_list(
            "0.1.0",
            &[("aarch64-macos", &good_sum, &format!("{base}/good.tar.gz"))],
        );
        let broken = release_list(
            "0.1.1",
            &[(
                "aarch64-macos",
                &"ab".repeat(32),
                &format!("{base}/evil.tar.gz"),
            )],
        );
        let _ = std::fs::remove_dir_all(&dir);
        vec![
            ("/latest".to_string(), latest),
            ("/0.1.1".to_string(), broken),
            ("/good.tar.gz".to_string(), good),
            ("/evil.tar.gz".to_string(), evil),
        ]
    });
    let home = home_of(&host.dir, "home");
    let output = run(&home, &host.base(), &[]);
    assert!(output.status.success(), "{}", text(&output).1);
    let output = run(&home, &host.base(), &["--version", "0.1.1"]);
    let (stdout, stderr) = text(&output);
    assert!(!output.status.success(), "{stdout}");
    assert!(stderr.contains("checksum"), "{stderr}");
    assert_eq!(installed(&home), "echo hex-good\n");
}

#[test]
fn release_install_refuses_a_bad_archive_and_a_missing_release() {
    let host = Host::start("bad", &["/cut"], |base| {
        let dir = workdir("bad-files");
        let one = archive(&dir, "one", "echo hex\n");
        let sum = sha256(&one);
        let linked = symlink_archive(&dir);
        let linked_sum = sha256(&linked);
        let escaped = escape_archive();
        let escaped_sum = sha256(&escaped);
        let bare = bare_archive(&dir);
        let bare_sum = sha256(&bare);
        let linux_only = release_list(
            "0.1.0",
            &[("x86_64-linux", &sum, &format!("{base}/one.tar.gz"))],
        );
        let linked_list = release_list(
            "0.1.0",
            &[("aarch64-macos", &linked_sum, &format!("{base}/link.tar.gz"))],
        );
        let escape_list = release_list(
            "0.1.0",
            &[(
                "aarch64-macos",
                &escaped_sum,
                &format!("{base}/escape.tar.gz"),
            )],
        );
        let bare_list = release_list(
            "0.1.0",
            &[("aarch64-macos", &bare_sum, &format!("{base}/bare.tar.gz"))],
        );
        let mismatch = release_list(
            "9.9.9",
            &[("aarch64-macos", &sum, &format!("{base}/one.tar.gz"))],
        );
        let cut_list = release_list("0.1.0", &[("aarch64-macos", &sum, &format!("{base}/cut"))]);
        let _ = std::fs::remove_dir_all(&dir);
        vec![
            ("/linux".to_string(), linux_only),
            ("/linked".to_string(), linked_list),
            ("/escape".to_string(), escape_list),
            ("/bare".to_string(), bare_list),
            ("/0.1.0".to_string(), mismatch),
            ("/nover".to_string(), b"aarch64-macos abc\n".to_vec()),
            ("/cut-list".to_string(), cut_list),
            ("/one.tar.gz".to_string(), one),
            ("/link.tar.gz".to_string(), linked),
            ("/escape.tar.gz".to_string(), escaped),
            ("/bare.tar.gz".to_string(), bare),
            ("/cut".to_string(), b"not-a-full-archive".to_vec()),
        ]
    });
    let home = home_of(&host.dir, "mismatch");
    let output = run(&home, &host.base(), &["--version", "0.1.0"]);
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("says version 9.9.9"), "{stderr}");
    assert!(!home.join(".hex/bin/hex").exists());
}

#[test]
fn release_install_refuses_the_machine_and_a_missing_list() {
    let host = Host::start("machine", &[], |_| vec![]);
    let home = home_of(&host.dir, "arch");
    let output = run_os(&home, &host.base(), "Darwin", "sparc");
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("unsupported architecture"), "{stderr}");
    assert!(!home.join(".hex").exists());

    let home = home_of(&host.dir, "windows");
    let output = run_os(&home, &host.base(), "MINGW64_NT-10.0", "x86_64");
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("WSL"), "{stderr}");
    assert!(!home.join(".hex").exists());

    let home = home_of(&host.dir, "none");
    let output = run(&home, &host.base(), &[]);
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("not be released yet"), "{stderr}");

    let home = home_of(&host.dir, "args");
    let output = run(&home, &host.base(), &["--nope"]);
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("unknown argument"), "{stderr}");
    let output = run(&home, &host.base(), &["--version"]);
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("--version needs a version"), "{stderr}");
    let output = run(&home, &host.base(), &["--help"]);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("Usage"), "{stdout}");
}

#[test]
fn release_install_refuses_an_archive_that_is_not_a_build() {
    let cases = [
        ("link", "regular files"),
        ("escape", "unsafe path"),
        ("bare", "no bin/hex"),
        ("linux", "no build for aarch64-macos"),
        ("nover", "no version line"),
        ("cut", "could not download"),
    ];
    for (name, needle) in cases {
        let host = Host::start(name, if name == "cut" { &["/cut"] } else { &[] }, |base| {
            let dir = workdir(&format!("{name}-files"));
            let (bytes, sum, path) = if name == "link" {
                let bytes = symlink_archive(&dir);
                let sum = sha256(&bytes);
                (bytes, sum, "/link.tar.gz".to_string())
            } else if name == "escape" {
                let bytes = escape_archive();
                let sum = sha256(&bytes);
                (bytes, sum, "/escape.tar.gz".to_string())
            } else if name == "bare" {
                let bytes = bare_archive(&dir);
                let sum = sha256(&bytes);
                (bytes, sum, "/bare.tar.gz".to_string())
            } else if name == "cut" {
                (b"short".to_vec(), "ab".repeat(32), "/cut".to_string())
            } else if name == "linux" {
                let bytes = archive(&dir, "one", "echo hex\n");
                let sum = sha256(&bytes);
                let list = release_list(
                    "0.1.0",
                    &[("x86_64-linux", &sum, &format!("{base}/one.tar.gz"))],
                );
                let _ = std::fs::remove_dir_all(&dir);
                return vec![
                    ("/latest".to_string(), list),
                    ("/one.tar.gz".to_string(), bytes),
                ];
            } else {
                let _ = std::fs::remove_dir_all(&dir);
                return vec![(
                    "/latest".to_string(),
                    b"aarch64-macos abc http://127.0.0.1/x\n".to_vec(),
                )];
            };
            let list = release_list(
                "0.1.0",
                &[("aarch64-macos", &sum, &format!("{base}{path}"))],
            );
            let _ = std::fs::remove_dir_all(&dir);
            vec![("/latest".to_string(), list), (path, bytes)]
        });
        let home = home_of(&host.dir, "home");
        let output = run(&home, &host.base(), &[]);
        let (stdout, stderr) = text(&output);
        assert!(!output.status.success(), "{name}: {stdout}");
        assert!(stderr.contains(needle), "{name}: {stderr}");
        assert!(
            !home.join(".hex/bin/hex").exists(),
            "{name} installed something"
        );
    }
}

#[test]
fn release_install_uses_wget_when_curl_is_absent_and_warns_without_cc() {
    let host = Host::start("wget", &[], |base| {
        let dir = workdir("wget-files");
        let bytes = archive(&dir, "one", "echo hex-wget\n");
        let sum = sha256(&bytes);
        let list = release_list(
            "0.1.0",
            &[("aarch64-linux", &sum, &format!("{base}/one.tar.gz"))],
        );
        let _ = std::fs::remove_dir_all(&dir);
        vec![
            ("/latest".to_string(), list),
            ("/one.tar.gz".to_string(), bytes),
        ]
    });
    let bin = host.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // GNU tar runs `gzip` for `-z`; bsdtar reads gzip itself.
    for tool in [
        "tar",
        "gzip",
        "mktemp",
        "cp",
        "chmod",
        "mv",
        "mkdir",
        "awk",
        "tr",
        "basename",
        "rm",
        "shasum",
        "sha256sum",
    ] {
        if let Some(found) = which(tool) {
            let _ = std::os::unix::fs::symlink(&found, bin.join(tool));
        }
    }
    let curl = which("curl").expect("curl");
    let wget = bin.join("wget");
    std::fs::write(
        &wget,
        format!("#!/bin/sh\nout=\nurl=\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    -O) out=$2; shift 2 ;;\n    -q) shift ;;\n    *) url=$1; shift ;;\n  esac\ndone\nexec {curl} -fsSL \"$url\" -o \"$out\"\n", curl = curl.display()),
    )
    .unwrap();
    std::fs::set_permissions(&wget, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let home = home_of(&host.dir, "home");
    let output = command(
        &home,
        &host.base(),
        &[],
        Some(bin.to_str().unwrap()),
        "Linux",
        "arm64",
    );
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert_eq!(installed(&home), "echo hex-wget\n");
    assert!(stderr.contains("build-essential"), "{stderr}");
    assert!(
        stdout.contains("export PATH=\"$HOME/.hex/bin:$PATH\""),
        "{stdout}"
    );
}

#[test]
fn release_install_refuses_a_linux_that_hex_does_not_run_on() {
    let dir = workdir("libc");
    for (libc, installs) in [
        ("musl", false),
        ("glibc 2.17", false),
        ("glibc 2.30", false),
        ("glibc 2.31", true),
        ("glibc 2.41", true),
    ] {
        let home = home_of(&dir, &libc.replace(' ', "-"));
        // Past the check it looks for the list, which is not there.
        let output = Command::new("/bin/sh")
            .arg(script())
            .env("HOME", &home)
            .env("HEX_HOME", home.join(".hex"))
            .env("HEX_RELEASES_URL", "http://127.0.0.1:1")
            .env("HEX_INSTALL_OS", "Linux")
            .env("HEX_INSTALL_ARCH", "x86_64")
            .env("HEX_INSTALL_LIBC", libc)
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        assert!(!output.status.success(), "{libc}");
        assert_eq!(
            !stderr.contains("needs glibc 2.31 or newer"),
            installs,
            "{libc}: {stderr}"
        );
        assert_eq!(
            stderr.contains("Alpine"),
            libc == "musl",
            "{libc}: {stderr}"
        );
        assert!(stderr.contains("Nothing was installed"), "{libc}: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn release_install_needs_a_downloader() {
    let host = Host::start("nocurl", &[], |_| {
        vec![("/latest".to_string(), b"version 0.1.0\n".to_vec())]
    });
    let bin = host.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in ["mktemp", "rm", "shasum"] {
        if let Some(found) = which(tool) {
            let _ = std::os::unix::fs::symlink(&found, bin.join(tool));
        }
    }
    let home = home_of(&host.dir, "home");
    let output = command(
        &home,
        &host.base(),
        &[],
        Some(bin.to_str().unwrap()),
        "Darwin",
        "arm64",
    );
    let (_, stderr) = text(&output);
    assert!(!output.status.success());
    assert!(stderr.contains("need curl or wget"), "{stderr}");
    assert!(!home.join(".hex/bin/hex").exists());
}

fn which(name: &str) -> Option<PathBuf> {
    let output = Command::new("sh")
        .args(["-c", &format!("command -v {name}")])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8(output.stdout).ok()?;
    let path = path.trim();
    if path.starts_with('/') {
        Some(PathBuf::from(path))
    } else {
        None
    }
}

/// The names in `dir`, in order.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A `hex` that prints its version for `--version`, and otherwise that it
/// ran, with its arguments, and exits with 7.
fn fake_hex(version: &str) -> String {
    format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo \"hex {version} (test)\"; exit 0; fi\n\
         echo \"{version} ran: $*\"\nexit 7\n"
    )
}

const HOST: &str = match (cfg!(target_os = "macos"), cfg!(target_arch = "aarch64")) {
    (true, true) => "aarch64-macos",
    (true, false) => "x86_64-macos",
    (false, true) => "aarch64-linux",
    (false, false) => "x86_64-linux",
};

/// Releases of `versions`, the last one the newest, for this machine. `odd`
/// are more lists, each with its checksum and archive.
fn releases(name: &str, versions: &[&str], odd: &[(&str, &str, Option<&str>)]) -> Host {
    Host::start(name, &[], |base| {
        let dir = workdir(&format!("{name}-files"));
        let mut files = Vec::new();
        let builds = versions.iter().map(|v| (*v, fake_hex(v), None));
        let odd = odd
            .iter()
            .map(|(v, body, sum)| (*v, body.to_string(), *sum));
        for (version, body, sum) in builds.chain(odd) {
            let bytes = archive(&dir, version, &body);
            let sum = sum.map_or_else(|| sha256(&bytes), str::to_string);
            let url = format!("{base}/{version}.tar.gz");
            let list = release_list(version, &[(HOST, &sum, &url)]);
            if Some(&version) == versions.last() {
                files.push(("/latest".to_string(), list.clone()));
            }
            files.push((format!("/{version}"), list));
            files.push((format!("/{version}.tar.gz"), bytes));
        }
        let _ = std::fs::remove_dir_all(&dir);
        files
    })
}

/// A home with the `hex` under test on PATH, as `install.sh` leaves it, and
/// with `version` chosen and installed.
fn home_with(host: &Host, version: &str) -> PathBuf {
    let home = home_of(&host.dir, "home").canonicalize().unwrap();
    std::fs::create_dir_all(home.join(".hex/bin")).unwrap();
    std::fs::create_dir_all(home.join("work/deep")).unwrap();
    let bin = version_dir(&home, version).join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    own_hex(&home.join(".hex/bin/hex"));
    program(&bin.join("hex"), &fake_hex(version));
    std::fs::write(home.join(".hex/version"), format!("{version}\n")).unwrap();
    home
}

/// Runs the `hex` on PATH in `<home>/<dir>`: its status and what it said,
/// with the paths and ports of this run left out.
fn hex(host: &Host, home: &Path, dir: &str, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(home.join(".hex/bin/hex"))
        .args(args)
        .current_dir(home.join(dir))
        .env("HOME", home)
        .env("HEX_RELEASES_URL", host.base())
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    let said = format!("{stdout}{stderr}")
        .replace(home.to_str().unwrap(), "~")
        .replace(&host.base(), "<releases>")
        .replace(HOST, "<machine>")
        .replace(env!("CARGO_PKG_VERSION"), "<own>");
    (output.status.code(), said)
}

#[test]
fn hex_runs_the_version_that_is_chosen_or_that_the_project_names() {
    let host = releases("use", &["0.1.0", "0.2.0"], &[]);
    let home = home_with(&host, "0.1.0");
    let ran = |dir: &str, args: &[&str]| hex(&host, &home, dir, args);

    // The arguments and the exit status go through.
    let (code, said) = ran("work", &["build", "--release", "a b.hex"]);
    assert_eq!(
        (code, &*said),
        (Some(7), "0.1.0 ran: build --release a b.hex\n")
    );

    // A version that is missing is downloaded once.
    let (code, said) = ran("work", &["use", "0.2.0"]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        said,
        "downloading hex 0.2.0 for <machine>\nhex 0.2.0 is in use\n"
    );
    assert_eq!(ran("work", &["test"]).1, "0.2.0 ran: test\n");
    assert_eq!(ran("work", &["use", "0.1.0"]).1, "hex 0.1.0 is in use\n");
    assert_eq!(ran("work", &["use", "0.2.0"]).1, "hex 0.2.0 is in use\n");
    assert!(version_dir(&home, "0.2.0")
        .join("bin")
        .join(WINDOWS_RUNTIME)
        .exists());

    // A project's file wins in its folder and below, and only there.
    std::fs::write(home.join("work/.hex-version"), "0.1.0\n").unwrap();
    assert_eq!(ran("work/deep", &["test"]).1, "0.1.0 ran: test\n");
    assert_eq!(ran("", &["test"]).1, "0.2.0 ran: test\n");
    insta::assert_snapshot!(ran("work/deep", &["use"]).1, @r"
      0.2.0
    * 0.1.0  (~/work/.hex-version)
    ");
    insta::assert_snapshot!(ran("work", &["use", "0.2.0"]).1, @r"
    hex 0.2.0 is in use
    in this folder it is 0.1.0, which `~/work/.hex-version` names
    ");

    // One that is not there stops everything but `hex use` and `hex upgrade`.
    std::fs::write(home.join("work/.hex-version"), "0.3.0").unwrap();
    let (code, said) = ran("work", &["build"]);
    assert_eq!(code, Some(1));
    insta::assert_snapshot!(said, @r"
    hex: Hex 0.3.0 is not installed; `~/work/.hex-version` asks for it
    run `hex use 0.3.0` to install it
    ");
    let (code, said) = ran("work", &["use", "0.3.0"]);
    assert_eq!(code, Some(1));
    assert!(said.contains("is there a release 0.3.0?"), "{said}");
    std::fs::write(home.join("work/.hex-version"), "../../evil\n").unwrap();
    let (code, said) = ran("work", &["build"]);
    assert_eq!(code, Some(1));
    insta::assert_snapshot!(said, @"hex: `~/work/.hex-version` does not name a version of Hex; write one line, such as `<own>`");

    // Help for the two is there whatever version is chosen.
    assert!(ran("", &["help", "use"]).1.starts_with("hex use - "));
    assert!(ran("", &["upgrade", "--help"])
        .1
        .starts_with("hex upgrade - "));

    // After an install from source, which leaves no choice, that one runs.
    std::fs::remove_file(home.join(".hex/version")).unwrap();
    assert!(ran("", &["--version"]).1.starts_with("hex <own> ("));
    insta::assert_snapshot!(ran("", &["use"]).1, @r"
      0.2.0
      0.1.0
    * <own>  (built from source)
    ");
}

#[test]
fn hex_upgrade_installs_the_newest_and_keeps_the_one_before() {
    let host = releases("upgrade", &["0.1.0", "0.2.0"], &[]);
    let home = home_with(&host, "0.1.0");
    let ran = |args: &[&str]| hex(&host, &home, "work", args);

    let (code, said) = ran(&["upgrade", "--check"]);
    assert_eq!(code, Some(0));
    insta::assert_snapshot!(said, @"hex 0.2.0 is out, and 0.1.0 is in use; `hex upgrade` installs it");
    assert_eq!(names(&home.join(".hex/versions")), ["0.1.0"]);

    let (code, said) = ran(&["upgrade"]);
    assert_eq!(code, Some(0), "{said}");
    insta::assert_snapshot!(said, @r"
    downloading hex 0.2.0 for <machine>
    hex 0.2.0 is in use
    0.1.0 is still installed; `hex use 0.1.0` goes back to it
    ");
    assert_eq!(names(&home.join(".hex/versions")), ["0.1.0", "0.2.0"]);
    // The one on PATH is the new one.
    assert_eq!(installed(&home), fake_hex("0.2.0"));

    own_hex(&home.join(".hex/bin/hex"));
    let (code, said) = ran(&["upgrade"]);
    assert_eq!(
        (code, &*said),
        (Some(0), "hex 0.2.0 is the newest version\n")
    );
    let (code, said) = ran(&["upgrade", "0.1.0"]);
    assert_eq!(code, Some(2));
    assert!(said.contains("run `hex use 0.1.0`"), "{said}");
}

#[test]
fn a_failed_download_changes_nothing() {
    let other = fake_hex("9.9.9");
    let host = releases(
        "failed",
        &["0.1.0"],
        &[
            ("0.3.0", &fake_hex("0.3.0"), Some(&"ab".repeat(32))),
            (
                "0.4.0",
                "#!/bin/sh\necho 'no such library' >&2\nexit 1\n",
                None,
            ),
            ("0.5.0", &other, None),
        ],
    );
    let home = home_with(&host, "0.1.0");
    for (version, needle) in [
        ("0.3.0", "failed its checksum"),
        ("0.4.0", "does not run on this machine: no such library"),
        ("0.5.0", "does not run on this machine: hex 9.9.9 (test)"),
        ("0.6.0", "is there a release 0.6.0?"),
    ] {
        let (code, said) = hex(&host, &home, "work", &["use", version]);
        assert_eq!(code, Some(1), "{version}: {said}");
        assert!(said.contains(needle), "{version}: {said}");
        assert_eq!(names(&home.join(".hex/versions")), ["0.1.0"], "{version}");
        assert_eq!(hex(&host, &home, "work", &["x"]).1, "0.1.0 ran: x\n");
    }
    for bad in ["latest", "../0.1.0", "0.1"] {
        let (code, said) = hex(&host, &home, "work", &["use", bad]);
        assert_eq!(code, Some(2), "{said}");
        assert!(said.contains("is not a version"), "{said}");
    }
}

#[test]
fn a_hex_that_install_sh_did_not_put_there_has_no_versions() {
    let dir = workdir("brew").canonicalize().unwrap();
    for (folder, needle) in [
        ("opt/Cellar/hex/0.1.0/bin", "brew upgrade"),
        ("src/target/debug", "was not installed by install.sh"),
    ] {
        let bin = dir.join(folder);
        std::fs::create_dir_all(&bin).unwrap();
        own_hex(&bin.join("hex"));
        for args in [&["upgrade"][..], &["use"], &["use", "0.1.0"]] {
            let output = Command::new(bin.join("hex")).args(args).output().unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert!(text(&output).1.contains(needle), "{:?}", text(&output));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The version on PATH, when it is the chosen one, runs without starting
/// again, and still finds what is beside it in its folder.
#[test]
fn the_newest_version_finds_its_own_runtimes() {
    let own = env!("CARGO_PKG_VERSION");
    let host = releases("own", &["0.1.0"], &[]);
    let home = home_with(&host, own);
    own_hex(&version_dir(&home, own).join("bin/hex"));
    std::fs::write(
        home.join("work/a.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(home.join(".hex/bin/hex"), home.join("linked")).unwrap();
    for program in [".hex/bin/hex", "linked"] {
        let output = Command::new(home.join(program))
            .args(["build", "--target", "x86_64-windows", "a.hex"])
            .current_dir(home.join("work"))
            .env_remove("HEX_RUNTIME_DIR")
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        let folder = version_dir(&home, own).join("bin/runtimes/x86_64-windows");
        assert!(stderr.contains(folder.to_str().unwrap()), "{stderr}");
    }
}

/// `0.1.0-pre.4` and the like cannot run another version: they get the old
/// layout, or a folder beside the others when there is a `hex` that can.
#[test]
fn release_install_keeps_old_releases_off_the_path() {
    let host = releases("legacy", &["0.1.0-pre.4", "0.1.0-pre.6"], &[]);
    let (old, new) = ("0.1.0-pre.4", "0.1.0-pre.6");
    let (os, arch) = HOST.split_once('-').map(|(arch, os)| (os, arch)).unwrap();
    let os = if os == "macos" { "Darwin" } else { "Linux" };
    let home = home_of(&host.dir, "home");
    let install = |version: &str| {
        let args = ["--version", version];
        let output = command(&home, &host.base(), &args, None, os, arch);
        assert!(output.status.success(), "{:?}", text(&output));
    };
    install(old);
    assert_eq!(installed(&home), fake_hex(old));
    assert!(home.join(".hex/bin/libhex_runtime.a").exists());
    assert!(!home.join(".hex/versions").exists());

    // The next one brings the new layout, and takes the old files away.
    install(new);
    assert_eq!(installed(&home), fake_hex(new));
    assert_eq!(names(&home.join(".hex/bin")), ["hex"]);
    assert_eq!(names(&home.join(".hex/versions")), [new]);

    install(old);
    assert_eq!(installed(&home), fake_hex(new));
    assert_eq!(names(&home.join(".hex/versions")), [old, new]);
    assert_eq!(
        std::fs::read_to_string(home.join(".hex/version")).unwrap(),
        format!("{old}\n")
    );
}
