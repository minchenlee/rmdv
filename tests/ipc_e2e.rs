use std::process::Command;

#[test]
fn list_sections_subprocess_emits_json_array() {
    let exe = env!("CARGO_BIN_EXE_rmdv");
    let out = Command::new(exe)
        .args(["list-sections", "tests/fixtures/sections.md"])
        .output()
        .expect("spawn rmdv");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    let arr = v.as_array().expect("array");
    assert!(arr.iter().any(|s| s["path"] == "Foo/Install/Setup"));
    assert!(arr.iter().any(|s| s["path"] == "Foo/Usage/Setup"));
}

#[test]
fn list_sections_pretty_flag() {
    let exe = env!("CARGO_BIN_EXE_rmdv");
    let out = Command::new(exe)
        .args(["--pretty", "list-sections", "tests/fixtures/sections.md"])
        .output()
        .expect("spawn rmdv");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains('\n'), "pretty output should be multiline");
}

#[test]
fn export_subprocess_writes_html_from_stdin() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let exe = env!("CARGO_BIN_EXE_rmdv");
    let mut child = Command::new(exe)
        .args(["--offline", "export", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn rmdv export");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"# Piped\n\n![r](https://example.com/x.png)\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let html = String::from_utf8(out.stdout).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<title>Piped</title>"));
    assert!(!html.contains("<img src=\"https://"));
}

#[test]
fn export_subprocess_writes_beside_the_input() {
    let exe = env!("CARGO_BIN_EXE_rmdv");
    let dir = std::env::temp_dir().join(format!("rmdv-export-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let md = dir.join("note.md");
    std::fs::write(&md, "no heading here\n").unwrap();
    let out = std::process::Command::new(exe)
        .arg("export")
        .arg(&md)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let html = std::fs::read_to_string(dir.join("note.html")).unwrap();
    assert!(html.contains("<title>note</title>"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_refuses_to_overwrite_its_input_through_another_path() {
    let exe = env!("CARGO_BIN_EXE_rmdv");
    let dir = std::env::temp_dir().join(format!("rmdv-export-alias-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let md = dir.join("note.md");
    std::fs::write(&md, "# Keep me\n").unwrap();
    let alias = dir.join("sub").join("..").join("note.md");
    let out = std::process::Command::new(exe)
        .arg("export")
        .arg(&md)
        .arg("-o")
        .arg(&alias)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(std::fs::read_to_string(&md).unwrap(), "# Keep me\n");
    let _ = std::fs::remove_dir_all(&dir);
}
