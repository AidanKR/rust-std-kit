//! Hostile inputs: long runs, deep regex nesting and impossible chunk sizes end
//! normally instead of overflowing the stack. Each check runs on a thread with a
//! 2 MiB stack (the std default for spawned threads).

use stdkit_split::{semchunk, CharacterSplitter};

fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(2 << 20).spawn(f).unwrap().join().unwrap();
}

#[test]
fn long_single_char_runs_split_without_recursion() {
    on_small_stack(|| {
        let text = format!("a{}b{}c", "x".repeat(200_000), " ".repeat(200_000));
        let parts = CharacterSplitter::new(10, 0).separator("x+", true).split(&text);
        assert_eq!(parts.len(), 2);
        let parts = CharacterSplitter::new(10, 0).separator(r"\s+", true).split(&text);
        assert_eq!(parts.len(), 2);
        let lazy = CharacterSplitter::new(10, 0).separator("x+?b", true).split(&text);
        assert_eq!(lazy, ["a", "c"]);
    });
}

#[test]
fn deeply_nested_regex_is_used_as_text() {
    on_small_stack(|| {
        let n = 100_000;
        let sep = "(".repeat(n) + "a" + &")".repeat(n);
        let parts = CharacterSplitter::new(10, 0).separator(&sep, true).split("aaa bbb");
        assert_eq!(parts, ["aaa bbb"]);
    });
}

#[test]
fn semchunk_character_over_the_limit_is_its_own_chunk() {
    on_small_stack(|| {
        let chunks = semchunk("hello world foo bar baz", 3, &|_s: &str| 100);
        assert!(!chunks.is_empty());
        assert!(chunks.iter().all(|c| c.chars().count() == 1));
    });
}

#[test]
#[should_panic(expected = "chunk_size must be at least 1")]
fn semchunk_zero_chunk_size_panics() {
    semchunk("hello", 0, &|s: &str| s.len());
}

#[test]
#[should_panic(expected = "chunk_size must be > 0")]
fn langchain_zero_chunk_size_panics() {
    stdkit_split::RecursiveSplitter::new(0, 0);
}

#[test]
#[should_panic(expected = "chunk_overlap must not be larger than chunk_size")]
fn langchain_overlap_larger_than_size_panics() {
    stdkit_split::RecursiveSplitter::new(5, 10);
}
