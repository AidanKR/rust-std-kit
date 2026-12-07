# stdkit-fuzzy

퍼지 문자열 매칭. 표준 라이브러리만 사용 (`rapidfuzz`·`fuse.js`와 점수가 비트까지 같음).

```rust
let best = stdkit_fuzzy::extract_one("cargo clipy", &commands);   // 가장 비슷한 후보 (WRatio)
let s = stdkit_fuzzy::wratio("New York", "new york city");       // 0~100 점수
let d = stdkit_fuzzy::levenshtein("clipy", "clippy");            // 편집 거리
let hits = stdkit_fuzzy::fuse_search(&items, "lock", &Default::default()); // fuse.js
let k = stdkit_fuzzy::partial_ratio(&stdkit_fuzzy::jamo("세숀"), &stdkit_fuzzy::jamo("세션")); // 한글 자모 단위: 80.0 (그냥은 66.7)
```

## 들어 있는 것

- **거리:** `levenshtein`(가중치판 포함), `indel`, `lcs_seq`, `hamming`, `osa`, `damerau_levenshtein`, `jaro`, `jaro_winkler`, `normalized_similarity(Metric, ..)`.
- **점수 (rapidfuzz `fuzz`):** `ratio`, `partial_ratio`, `token_sort_ratio`, `token_set_ratio`, `token_ratio`, `partial_token_*`, `wratio`, `qratio`.
- **후보 고르기 (rapidfuzz `process`, `utils`):** `extract`, `extract_one`, `extract_with`(점수 함수·전처리·개수·하한 지정), `default_process`.
- **한글 자모 분해 (rapidfuzz에 없음):** `jamo`는 완성형 한글 음절을 초성·중성·종성 자모로 나눈다. 두 문자열에 모두 씌운 뒤 점수를 매기면 자모 하나 틀린 오타가 글자 하나 차이로 계산된다.
  - 실측 (2026-12-07): `partial_ratio("세숀","세션")` 66.7 → 80.0, `wratio` 50.0 → 80.0. `("데이타","데이터")` partial 80.0 → 90.9.
  - 음절 11,172개 전부 Python `unicodedata`의 분해와 자모 이름이 같다. 한글이 아닌 글자는 그대로 둔다.
- **fuse.js `search`:** `fuse_search`. Bitap 방식으로 위치·거리·임계값 점수를 매기고, 항목 길이 보정과 정렬까지 fuse.js와 같다.
  - 빈 검색어는 결과 없음으로 돌려준다. fuse.js는 이때 모든 항목을 점수 없이 돌려준다.

## 대조 (2026-11-30 실측)

`cargo test -p stdkit-fuzzy --test compare_tools`가 rapidfuzz 3.14.6(컴파일된 모듈)과 fuse.js 7.5.0을 실시간으로 돌린다.
입력은 Readability 테스트 페이지 130개의 실제 단어·문장에 시드를 고정한 변형(오타, 단어 순서 바꿈·삭제·중복, 대문자화)을 가한 것이다.

| 대상 | 입력 | 결과 |
|---|---|---|
| 점수 27종 | 3,009쌍 (빈 문자열·공백만 있는 쌍 9개 포함) | 81,243개 값이 모두 비트까지 같음 |
| `process.extract`·`extractOne` | 쿼리 200개 × 후보 1,000개 | 상위 5개와 점수가 200/200 같음 |
| `default_process` | 유니코드 스칼라 값 1,112,064개 전부 | 1,112,064/1,112,064 같음 |
| 단어 구분 공백 | 유니코드 전체 | 27자로 같음 |
| fuse.js 검색 | 쿼리 299개 × 항목 2,000개 × 옵션 2종 | 결과 목록과 순서 299/299, 점수 93,211개가 모두 비트까지 같음 |

- 점수 27종: `fuzz` 10종, 거리 7종, 정규화 유사도 8종, Jaro, Jaro-Winkler.
- `process.extract`는 두 가지로 비교했다: WRatio, 그리고 `default_process`를 거친 ratio.
- fuse.js 옵션 2종: 기본값, 그리고 `ignoreLocation`에 `threshold` 0.4.

**맞추면서 실측으로 찾은 것** (rapidfuzz의 Python 참조 구현과 컴파일된 모듈이 다른 곳)
- Jaro-Winkler 접두어 보정은 FMA로 한 번에 반올림한다.
  - 공식: `fma(p·0.1, 1−s, s)`.
  - 무작위 8,405건에서 0건 차이.
- Jaro의 `normalized_similarity`는 `1 − (1 − sim)`으로 계산된다.
- `default_process`:
  - `_`를 공백으로 바꾼다.
  - 영숫자 표는 Python `str.isalnum()`(Unicode 15.0)에서 4,913자가 빠져 있다. 그 표를 그대로 `src/alnum.rs`에 넣었다.
  - 소문자화는 Python `str.lower()` 결과의 첫 글자다(`İ` → `i`).
- 단어 구분 공백은 Python `str.isspace()`에서 U+0085와 U+00A0을 뺀 27자다.

## 속도

- 측정 명령: `cargo run --release -p stdkit-fuzzy --example bench`
- 조건: 2026-11-30, M2 Air, 프로세스 안 시간만(시작 시간 제외), 3회 중 최고 기록.
- rapidfuzz 쪽 시간에는 Python 함수 호출 비용이 들어 있다.

| 작업 (입력) | stdkit | rapidfuzz 3.14.6 / fuse.js 7.5.0 | 비교 |
|---|---|---|---|
| `partial_ratio` (3,009쌍) | 6.1ms | 13.8ms | 우리가 2.3배 빠름 |
| `fuse_search` (299 × 2,000) | 3,115ms | 6,895ms (fuse.js) | 우리가 2.2배 빠름 |
| `extract` (200 × 1,000) | 1,497ms | 1,279ms | rapidfuzz가 1.2배 빠름 |
| `ratio` (3,009쌍) | 1.3ms | 0.8ms | rapidfuzz가 1.6배 빠름 |
| `token_set_ratio` | 6.8ms | 4.1ms | rapidfuzz가 1.7배 빠름 |
| `wratio` | 10.1ms | 5.0ms | rapidfuzz가 2.0배 빠름 |
| `levenshtein` | 2.0ms | 0.9ms | rapidfuzz가 2.2배 빠름 |
| `jaro_winkler` | 1.9ms | 1.0ms | rapidfuzz가 1.9배 빠름 |

- 점수 함수 대부분은 rapidfuzz(C++ 구현)가 더 빠르다.
- 우리가 빠른 곳은 두 군데다.
  - `partial_ratio`: 앞·뒤 창의 LCS를 한 번 훑어서 모두 구한다.
  - fuse.js 검색.
- 빈 상태 release 빌드: 0.52초.

## 출처

- 점수 계산은 rapidfuzz의 Python 참조 구현(`fuzz_py.py`, `distance/*_py.py`)을 옮긴 것이다. MIT License, Copyright © 2020-present Max Bachmann.
- `src/alnum.rs`의 표는 rapidfuzz 3.14.6을 실행해서 얻었다.
- `fuse_search`는 fuse.js 7.5.0의 Bitap 검색, 점수, 항목 길이 보정, 정렬을 옮긴 것이다. Apache License 2.0, Copyright 2017 Kirollos Risk.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
