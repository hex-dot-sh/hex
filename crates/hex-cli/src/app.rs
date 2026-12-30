//! The app that `hex build` makes of a program for iOS (D462): the folder
//! `Hills.app`, from `[app]` in `hex.toml`. It holds the program, the files
//! it reads, its icon, and what the system wants to know before it starts
//! it. A phone opens nothing else.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Os, Target, OLDEST_IOS};
use hex_types::manifest::{AppDecl, Orientation};

use crate::cli::io_text;
use crate::fresh;

/// An app that a build is to make, whose files are all there.
pub(crate) struct App<'a> {
    decl: &'a AppDecl,
    /// `Hills.app`.
    folder: PathBuf,
    /// The name of the program in it, which is that of the package.
    program: &'a str,
    /// Each file that goes into it: where it is there, and where it is now.
    files: Vec<(PathBuf, PathBuf)>,
    icon: Option<PathBuf>,
}

/// What an app has at its top besides the files of the package.
const TAKEN: [&str; 5] = [
    "Info.plist",
    "PkgInfo",
    "Assets.car",
    "_CodeSignature",
    "embedded.mobileprovision",
];

/// The side of an icon, in pixels, from which Apple's tool makes the rest.
const ICON: u32 = 1024;

impl<'a> App<'a> {
    /// The app of the package in the folder `package`, to be made in `dir`,
    /// or why it cannot be made.
    pub(crate) fn read(
        decl: &'a AppDecl,
        package: &Path,
        dir: &Path,
        program: &'a str,
    ) -> Result<App<'a>, String> {
        let folder = dir.join(format!("{}.app", decl.name));
        if folder.exists() && !folder.join("Info.plist").is_file() {
            return Err(format!(
                "cannot write the app `{}`: something else has that name; move it, or give the \
                 app another `name` in `[app]`",
                folder.display()
            ));
        }
        let mut files = Vec::new();
        for path in &decl.files {
            let top = path.split('/').next().unwrap_or(path);
            if let Some(taken) =
                (TAKEN.iter().chain([&program])).find(|taken| taken.eq_ignore_ascii_case(top))
            {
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
        Ok(App {
            decl,
            folder,
            program,
            files,
            icon,
        })
    }

    /// Where the program goes.
    pub(crate) fn binary(&self) -> PathBuf {
        self.folder.join(self.program)
    }

    /// What tells whether the files that go into the app have changed.
    pub(crate) fn state(&self) -> Option<Vec<(&Path, String)>> {
        let sources = (self.files.iter().map(|(_, source)| source)).chain(&self.icon);
        sources
            .map(|path| Some((path.as_path(), fresh::identity(path)?)))
            .collect()
    }

    /// Makes the folder anew, without what an earlier build left in it.
    pub(crate) fn clear(&self) -> Result<(), String> {
        if self.folder.exists() {
            std::fs::remove_dir_all(&self.folder)
                .map_err(|e| failed("replace", &self.folder, e))?;
        }
        std::fs::create_dir_all(&self.folder).map_err(|e| failed("make", &self.folder, e))
    }

    /// Puts everything beside the program, and signs it all. `cache` is the
    /// folder of the compile cache, which keeps the icon.
    pub(crate) fn finish(&self, target: Target, cache: &Path) -> Result<(), String> {
        for (path, source) in &self.files {
            copy(source, &self.folder.join(path))?;
        }
        if let Some(icon) = &self.icon {
            let made = make_icon(icon, target, cache)?;
            for name in list(&made)? {
                copy(&made.join(&name), &self.folder.join(&name))?;
            }
        }
        let plist = self.folder.join("Info.plist");
        std::fs::write(&plist, info(self.decl, self.program, target))
            .map_err(|e| failed("write", &plist, e))?;
        // Signed by nobody, which the simulator takes.
        let mut codesign = Command::new("codesign");
        codesign.args(["--force", "--sign", "-", "--timestamp=none"]);
        run(codesign.arg(&self.folder), "sign the app")
    }
}

fn failed(what: &str, path: &Path, e: std::io::Error) -> String {
    format!("cannot {what} `{}`: {}", path.display(), io_text(&e))
}

/// Runs a tool of Xcode, whose words are shown only when it fails.
fn run(command: &mut Command, what: &str) -> Result<(), String> {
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

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| failed("make", folder, e))?;
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| failed("copy", from, e))
}

/// The names in a folder, in order.
fn list(folder: &Path) -> Result<Vec<std::ffi::OsString>, String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .and_then(|entries| entries.map(|entry| Ok(entry?.file_name())).collect())
        .map_err(|e| failed("read", folder, e))?;
    names.sort();
    Ok(names)
}

/// Adds the file `path` of the package, or all in the folder `path` but what
/// begins with a dot, as `.DS_Store` does.
fn walk(package: &Path, path: &Path, files: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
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
fn info(decl: &AppDecl, program: &str, target: Target) -> String {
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
    add("MinimumOSVersion", text(OLDEST_IOS));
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

fn escape(text: &str) -> String {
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
        let plain = info(&decl("Hills", &[]), "hills", phone);
        let held = AppDecl {
            icon: Some("icon.png".to_string()),
            orientation: Some(Orientation::Landscape),
            ..decl("Rock & <Roll>", &[])
        };
        let simulator = Target::parse("aarch64-ios-simulator").unwrap();
        let held = info(&held, "rock", simulator);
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
        let read = |decl: &AppDecl| {
            App::read(decl, package, package, "hills").map(|app| {
                let paths = app.files.iter().map(|(path, _)| path.display().to_string());
                paths.collect::<Vec<_>>()
            })
        };
        let all = decl("Hills", &["images", "one.txt"]);
        assert_eq!(
            read(&all).unwrap(),
            ["images/a.png", "images/deep/b.png", "one.txt"]
        );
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
