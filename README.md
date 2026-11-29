# rust-std-kit

AI 에이전트가 자주 찾지만 Rust에는 아직 정해진 표준이 없는 라이브러리를 **Rust 표준 라이브러리만으로** 구현하는 cargo workspace.

## 바로 쓰기

| 할 일 | 한 줄 | 기준 도구 대비 속도 (실측, 각 crate README) |
|---|---|---|
| YAML 읽기·쓰기 | `stdkit_yaml::load(s)?` / `dump(&y)` | PyYAML libyaml보다 10.2배 빠름 |
| 깨진 LLM JSON 고치기 | `stdkit_json_repair::repair_value(s)?` | json-repair보다 2.5~16배 빠름 |
| 토큰 세기 | `stdkit_tokenizer::count("gpt-4o", s)?` | tiktoken보다 1.86배 빠름 |
| HTML → 마크다운 | `stdkit_html::to_markdown(s)` | turndown보다 6.2배 빠름 |
| 웹페이지 본문만 | `stdkit_html::extract(s)` | readability+jsdom보다 20.9배 빠름 |
| LLM diff 적용 | `stdkit_diff::apply(&old, &diff)?` | jsdiff보다 2.5배 빠름 · 오류 diff도 적용 |
| 비슷한 문자열 찾기 | `stdkit_fuzzy::extract_one(q, &choices)` | rapidfuzz와 점수 비트 일치 · extract는 rapidfuzz가 1.2배 빠름 · fuse.js 검색보다 2.2배 빠름 |
| JSON 질의 | `stdkit_jsonquery::jsonpath(&doc, "$..name")?` / `jmespath(&doc, expr)?` | python-jsonpath보다 75배, jmespath.py보다 13배 빠름 (무작위 4,000건) |
| 자연어 날짜 | `stdkit_date::parse("next friday at 5pm", now)` / `find(text, now)` | dateparser보다 1,255배, chrono-node보다 27배 빠름 |
| RAG 텍스트 분할 | `stdkit_split::RecursiveSplitter::new(1000, 200).split(s)` / `semchunk(s, 512, &count)` | langchain·semchunk와 조각 134,138개 같음 · 1.3~12배 빠름 |
| 인코딩 감지 | `stdkit_charset::detect(&bytes).encoding` / `decode(&bytes)` | chardet보다 정답 많음(2,152 대 2,146/2,160) · 13배 빠름 |
| JSON | `stdkit_json::from_str(s)?` / `to_string(&v)` | Python json(C)보다 1.6배 빠름 |

```toml
[dependencies]
stdkit-html = { git = "<이 저장소>", package = "stdkit-html" }   # 외부 의존 0개. 빈 상태 release 빌드 0.5~3.2초(crate별, 2026-11-29~30 실측)
```

각 crate README 맨 앞(제목~첫 코드 블록)은 114~154토큰(o200k 기준, 2026-11-30 실측)이다.

## 기준

- 모든 crate 루트에 `#![forbid(unsafe_code)]` (workspace lint로도 `unsafe_code = "forbid"`).
- 외부 crate 의존 0개. dev-dependency도 외부 crate는 0개. workspace 내부 crate만 쓴다: `stdkit-json`을 `stdkit-yaml`(테스트), `stdkit-json-repair`, `stdkit-tokenizer`(tokenizer.json 읽기), `stdkit-jsonquery`, `stdkit-date`(테스트), `stdkit-split`(테스트), `stdkit-charset`(테스트)가 씀. `stdkit-tokenizer`를 `stdkit-split`이, `stdkit-html`을 `stdkit-split`(테스트)이 씀.
- 파일당 400줄 목표, 600줄 상한. 공개 항목 전부 rustdoc + 실행되는 doc-test.
- `cargo test` 전부 통과, `cargo clippy --all-targets -- -D warnings` 경고 0.
- 정답 대조: 같은 입력을 CPython 표준 라이브러리에 넣은 결과와 비교하는 테스트를 둔다.
  `python3`이 PATH에 있어야 한다. 없으면 테스트가 실패한다(비교 없이 통과하지 않도록).
  일부러 건너뛸 때만 `STDKIT_SKIP_PYTHON=1`.
- `publish = false` — crates.io 게시 안 함.

## crate 현황

목록은 2026-11-29 확정본: AI 에이전트가 많이 찾는데 Rust에는 아직 정해진 표준이 없는 10개.

