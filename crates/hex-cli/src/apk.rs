//! The app that `hex build` makes of a program for Android (D479): the file
//! `Hills.apk`, from `[app]` in `hex.toml`. Android starts Java, so a crate
//! with `#[start]` brings that along in its folder `android/`, and its class
//! `Main` is what a tap on the icon opens. The tools are those of the SDK,
//! called one by one, without Gradle.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Arch, Target, OLDEST_ANDROID};
use hex_types::manifest::{AppDecl, Orientation};

use crate::android::{newest, sdk};
use crate::app::{copy, failed, list, run, walk, App};
use crate::cli::io_text;
use crate::fresh;

/// The version of Android whose rules the app is made for: what an older one
/// allowed and this one does not, it does not ask for. Google Play takes no
/// lower one.
const RULES: u64 = 36;

/// What makes an app: the tools in Android's SDK, and Java, in which most of
/// them are written.
struct Kit {
    /// The newest folder in `build-tools`.
    tools: PathBuf,
    /// What Java can call on a phone.
    platform: PathBuf,
    java: PathBuf,
}

impl Kit {
    fn find() -> Result<Kit, String> {
        let sdk = sdk();
        let missing = |what: &str| {
            format!(
                "an app for Android needs `{what}` of Android's SDK, and there is none in `{}`; \
                 install it in Android Studio, in its settings under Android SDK, or set \
                 ANDROID_HOME to the folder of the SDK",
                sdk.display()
            )
        };
        let tools = newest(&sdk.join("build-tools"), "")
            .filter(|(_, folder)| folder.join("aapt2").is_file())
            .ok_or_else(|| missing("Android SDK Build-Tools"))?;
        let platform = newest(&sdk.join("platforms"), "android-")
            .filter(|(version, _)| version[0] >= RULES)
            .map(|(_, folder)| folder.join("android.jar"))
            .filter(|jar| jar.is_file())
            .ok_or_else(|| missing(&format!("Android SDK Platform {RULES}")))?;
        Ok(Kit {
            tools: tools.1,
            platform,
            java: java()?,
        })
    }

    /// The program `name` of Java's.
    fn java(&self, name: &str) -> Command {
        Command::new(self.java.join("bin").join(name))
    }

    /// A tool of the SDK that is written in Java.
    fn tool(&self, archive: &str) -> PathBuf {
        self.tools.join("lib").join(archive)
    }
}

/// The folder of a Java that can compile: what `JAVA_HOME` names, the
/// system's, the one in `PATH`, or that of Android Studio.
fn java() -> Result<PathBuf, String> {
    let is_whole = |home: &PathBuf| {
        let has = |name| home.join("bin").join(name).is_file();
        has("java") && has("javac") && has("keytool")
    };
    if let Some(named) = std::env::var_os("JAVA_HOME").map(PathBuf::from) {
        return Some(named).filter(is_whole).ok_or_else(|| {
            "JAVA_HOME names a folder without `bin/javac`; point it at a JDK, which has the \
             compiler, or leave it out"
                .to_string()
        });
    }
    let system = || {
        let output = Command::new("/usr/libexec/java_home").output().ok()?;
        let path = String::from_utf8(output.stdout).ok()?;
        output.status.success().then(|| PathBuf::from(path.trim()))
    };
    // That of a Mac without Java only says that there is none.
    let in_path = || {
        let javac = crate::native::in_path("javac")?.canonicalize().ok()?;
        let bin = javac.parent()?;
        (bin != Path::new("/usr/bin")).then(|| bin.parent().map(Path::to_path_buf))?
    };
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let studios = [
        PathBuf::from("/Applications/Android Studio.app/Contents/jbr/Contents/Home"),
        home.join("Applications/Android Studio.app/Contents/jbr/Contents/Home"),
        PathBuf::from("/opt/android-studio/jbr"),
        home.join("android-studio/jbr"),
    ];
    let found = (system().filter(is_whole))
        .or_else(|| in_path().filter(is_whole))
        .or_else(|| studios.into_iter().find(is_whole));
    found.ok_or_else(|| {
        "an app for Android needs Java, and there is none here; install Android Studio, which \
         has one, or a JDK, and set JAVA_HOME to its folder"
            .to_string()
    })
}

