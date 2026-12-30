//! `hex upgrade` and `hex use`: more than one version of Hex on a machine
//! (REL12, D460).
//!
//! `install.sh` puts each version in a folder of its own, since `hex` looks
//! for its runtime beside itself:
//!
//! ```text
//! ~/.hex/bin/hex                     the one on PATH: runs the chosen version
//! ~/.hex/version                     the version chosen by `hex use`
//! ~/.hex/versions/0.1.0/bin/hex      a version, with its runtime beside it
//! ```
//!
//! The `hex` on `PATH` is a copy of the newest that was installed. It reads
//! which version is wanted, from `.hex-version` in this folder or one above
//! it, or from `~/.hex/version`, and becomes that `hex`. Only `hex upgrade`
//! and `hex use` it does itself: a version from before them could not be
//! left again otherwise.

use std::cmp::Ordering;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::OnceLock;

use hex_codegen::target::Target;
use hex_types::registry::{curl_from, hex_encode, sha256};

use crate::cli::{self, io_text, FAILED};

const OWN: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://hex.sh/releases";
/// The file that names the version a project is built with.
const PIN: &str = ".hex-version";

const UPGRADE_USAGE: &str = "hex upgrade [--check]";
const USE_USAGE: &str = "hex use [<version>]";

pub const UPGRADE_HELP: &str = "\
hex upgrade - install the newest version of Hex

Usage: hex upgrade [--check]

Downloads the newest release for this machine, checks its SHA-256, and
uses it from then on. The version before stays installed: `hex use
<version>` goes back to it. If anything fails, nothing changes.

Options:
  --check
      Only say whether there is a newer version. `hex` never looks for one
      by itself.

`HEX_RELEASES_URL` names another place for the releases.
";

pub const USE_HELP: &str = "\
hex use - choose which version of Hex runs

Usage: hex use [<version>]

  hex use                 List the installed versions, and which one runs here
  hex use 0.1.0-pre.6     Use that version from now on, for every folder that
                          names none; it is downloaded first if it is missing

A project names its version in a file `.hex-version`, a line such as
`0.1.0-pre.6`. In its folder, and those below it, `hex` runs that version,
whatever `hex use` chose. If it is not installed, `hex` says so and stops.

Each version is a folder in `~/.hex/versions`; delete the folder to remove
it.
";

/// The folder that `install.sh` made, if this is the `hex` on `PATH` in it:
/// `<home>/bin/hex` beside `<home>/versions/`.
struct Home(PathBuf);

impl Home {
    fn find() -> Option<Home> {
        // A link to it from another folder of PATH is that `hex` too.
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        let bin = exe.parent().filter(|dir| dir.ends_with("bin"))?;
        let home = bin.parent()?;
        home.join("versions")
            .is_dir()
            .then(|| Home(home.to_path_buf()))
    }

    fn versions(&self) -> PathBuf {
        self.0.join("versions")
    }

    fn hex(&self, version: &str) -> PathBuf {
        self.versions().join(version).join("bin").join("hex")
    }

    fn has(&self, version: &str) -> bool {
        self.hex(version).is_file()
    }

    /// What `hex use` chose; none after an install from source, which is
    /// then the one that runs.
    fn chosen(&self) -> Result<Option<String>, String> {
        read_version(&self.0.join("version"))
    }

    fn choose(&self, version: &str) -> Result<(), String> {
        let file = self.0.join("version");
        let new = self.0.join(format!(".version.new.{}", std::process::id()));
        std::fs::write(&new, format!("{version}\n"))
            .and_then(|()| std::fs::rename(&new, &file))
            .map_err(|e| {
                let _ = std::fs::remove_file(&new);
                format!("cannot write `{}`: {}", file.display(), io_text(&e))
            })
    }

    /// The installed versions, the newest first.
    fn installed(&self) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(self.versions())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| is_version(name) && self.has(name))
            .collect();
        found.sort_by(|a, b| newer(b, a));
        found
    }
}

/// A version that a project names, and the file that does.
struct Pin {
    version: String,
    file: PathBuf,
}

/// The nearest `.hex-version`, from the current folder upwards.
fn pin() -> Result<Option<Pin>, String> {
    let Ok(here) = std::env::current_dir() else {
        return Ok(None);
    };
    for dir in here.ancestors() {
        let file = dir.join(PIN);
        if let Some(version) = read_version(&file)? {
            return Ok(Some(Pin { version, file }));
        }
    }
    Ok(None)
}

