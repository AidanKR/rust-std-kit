//! Runs every case of the official yaml-test-suite (data branch) through the parser.
//!
//! The suite is not committed; it lives in `<workspace>/.refs/yaml-test-suite`
//! (override with `YAML_TEST_SUITE=<dir>`). A missing suite fails the test
//! unless `STDKIT_SKIP_SUITE=1` is set, so a pass always means the suite ran.

use std::fs;
use std::path::{Path, PathBuf};

/// Cases this crate fails on purpose or has not fixed yet: (id, reason).
const KNOWN_FAILURES: &[(&str, &str)] = &[];

fn suite_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("YAML_TEST_SUITE") {
        return Some(d.into());
    }
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs/yaml-test-suite");
    if d.is_dir() {
        return Some(d);
    }
    assert!(std::env::var_os("STDKIT_SKIP_SUITE").is_some(), "yaml-test-suite not found at {d:?} (set STDKIT_SKIP_SUITE=1 to skip)");
    None
}

fn cases(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for e in fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !p.is_dir() || name.starts_with('.') || name == "name" || name == "tags" {
            continue;
        }
        if p.join("in.yaml").exists() {
            out.push((name, p));
        } else {
            for s in fs::read_dir(&p).unwrap() {
                let sp = s.unwrap().path();
                if sp.join("in.yaml").exists() {
                    out.push((format!("{name}/{}", sp.file_name().unwrap().to_string_lossy()), sp));
                }
            }
        }
    }
    out.sort();
    out
}

/// Returns None on pass, Some(reason) on failure.
fn run_case(dir: &Path) -> Option<String> {
    let input = fs::read_to_string(dir.join("in.yaml")).unwrap();
    let expect_error = dir.join("error").exists();
    let result = std::panic::catch_unwind(|| stdkit_yaml::parse_events(&input));
    let result = match result {
        Ok(r) => r,
        Err(_) => return Some("panic".into()),
    };
    match (expect_error, result) {
        (true, Ok(_)) => Some("accepted invalid input".into()),
        (true, Err(_)) => None,
        (false, Err(e)) => Some(format!("rejected valid input: {e}")),
        (false, Ok(events)) => {
            let want = fs::read_to_string(dir.join("test.event")).unwrap();
            let want: Vec<&str> = want.lines().collect();
            let got: Vec<String> = events.iter().map(|e| e.to_test_event()).collect();
            if got == want {
                None
            } else {
                let i = got.iter().zip(&want).position(|(g, w)| g != w).unwrap_or(got.len().min(want.len()));
                Some(format!("event {i}: got {:?}, want {:?}", got.get(i), want.get(i)))
            }
        }
    }
}

#[test]
fn yaml_test_suite_events() {
    let Some(root) = suite_dir() else { return };
    let all = cases(&root);
    assert!(all.len() > 300, "suite looks incomplete: {} cases", all.len());
    let mut unexpected = Vec::new();
    let mut failed = 0;
    for (id, dir) in &all {
        if std::env::var_os("SUITE_TRACE").is_some() {
            eprintln!("RUN {id}");
        }
        if let Some(reason) = run_case(dir) {
            failed += 1;
            if !KNOWN_FAILURES.iter().any(|(k, _)| k == id) {
                unexpected.push(format!("{id}: {reason}"));
            }
        }
    }
    eprintln!("yaml-test-suite: {} / {} passed", all.len() - failed, all.len());
    for line in &unexpected {
        eprintln!("FAIL {line}");
    }
    assert!(unexpected.is_empty(), "{} unexpected failures", unexpected.len());
}
