//! The package `htmx` for tests (D387): its module, `src/htmx.hex`, at the
//! version Hex is tested with. It comes from GitHub once and stays in
//! `target/tmp`. A test puts it beside its program, which then has `Htmx`.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// The version, which `examples/` and the site use too.
const TAG: &str = "v0.0.1";

/// The text of `src/htmx.hex`.
pub fn source() -> &'static str {
    static SOURCE: OnceLock<String> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        let clone = kept.join(format!("htmx-{TAG}"));
        let module = clone.join("src/htmx.hex");
        // The file, not the folder: a cache of `target` may bring back the
        // folders of `tmp` without their files.
        if !module.exists() {
            // Beside it first: another test program may be doing the same.
            std::fs::create_dir_all(&kept).unwrap();
            let own = kept.join(format!("htmx-{TAG}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&own);
            let got = Command::new("git")
                .args(["-c", "advice.detachedHead=false", "clone", "--quiet"])
                .args(["--depth", "1", "--branch", TAG])
                .arg("https://github.com/hex-dot-sh/htmx")
                .arg(&own)
                // Not the repository the tests run in (a worktree's `.git`
                // does not exist in a container).
                .current_dir(&kept)
                .output()
                .expect("git runs");
            assert!(
                got.status.success(),
                "the package htmx: {}",
                String::from_utf8_lossy(&got.stderr)
            );
            // Only the module, in one step, over whatever is there.
            std::fs::create_dir_all(clone.join("src")).unwrap();
            std::fs::rename(own.join("src/htmx.hex"), &module).unwrap();
            let _ = std::fs::remove_dir_all(&own);
        }
        std::fs::read_to_string(module).unwrap()
    })
}