/// The version in `file`; none if there is no such file.
fn read_version(file: &Path) -> Result<Option<String>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read `{}`: {}", file.display(), io_text(&e))),
    };
    let version = text.trim();
    if !is_version(version) {
        return Err(format!(
            "`{}` does not name a version of Hex; write one line, such as `{OWN}`",
            file.display()
        ));
    }
    Ok(Some(version.to_string()))
}

/// Whether `text` looks like `0.1.0` or `0.1.0-pre.6`. It becomes the name
/// of a folder and a part of a URL, so nothing else may pass.
fn is_version(text: &str) -> bool {
    let (numbers, pre) = parts(text);
    let number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    numbers.split('.').count() == 3
        && numbers.split('.').all(number)
        && pre.is_none_or(|pre| {
            pre.split('.').all(|part| {
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        })
}

fn parts(version: &str) -> (&str, Option<&str>) {
    match version.split_once('-') {
        Some((numbers, pre)) => (numbers, Some(pre)),
        None => (version, None),
    }
}

/// The order of two versions, as semver has it: `0.1.0-pre.9` is before
/// `0.1.0-pre.10`, and both are before `0.1.0`.
fn newer(a: &str, b: &str) -> Ordering {
    let identifier = |a: &str, b: &str| match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    };
    let list = |a: &str, b: &str| {
        let (mut a, mut b) = (a.split('.'), b.split('.'));
        loop {
            match (a.next(), b.next()) {
                (None, None) => return Ordering::Equal,
                (None, Some(_)) => return Ordering::Less,
                (Some(_), None) => return Ordering::Greater,
                (Some(a), Some(b)) => match identifier(a, b) {
                    Ordering::Equal => {}
                    other => return other,
                },
            }
        }
    };
    let ((a, a_pre), (b, b_pre)) = (parts(a), parts(b));
    list(a, b).then_with(|| match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => list(a, b),
    })
}

/// The `hex` of the version that runs, when it is this one under the name
/// on `PATH`.
static AS: OnceLock<PathBuf> = OnceLock::new();

/// Where this `hex` is, with its runtime beside it.
pub fn exe() -> std::io::Result<PathBuf> {
    match AS.get() {
        Some(exe) => Ok(exe.clone()),
        None => std::env::current_exe(),
    }
}

/// Whether two names are of one file.
#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(_: &Path, _: &Path) -> bool {
    false
}

/// Becomes the version that is wanted here, when this is the `hex` on
/// `PATH`. Gives back a status only if that cannot be done. If it is that
/// version already, it goes on: starting `hex` again takes 17 ms.
pub fn forward() -> Option<ExitCode> {
    let home = Home::find()?;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let word = |at: usize| args.get(at).and_then(|arg| arg.to_str());
    let command = match word(0) {
        Some("help") => word(1),
        first => first,
    };
    if matches!(command, Some("upgrade" | "use")) {
        return None;
    }
    let (version, by) = match wanted(&home) {
        Ok(Some(found)) => found,
        Ok(None) => return None,
        Err(message) => return Some(failed(&message)),
    };
    if !home.has(&version) {
        return Some(failed(&format!(
            "Hex {version} is not installed; `{}` asks for it\n\
             run `hex use {version}` to install it",
            by.display()
        )));
    }
    let hex = home.hex(&version);
    if same_file(&hex, &home.0.join("bin").join("hex")) {
        let _ = AS.set(hex);
        return None;
    }
    let e = run_instead(Command::new(&hex).args(&args));
    Some(failed(&format!(
        "cannot run `{}`: {}",
        hex.display(),
        io_text(&e)
    )))
}

/// The version that runs in this folder, and the file that says so.
fn wanted(home: &Home) -> Result<Option<(String, PathBuf)>, String> {
    if let Some(pin) = pin()? {
        return Ok(Some((pin.version, pin.file)));
    }
    let chosen = home.chosen()?;
    Ok(chosen.map(|version| (version, home.0.join("version"))))
}

/// Replaces this process, so signals and the exit status are those of the
/// other `hex`.
#[cfg(unix)]
fn run_instead(command: &mut Command) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    command.exec()
}

#[cfg(not(unix))]
fn run_instead(command: &mut Command) -> std::io::Error {
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => e,
    }
}

