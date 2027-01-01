//! The app that `hex build` makes of a program for a phone or a browser, from
//! `[app]` in `hex.toml`: the folder `Hills.app` for iOS (D462), for Android
//! the file `Hills.apk` ([`crate::apk`], D491), and for a browser the folder
//! `Hills.web` ([`crate::page`], D495). It holds the program, the files it
//! reads, its icon, and what the system wants to know before it starts it. A
//! phone opens nothing else.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Os, Target, OLDEST_IOS};
use hex_types::manifest::{AppDecl, Orientation};

use crate::apk::{self, Apk};
use crate::cli::io_text;
use crate::fresh;
use crate::native::Native;
use crate::page;

/// What an app is, which depends on the system that it is for.
enum Kind {
    /// A folder for iOS.
    Folder,
    /// A file for Android.
    Apk(Apk),
    /// A folder for a web server.
    Page,
}

/// An app that a build is to make, whose files are all there.
pub(crate) struct App<'a> {
    pub(crate) decl: &'a AppDecl,
    /// `Hills.app` or `Hills.web`, which are folders, or `Hills.apk`.
    pub(crate) made: PathBuf,
    kind: Kind,
    /// The name of the program in it, which is that of the package.
    pub(crate) program: &'a str,
    /// Each file that goes into it: where it is there, and where it is now.
    pub(crate) files: Vec<(PathBuf, PathBuf)>,
    pub(crate) icon: Option<PathBuf>,
    /// The oldest iOS that opens it.
    oldest: String,
}

/// What iOS wants to know of an app, which each has.
const PLIST: &str = "Info.plist";

/// What an app for iOS has at its top besides the files of the package.
const TAKEN: [&str; 5] = [
    PLIST,
    "PkgInfo",
    "Assets.car",
    "_CodeSignature",
    "embedded.mobileprovision",
];

/// The side of an icon, in pixels, from which Apple's tool makes the rest.
const ICON: u32 = 1024;

impl<'a> App<'a> {
    /// The app of the package in the folder `package`, to be made in `dir`,
    /// or why it cannot be made. There is none for a computer, and none for
    /// Android of a program that no crate starts, as only Java can. `library`
    /// is where such a program is linked.
    pub(crate) fn read(
        decl: &'a AppDecl,
        package: &Path,
        dir: &Path,
        program: &'a str,
        target: Target,
        natives: &[Native],
        library: PathBuf,
    ) -> Result<Option<App<'a>>, String> {
        let kind = match target.os {
            Os::Ios | Os::IosSimulator => Kind::Folder,
            Os::Browser => Kind::Page,
            Os::Android => {
                let Some(native) = crate::link::starter(natives)? else {
                    return Ok(None);
                };
                apk::id(decl)?;
                Kind::Apk(Apk::read(&native.folder, library)?)
            }
            _ => return Ok(None),
        };
        let made = |ending| dir.join(format!("{}.{ending}", decl.name));
        let (made, is_app) = match kind {
            Kind::Folder => (made("app"), made("app").join(PLIST).is_file()),
            Kind::Apk(_) => (made("apk"), made("apk").is_file()),
            Kind::Page => (made("web"), page::is_page(&made("web"))),
        };
        if made.exists() && !is_app {
            return Err(format!(
                "cannot write the app `{}`: something else has that name; move it, or give the \
                 app another `name` in `[app]`",
                made.display()
            ));
        }
        let mut files = Vec::new();
        for path in &decl.files {
            let top = path.split('/').next().unwrap_or(path);
            let taken = match kind {
                Kind::Folder => (TAKEN.iter().chain([&program]))
                    .find(|taken| taken.eq_ignore_ascii_case(top))
                    .map(|taken| taken.to_string()),
                // There they are in a folder of their own.
                Kind::Apk(_) => None,
                Kind::Page => page::taken(top, program),
            };
            if let Some(taken) = taken {
                return Err(format!(
                    "`[app]` lists `{path}` in `files`, but the app has a `{taken}` of its own; \
                     rename yours"
                ));
            }
            walk(package, Path::new(path), &mut files)?;
        }
        let icon = decl.icon.as_ref().map(|icon| package.join(icon));
        if let Some(icon) = &icon {
            check_icon(icon)?;
        }
        Ok(Some(App {
            decl,
            made,
            kind,
            program,
            files,
            icon,
            oldest: crate::link::oldest_ios(natives)?,
        }))
    }

    /// Where the program is linked.
    pub(crate) fn binary(&self) -> PathBuf {
        match &self.kind {
            Kind::Folder => self.made.join(self.program),
            Kind::Apk(apk) => apk.library.clone(),
            Kind::Page => self.made.join(format!("{}.wasm", self.program)),
        }
    }

    /// The file that is new when the app is.
    pub(crate) fn output(&self) -> PathBuf {
        match self.kind {
            Kind::Apk(_) => self.made.clone(),
            Kind::Folder | Kind::Page => self.binary(),
        }
    }

    fn apk(&self) -> Option<&Apk> {
        match &self.kind {
            Kind::Apk(apk) => Some(apk),
            Kind::Folder | Kind::Page => None,
        }
    }

    /// Whether the program is linked as a library.
    pub(crate) fn is_library(&self) -> bool {
        self.apk().is_some()
    }

    /// What tells whether the files that go into the app have changed.
    pub(crate) fn state(&self) -> Option<Vec<(&Path, String)>> {
        let sources = (self.files.iter().map(|(_, source)| source)).chain(&self.icon);
        (sources.map(PathBuf::as_path))
            .chain(self.apk().into_iter().flat_map(Apk::inputs))
            .map(|path| Some((path, fresh::identity(path)?)))
            .collect()
    }

    /// Makes the folder anew, without what an earlier build left in it.
    pub(crate) fn clear(&self) -> Result<(), String> {
        if self.is_library() {
            return Ok(());
        }
        if self.made.exists() {
            std::fs::remove_dir_all(&self.made).map_err(|e| failed("replace", &self.made, e))?;
        }
        std::fs::create_dir_all(&self.made).map_err(|e| failed("make", &self.made, e))?;
        // By which the next build knows the folder, should this one stop here.
        let (name, text) = match self.kind {
            Kind::Page => (page::INDEX, page::MARK),
            Kind::Folder | Kind::Apk(_) => (PLIST, ""),
        };
        let path = self.made.join(name);
        std::fs::write(&path, text).map_err(|e| failed("write", &path, e))
    }

    /// Puts everything beside the program, and signs it all. `cache` is the
    /// folder of the compile cache, which keeps the icon.
    pub(crate) fn finish(&self, target: Target, release: bool, cache: &Path) -> Result<(), String> {
        match &self.kind {
            Kind::Folder => {}
            Kind::Apk(apk) => return apk.make(self, target, release, cache),
            Kind::Page => return page::write(self),
        }
        for (path, source) in &self.files {
            copy(source, &self.made.join(path))?;
        }
        if let Some(icon) = &self.icon {
            let made = make_icon(icon, target, cache)?;
            for name in list(&made)? {
                copy(&made.join(&name), &self.made.join(&name))?;
            }
        }
        let plist = self.made.join(PLIST);
        std::fs::write(&plist, info(self.decl, self.program, target, &self.oldest))
            .map_err(|e| failed("write", &plist, e))?;
        // Signed by nobody, which the simulator takes.
        let mut codesign = Command::new("codesign");
        codesign.args(["--force", "--sign", "-", "--timestamp=none"]);
        run(codesign.arg(&self.made), "sign the app")
    }
}

