//! What `hex --version` prints (REL1).

use hex_codegen::target::Target;

/// The version, the commit and date it was built from, and the machine it
/// runs on: `hex 0.1.0 (abc1234 2026-12-02, aarch64-macos)`.
pub fn line() -> String {
    format(
        env!("CARGO_PKG_VERSION"),
        env!("HEX_BUILD_COMMIT"),
        env!("HEX_BUILD_DATE"),
        Target::host().name(),
    )
}

fn format(version: &str, commit: &str, date: &str, target: &str) -> String {
    let built = match (commit, date) {
        ("unknown", _) => "unknown".to_string(),
        (commit, "unknown") => commit.to_string(),
        (commit, date) => format!("{commit} {date}"),
    };
    format!("hex {version} ({built}, {target})")
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn the_line_names_the_build() {
        let lines = [
            format("0.1.0", "abc1234", "2026-12-02", "aarch64-macos"),
            format("0.1.0", "abc1234", "unknown", "x86_64-linux"),
            format("0.1.0", "unknown", "unknown", "x86_64-linux"),
        ];
        insta::assert_snapshot!(lines.join("\n"), @r"
        hex 0.1.0 (abc1234 2026-12-02, aarch64-macos)
        hex 0.1.0 (abc1234, x86_64-linux)
        hex 0.1.0 (unknown, x86_64-linux)
        ");
    }
}
