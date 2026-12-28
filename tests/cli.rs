use std::process::Command;

fn sickbay(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_sickbay"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn run_example_groups_by_queue() {
    let (out, _, code) = sickbay(&["run", "examples/rules.sb", "examples/returns.csv"]);
    assert_eq!(code, 0);
    assert!(out.contains("== isolate (4) =="));
    assert!(out.contains("== conservator (3) =="));
    assert!(out.contains("== withdraw (1) =="));
    assert!(out.contains("21 books"));
    // isolate comes before shelve
    assert!(out.find("== isolate").unwrap() < out.find("== shelve").unwrap());
}

#[test]
fn missing_file_is_an_error() {
    let (_, err, code) = sickbay(&["run", "nope.sb", "examples/returns.csv"]);
    assert_eq!(code, 2);
    assert!(err.contains("nope.sb"));
}

#[test]
fn syntax_error_shows_position() {
    let dir = std::env::temp_dir().join("sickbay-test-syntax");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("bad.sb");
    std::fs::write(&f, "rule \"x\" {\n  set = 1\n}\n").unwrap();
    let (_, err, code) = sickbay(&["run", f.to_str().unwrap(), "examples/returns.csv"]);
    assert_eq!(code, 2);
    assert!(err.contains("bad.sb:2:"));
}