/// What an app for Android has besides the files of the package.
pub(crate) struct Apk {
    kit: Kit,
    /// Each file of Java: its place in the folder `android/`, and where it is.
    sources: Vec<(PathBuf, PathBuf)>,
    /// `sh.hex.game.Main`.
    main: String,
    /// Where the program is linked, as a library that the app loads.
    pub(crate) library: PathBuf,
}

impl Apk {
    /// That of the crate in `folder`, which starts the app.
    pub(crate) fn read(folder: &Path, library: PathBuf) -> Result<Apk, String> {
        let java = folder.join("android");
        let mut sources = Vec::new();
        if java.is_dir() {
            for name in list(&java)? {
                walk(&java, Path::new(&name), &mut sources)?;
            }
        }
        sources.retain(|(path, _)| path.extension().is_some_and(|ext| ext == "java"));
        Ok(Apk {
            main: main_class(&java, &sources)?,
            kit: Kit::find()?,
            sources,
            library,
        })
    }

    /// What the app is made of, for the next build to see whether it changed.
    pub(crate) fn inputs(&self) -> impl Iterator<Item = &Path> {
        let sources = self.sources.iter().map(|(_, source)| source);
        (sources.chain([&self.kit.platform, &self.kit.tools])).map(PathBuf::as_path)
    }

    /// Makes `app` of the linked program. `cache` keeps the compiled Java.
    pub(crate) fn make(
        &self,
        app: &App,
        target: Target,
        release: bool,
        cache: &Path,
    ) -> Result<(), String> {
        let work = crate::cli::TempDir::new("hex-apk")
            .map_err(|e| format!("cannot make a temporary folder: {}", io_text(&e)))?;
        let work = work.path();
        let mut entries = self.resources(app.decl, app.icon.as_deref(), release, work)?;
        let dex = self.compiled(cache)?;
        for name in list(&dex)? {
            entries.push((PathBuf::from(&name), dex.join(&name)));
        }
        let abi = match target.arch {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "arm64-v8a",
        };
        let library = Path::new("lib").join(abi).join("libmain.so");
        entries.push((library, self.library.clone()));
        for (path, source) in &app.files {
            entries.push((Path::new("assets").join(path), source.clone()));
        }
        let plain = work.join("plain.apk");
        write_zip(&entries, &plain)?;
        self.sign(&plain, &app.made)
    }

    /// The manifest and the icon as Android reads them, which are not text.
    fn resources(
        &self,
        decl: &AppDecl,
        icon: Option<&Path>,
        release: bool,
        work: &Path,
    ) -> Result<Vec<(PathBuf, PathBuf)>, String> {
        let aapt = || Command::new(self.kit.tools.join("aapt2"));
        let texts = work.join("AndroidManifest.xml");
        let made = work.join("made");
        write(&texts, &manifest(decl, &self.main, release))?;
        std::fs::create_dir_all(&made).map_err(|e| failed("make", &made, e))?;
        let mut link = aapt();
        link.arg("link").arg("-I").arg(&self.kit.platform);
        link.arg("--manifest").arg(&texts);
        link.arg("--output-to-dir").arg("-o").arg(&made);
        if let Some(icon) = icon {
            let picture = work.join("res/drawable-nodpi/picture.png");
            let shape = work.join("res/mipmap-anydpi/icon.xml");
            copy(icon, &picture)?;
            write(&shape, ICON)?;
            let mut compile = aapt();
            compile.arg("compile").arg("-o").arg(work);
            run(compile.args([&picture, &shape]), "make the icon of the app")?;
            link.arg(work.join("drawable-nodpi_picture.png.flat"));
            link.arg(work.join("mipmap-anydpi_icon.xml.flat"));
        }
        run(&mut link, "make the manifest of the app")?;
        let mut entries = Vec::new();
        for name in list(&made)? {
            walk(&made, Path::new(&name), &mut entries)?;
        }
        Ok(entries)
    }