pub(crate) fn failed(what: &str, path: &Path, e: std::io::Error) -> String {
    format!("cannot {what} `{}`: {}", path.display(), io_text(&e))
}

/// Runs a tool that makes an app, whose words are shown only when it fails.
pub(crate) fn run(command: &mut Command, what: &str) -> Result<(), String> {
    let output = (command.output()).map_err(|e| format!("cannot {what}: {}", io_text(&e)))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "cannot {what}:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr).trim_end()
    ))
}

pub(crate) fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| failed("make", folder, e))?;
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| failed("copy", from, e))
}

/// The names in a folder, in order.
pub(crate) fn list(folder: &Path) -> Result<Vec<std::ffi::OsString>, String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .and_then(|entries| entries.map(|entry| Ok(entry?.file_name())).collect())
        .map_err(|e| failed("read", folder, e))?;
    names.sort();
    Ok(names)
}

/// Adds the file `path` of the package, or all in the folder `path` but what
/// begins with a dot, as `.DS_Store` does.
pub(crate) fn walk(
    package: &Path,
    path: &Path,
    files: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    let source = package.join(path);
    if !source.exists() {
        return Err(format!(
            "`[app]` lists `{}` in `files`, but the package has no such file or folder",
            path.display()
        ));
    }
    if !source.is_dir() {
        files.push((path.to_path_buf(), source));
        return Ok(());
    }
    // A link to a folder above would never end.
    if path.components().count() > 32 {
        return Err(format!(
            "`{}` is too many folders deep to go into an app",
            path.display()
        ));
    }
    for name in list(&source)? {
        if !name.as_encoded_bytes().starts_with(b".") {
            walk(package, &path.join(name), files)?;
        }
    }
    Ok(())
}

