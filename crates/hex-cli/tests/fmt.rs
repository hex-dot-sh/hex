//! `hex fmt` on files and directories (T53).

use std::path::PathBuf;
use std::process::{Command, Output};

fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-fmt-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hex_fmt(dir: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("fmt")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("hex runs")
}

#[test]
fn formats_files_in_place() {
    let dir = workdir("files");
    std::fs::create_dir_all(dir.join("src/.hidden")).unwrap();
    std::fs::write(dir.join("a.hex"), "let  a=1+2\n").unwrap();
    std::fs::write(dir.join("src/b.hex"), "let b = (x)=>x\n").unwrap();
    std::fs::write(
        dir.join("src/b.test.hex"),
        "let  testB=()=>Test.equal(b(1),1)\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/.hidden/c.hex"), "let  c=1\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "let  d=1\n").unwrap();

    // A file, then the working directory.
    let out = hex_fmt(&dir, &["a.hex"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("a.hex")).unwrap(),
        "let a = 1 + 2\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("src/b.hex")).unwrap(),
        "let b = (x)=>x\n"
    );
    let out = hex_fmt(&dir, &[]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"");
    assert_eq!(
        std::fs::read_to_string(dir.join("src/b.hex")).unwrap(),
        "let b = x => x\n"
    );
    // A test file is a `.hex` file as any other.
    assert_eq!(
        std::fs::read_to_string(dir.join("src/b.test.hex")).unwrap(),
        "let testB = () => Test.equal(b(1), 1)\n"
    );
    // Hidden directories and other files are left alone.
    assert_eq!(
        std::fs::read_to_string(dir.join("src/.hidden/c.hex")).unwrap(),
        "let  c=1\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
        "let  d=1\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_with_errors_is_left_alone() {
    let dir = workdir("errors");
    std::fs::write(dir.join("bad.hex"), "let = 1\n").unwrap();
    std::fs::write(dir.join("good.hex"), "let  g=1\n").unwrap();
    let out = hex_fmt(&dir, &["bad.hex", "good.hex"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("bad.hex:1:"), "{stderr}");
    assert!(
        stderr.contains("`bad.hex` was not formatted (1 error)"),
        "{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("bad.hex")).unwrap(),
        "let = 1\n"
    );
    // The other files are still formatted.
    assert_eq!(
        std::fs::read_to_string(dir.join("good.hex")).unwrap(),
        "let g = 1\n"
    );

    let out = hex_fmt(&dir, &["--check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("has no options"));
    let _ = std::fs::remove_dir_all(&dir);
}
