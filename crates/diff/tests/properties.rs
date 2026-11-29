//! Round trips on random texts with repeated lines, and the apply rules on small cases.

use stdkit_diff::{apply, apply_file, diff, parse, unified_diff, ApplyOptions, DiffOptions, Error, Reject};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n.max(1)
    }
}

fn random_text(r: &mut Rng) -> String {
    let n = r.below(14);
    let mut s: String = (0..n).map(|_| format!("{}\n", ["a", "b", "c", "", "  d", "}"][r.below(6) as usize])).collect();
    if !s.is_empty() && r.below(3) == 0 {
        s.pop();
    }
    s
}

#[test]
fn round_trip_with_repeated_lines_and_missing_final_newline() {
    let mut r = Rng(7);
    for _ in 0..5000 {
        let (a, b) = (random_text(&mut r), random_text(&mut r));
        for context in [0, 1, 3] {
            let d = unified_diff(&a, &b, &DiffOptions { context, ..Default::default() });
            if a == b {
                assert_eq!(d, "");
                continue;
            }
            let f = &parse(&d).unwrap()[0];
            let strict = apply_file(&a, f, &ApplyOptions { fuzzy: false }).unwrap();
            assert_eq!(strict.text, b, "context {context}\n{a:?}\n{b:?}\n{d}");
            assert_eq!(apply(&a, &d).unwrap(), b, "context {context}\n{a:?}\n{b:?}\n{d}");
        }
    }
}

#[test]
fn already_applied_is_reported() {
    let d = diff("a\nb\nc\n", "a\nB\nc\n");
    assert_eq!(apply("a\nB\nc\n", &d), Err(Error::Apply(stdkit_diff::ApplyError { hunk: 1, reason: Reject::AlreadyApplied })));
}

#[test]
fn crlf_file_with_lf_diff() {
    let d = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";
    assert_eq!(apply("a\r\nb\r\nc\r\n", d).unwrap(), "a\r\nB\r\nc\r\n");
}

#[test]
fn repeated_block_without_line_numbers_is_refused() {
    let text = "x\n}\ny\n}\n";
    assert_eq!(apply(text, "@@ @@\n-}\n+};\n").unwrap_err().to_string(), "hunk 1: fits more than one place");
    // with the line number it is clear
    assert_eq!(apply(text, "@@ -4 +4 @@\n-}\n+};\n").unwrap(), "x\n}\ny\n};\n");
}

#[test]
fn missing_and_changed_context() {
    let text = "fn f() {\n    let a = 1;\n    let b = 2;\n    let c = 3;\n    a + b + c\n}\n";
    // `let b` left out, `let a` misspelled: the deleted line decides.
    let d = "@@ -1,5 +1,5 @@\n fn f() {\n     let a = 10;\n-    let c = 3;\n+    let c = 30;\n     a + b + c\n";
    assert_eq!(apply(text, d).unwrap(), text.replace("c = 3;", "c = 30;"));
}

#[test]
fn multi_file_needs_apply_file() {
    let d = "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n--- a/y\n+++ b/y\n@@ -1 +1 @@\n-c\n+d\n";
    assert_eq!(apply("a\n", d), Err(Error::MultipleFiles(2)));
    let files = parse(d).unwrap();
    assert_eq!(files.iter().map(|f| f.path().unwrap()).collect::<Vec<_>>(), ["x", "y"]);
}

#[test]
fn new_and_deleted_files() {
    assert_eq!(apply("", &diff("", "x\ny\n")).unwrap(), "x\ny\n");
    assert_eq!(apply("x\ny\n", &diff("x\ny\n", "")).unwrap(), "");
}