/// Apple's tool says little of a picture that it does not take.
fn check_icon(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut start = [0; 24];
    let read = std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut start));
    match read {
        Err(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => {
            return Err(failed("read the icon", path, e))
        }
        Err(_) => start = [0; 24],
        Ok(()) => {}
    }
    if !start.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(format!("the icon `{}` is not a PNG", path.display()));
    }
    let side = |at: usize| u32::from_be_bytes(start[at..at + 4].try_into().expect("four"));
    let (width, height) = (side(16), side(20));
    if (width, height) != (ICON, ICON) {
        return Err(format!(
            "the icon `{}` is {width} by {height} pixels, and an app needs one of {ICON} by \
             {ICON}, from which the smaller ones are made",
            path.display()
        ));
    }
    Ok(())
}

/// The folder with the icons of every size that `actool` makes of `icon`.
/// That takes seconds, so they are kept in `cache` for the next build.
fn make_icon(icon: &Path, target: Target, cache: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(icon).map_err(|e| failed("read the icon", icon, e))?;
    let platform = crate::link::ios_sdk(target);
    let made = cache.join(format!("icon-{}-{platform}", &fresh::hash(&bytes)[..16]));
    if made.join("Assets.car").is_file() {
        return Ok(made);
    }
    let work = crate::cli::TempDir::new("hex-icon")
        .map_err(|e| format!("cannot make a temporary folder: {}", io_text(&e)))?;
    let all = work.path().join("All.xcassets");
    let set = all.join("AppIcon.appiconset");
    copy(icon, &set.join("icon.png"))?;
    let info = r#""info":{"author":"xcode","version":1}"#;
    let image =
        r#"{"filename":"icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}"#;
    for (folder, text) in [
        (&all, format!("{{{info}}}")),
        (&set, format!("{{\"images\":[{image}],{info}}}")),
    ] {
        let path = folder.join("Contents.json");
        std::fs::write(&path, text).map_err(|e| failed("write", &path, e))?;
    }
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).map_err(|e| failed("make", &made, e))?;
    let mut actool = Command::new("xcrun");
    actool.arg("actool").arg(&all).arg("--compile").arg(&made);
    actool.args(["--platform", platform, "--app-icon", "AppIcon"]);
    actool.args(["--minimum-deployment-target", OLDEST_IOS]);
    actool.args(["--target-device", "iphone", "--target-device", "ipad"]);
    actool.arg("--output-partial-info-plist");
    actool.arg(work.path().join("icon.plist"));
    actool.args(["--errors", "--output-format", "human-readable-text"]);
    run(&mut actool, "make the icon of the app")?;
    // It ends well also when it made nothing.
    if !made.join("Assets.car").is_file() {
        return Err(format!(
            "Xcode made no icon of `{}`; open it in Preview and save it again as a PNG",
            icon.display()
        ));
    }
    Ok(made)
}

