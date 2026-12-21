# rust-std-kit

AI 에이전트가 자주 찾지만 Rust에는 아직 정해진 표준이 없는 라이브러리를 **Rust 표준 라이브러리만으로** 구현하는 cargo workspace.

AI 에이전트가 자주 쓰는 10가지 일과 한글 처리를 외부 crate 없이 처리한다. 결과는 기준 도구와 같은 입력으로 대조해 맞췄다.

## 11개 한눈에

| # | crate | 하는 일 | 한 줄 호출 | 받기·문서 |
|---|---|---|---|---|
| 1 | [`stdkit-yaml`](crates/yaml) | YAML 읽기·쓰기 | `stdkit_yaml::load(s)?` / `dump(&y)` | [crates.io](https://crates.io/crates/stdkit-yaml) · [docs](https://docs.rs/stdkit-yaml) |
| 2 | [`stdkit-json-repair`](crates/json-repair) | 깨진 LLM JSON 고치기, 스트리밍 부분 파싱 | `stdkit_json_repair::repair_value(s)?` | [crates.io](https://crates.io/crates/stdkit-json-repair) · [docs](https://docs.rs/stdkit-json-repair) |
| 3 | [`stdkit-tokenizer`](crates/tokenizer) | 모델별 토큰 수 | `stdkit_tokenizer::count("gpt-4o", s)?` | [crates.io](https://crates.io/crates/stdkit-tokenizer) · [docs](https://docs.rs/stdkit-tokenizer) |
| 4 | [`stdkit-html`](crates/html) | HTML → 마크다운, 본문 추출 | `stdkit_html::to_markdown(s)` / `extract(s)` | [crates.io](https://crates.io/crates/stdkit-html) · [docs](https://docs.rs/stdkit-html) |
| 5 | [`stdkit-diff`](crates/diff) | diff 만들기, LLM diff 적용 | `stdkit_diff::apply(&old, &diff)?` | [crates.io](https://crates.io/crates/stdkit-diff) · [docs](https://docs.rs/stdkit-diff) |
| 6 | [`stdkit-fuzzy`](crates/fuzzy) | 퍼지 문자열 매칭·검색 | `stdkit_fuzzy::extract_one(q, &choices)` | [crates.io](https://crates.io/crates/stdkit-fuzzy) · [docs](https://docs.rs/stdkit-fuzzy) |
| 7 | [`stdkit-jsonquery`](crates/jsonquery) | JSONPath(RFC 9535)·JMESPath | `stdkit_jsonquery::jsonpath(&doc, "$..name")?` | [crates.io](https://crates.io/crates/stdkit-jsonquery) · [docs](https://docs.rs/stdkit-jsonquery) |
| 8 | [`stdkit-date`](crates/date) | 자연어 날짜·시각 | `stdkit_date::parse("next friday at 5pm", now)` | [crates.io](https://crates.io/crates/stdkit-date) · [docs](https://docs.rs/stdkit-date) |
| 9 | [`stdkit-split`](crates/split) | RAG 텍스트 분할 | `stdkit_split::RecursiveSplitter::new(1000, 200).split(s)` | [crates.io](https://crates.io/crates/stdkit-split) · [docs](https://docs.rs/stdkit-split) |
| 10 | [`stdkit-charset`](crates/charset) | 문자 인코딩 감지·디코딩(UTF, 단일 바이트, CP949·EUC-KR), CP949·EUC-KR 인코딩 | `stdkit_charset::detect(&bytes).encoding` | [crates.io](https://crates.io/crates/stdkit-charset) · [docs](https://docs.rs/stdkit-charset) |
| 11 | [`stdkit-hangul`](crates/hangul) | 한글 분해·조립, 초성 검색, 조사, 숫자를 한글로, 자판 변환, 표준 발음·로마자(es-hangul과 같음) | `stdkit_hangul::get_choseong(s, false)` | [crates.io](https://crates.io/crates/stdkit-hangul) · [docs](https://docs.rs/stdkit-hangul) |

보관: [`stdkit-json`](crates/json) — JSON 파싱·직렬화(`stdkit_json::from_str(s)?`). 다른 crate가 값 타입으로 쓴다.

## 정확도와 속도 (실측)

- 모든 수치는 각 crate README에 측정 명령과 함께 있다.
- **측정 조건:** 2026-11-29~30(11번은 2026-12-20), M2 Air, 프로세스 안 시간만(시작 시간 제외), 같은 입력.
- **"배":** 기준 도구 시간 ÷ 우리 시간이다. 1보다 작으면 우리가 느리다.

| # | 정확도 (같은 입력, 기준 도구와 대조) | 속도 (입력) |
|---|---|---|
| 1 | yaml-test-suite 파서 402/402, 로더 279/279 | 1.4MB 문서: PyYAML libyaml 대비 10.2배, npm yaml 대비 126배 |
| 2 | 복구 도구 일치 71/71, 부분 파싱 250/250 | 2.0MB JSON: json-repair 대비 2.5배(올바른 입력)~16.1배(잘린 입력) |
| 3 | 토큰 합계가 tiktoken·HF tokenizers와 같음(6,923,013 / 7,791,590) | 25.7MB: tiktoken 대비 1.86배, HF 대비 1.74배 |
| 4 | 마크다운: 두 도구가 합의한 줄의 99.98%. 본문: readability와 같은 텍스트 130/130 | 130쪽: turndown 대비 6.2배, readability+jsdom 대비 20.9배 |
| 5 | 생성 diff가 patch·git apply에서 모두 적용(2026-11-30 마지막 실행 205/205쌍). 오류 diff 5종을 틀린 텍스트로 적용한 경우 0건 | 183쌍 적용: jsdiff 대비 2.5배 |
| 6 | rapidfuzz 값 81,243개 비트 일치, fuse.js 점수 93,211개 비트 일치 | partial_ratio 2.3배 · fuse 검색 2.2배 빠름. extract는 rapidfuzz가 1.2배, 다른 점수는 1.6~2.2배 빠름 |
| 7 | JSONPath CTS 715/715, JMESPath compliance 908/908 | 무작위 4,000건: python-jsonpath 대비 75배, jmespath.py 대비 13배 |
| 8 | 두 도구가 같은 날짜를 낸 4,191건 모두 같음. dateparser와 4,586/4,810 일치(나머지는 의도한 규칙 차이) | 4,810건: dateparser 대비 1,255배, chrono-node 대비 27배 |
| 9 | langchain·semchunk와 조각 134,138개 모두 같음 | Python 대비 1.3~12.4배 |
| 10 | 2,160건 정답 2,152(chardet 2,146, charset-normalizer 1,842, jschardet 2,146). CP949·EUC-KR 디코딩은 Python 코덱과 1,727,220건, 인코딩은 241,614건 모두 같음 | 2,160건: chardet 대비 13배 |
| 11 | es-hangul 2.4.0의 27개 함수 전부, 7,476,571건 모두 같음(2026-12-21) | 223,560자 분해: es-hangul 대비 6.4배, 20,000자 조립 1,272배, 숫자 4.1배, 표준 발음 10.6배, 로마자 11.7배. 조사는 1.1배 |

## AI가 읽는 사용법 분량

각 crate README의 맨 앞(제목~첫 코드 블록)이 사용법 전부다. 길이는 o200k 토큰으로 2026-12-20에 쟀다.

| yaml | json-repair | tokenizer | html | diff | fuzzy | jsonquery | date | split | charset | hangul | json |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 115 | 125 | 191 | 152 | 134 | 210 | 129 | 149 | 153 | 145 | 215 | 114 |

```toml
[dependencies]
stdkit-html = "0.1"   # 외부 의존 0개. 빈 상태 release 빌드 0.5~3.2초(crate별, 실측)
```

업데이트 내역: [CHANGELOG.md](CHANGELOG.md) (영문).
옮긴 코드·데이터의 출처와 라이선스: [THIRD_PARTY.md](THIRD_PARTY.md) (원문은 [`licenses/`](licenses)).

## 만든 사람

이동혁 (Aidan Lee) — 30년 차 개발자. AI 에이전트가 쓰는 도구를 표준 라이브러리만으로 만들고, 기준 도구와 같은 입력으로 결과를 대조합니다.
포팅, 대조 테스트, 성능 개선 같은 일을 맡기고 싶으면 [loook.day 문의](https://loook.day/#contact)로 연락 주세요.

## 라이선스

다음 둘 중 하나를 골라 쓸 수 있다(`MIT OR Apache-2.0`).

- MIT License ([LICENSE-MIT](LICENSE-MIT))
- Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

다른 프로젝트에서 옮긴 부분은 각 원 라이선스를 따른다. 목록은 [THIRD_PARTY.md](THIRD_PARTY.md)에 있다.

## 기준

- 모든 crate 루트에 `#![forbid(unsafe_code)]` (workspace lint로도 `unsafe_code = "forbid"`).
- 외부 crate 의존 0개. dev-dependency도 외부 crate는 0개. workspace 내부 crate만 쓴다: `stdkit-json`을 `stdkit-yaml`(테스트), `stdkit-json-repair`, `stdkit-tokenizer`(tokenizer.json 읽기), `stdkit-jsonquery`, `stdkit-date`(테스트), `stdkit-split`(테스트), `stdkit-charset`(테스트)가 씀. `stdkit-tokenizer`를 `stdkit-split`이, `stdkit-html`을 `stdkit-split`(테스트)이 씀.
- 파일당 400줄 목표, 600줄 상한. 공개 항목 전부 rustdoc + 실행되는 doc-test.
- `cargo test` 전부 통과, `cargo clippy --all-targets -- -D warnings` 경고 0.
- 정답 대조: 같은 입력을 CPython 표준 라이브러리에 넣은 결과와 비교하는 테스트를 둔다.
  `python3`이 PATH에 있어야 한다. 없으면 테스트가 실패한다(비교 없이 통과하지 않도록).
  일부러 건너뛸 때만 `STDKIT_SKIP_PYTHON=1`.
- crates.io: 11개 crate 모두 게시함(0.1.0: 2026-11-30, 0.1.1: 2026-12-03 라이선스 저작권 줄 보완, 0.1.2: 2026-12-03 레드팀 수정·패키지 테스트, 0.1.3: 2026-12-03 split 정규식 속도 회귀 수정, 0.1.4: 2026-12-07 fuzzy 한글 자모 분해·tokenizer 안내, 0.1.5: 2026-12-20 `stdkit-hangul` 첫 게시(이 crate만), 2026-12-21 `stdkit-hangul` 0.1.6(자판·표준 발음·로마자)과 `stdkit-charset` 0.1.5(CP949·EUC-KR 인코딩). 소유자 AidanKR). 주소는 `https://crates.io/crates/<crate 이름>`.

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

## 버전과 MSRV

- MSRV(지원하는 가장 오래된 Rust): 1.98, edition 2024. 1.98.1에서 검증했고, 1.98 미만은 재지 않았다.
- 버전 정책: 0.1.x 안에서는 공개 API를 깨지 않는다. 깨는 변경은 0.2.0으로 낸다.
- crates.io 패키지에는 혼자 도는 테스트(doc-test, 속성 테스트, `tests/hostile.rs`)만 넣는다.
  기준 도구와 대조하는 테스트는 이 저장소에서 `.refs/`를 갖춘 뒤 돌린다.

## 실행

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

검증 환경(2026-11-29): rustc 1.98.1, Python 3.9.6, macOS.