fn failed(message: &str) -> ExitCode {
    eprintln!("hex: {message}");
    ExitCode::from(FAILED)
}

/// `hex upgrade`.
pub fn run_upgrade(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(UPGRADE_HELP);
    }
    let check = match args {
        [] => false,
        [arg] if arg == "--check" => true,
        [arg, ..] if arg.starts_with('-') && arg != "--check" => {
            return cli::usage_error("upgrade", &format!("unknown option `{arg}`"), UPGRADE_USAGE)
        }
        [arg] => {
            let message = format!(
                "unexpected argument `{arg}`: for a particular version, run `hex use {arg}`"
            );
            return cli::usage_error("upgrade", &message, UPGRADE_USAGE);
        }
        _ => return cli::usage_error("upgrade", "too many arguments", UPGRADE_USAGE),
    };
    finish("upgrade", home().and_then(|home| upgrade(&home, check)))
}

/// `hex use`.
pub fn run_use(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(USE_HELP);
    }
    let version = match args {
        [] => return finish("use", home().and_then(|home| list(&home))),
        [arg] if arg.starts_with('-') => {
            return cli::usage_error("use", &format!("unknown option `{arg}`"), USE_USAGE)
        }
        [version] => version,
        _ => return cli::usage_error("use", "too many arguments", USE_USAGE),
    };
    if !is_version(version) {
        let message = format!("`{version}` is not a version; it looks like `{OWN}`");
        return cli::usage_error("use", &message, USE_USAGE);
    }
    finish("use", home().and_then(|home| choose(&home, version)))
}

fn finish(command: &str, result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("hex {command}: {message}");
            ExitCode::from(FAILED)
        }
    }
}

/// The folder of the versions, or why this `hex` has none.
fn home() -> Result<Home, String> {
    if let Some(home) = Home::find() {
        return Ok(home);
    }
    let exe = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .map_err(|e| format!("cannot tell where `hex` is: {}", io_text(&e)))?;
    if exe.components().any(|part| part.as_os_str() == "Cellar") {
        return Err("this `hex` is from Homebrew; `brew upgrade` brings a newer one".to_string());
    }
    Err(format!(
        "`{}` was not installed by install.sh, so there are no versions to change\n\
         install a release with: curl -fsSL https://hex.sh/install.sh | sh",
        exe.display()
    ))
}

fn upgrade(home: &Home, check: bool) -> Result<(), String> {
    let release = release(None)?;
    let newest = &release.version;
    // An install from source is the version it was built as.
    let now = home.chosen()?.unwrap_or_else(|| OWN.to_string());
    if newer(newest, &now) != Ordering::Greater {
        println!("hex {now} is the newest version");
        return Ok(());
    }
    if check {
        println!("hex {newest} is out, and {now} is in use; `hex upgrade` installs it");
        return Ok(());
    }
    if !home.has(newest) {
        install(home, &release)?;
    }
    home.choose(newest)?;
    if newer(newest, OWN) == Ordering::Greater {
        replace_front(home, newest)?;
    }
    println!("hex {newest} is in use");
    if home.has(&now) {
        println!("{now} is still installed; `hex use {now}` goes back to it");
    }
    say_pin(newest)
}

fn choose(home: &Home, version: &str) -> Result<(), String> {
    if !home.has(version) {
        install(home, &release(Some(version))?)?;
    }
    home.choose(version)?;
    println!("hex {version} is in use");
    say_pin(version)
}

/// Says when this folder runs another version than the one just chosen.
fn say_pin(chosen: &str) -> Result<(), String> {
    if let Some(pin) = pin()?.filter(|pin| pin.version != chosen) {
        println!(
            "in this folder it is {}, which `{}` names",
            pin.version,
            pin.file.display()
        );
    }
    Ok(())
}

fn list(home: &Home) -> Result<(), String> {
    let here = wanted(home)?;
    let installed = home.installed();
    for version in &installed {
        match &here {
            Some((wanted, by)) if wanted == version => {
                println!("* {version}  ({})", by.display());
            }
            _ => println!("  {version}"),
        }
    }
    match here {
        Some((version, by)) if !installed.contains(&version) => Err(format!(
            "Hex {version} is not installed; `{}` asks for it\n\
             run `hex use {version}` to install it",
            by.display()
        )),
        Some(_) => Ok(()),
        None => {
            println!("* {OWN}  (built from source)");
            Ok(())
        }
    }
}