| # | crate | 대응 (Python / JS) | 상태 |
|---|-------|------|------|
| 1 | [`stdkit-yaml`](crates/yaml) | PyYAML / yaml·js-yaml | 완료: 파서 402/402 · 로더 in.json 279/279 · 출력기 왕복 · YAML 1.1 모드(PyYAML 98/98) |
| 2 | [`stdkit-json-repair`](crates/json-repair) 깨진 JSON 복구·부분 파싱 | json-repair / jsonrepair·partial-json | 완료: (a) 복구 (도구 일치 71/71) · (b) 부분 파싱 (도구 일치 250/250) |
| 3 | [`stdkit-tokenizer`](crates/tokenizer) 여러 모델 토큰 계산 | tiktoken / js-tiktoken | 완료: OpenAI o200k·cl100k (tiktoken 일치) · Qwen·Mistral·Phi tokenizer.json (HF tokenizers 일치) · Claude는 공개 토크나이저 없음 |
| 4 | [`stdkit-html`](crates/html) HTML→마크다운·본문 추출 | markdownify·trafilatura / turndown·readability | 완료: (a) 마크다운 (예제 합의 36/36 · 실페이지 합의 줄 99.98% · turndown보다 6.2배 빠름) · (b) 본문 추출 (도구 합의 109/109 · readability와 같은 텍스트 130/130 · 20.9배 빠름) |
| 5 | [`stdkit-diff`](crates/diff) diff·patch 퍼지 적용 | unidiff·difflib / diff(jsdiff) · patch · git apply | 완료: 생성 diff 183/183 patch·git apply 통과·git --minimal과 줄 수 같음 · 파싱 unidiff 일치 196/196 · 오류 diff 적용 틀린 결과 0건(5종 오류 각 180~183/183) |
| 6 | [`stdkit-fuzzy`](crates/fuzzy) 퍼지 문자열 매칭 | rapidfuzz / fuse.js | 완료: 점수 27종 81,243/81,243 비트 일치 · extract 200/200 · default_process 유니코드 전체 일치 · fuse.js 299/299 (점수 93,211개 비트 일치) |
| 7 | [`stdkit-jsonquery`](crates/jsonquery) JSON 질의 (JSONPath RFC 9535·JMESPath) | jmespath·python-jsonpath / jsonpath-plus | 완료: JSONPath CTS 715/715 · JMESPath compliance 908/908 · 무작위 대조 jmespath.py 3,986/3,986 · python-jsonpath strict 4,000/4,000 |
| 8 | [`stdkit-date`](crates/date) 날짜 자연어 파싱 | dateparser / chrono-node | 완료: dateparser 일치 4,586/4,810(차이는 의도한 월+연도 224건) · 두 도구 합의 날짜 4,191/4,191 · 문장 속 찾기 906/906 · 실제 글 합의 구간 1,127/1,161(나머지 34개는 도구 오탐 등으로 분류) |
| 9 | [`stdkit-split`](crates/split) 텍스트 분할 (RAG) | langchain-text-splitters·semchunk | 완료: 17개 설정 2,286개 텍스트의 조각 134,138개 전부 같음 · 언어 프리셋 27개 648/648 |
| 10 | [`stdkit-charset`](crates/charset) 문자 인코딩 감지 | charset-normalizer·chardet / jschardet | 완료: 2,160건 정답 2,152(chardet 2,146 · charset-normalizer 1,842 · jschardet 2,146) · 세 도구 모두 맞힌 1,837건 전부 정답 · 새 시드 3개에서도 chardet 이상 |

보관: [`stdkit-json`](crates/json) — 이전 목록 1번(JSON 파싱·직렬화). 완료 상태로 둔다.

대조용 외부 자료는 `.refs/`(git 제외)에 둔다: yaml-test-suite, npm `yaml` 2.9.1, PyYAML 6.0.3 venv, json-repair 0.64.9·partial-json-parser 0.2.1.1.post7 venv(Python 3.12), npm `jsonrepair` 3.15.0, npm `partial-json` 0.1.7, OpenAI `.tiktoken` 2개·HF `tokenizer.json` 3개, tiktoken 0.14.0·tokenizers 0.23.3(같은 3.12 venv), markdownify 1.2.4·trafilatura 2.4.0(같은 3.12 venv), npm turndown 7.2.5·@mozilla/readability 0.6.0·jsdom 31.0.1, Readability 테스트 페이지 130개(git ab4027a), unidiff 1.0.1·diff-match-patch 20241021(같은 3.12 venv), npm diff 9.0.0·diff-match-patch 1.0.5, rapidfuzz 3.14.6(같은 3.12 venv), npm fuse.js 7.5.0, JSONPath CTS(20ebdcc)·JMESPath compliance tests(jmespath.py 2812594), jmespath 1.1.0·python-jsonpath 2.2.2·jsonpath-rfc9535 2.0.2(같은 3.12 venv), npm jsonpath-plus 11.3.0, dateparser 1.5.1(같은 3.12 venv), npm chrono-node 2.10.3, langchain-text-splitters 1.1.3·semchunk 4.1.1(같은 3.12 venv, 의존성 없이), chardet 7.7.0(같은 3.12 venv, charset-normalizer 3.5.3은 이미 있음), npm jschardet 4.1.0.

## 실행

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

검증 환경(2026-11-29): rustc 1.98.1, Python 3.9.6, macOS.
