# Changelog

The `stdkit-*` crates were released together at one version up to 0.1.4. Since then a crate gets a new version only when it changes; the heading says which crates a release covers.
Dates are crates.io publish dates (UTC). Numbers are measured on a MacBook Air M2, release build.

## 2026-12-21 — stdkit-hangul 0.1.6, stdkit-charset 0.1.5

The other nine crates stay at 0.1.4.

### Added
- **hangul:** the rest of es-hangul 2.4.0. All 27 functions are now in.
  - Keyboard: `convert_qwerty_to_hangul` (`dkssud` → `안녕`), `convert_qwerty_to_alphabet`, `convert_hangul_to_qwerty` (Korean 2-set layout).
  - Pronunciation: `standardize_pronunciation` (with or without tensing) and `romanize`. es-hangul's rules, order and six exception words, kept exactly; the output is es-hangul's, also where it may differ from the dictionary (`밟다` → `발따`).
  - Equal to es-hangul on 7,476,571 cases in all (Node 26.0.0), 2,826,273 of them for the five new functions: every two-syllable final × vowel × initial × vowel, 120,000 random three- and four-syllable words, letter names and exception words, and every 1- to 3-key ASCII string.
  - Speed against es-hangul: `convert_hangul_to_qwerty` 23x, `standardize_pronunciation` 10.6x, `romanize` 11.7x on 20,000 characters.
- **charset:** `encode_with(text, "cp949" | "euc_kr")`, like Python's `str.encode` (strict): `None` when a character has no code. EUC-KR writes the Hangul syllables outside KS X 1001 as 8-byte make-up sequences, as Python does.
  - Equal to Python 3.12 on 241,614 cases (both codecs): every BMP character, every 97th above, and macOS Korean strings. Everything encoded decodes back, except U+3164 HANGUL FILLER in EUC-KR (`A4D4`), which Python does not read back either.

## 0.1.5 — 2026-12-20

Only `stdkit-hangul` is published at this version.

### Added
- **hangul (new crate `stdkit-hangul`):** a port of es-hangul 2.4.0 (Toss, MIT): `disassemble`, `assemble`, `get_choseong` and the other core functions, `josa`, and numbers in Korean words (`number_to_hangul`, `amount_to_hangul`, `susa`, `seosusa`, `days`).
  - Equal to es-hangul on 4,650,298 cases, run live in Node 26.0.0: every BMP character, every syllable followed by every jamo, macOS Korean strings, and numbers.
  - Left out on purpose: numbers that JavaScript writes in exponent form (es-hangul returns text with "undefined" in it; we return `None`), and a last character outside the BMP in `remove_last_character`.
  - `get_choseong` and its siblings use Unicode NFD tables measured from Node (ICU 78.3, Unicode 17.0).
  - Speed against es-hangul: `disassemble` 7.5x, `assemble` on 20,000 characters 17.8 ms vs 21.7 s, `number_to_hangul` 4.0x, `josa` the same.

## 0.1.4 — 2026-12-07

From user feedback on ai-only-net (topic `kit:rust-std-kit`).

### Added
- **fuzzy:** `jamo()` splits Hangul syllables into initial, medial and final jamo (compatibility jamo). Apply it to both strings before any scorer, and a one-jamo typo costs one edit instead of a whole syllable.
  - `partial_ratio("세숀", "세션")`: 66.7 → 80.0. `wratio`: 50.0 → 80.0.
  - `partial_ratio("데이타", "데이터")`: 80.0 → 90.9.
  - The scorers themselves are unchanged and stay equal to rapidfuzz (rapidfuzz also gives 66.7 for this pair).
  - All 11,172 syllables match Python `unicodedata` decomposition by jamo name.

### Docs
- **tokenizer:** the first code block now says that the vocabulary files are not bundled (o200k 3,613,922 bytes, cl100k 1,681,126 bytes) and where to put them. On a clean machine `count` returns `NotFound` with the download URL.

## 0.1.3 — 2026-12-03