/// One release for this machine, as its list says.
#[derive(Debug, PartialEq)]
struct Release {
    version: String,
    sum: String,
    url: String,
}

/// The newest release, or the one named `version`.
fn release(version: Option<&str>) -> Result<Release, String> {
    let base = releases_url();
    let url = format!("{base}/{}", version.unwrap_or("latest"));
    let text = curl_from(&url, protocol(&base)).map_err(|message| match version {
        Some(version) => format!("{message}\nis there a release {version}?"),
        None => message,
    })?;
    let text = String::from_utf8_lossy(&text);
    let release = read_release(&text, Target::host().name())
        .map_err(|message| format!("the release list `{url}` {message}"))?;
    if let Some(version) = version.filter(|version| *version != release.version) {
        return Err(format!(
            "the release list `{url}` is of {}, not {version}",
            release.version
        ));
    }
    Ok(release)
}

fn releases_url() -> String {
    let url = std::env::var("HEX_RELEASES_URL").unwrap_or_default();
    let url = if url.is_empty() { RELEASES } else { &url };
    url.trim_end_matches('/').to_string()
}

/// Only a release list that was asked for over `http` may be, and may name
/// an archive that is: a mirror on this machine or in a closed network.
fn protocol(base: &str) -> &'static str {
    if base.starts_with("http://") {
        "=http,https"
    } else {
        "=https"
    }
}

/// Reads the list that `install.sh` describes: `version <version>`, then a
/// line `<target> <sha256> <url>` for each machine.
fn read_release(text: &str, target: &str) -> Result<Release, String> {
    let mut version = None;
    let mut build = None;
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            ["version", found] if version.is_none() => version = Some(found),
            [name, sum, url] if name == target => build = Some((sum, url)),
            _ => {}
        }
    }
    let version = version
        .filter(|version| is_version(version))
        .ok_or("names no version")?;
    let (sum, url) = build.ok_or_else(|| format!("has no Hex {version} for {target}"))?;
    if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("has a checksum for {target} that is not a SHA-256"));
    }
    Ok(Release {
        version: version.to_string(),
        sum: sum.to_ascii_lowercase(),
        url: url.to_string(),
    })
}

/// Downloads `release` into its folder. The folder gets its name last, when
/// all of it is there and its `hex` runs, so a version is whole or absent.
fn install(home: &Home, release: &Release) -> Result<(), String> {
    let Release { version, sum, url } = release;
    println!("downloading hex {version} for {}", Target::host().name());
    let archive = curl_from(url, protocol(&releases_url()))?;
    let found = hex_encode(&sha256(&archive));
    if found != *sum {
        return Err(format!(
            "the download failed its checksum; nothing was installed\n\
             expected {sum}\n\
             got      {found}"
        ));
    }
    let stage = Stage::new(home)?;
    unpack(&archive, &stage.0)
        .and_then(|()| try_it(&stage.0, version))
        .map_err(|message| format!("{message}\nnothing was installed"))?;
    let folder = home.versions().join(version);
    match std::fs::rename(&stage.0, &folder) {
        Ok(()) => Ok(()),
        // Another `hex use` was faster.
        Err(_) if home.has(version) => Ok(()),
        Err(e) => Err(format!(
            "cannot make `{}`: {}",
            folder.display(),
            io_text(&e)
        )),
    }
}

/// A folder beside the versions, removed unless it became one of them.
struct Stage(PathBuf);

