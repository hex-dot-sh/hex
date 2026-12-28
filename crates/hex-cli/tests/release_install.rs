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
const BROWSER_RUNTIME: &str = "runtimes/wasm32-browser/libhex_runtime.a";

/// A `.tar.gz` with `bin/hex`, the runtime, a file of `hex-ffi` that names
/// the release, `VERSION` and `LICENSE-MIT`.
fn archive(dir: &Path, name: &str, hex_body: &str) -> Vec<u8> {
    let root = dir.join(name);
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("hex"), hex_body).unwrap();
    std::fs::write(bin.join("libhex_runtime.a"), b"runtime-bytes").unwrap();
    std::fs::create_dir_all(bin.join("hex-ffi/src")).unwrap();
    std::fs::write(bin.join("hex-ffi/src/lib.rs"), hex_body).unwrap();
    std::fs::write(bin.join("hex-ffi").join(name), b"").unwrap();
    // The first release had no runtime for another target (D407).
    if name != "first" {
        for runtime in [WINDOWS_RUNTIME, BROWSER_RUNTIME] {
            let runtime = bin.join(runtime);
            std::fs::create_dir_all(runtime.parent().unwrap()).unwrap();
            std::fs::write(runtime, hex_body).unwrap();
        }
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
        std::fs::read(home.join(".hex/bin/libhex_runtime.a")).unwrap(),
        b"runtime-bytes"
    );
    assert!(std::fs::read_to_string(home.join(".hex/bin/VERSION"))
        .unwrap()
        .contains("commit abc"));
    assert_eq!(
        std::fs::read_to_string(home.join(".hex/LICENSE-MIT")).unwrap(),
        "license\n"
    );
    let mode = std::fs::metadata(home.join(".hex/bin/hex"))
        .unwrap()
        .permissions();
    assert!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o111 != 0,
        "hex is not executable"
    );
    let by_hand = home.join(".hex/bin/runtimes/x86_64-linux");
    std::fs::create_dir_all(&by_hand).unwrap();
    std::fs::write(by_hand.join("libhex_runtime.a"), "").unwrap();

    let output = run(&home, &host.base(), &["--version", "0.2.0"]);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("installed hex 0.2.0"), "{stdout}");
    assert_eq!(installed(&home), "echo hex-second\n");
    // D386: the crate for `[native]` packages is the new one, with no file
    // of the old one left.
    let ffi = home.join(".hex/bin/hex-ffi");
    assert_eq!(
        std::fs::read_to_string(ffi.join("src/lib.rs")).unwrap(),
        "echo hex-second\n"
    );
    assert!(ffi.join("second").exists() && !ffi.join("first").exists());
    // D394, D407: so are the runtimes for the browser and for Windows, which
    // go with their `hex`.
    let runtimes = [WINDOWS_RUNTIME, BROWSER_RUNTIME].map(|r| home.join(".hex/bin").join(r));
    for runtime in &runtimes {
        assert_eq!(
            std::fs::read_to_string(runtime).unwrap(),
            "echo hex-second\n"
        );
    }
    let output = run(&home, &host.base(), &["--version", "0.1.0"]);
    assert!(output.status.success(), "{:?}", text(&output));
    for runtime in &runtimes {
        assert!(!runtime.exists(), "a runtime of another version is left");
    }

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
