//! Loads every valid yaml-test-suite case that has an `in.json` and compares
//! the documents with the JSON values (one per document).

use std::fs;
use std::path::{Path, PathBuf};

use stdkit_json::Value as Json;
use stdkit_yaml::Yaml;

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

fn case_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for e in fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !p.is_dir() || name.starts_with('.') || name == "name" || name == "tags" {
            continue;
        }
        let subs: Vec<PathBuf> = if p.join("in.yaml").exists() {
            vec![p.clone()]
        } else {
            fs::read_dir(&p).unwrap().map(|s| s.unwrap().path()).filter(|s| s.join("in.yaml").exists()).collect()
        };
        for s in subs {
            let id = if s == p { name.clone() } else { format!("{name}/{}", s.file_name().unwrap().to_string_lossy()) };
            if s.join("in.json").exists() && !s.join("error").exists() {
                out.push((id, s));
            }
        }
    }
    out.sort();
    out
}

/// Splits concatenated JSON texts (the suite writes one value per document).
fn split_json(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let start = i;
        let (mut depth, mut in_str, mut esc) = (0i32, false, false);
        while i < b.len() {
            let c = b[i];
            if in_str {
                if esc {
                    esc = false;
                } else if c == b'\\' {
                    esc = true;
                } else if c == b'"' {
                    in_str = false;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
            } else if c == b'"' {
                in_str = true;
            } else if c == b'[' || c == b'{' {
                depth += 1;
            } else if c == b']' || c == b'}' {
                depth -= 1;
                if depth == 0 {
                    i += 1;
                    break;
                }
            } else if depth == 0 && c.is_ascii_whitespace() {
                break;
            }
            i += 1;
        }
        out.push(&text[start..i]);
    }
    out
}

fn key_text(k: &Yaml) -> Option<String> {
    Some(match k.untagged() {
        Yaml::String(s) => s.clone(),
        Yaml::Int(i) => i.to_string(),
        Yaml::Bool(b) => b.to_string(),
        Yaml::Null => "null".into(),
        Yaml::Float(f) => f.to_string(),
        _ => return None,
    })
}

fn same(y: &Yaml, j: &Json) -> bool {
    match (y.untagged(), j) {
        (Yaml::Null, Json::Null) => true,
        (Yaml::Bool(a), Json::Bool(b)) => a == b,
        (Yaml::Int(_) | Yaml::Float(_), Json::Number(n)) => y.untagged().as_f64() == Some(n.as_f64()),
        (Yaml::String(a), Json::String(b)) => a == b,
        (Yaml::Seq(a), Json::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y)),
        (Yaml::Map(a), Json::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(k, v)| key_text(k).and_then(|k| b.get(&k)).is_some_and(|jv| same(v, jv)))
        }
        _ => false,
    }
}

#[test]
fn loaded_documents_match_in_json() {
    let Some(root) = suite_dir() else { return };
    let cases = case_dirs(&root);
    assert!(cases.len() > 250, "suite looks incomplete: {} cases", cases.len());
    let mut failed = Vec::new();
    for (id, dir) in &cases {
        let yaml = fs::read_to_string(dir.join("in.yaml")).unwrap();
        let json = fs::read_to_string(dir.join("in.json")).unwrap();
        let want: Vec<Json> = split_json(&json).into_iter().map(|t| stdkit_json::from_str(t).unwrap()).collect();
        let reason = match stdkit_yaml::load_all(&yaml) {
            Err(e) => Some(format!("load error: {e}")),
            Ok(docs) if docs.len() != want.len() => Some(format!("{} documents, want {}", docs.len(), want.len())),
            Ok(docs) => docs.iter().zip(&want).position(|(d, w)| !same(d, w)).map(|i| format!("document {i}: got {:?}, want {}", docs[i], want[i])),
        };
        if let Some(r) = reason
            && !KNOWN_FAILURES.iter().any(|(k, _)| k == id)
        {
            failed.push(format!("{id}: {r}"));
        }
    }
    eprintln!("in.json: {} / {} matched", cases.len() - failed.len(), cases.len());
    for f in &failed {
        eprintln!("FAIL {f}");
    }
    assert!(failed.is_empty(), "{} unexpected failures", failed.len());
}