impl Stage {
    fn new(home: &Home) -> Result<Stage, String> {
        let dir = home.versions().join(format!(".new.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir)
            .map_err(|e| format!("cannot make `{}`: {}", dir.display(), io_text(&e)))?;
        Ok(Stage(dir))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unpack(archive: &[u8], dir: &Path) -> Result<(), String> {
    let file = dir.join("hex.tar.gz");
    std::fs::write(&file, archive)
        .map_err(|e| format!("cannot write `{}`: {}", file.display(), io_text(&e)))?;
    let tar = |options: &[&str]| {
        Command::new("tar")
            .arg(options[0])
            .arg(&file)
            .args(&options[1..])
            .current_dir(dir)
            .output()
            .map_err(|e| format!("cannot run `tar`: {}", io_text(&e)))
            .and_then(|output| match output.status.success() {
                true => Ok(output.stdout),
                false => Err(format!(
                    "`tar` cannot read the archive: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )),
            })
    };
    let names = tar(&["-tzf"])?;
    for name in String::from_utf8_lossy(&names).lines() {
        if name.starts_with('/') || name.split('/').any(|part| part == "..") {
            return Err(format!("the archive has an unsafe path, `{name}`"));
        }
    }
    tar(&["-xzf"])?;
    let _ = std::fs::remove_file(&file);
    for name in ["bin/hex", "bin/libhex_runtime.a"] {
        if !std::fs::symlink_metadata(dir.join(name)).is_ok_and(|file| file.is_file()) {
            return Err(format!("the archive has no file `{name}`"));
        }
    }
    Ok(())
}

/// Whether the new `hex` runs on this machine and is the version it should
/// be: one that needs a newer system would leave no `hex` that works.
fn try_it(dir: &Path, version: &str) -> Result<(), String> {
    let output = Command::new(dir.join("bin/hex"))
        .arg("--version")
        .output()
        .map_err(|e| {
            format!(
                "Hex {version} does not run on this machine: {}",
                io_text(&e)
            )
        })?;
    let line = String::from_utf8_lossy(&output.stdout);
    let mut words = line.split_whitespace();
    if output.status.success() && words.next() == Some("hex") && words.next() == Some(version) {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(format!(
        "Hex {version} does not run on this machine: {}{}",
        line.trim(),
        said.trim()
    ))
}

/// Puts `version` at `bin/hex`, the one on `PATH`. It is the same file
/// under a second name where the disk can do that.
fn replace_front(home: &Home, version: &str) -> Result<(), String> {
    let bin = home.0.join("bin");
    let new = bin.join(format!(".hex.new.{}", std::process::id()));
    let from = home.hex(version);
    let _ = std::fs::remove_file(&new);
    std::fs::hard_link(&from, &new)
        .or_else(|_| std::fs::copy(&from, &new).map(|_| ()))
        .and_then(|()| std::fs::rename(&new, bin.join("hex")))
        .map_err(|e| {
            let _ = std::fs::remove_file(&new);
            format!(
                "cannot replace `{}`: {}",
                bin.join("hex").display(),
                io_text(&e)
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_ordered_as_semver_has_them() {
        let sorted = [
            "0.1.0-alpha",
            "0.1.0-pre.6",
            "0.1.0-pre.10",
            "0.1.0-pre.10.1",
            "0.1.0",
            "0.2.0-pre.1",
            "0.2.0",
            "0.10.0",
        ];
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(newer(a, b), i.cmp(&j), "{a} {b}");
            }
        }
    }

    #[test]
    fn only_a_version_is_a_version() {
        for good in ["0.1.0", "0.1.0-pre.6", "10.20.30", "1.0.0-rc-1"] {
            assert!(is_version(good), "{good}");
        }
        for bad in [
            "",
            "0.1",
            "0.1.0.0",
            "v0.1.0",
            "latest",
            "0.1.0-",
            "0.1.0-a..b",
            "0.1.0-../x",
            "0.1.0-a/b",
            "../0.1.0",
            "0.1.0 ",
            "0.1.x",
        ] {
            assert!(!is_version(bad), "{bad}");
        }
    }

    #[test]
    fn a_release_list_has_a_line_for_each_machine() {
        let sum = "AB".repeat(32);
        let list = format!(
            "version 0.2.0\naarch64-macos {sum} https://x/a\nx86_64-linux {} https://x/b\r\n",
            "z".repeat(64)
        );
        assert_eq!(
            read_release(&list, "aarch64-macos"),
            Ok(Release {
                version: "0.2.0".to_string(),
                sum: "ab".repeat(32),
                url: "https://x/a".to_string(),
            })
        );
        let error = |list: &str, target| read_release(list, target).unwrap_err();
        insta::assert_snapshot!(
            [
                error(&list, "x86_64-linux"),
                error(&list, "x86_64-macos"),
                error("<html>", "x86_64-macos"),
                error("version ../..\n", "x86_64-macos"),
            ]
            .join("\n"),
            @r"
        has a checksum for x86_64-linux that is not a SHA-256
        has no Hex 0.2.0 for x86_64-macos
        names no version
        names no version
        "
        );
    }
}
