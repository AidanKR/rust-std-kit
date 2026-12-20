# 출처와 라이선스

이 저장소가 다른 프로젝트에서 옮긴 코드와 데이터 목록이다. 원 라이선스 전문은 [`licenses/`](licenses)에 있다.
링크는 2026-11-30에 열어 응답(HTTP 200)을 확인했다.

## 옮긴 코드 (알고리즘을 규칙 그대로 Rust로 다시 씀)

| crate | 원본 | 버전 | 라이선스 | 저작권 | 출처 |
|---|---|---|---|---|---|
| stdkit-html (`src/extract/`) | Mozilla Readability | 0.6.0 | Apache-2.0 | Copyright (c) 2010 Arc90 Inc | https://github.com/mozilla/readability |
| stdkit-html (`src/markdown/`) | turndown | 7.2.5 | MIT | Copyright (c) 2017 Dom Christie | https://github.com/mixmark-io/turndown |
| stdkit-html (`src/markdown/whitespace.rs`) | collapse-whitespace (turndown에 포함된 판) | — | MIT | Copyright (c) 2014 Luc Thevenard | https://github.com/lucthev/collapse-whitespace |
| stdkit-fuzzy (`src/fuzz.rs`, `src/distance.rs`) | rapidfuzz 순수 Python 참조 구현 | 3.14.6 | MIT | Copyright © 2020-present Max Bachmann | https://github.com/rapidfuzz/RapidFuzz |
| stdkit-fuzzy (`src/fuse.rs`) | fuse.js | 7.5.0 | Apache-2.0 | Copyright 2017 Kirollos Risk | https://github.com/krisk/Fuse |
| stdkit-jsonquery (`src/jmespath/`) | jmespath.py | 1.1.0 | MIT | Copyright (c) 2013 Amazon.com, Inc. or its affiliates | https://github.com/jmespath/jmespath.py |
| stdkit-split (`src/langchain.rs`) | langchain-text-splitters | 1.1.3 | MIT | Copyright (c) LangChain, Inc. | https://github.com/langchain-ai/langchain |
| stdkit-split (`src/semchunk.rs`) | semchunk | 4.1.1 | MIT | Copyright (c) 2024-2026 Isaacus Pty Ltd and Umar Butler | https://github.com/isaacus-dev/semchunk |
| stdkit-hangul (`src/`) | es-hangul | 2.4.0 | MIT | Copyright (c) 2024 Viva Republica, Inc | https://github.com/toss/es-hangul |

## 가져온 데이터

| 파일 | 원본 | 라이선스 | 만든 방법 |
|---|---|---|---|
| `crates/charset/data/models.bin`, `data/idf.bin` | chardet 7.7.0 모델 (`models.bin`, `idf.bin`) | 0BSD, Copyright (c) 2026 Dan Blanchard — https://github.com/chardet/chardet | `tools/gen_data.py`: 쓰는 인코딩의 133개 모델을 희소 형식으로 다시 씀, IDF는 그대로 |
| `crates/split/src/languages.rs` | langchain-text-splitters 1.1.3 `get_separators_for_language` | MIT (위와 같음) | `tools/gen_languages.py` |
| `crates/tokenizer/src/models.rs` | tiktoken 0.14.0 `tiktoken/model.py`의 모델 이름 → 인코딩 표 | MIT, Copyright (c) 2022 OpenAI, Shantanu Jain — https://github.com/openai/tiktoken | 손으로 옮김(같은 순서) |
| `crates/tokenizer/src/normalize/hf_compat.rs` | HF tokenizers 0.23.3의 NFC가 결합 문자로 보지 않는 코드 포인트 | Apache-2.0 — https://github.com/huggingface/tokenizers | `tools/gen_hf_nfc.py`: HF tokenizers를 실행해 측정 |
| `crates/fuzzy/src/alnum.rs` | rapidfuzz 3.14.6 `default_process`가 남기는 문자 집합 | MIT (위와 같음) | rapidfuzz를 모든 유니코드 문자에 실행해 측정 |
| `crates/html/src/entities.rs` | WHATWG HTML named character references (Python 3.12 `html.entities.html5`) | CC BY 4.0 (WHATWG) — https://html.spec.whatwg.org/entities.json | `tools/gen_entities.py` |
| `crates/jsonquery/src/jsonpath/categories.rs`, `crates/tokenizer/src/split/unicode.rs`, `src/normalize/tables.rs`·`decomp.rs` | Unicode Character Database (Python `unicodedata`) | Unicode License v3 — https://www.unicode.org/license.txt | 각 crate의 `tools/gen_*.py` |
| `crates/charset/data/euc-kr.bin` | WHATWG Encoding Standard `index-euc-kr.txt` (2024-09-18, 671,621바이트, SHA-256 89af20dd…e267) | BSD 3-Clause (표준이 정한 소스 코드 편입분 라이선스), Copyright © WHATWG — https://encoding.spec.whatwg.org/ | `tools/gen_euckr.py`: 126 × 190 u16 표 |
| `crates/hangul/src/nfd.rs` | Unicode 17.0 정규 분해(NFD)와 결합 문자 정렬 순서 (Node 26.0.0의 ICU 78.3에서 측정) | Unicode License v3 — https://www.unicode.org/license.txt | `tools/gen_nfd.mjs`: 모든 코드 포인트에 `normalize("NFD")`를 실행해 측정 |
| `crates/charset/src/tables.rs` | 단일 바이트 인코딩 표 (Python 3.12 codecs, Unicode·벤더 매핑 파일에서 생성된 것) | Python: PSF-2.0 — https://docs.python.org/3/license.html | `tools/gen_data.py` |

## 저장소에 넣지 않은 것

대조 테스트와 벤치마크가 실행 중에 `.refs/`(git 제외)에서 읽기만 하는 것이다.

- **도구:** es-hangul, chardet, charset-normalizer, jschardet, rapidfuzz, fuse.js, dateparser, chrono-node, jmespath, python-jsonpath, jsonpath-plus, langchain-text-splitters, semchunk, unidiff, jsdiff, diff-match-patch, PyYAML, npm yaml, json-repair, jsonrepair, partial-json, tiktoken, HF tokenizers, markdownify, trafilatura, turndown, Readability, jsdom
- **표준 테스트:** yaml-test-suite, JSONPath CTS(BSD-2-Clause), JMESPath compliance tests(MIT)
- **토크나이저 어휘 파일:** OpenAI `.tiktoken`, HF `tokenizer.json`. 파일 자체의 라이선스 표기를 찾지 못해서 넣지 않았다. 사용자가 받아 둔 경로에서 읽는다.
- **문자 인코딩 테스트 원문:** macOS 번역 표, Readability 테스트 페이지, CPython `Lib/test/cjkencodings`. 테스트 때만 읽는다.
