# stdkit-split

RAG용 텍스트 분할. 표준 라이브러리만 사용 (langchain-text-splitters·semchunk와 조각이 같음).

```rust
let chunks = stdkit_split::RecursiveSplitter::new(1000, 200).split(&text);           // 글자 수
let code = stdkit_split::RecursiveSplitter::for_language(stdkit_split::Language::Rust, 400, 40).split(&src);
let enc = stdkit_tokenizer::for_model("gpt-4o")?;
let sem = stdkit_split::semchunk(&text, 512, &|s: &str| enc.count(s));               // 토큰 수
```

## 들어 있는 것

**langchain-text-splitters 1.1.3** (규칙을 그대로 옮김)
- `RecursiveSplitter` (`RecursiveCharacterTextSplitter`)
  - 구분자 목록과 정규식 여부를 지정할 수 있다.
  - `keep_separator`(앞/뒤/버림), `strip_whitespace`, 길이 함수(예: 토큰 수)를 지정할 수 있다.
  - 언어 프리셋 27개(`Language`, `from_language`)가 있다.
- `CharacterSplitter` (`CharacterTextSplitter`): 리터럴 또는 정규식 구분자 하나로 나눈다.
- `token_split` (`TokenTextSplitter`): 토큰 창으로 나눈다.
  - 창 경계에서 잘린 UTF-8은 U+FFFD가 된다. tiktoken `decode`와 같다.

**semchunk 4.1.1**
- `semchunk`, `semchunk_offsets`(문자 위치, 겹침 비율 또는 토큰 수)
- 줄바꿈 연속, 탭, 공백 연속, 구두점 뒤 공백, 구두점, 글자 순으로 의미가 큰 경계를 고른다.
- 토큰 수로 이분 탐색해 합친다.

**구분자 정규식**
- langchain 언어 구분자는 Python `re` 정규식이다(`\n(?!End\s)If\s+`, `\n#{1,6} `, `$`).
- 그래서 그 범위의 Python `re`를 직접 구현했다.
  - 역추적 방식이라 Python과 같은 매치를 고른다.
  - `re.split`의 Python 3.7 빈 매치 규칙을 따른다.
- 리터럴 구분자는 문자열 검색으로 바로 찾는다.

## 대조 (2026-11-30 실측)

`cargo test -p stdkit-split --test compare_tools`가 Python에서 두 도구를 실시간으로 돌린다.

- **도구:** langchain-text-splitters 1.1.3, semchunk 4.1.1. 토큰 길이는 둘 다 tiktoken 0.14.0 cl100k_base다.
- **langchain-core 없이 불러온 방법:**
  - langchain-core는 의존성 10여 개(pydantic, langsmith 등)를 끌어와서 받지 않았다.
  - `tests/lc_stub.py`가 `base.py`와 `character.py`만 불러온다.
  - 분할에 쓰지 않는 `Document` 클래스는 가짜로 채운다.
- **입력:**
  - Readability 테스트 페이지: 본문 텍스트 130개, 원본 HTML 40개, stdkit-html로 만든 마크다운 40개
  - 이 저장소의 Rust 파일 60개
  - `.refs`의 Python 파일 14개, JavaScript 파일 18개

| 설정 | 텍스트 | 같음 | 조각 |
|---|---|---|---|
| recursive 200/0 | 170 | 170 | 16,718 |
| recursive 1000/200 | 230 | 230 | 4,199 |
| recursive 300/50, 구분자 뒤에 붙임 | 130 | 130 | 6,398 |
| recursive 300/0, 구분자 버림 | 130 | 130 | 5,978 |
| character 500/50 | 170 | 170 | 2,260 |
| character 정규식 `\n+` 400/0 | 130 | 130 | 3,731 |
| markdown 400/40 | 40 | 40 | 4,212 |
| html 400/40 | 40 | 40 | 24,807 |
| rust 400/40 | 60 | 60 | 1,830 |
| python 400/40 | 14 | 14 | 794 |
| js 400/40 | 18 | 18 | 1,483 |
| recursive, cl100k 토큰 256/32 | 190 | 190 | 2,438 |
| token cl100k 128/16 | 190 | 190 | 4,074 |
| semchunk cl100k 128 | 244 | 244 | 9,953 |
| semchunk cl100k 512 | 170 | 170 | 1,658 |
| semchunk cl100k 256, 겹침 0.25 | 190 | 190 | 3,357 |
| semchunk 글자 300 | 170 | 170 | 40,248 |
| **합계** | **2,286** | **2,286** | **134,138** |

- 언어 프리셋 27개 전부도 비교했다. 각 언어를 텍스트 24개에 돌린 648건이 모두 같다.

## 속도

- 측정 명령: `cargo run --release -p stdkit-split --example bench`
- 조건: 2026-11-30, M2 Air, 프로세스 안 시간만, 양쪽 모두 3회 중 최고 기록.
- 토큰 설정은 양쪽 모두 토큰 세는 시간을 포함한다(우리는 stdkit-tokenizer, Python은 tiktoken).

| 설정 (입력) | stdkit | Python | 배 |
|---|---|---|---|
| recursive 1000/200 (3.1MB) | 17.9ms | 102.3ms | 5.7 |
| recursive 200/0 (2.6MB) | 50.6ms | 138.2ms | 2.7 |
| html 400/40 (7.5MB) | 195.6ms | 2,431.6ms | 12.4 |
| markdown 400/40 (1.2MB) | 36.2ms | 73.1ms | 2.0 |
| rust 400/40 (0.5MB) | 4.4ms | 7.4ms | 1.7 |
| character 500/50 (2.6MB) | 2.2ms | 3.6ms | 1.6 |
| character 정규식 `\n+` (1.4MB) | 10.7ms | 14.1ms | 1.3 |
| recursive cl100k 256/32 (1.9MB) | 160.4ms | 447.1ms | 2.8 |
| token cl100k 128/16 (1.9MB) | 80.8ms | 122.3ms | 1.5 |
| semchunk cl100k 128 (3.3MB) | 574.8ms | 1,122.8ms | 2.0 |
| semchunk 글자 300 (8.9MB) | 448.3ms | 578.8ms | 1.3 |

- 처음 측정했을 때는 몇 설정에서 Python보다 느렸다(character 0.2배, 언어 프리셋 0.2~0.3배).
  - 원인: 분할할 때마다 정규식을 다시 컴파일했고, 리터럴 구분자도 문자 단위 역추적으로 찾았다.
  - 정규식을 한 번만 컴파일하고 리터럴은 문자열 검색으로 바꾼 뒤 위 숫자가 됐다.
- 빈 상태 release 빌드(`stdkit-tokenizer` 포함): 1.58초.

## 출처

- `src/langchain.rs`와 `src/languages.rs`(`tools/gen_languages.py`로 생성)는 langchain-text-splitters 1.1.3을 옮긴 것이다. MIT License, Copyright (c) LangChain, Inc.
- `src/semchunk.rs`는 semchunk 4.1.1을 옮긴 것이다. MIT License, Copyright (c) 2024-2026 Isaacus Pty Ltd and Umar Butler.