    /// The folder with what is compiled of the Java, which takes a second or
    /// two and hardly ever changes.
    fn compiled(&self, cache: &Path) -> Result<PathBuf, String> {
        let mut key = format!("{:?}", (&self.kit.tools, &self.kit.platform));
        for (path, source) in &self.sources {
            let text = std::fs::read(source).map_err(|e| failed("read", source, e))?;
            let _ = write!(key, "{path:?} {}", fresh::hash(&text));
        }
        let made = cache.join(format!("java-{}", &fresh::hash(key.as_bytes())[..16]));
        if made.join("classes.dex").is_file() {
            return Ok(made);
        }
        std::fs::create_dir_all(cache).map_err(|e| failed("make", cache, e))?;
        // Beside its place, which it takes when it is whole.
        let work = cache.join(format!("java-{}.partial", std::process::id()));
        let result = self.compile(&work);
        if result.is_ok() {
            let _ = std::fs::rename(work.join("dex"), &made);
        }
        let _ = std::fs::remove_dir_all(&work);
        result.map(|()| made)
    }

    fn compile(&self, work: &Path) -> Result<(), String> {
        let (classes, dex) = (work.join("classes"), work.join("dex"));
        for folder in [&classes, &dex] {
            std::fs::create_dir_all(folder).map_err(|e| failed("make", folder, e))?;
        }
        let mut javac = self.kit.java("javac");
        javac.args(["--release", "11", "-encoding", "UTF-8", "-nowarn"]);
        javac.arg("-cp").arg(&self.kit.platform);
        javac.arg("-d").arg(&classes);
        javac.args(self.sources.iter().map(|(_, source)| source));
        run(&mut javac, "compile the Java of the app")?;
        let mut files = Vec::new();
        for name in list(&classes)? {
            walk(&classes, Path::new(&name), &mut files)?;
        }
        let mut d8 = self.kit.java("java");
        d8.arg("-cp").arg(self.kit.tool("d8.jar"));
        d8.args([
            "com.android.tools.r8.D8",
            "--release",
            "--min-api",
            OLDEST_ANDROID,
        ]);
        d8.arg("--lib").arg(&self.kit.platform);
        d8.arg("--output").arg(&dex);
        d8.args(files.iter().map(|(_, source)| source));
        run(&mut d8, "compile the Java of the app")
    }

    /// Signs the app with the key that every tool of Android uses for apps
    /// that are not published, so one replaces another on a phone.
    fn sign(&self, app: &Path, output: &Path) -> Result<(), String> {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let key = home.join(".android").join("debug.keystore");
        if !key.is_file() {
            self.make_key(&key)?;
        }
        // Beside its place, so a build that fails leaves what was there.
        let mut partial = output.as_os_str().to_owned();
        partial.push(".partial");
        let partial = PathBuf::from(partial);
        let mut signer = self.kit.java("java");
        signer.arg("-jar").arg(self.kit.tool("apksigner.jar"));
        signer.arg("sign").arg("--ks").arg(&key);
        signer.args(["--ks-key-alias", KEY, "--ks-pass", "pass:android"]);
        signer.args([
            "--key-pass",
            "pass:android",
            "--v4-signing-enabled",
            "false",
        ]);
        signer.arg("--out").arg(&partial).arg(app);
        let result = run(&mut signer, "sign the app").and_then(|()| {
            std::fs::rename(&partial, output).map_err(|e| failed("write", output, e))
        });
        if result.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
        result
    }

    fn make_key(&self, key: &Path) -> Result<(), String> {
        let folder = key.parent().unwrap_or(key);
        std::fs::create_dir_all(folder).map_err(|e| failed("make", folder, e))?;
        let partial = folder.join(format!("debug.keystore.{}", std::process::id()));
        let mut keytool = self.kit.java("keytool");
        keytool.args(["-genkeypair", "-alias", KEY, "-storepass", "android"]);
        keytool.args(["-keypass", "android", "-keyalg", "RSA", "-keysize", "2048"]);
        keytool.args(["-validity", "10950", "-dname"]);
        keytool.arg("CN=Android Debug,O=Android,C=US");
        keytool.arg("-keystore").arg(&partial);
        run(&mut keytool, "make a key to sign the app with")?;
        std::fs::rename(&partial, key).map_err(|e| failed("write", key, e))
    }
}

/// The name of the key in its file.
const KEY: &str = "androiddebugkey";