/// `Info.plist`: what iOS wants to know of an app.
fn info(decl: &AppDecl, program: &str, target: Target, oldest: &str) -> String {
    // Of `0.1.0-pre.2` the three numbers, which is all that Apple takes.
    let version = decl.version.split(['-', '+']).next().unwrap_or_default();
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    let mut add = |key: &str, value: String| {
        let _ = writeln!(out, "\t<key>{key}</key>\n\t{value}");
    };
    let text = |text: &str| format!("<string>{}</string>", escape(text));
    let texts = |texts: &[&str]| {
        let all: String = texts.iter().map(|one| text(one)).collect();
        format!("<array>{all}</array>")
    };
    let yes = || "<true/>".to_string();
    add("CFBundleIdentifier", text(&decl.id));
    add("CFBundleName", text(&decl.name));
    add("CFBundleDisplayName", text(&decl.name));
    add("CFBundleExecutable", text(program));
    add("CFBundlePackageType", text("APPL"));
    add("CFBundleInfoDictionaryVersion", text("6.0"));
    add("CFBundleShortVersionString", text(version));
    add("CFBundleVersion", text(version));
    let platform = match target.os {
        Os::IosSimulator => "iPhoneSimulator",
        _ => "iPhoneOS",
    };
    add("CFBundleSupportedPlatforms", texts(&[platform]));
    add("MinimumOSVersion", text(oldest));
    add("LSRequiresIPhoneOS", yes());
    // The iPhone and the iPad.
    add(
        "UIDeviceFamily",
        "<array><integer>1</integer><integer>2</integer></array>".to_string(),
    );
    // Without this the app gets the small screen of an old phone.
    add("UILaunchScreen", "<dict/>".to_string());
    // Else an iPhone with a screen of 120 Hz shows 60 frames a second.
    add("CADisableMinimumFrameDurationOnPhone", yes());
    // A mouse is a mouse, and no finger.
    add("UIApplicationSupportsIndirectInputEvents", yes());
    let upright = ["UIInterfaceOrientationPortrait"];
    let aside = [
        "UIInterfaceOrientationLandscapeLeft",
        "UIInterfaceOrientationLandscapeRight",
    ];
    let ways = match decl.orientation {
        Some(Orientation::Portrait) => upright.to_vec(),
        Some(Orientation::Landscape) => aside.to_vec(),
        None => [&upright[..], &aside[..]].concat(),
    };
    add("UISupportedInterfaceOrientations", texts(&ways));
    // An iPad can hold any app upside down, unless it is to be held one way.
    // Then the app has the screen to itself, or iPadOS turns it anyway.
    if decl.orientation.is_some() {
        add("UIRequiresFullScreen", yes());
    } else {
        let all = [&ways[..], &["UIInterfaceOrientationPortraitUpsideDown"]].concat();
        add("UISupportedInterfaceOrientations~ipad", texts(&all));
    }
    if decl.icon.is_some() {
        let mut icons = |key: &str, files: &[&str]| {
            let files = texts(files);
            add(
                key,
                format!(
                    "<dict><key>CFBundlePrimaryIcon</key><dict>\
                     <key>CFBundleIconFiles</key>{files}\
                     <key>CFBundleIconName</key><string>AppIcon</string></dict></dict>"
                ),
            );
        };
        icons("CFBundleIcons", &["AppIcon60x60"]);
        icons("CFBundleIcons~ipad", &["AppIcon60x60", "AppIcon76x76"]);
    }
    out.push_str("</dict>\n</plist>\n");
    out
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(name: &str, files: &[&str]) -> AppDecl {
        AppDecl {
            id: "sh.hex.hills".to_string(),
            name: name.to_string(),
            icon: None,
            orientation: None,
            files: files.iter().map(|file| file.to_string()).collect(),
            version: "0.2.0-pre.1".to_string(),
        }
    }

    #[test]
    fn what_ios_is_told() {
        let phone = Target::parse("aarch64-ios").unwrap();
        let plain = info(&decl("Hills", &[]), "hills", phone, "15.0");
        let held = AppDecl {
            icon: Some("icon.png".to_string()),
            orientation: Some(Orientation::Landscape),
            ..decl("Rock & <Roll>", &[])
        };
        let simulator = Target::parse("aarch64-ios-simulator").unwrap();
        let held = info(&held, "rock", simulator, "17.0");
        insta::assert_snapshot!(format!("{plain}\n{held}"));
    }

    #[test]
    fn what_goes_into_an_app() {
        let dir = crate::cli::TempDir::new("hex-app").unwrap();
        let package = dir.path();
        for path in [
            "images/a.png",
            "images/deep/b.png",
            "images/.DS_Store",
            "one.txt",
        ] {
            copy_text(&package.join(path));
        }
        let read_for = |decl: &AppDecl, target: &str| {
            let target = Target::parse(target).unwrap();
            let app = App::read(decl, package, package, "hills", target, &[], PathBuf::new())?;
            Ok::<_, String>(app.map(|app| {
                let paths = app.files.iter().map(|(path, _)| path.display().to_string());
                paths.collect::<Vec<_>>()
            }))
        };
        let read = |decl: &AppDecl| read_for(decl, "aarch64-ios").map(Option::unwrap);
        let all = decl("Hills", &["images", "one.txt"]);
        assert_eq!(
            read(&all).unwrap(),
            ["images/a.png", "images/deep/b.png", "one.txt"]
        );
        // A computer opens a program alone, and on Android a crate starts it.
        assert_eq!(read_for(&all, "x86_64-linux"), Ok(None));
        assert_eq!(read_for(&all, "aarch64-android"), Ok(None));
        // What is wrong is said before the program is compiled.
        let message = read(&decl("Hills", &["sounds"])).unwrap_err();
        assert!(message.contains("no such file or folder"), "{message}");
        let message = read(&decl("Hills", &["Hills/a.png"])).unwrap_err();
        assert!(message.contains("rename yours"), "{message}");
        std::fs::create_dir(package.join("Hills.app")).unwrap();
        let message = read(&all).unwrap_err();
        assert!(message.contains("something else"), "{message}");
        copy_text(&package.join("Hills.app/Info.plist"));
        assert!(read(&all).is_ok());
    }

    fn copy_text(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "text").unwrap();
    }

    #[test]
    fn an_icon_is_a_large_square() {
        let dir = crate::cli::TempDir::new("hex-icons").unwrap();
        let path = dir.path().join("icon.png");
        let png = |width: u32, height: u32| {
            let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            bytes.extend(width.to_be_bytes());
            bytes.extend(height.to_be_bytes());
            std::fs::write(&path, bytes).unwrap();
            check_icon(&path)
        };
        assert_eq!(png(1024, 1024), Ok(()));
        let message = png(64, 32).unwrap_err();
        assert!(message.contains("64 by 32"), "{message}");
        std::fs::write(&path, "GIF").unwrap();
        assert!(check_icon(&path).unwrap_err().contains("not a PNG"));
        std::fs::remove_file(&path).unwrap();
        assert!(check_icon(&path).unwrap_err().contains("cannot read"));
    }
}
