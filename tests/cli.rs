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
    // Without a declaration the queues stay alphabetical, with shelve last.
    let names = ["bench", "conservator", "isolate", "withdraw", "shelve"];
    assert!(
        names
            .map(|q| out.find(&format!("== {q} ")).unwrap())
            .is_sorted()
    );
}

#[test]
fn queue_order_applies_to_all_reports() {
    let dir = std::env::temp_dir().join(format!("sickbay-queues-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rules = dir.join("ordered.sb");
    let example = std::fs::read_to_string("examples/rules.sb").unwrap();
    std::fs::write(
        &rules,
        format!("queues \"withdraw\", \"unused\", \"shelve\", \"isolate\"\n{example}"),
    )
    .unwrap();
    let rules = rules.to_str().unwrap();
    let (_, err, code) = sickbay(&["check", rules]);
    assert_eq!(code, 0, "{err}");
    for format in ["text", "csv", "json"] {
        let (out, err, code) = sickbay(&["run", rules, "examples/returns.csv", "--format", format]);
        assert_eq!(code, 0, "{err}");
        assert!(!out.contains("unused"));
        // Declared queues first, then bench and conservator. Within a
        // queue priority still wins, with ties broken by book ID.
        let ids = [
            "B0021", "B0006", "B0001", "B0008", "B0011", "B0013", "B0012",
        ];
        let positions = ids.map(|id| out.find(id).unwrap());
        assert!(positions.is_sorted(), "{format}: {out}");
    }
    std::fs::remove_file(rules).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn runtime_errors_dont_hide_the_rest() {
    let dir = std::env::temp_dir().join("sickbay-test-runtime");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("typo.sb");
    std::fs::write(
        &f,
        "rule \"x\" { when sevrity > 1 stop }\nrule \"y\" { set queue = \"ok\" }\n",
    )
    .unwrap();
    let (out, err, code) = sickbay(&["run", f.to_str().unwrap(), "examples/returns.csv"]);
    assert_eq!(code, 1);
    assert!(err.contains("unknown name 'sevrity'"));
    assert!(err.contains("+16 more"));
    assert!(out.contains("0 books"));
}

#[test]
fn year_changes_age() {
    let dir = std::env::temp_dir().join("sickbay-test-year");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("age.sb");
    std::fs::write(&f, "rule \"old\" { when age >= 100 set queue = \"old\" }\n").unwrap();
    let (out, _, _) = sickbay(&["run", f.to_str().unwrap(), "examples/returns.csv"]);
    assert!(out.contains("== old (4) =="));
    let (out, _, _) = sickbay(&[
        "run",
        f.to_str().unwrap(),
        "examples/returns.csv",
        "--year",
        "2040",
    ]);
    assert!(out.contains("== old (5) =="));
}

#[test]
fn check_reports_problems_with_exit_code() {
    let (out, _, code) = sickbay(&["check", "examples/rules.sb"]);
    assert_eq!(code, 0);
    assert!(out.contains("0 errors, 0 warnings"));

    let dir = std::env::temp_dir().join("sickbay-test-check");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("bad.sb");
    std::fs::write(&f, "rule \"x\" {\n  when sevrity > 1\n  stop\n}\n").unwrap();
    let (out, _, code) = sickbay(&["check", f.to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(out.contains("bad.sb:2: error: unknown name 'sevrity'"));
}

#[test]
fn check_warnings_alone_exit_zero() {
    let dir = std::env::temp_dir().join("sickbay-test-warn");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("warn.sb");
    std::fs::write(&f, "let spare = 1\nrule \"x\" { stop }\n").unwrap();
    let (out, _, code) = sickbay(&["check", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(out.contains("warn.sb:1: warning: let 'spare' is never used"));
}

#[test]
fn why_shows_trace() {
    let (out, _, code) = sickbay(&["why", "examples/rules.sb", "examples/returns.csv", "b0021"]);
    assert_eq!(code, 0);
    assert!(out.contains("Word Processing Made Easy"));
    assert!(out.contains("rule \"wet or mouldy goes to isolation first\": skipped"));
    assert!(out.contains("  queue: shelve -> bench"));
    assert!(out.contains("queue: bench -> withdraw"));
    assert!(out.contains("(stopped by rule \"not worth fixing\")"));
    assert!(out.contains("=> queue withdraw, priority 20, 0 min"));
}

#[test]
fn csv_and_json_output() {
    let (out, _, code) = sickbay(&[
        "run",
        "examples/rules.sb",
        "examples/returns.csv",
        "--format",
        "csv",
    ]);
    assert_eq!(code, 0);
    assert!(out.starts_with("id,title,queue,priority,minutes,tags,notes\n"));
    assert!(out.contains("\"Wild Swimming, Revised\",bench,35,30,"));
    assert_eq!(out.lines().count(), 22);

    let (out, _, _) = sickbay(&[
        "run",
        "examples/rules.sb",
        "examples/returns.csv",
        "--format",
        "json",
    ]);
    assert!(out.starts_with("[\n"));
    assert!(out.contains("\"id\": \"B0008\""));
    assert!(out.contains("\"queue\": \"withdraw\""));

    let (_, err, code) = sickbay(&[
        "run",
        "examples/rules.sb",
        "examples/returns.csv",
        "--format",
        "xml",
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown format"));
}

#[test]
fn why_unknown_book() {
    let (_, err, code) = sickbay(&["why", "examples/rules.sb", "examples/returns.csv", "B9999"]);
    assert_eq!(code, 2);
    assert!(err.contains("no book with id 'B9999'"));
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