/// The class of the one `Main.java`, which its folders name.
fn main_class(java: &Path, sources: &[(PathBuf, PathBuf)]) -> Result<String, String> {
    let mains: Vec<&PathBuf> = (sources.iter().map(|(path, _)| path))
        .filter(|path| path.file_name().is_some_and(|name| name == "Main.java"))
        .collect();
    let example = "as `sh/hex/game/Main.java` with the class `sh.hex.game.Main`";
    match mains[..] {
        [main] if main.components().count() > 1 => {
            let class = main.with_extension("");
            let parts = class
                .components()
                .map(|part| part.as_os_str().to_string_lossy());
            Ok(parts.collect::<Vec<_>>().join("."))
        }
        [_] => Err(format!(
            "`{}` is in no package, and Android opens no such class; put it in folders, {example}",
            java.join("Main.java").display()
        )),
        [] => Err(format!(
            "an app for Android begins in Java, and `{}` has no `Main.java`: an activity in the \
             folders of its package, {example}, which calls `hex_start_app`",
            java.display()
        )),
        [first, second, ..] => Err(format!(
            "`{}` has two files `Main.java`, and the app begins in one; rename `{}` or `{}`",
            java.display(),
            first.display(),
            second.display()
        )),
    }
}

/// The icon: the picture of `[app]` where a phone shows the middle, 72 of 108
/// parts, of which it cuts a circle or whatever shape its maker likes. A
/// little more, so that no edge shows.
const ICON: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@android:color/white"/>
    <foreground>
        <inset android:drawable="@drawable/picture" android:inset="16.5%"/>
    </foreground>
</adaptive-icon>
"#;

/// What an app may be told about without being started anew.
const TOLD: &str = "layoutDirection|locale|grammaticalGender|fontScale|fontWeightAdjustment|\
                    orientation|uiMode|screenLayout|screenSize|smallestScreenSize|density|\
                    keyboard|keyboardHidden|navigation";

/// The id on Android, which knows no `-`; or why there is none.
pub(crate) fn id(decl: &AppDecl) -> Result<String, String> {
    let id = decl.id.replace('-', "_");
    if id
        .split('.')
        .all(|part| part.starts_with(|c: char| c.is_ascii_alphabetic()))
    {
        return Ok(id);
    }
    Err(format!(
        "`[app]` has the id `{}`, and on Android each part of it begins with a letter; give the \
         app another `id`",
        decl.id
    ))
}

/// `AndroidManifest.xml`: what Android wants to know of an app.
fn manifest(decl: &AppDecl, main: &str, release: bool) -> String {
    let id = id(decl).unwrap_or_else(|_| decl.id.clone());
    let orientation = match decl.orientation {
        Some(Orientation::Portrait) => "portrait",
        // Either side up.
        Some(Orientation::Landscape) => "sensorLandscape",
        None => "fullUser",
    };
    let mut app = format!("android:label=\"{}\"", escape(&decl.name));
    if decl.icon.is_some() {
        app.push_str(" android:icon=\"@mipmap/icon\"");
    }
    if !release {
        app.push_str(" android:debuggable=\"true\"");
    }
    // Else a tablet turns the app as it likes.
    let held = match decl.orientation {
        Some(_) => {
            "        <property android:name=\"android.window.PROPERTY_COMPAT_ALLOW_RESTRICTED_\
             RESIZABILITY\" android:value=\"true\"/>\n"
        }
        None => "",
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{id}" android:versionCode="{code}" android:versionName="{version}">
    <uses-sdk android:minSdkVersion="{OLDEST_ANDROID}" android:targetSdkVersion="{RULES}"/>
    <uses-permission android:name="android.permission.INTERNET"/>
    <uses-permission android:name="android.permission.VIBRATE"/>
    <uses-feature android:name="android.hardware.touchscreen" android:required="false"/>
    <application {app} android:extractNativeLibs="false" android:enableOnBackInvokedCallback="false" android:theme="@android:style/Theme.NoTitleBar.Fullscreen">
{held}        <activity android:name="{main}" android:exported="true" android:launchMode="singleInstance" android:alwaysRetainTaskState="true" android:screenOrientation="{orientation}" android:configChanges="{TOLD}">
            <intent-filter>
                <action android:name="android.intent.action.MAIN"/>
                <category android:name="android.intent.category.LAUNCHER"/>
            </intent-filter>
        </activity>
    </application>
</manifest>
"#,
        code = code(&decl.version),
        version = escape(&decl.version),
    )
}