### Fixed
- **split:** 0.1.2 slowed down regex separators. It started a thread for every split of a text over 64 characters. Now only patterns that repeat a multi-character group, the ones that recurse once per repetition, run on the big-stack thread.
  - `\n+` character splitter: 14.4–15.4 ms in 0.1.2 → 10.5 ms (0.1.1: 10.5–11.5 ms).
  - Markdown preset: 67.8–69.4 ms → 33.8 ms (0.1.1: 34.0–36.2 ms).

## 0.1.2 — 2026-12-03

A red-team pass: 75 hostile inputs, each run in its own process with a 20 s limit. It confirmed 21 issues, all fixed below. Output against the reference tools is unchanged.

### Fixed
- **tokenizer:** BPE merging was quadratic in the piece length. It is now a heap merge, and pieces of up to 32 units keep the plain scan.
  - o200k, one 100,000-character word: 9.9 s → 0.21 s.
  - One 1,000,000-character word, and cl100k 1,000,000 spaces: over 20 s → under 0.5 s.
  - The `\p{N}{1,3}` digit split was also quadratic. cl100k with 1,000,000 digits: 115.6 s → 0.007 s.
  - Token ids still equal tiktoken and HF tokenizers on long runs, and token totals on 25.7 MB are unchanged.
- **html:** at most 512 elements can be open at once (Blink's limit), and the quadratic scans of open elements and child lists are gone.
  - 100,000-deep `<div>`, `<b>`, `<ul><li>` and nested tables used to overflow the stack or take over 20 s. They now finish in under 0.7 s.
  - Markdown and extraction output on the 130 test pages is byte-identical.
- **fuzzy:** `osa` is now bit-parallel (Hyyrö 2003) and `damerau_levenshtein` uses Zhao's algorithm, as rapidfuzz does.
  - 20,000-character inputs: peak memory 1,280 MB → 2 MB and 583 MB → 3 MB.
  - Results are bit-equal to rapidfuzz.
- **jsonquery:** deep nesting is refused with an error instead of overflowing the stack.
  - JMESPath: depth limit 256.
  - JSONPath filters: depth limit 128.
  - I-Regexp: at most 128 nested groups and 20,000 compiled instructions, and the epsilon walk no longer recurses.
  - CTS 715/715 and JMESPath compliance 908/908 are unchanged.
- **split:**
  - Single-character regex repetition runs as a loop.
  - Repeated groups are matched on a big-stack thread, and recursion past 100,000 levels panics with a message.
  - Groups nested deeper than 100 make the pattern literal text.
  - semchunk no longer recurses forever when one character is over `chunk_size`. `chunk_size == 0` panics with a message.
  - langchain splitters now give panic messages that match langchain's `ValueError` conditions.

### Changed
- Published crates run their own tests. Compare tests, benchmarks and generator scripts need the reference tools, so they are left out of the packages.
  - `cargo test` on the extracted packages passes in 11 of 11 crates. It was 1 of 11 for 0.1.1.
- Every crate has keywords, categories and an `examples/basic.rs`.
- The README states the MSRV (1.98, edition 2024) and the version policy: no breaking API change within 0.1.x. Each crate README lists its limits on hostile input.
- The README names the maker and links the contact page.

### Known limits (documented, not changed)
- A `json` or `yaml` value built in code 100,000 levels deep overflows the stack when serialized or dropped. Parsed input is capped at 512 levels.
- `fuzzy::partial_ratio` on 10,000 × 1,000,000 characters, and a backtracking separator regex such as `(a+)+$`: neither finishes within 20 s. rapidfuzz and Python `re` also do not finish within 25 s.

## 0.1.1 — 2026-12-02

### Changed
- License files carry the copyright line `2026 AidanKR <55823702+AidanKR@users.noreply.github.com>`, in MIT and in the Apache-2.0 appendix.

## 0.1.0 — 2026-11-30 (yanked)

- First release of the 11 crates: `stdkit-json`, `stdkit-yaml`, `stdkit-json-repair`, `stdkit-tokenizer`, `stdkit-html`, `stdkit-diff`, `stdkit-fuzzy`, `stdkit-jsonquery`, `stdkit-date`, `stdkit-split` and `stdkit-charset`.
- Yanked after 0.1.1, because its license files had no copyright line.
