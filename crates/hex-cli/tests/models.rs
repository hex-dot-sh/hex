//! The design models of `models/` (D342, `docs/plan-model.md`): each is a
//! package whose checks run `Formal.verify` on a design of Hex itself, such
//! as the lock of a `Shared` cell. Every model passes `hex test` as it is
//! written. Debug builds only: a model checks a design, not the code a
//! backend makes.

use std::path::Path;
use std::process::Command;
use std::sync::Once;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

/// Copies the package `from` to `to`, without its `target` cache.
fn copy_package(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            copy_package(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

#[test]
fn every_model_passes() {
    // D342 (b): each package of `models/` passes `hex test`, with no leak,
    // and its checks explore every state of their world. The packages run
    // at the same time.
    runtime();
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
    let mut names: Vec<String> = std::fs::read_dir(&models)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("hex.toml").is_file())
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no model in {}", models.display());
    let runs: Vec<_> = names
        .into_iter()
        .map(|name| {
            let source = models.join(&name);
            std::thread::spawn(move || {
                let dir =
                    std::env::temp_dir().join(format!("hex-models-{}-{name}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                copy_package(&source, &dir);
                let output = Command::new(env!("CARGO_BIN_EXE_hex"))
                    .arg("test")
                    .current_dir(&dir)
                    .env("HEX_LEAK_CHECK", "1")
                    .output()
                    .unwrap();
                let _ = std::fs::remove_dir_all(&dir);
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert_eq!(stderr, "", "{name}");
                assert!(output.status.success(), "{name}: {stdout}");
                assert!(
                    stdout.contains("Formal.verify checked every reachable state"),
                    "{name} has no complete model check: {stdout}"
                );
                assert!(!stdout.contains("Not complete"), "{name}: {stdout}");
            })
        })
        .collect();
    for run in runs {
        run.join().unwrap();
    }
}