/// The number by which Android tells a newer version from an older one:
/// 1002003 of `1.2.3`.
fn code(version: &str) -> u64 {
    let numbers = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts = numbers.split('.').map(|part| part.parse().unwrap_or(0u64));
    let mut next = || parts.next().unwrap_or(0).min(9_999_999);
    let code = next() * 1_000_000 + next() * 1_000 + next();
    // Of a greater one Google Play takes nothing.
    code.clamp(1, 2_100_000_000)
}

/// `text` as the value of an attribute, where a first `@` or `?` would name
/// something else.
fn escape(text: &str) -> String {
    let marked = match text.starts_with(['@', '?']) {
        true => format!("\\{text}"),
        false => text.to_string(),
    };
    crate::app::escape(&marked).replace('"', "&quot;")
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| failed("make", folder, e))?;
    }
    std::fs::write(path, text).map_err(|e| failed("write", path, e))
}

/// Writes the files `entries`, each with its path in it, as a zip without
/// compression. Android loads a library and reads its resources where they
/// are in the file, if they begin at a multiple of what it asks for: 16 KB,
/// the largest page of memory, and 4 bytes.
fn write_zip(entries: &[(PathBuf, PathBuf)], output: &Path) -> Result<(), String> {
    use std::io::Write;
    let too_large = || "the app is larger than 4 GB, and Android takes no such file".to_string();
    let file = std::fs::File::create(output).map_err(|e| failed("write", output, e))?;
    let mut file = std::io::BufWriter::new(file);
    let mut put = |bytes: &[u8]| (file.write_all(bytes)).map_err(|e| failed("write", output, e));
    let (mut at, mut directory) = (0u32, Vec::new());
    for (path, source) in entries {
        let name = (path.to_str()).ok_or_else(|| {
            format!(
                "`{}` cannot go into an app: its name is not text",
                path.display()
            )
        })?;
        let data = std::fs::read(source).map_err(|e| failed("read", source, e))?;
        let size = u32::try_from(data.len()).map_err(|_| too_large())?;
        let mut sum = flate2::Crc::new();
        sum.update(&data);
        let align: u32 = match name.ends_with(".so") {
            true => 16384,
            false => 4,
        };
        // What is the same in both places a file is listed at: UTF-8, stored,
        // of 1980, its sum, its size twice, and how long its name is.
        let mut common = Vec::new();
        for number in [10u16, 0x800, 0, 0, 0x21] {
            common.extend(number.to_le_bytes());
        }
        for number in [sum.sum(), size, size] {
            common.extend(number.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        // A field that says how the data is aligned, and is as long as that
        // takes.
        let start = at.checked_add(30 + name.len() as u32 + 6);
        let start = start.ok_or_else(too_large)?;
        let gap = (align - start % align) % align;
        let mut header = b"PK\x03\x04".to_vec();
        header.extend(&common);
        for number in [6 + gap as u16, 0xd935, 2 + gap as u16, align as u16] {
            // The first is that of all fields, before the name.
            header.extend(number.to_le_bytes());
            if header.len() == 30 {
                header.extend(name.as_bytes());
            }
        }
        header.resize(header.len() + gap as usize, 0);
        put(&header)?;
        put(&data)?;

        directory.extend(b"PK\x01\x02");
        directory.extend(10u16.to_le_bytes());
        directory.extend(&common);
        // No fields, no comment, on the first disk, and no attributes.
        directory.extend([0; 12]);
        directory.extend(at.to_le_bytes());
        directory.extend(name.as_bytes());
        let end = (start + gap).checked_add(size);
        at = end.ok_or_else(too_large)?;
    }
    let count = u16::try_from(entries.len())
        .map_err(|_| "an app for Android has 65535 files at most".to_string())?;
    put(&directory)?;
    let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
    end.extend(count.to_le_bytes());
    end.extend(count.to_le_bytes());
    end.extend((directory.len() as u32).to_le_bytes());
    end.extend(at.to_le_bytes());
    end.extend([0; 2]);
    put(&end)?;
    file.flush().map_err(|e| failed("write", output, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(id: &str, name: &str) -> AppDecl {
        AppDecl {
            id: id.to_string(),
            name: name.to_string(),
            icon: None,
            orientation: None,
            files: Vec::new(),
            version: "0.2.0-pre.1".to_string(),
        }
    }

    #[test]
    fn what_android_is_told() {
        let main = "sh.hex.game.Main";
        let plain = manifest(&decl("sh.hex.hills", "Hills"), main, false);
        let held = AppDecl {
            icon: Some("icon.png".to_string()),
            orientation: Some(Orientation::Landscape),
            ..decl("sh.hex.my-hills", "@Rock & \"<Roll>\"")
        };
        let held = manifest(&held, main, true);
        insta::assert_snapshot!(format!("{plain}\n{held}"));
    }

    #[test]
    fn an_id_for_android() {
        assert_eq!(id(&decl("sh.hex.my-hills", "")).unwrap(), "sh.hex.my_hills");
        let message = id(&decl("sh.hex.2048", "")).unwrap_err();
        assert!(message.contains("begins with a letter"), "{message}");
    }

    #[test]
    fn newer_versions_have_greater_numbers() {
        let codes = [
            "0.0.0",
            "0.1.0",
            "0.1.2",
            "1.0.0-pre.1",
            "1.2.3+4",
            "9999.0.0",
        ]
        .map(code);
        assert_eq!(codes, [1, 1000, 1002, 1_000_000, 1_002_003, 2_100_000_000]);
    }

    #[test]
    fn where_the_app_begins() {
        let files = |paths: &[&str]| {
            let paths = paths
                .iter()
                .map(|path| (PathBuf::from(path), PathBuf::new()));
            main_class(Path::new("rust/android"), &paths.collect::<Vec<_>>())
        };
        let library = "org/libsdl/app/SDL.java";
        let one = files(&[library, "sh/hex/game/Main.java"]);
        assert_eq!(one.unwrap(), "sh.hex.game.Main");
        let none = files(&[library]).unwrap_err();
        assert!(none.contains("has no `Main.java`"), "{none}");
        let alone = files(&["Main.java"]).unwrap_err();
        assert!(alone.contains("is in no package"), "{alone}");
        let two = files(&["a/Main.java", "b/Main.java"]).unwrap_err();
        assert!(two.contains("`a/Main.java` or `b/Main.java`"), "{two}");
    }

    #[test]
    fn a_zip_whose_libraries_begin_at_a_page() {
        let dir = crate::cli::TempDir::new("hex-zip").unwrap();
        let mut entries = Vec::new();
        for (name, data) in [
            ("a.txt", b"one".to_vec()),
            ("lib/x/libmain.so", vec![7; 100]),
            ("assets/h\u{e9}.txt", Vec::new()),
            ("lib/x/z.so", vec![9; 20_000]),
        ] {
            let source = dir.path().join(entries.len().to_string());
            std::fs::write(&source, data).unwrap();
            entries.push((PathBuf::from(name), source));
        }
        let path = dir.path().join("all.zip");
        write_zip(&entries, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let number = |at: usize, long: usize| {
            let bytes = &bytes[at..at + long];
            bytes
                .iter()
                .rev()
                .fold(0, |all, byte| all << 8 | usize::from(*byte))
        };
        // From its end, as a reader finds its way.
        let end = bytes.len() - 22;
        assert_eq!((number(end, 4), number(end + 10, 2)), (0x0605_4b50, 4));
        let mut at = number(end + 16, 4);
        assert_eq!(at + number(end + 12, 4), end);
        for (path, source) in &entries {
            assert_eq!(number(at, 4), 0x0201_4b50);
            let long = number(at + 28, 2);
            assert_eq!(
                &bytes[at + 46..at + 46 + long],
                path.to_str().unwrap().as_bytes()
            );
            let head = number(at + 42, 4);
            assert_eq!(number(head, 4), 0x0403_4b50);
            assert_eq!(bytes[head + 6..head + 28], bytes[at + 8..at + 30]);
            let data = head + 30 + long + number(head + 28, 2);
            let is_library = path.extension().is_some_and(|ext| ext == "so");
            assert_eq!(data % if is_library { 16384 } else { 4 }, 0);
            let wanted = std::fs::read(source).unwrap();
            assert_eq!(bytes[data..data + number(at + 24, 4)], wanted[..]);
            let mut sum = flate2::Crc::new();
            sum.update(&wanted);
            assert_eq!(number(at + 16, 4), sum.sum() as usize);
            at += 46 + long;
        }
    }
}
