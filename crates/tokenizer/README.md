# stdkit-tokenizer

여러 모델의 토큰 계산 (Python `tiktoken`, Hugging Face `tokenizers` 대응). 표준 라이브러리만 사용.

```rust
// 어휘 파일은 들어 있지 않다. o200k_base.tiktoken(3,613,922바이트, cl100k는 1,681,126바이트)을
// $TIKTOKEN_CACHE_DIR에 두거나 Python tiktoken을 한 번 돌려 둔다. 없으면 받을 주소가 담긴 NotFound 오류.
let n = stdkit_tokenizer::count("gpt-4o", text)?;   // OpenAI 모델 이름 또는 "o200k_base"
let hf = stdkit_tokenizer::HfTokenizer::from_file("tokenizer.json")?;
let m = hf.count(text);                             // Qwen·Mistral·Phi 등 HF BPE
```

- `count`는 tiktoken이 어휘 파일을 캐시하는 곳을 tiktoken과 같은 순서로 찾는다.
  - 순서: `$TIKTOKEN_CACHE_DIR` → `$DATA_GYM_CACHE_DIR` → `<임시 폴더>/data-gym-cache`.
  - 파일의 SHA-256을 tiktoken의 기대값과 비교해 확인한다.
  - 프로세스당 한 번만 읽는다.
  - 파일이 없으면 받을 주소를 담은 오류를 돌려준다. 네트워크에는 직접 접속하지 않는다.
- Claude 모델은 공개된 로컬 토크나이저가 없다. Anthropic의 토큰 계산 API를 써야 한다.

속도: Readability 테스트 페이지 130개의 원본 HTML(25.7MB)을 텍스트로 넣은 기준. 측정 명령은 `cargo run --release -p stdkit-tokenizer --example bench`, 2026-11-29, M2 Air.
- 단일 스레드, 3회 중 최고 기록.
- 토큰 합계는 두 도구와 같다(o200k 6,923,013 / qwen 7,791,590).

| | stdkit | 기준 도구 |
|---|---|---|
| o200k_base 로드(SHA-256 확인 포함) | 74.2ms | tiktoken 137.9ms (1.86배) |
| o200k_base 세기 | 591.9ms | tiktoken 1,103ms (1.86배) |
| Qwen2.5 tokenizer.json 로드 | 84.5ms | HF tokenizers 120.9ms (1.43배) |
| Qwen2.5 세기 | 4,671ms | HF tokenizers 8,128ms (1.74배) |

| 단계 | 내용 | 상태 |
|---|---|---|
| ① | OpenAI `o200k_base`·`cl100k_base` (`Tiktoken`, `Encoding`) | 완료 |
| ② | HF `tokenizer.json` byte-level BPE (Qwen) (`HfTokenizer`) | 완료 |
| ③ | sentencepiece 계열 BPE + byte_fallback (Mistral·Phi) | 완료 |

## 모델별 공개 상태 (2026-11-29 실측)

| 모델 | 로컬 토크나이저 | 비고 |
|---|---|---|
| OpenAI GPT-4o/4.1/5, o1/o3/o4 (`o200k_base`), GPT-4/3.5 (`cl100k_base`) | 공개 (openaipublic.blob) | tiktoken 코드는 MIT. 인코딩 파일 자체의 라이선스 표기는 못 찾음 → 저장소에 넣지 않고 경로로 읽음 |
| Qwen2.5/Qwen3 | 공개, Apache-2.0 | `HfTokenizer` (Qwen2.5-7B로 대조) |
| Mistral-7B v0.3 | 공개, Apache-2.0 | `HfTokenizer` |
| Phi-3.5-mini | 공개, MIT | `HfTokenizer` |
| DeepSeek-V3 | 공개 | LICENSE-CODE·LICENSE-MODEL 중 토크나이저가 어느 쪽인지 표기 없음 |
| Llama 3.x, Gemma 2/3 | HF gated (로그인·라이선스 동의 필요, 요청 시 401) | 받지 않음 |
| Claude | **공개 안 됨** (현재 모델용 로컬 토크나이저 확인 못 함) | Anthropic 토큰 계산 API(`count_tokens`)를 쓴다. npm `@anthropic-ai/tokenizer` 0.0.4는 마지막 릴리스 2023-07-05, 대상 모델 표기 없음 → 근사치 만들지 않음 |

## 구현

- 분할: tiktoken 0.14.0의 정규식(`pat_str`)을 정규식 엔진 없이 손으로 옮긴 매처. 왼쪽 우선·greedy·possessive 규칙을 그대로 따른다
  (예: `\s+(?!\S)`, `\s*[\r\n]+`의 되돌림, cl100k의 possessive 접두, `(?i)`의 `ſ`(U+017F)).
- Unicode 일반 범주 표: `tools/gen_unicode.py`로 Python 3.12.15 `unicodedata`(**Unicode 15.0.0**)에서 생성한 `src/split/unicode.rs`.
- BPE: tiktoken `_byte_pair_merge`와 같은 순서(가장 낮은 rank 쌍부터, 같으면 왼쪽).
- 특수 토큰: `encode_with_special`(= `allowed_special="all"`), `encode_ordinary`는 특수 토큰을 일반 텍스트로.
- 모델 이름 → 인코딩: tiktoken 0.14.0 `model.py` 표를 순서 그대로 (`src/models.rs`).

## 대조 (2026-11-29 실측, tiktoken 0.14.0 + 실제 `.tiktoken` 파일, SHA-256 = tiktoken의 expected_hash)

- 코퍼스 3,049개(다국어·코드·공백 경계·축약형·특수 토큰·무작위 문자열·전 평면 무작위 코드포인트):
  o200k_base·cl100k_base 모두 **3,049 / 3,049 토큰 id 완전 일치** (`encode_ordinary`, `encode(allowed_special="all")` 둘 다).
- 더 새 Unicode(Python `regex` 2026.11.25)와 우리 15.0 표가 범주를 다르게 보는 코드포인트 22,615개로 만든 67,845개 텍스트:
  두 인코딩 모두 **67,845 / 67,845 일치**. 즉 tiktoken 0.14.0도 이 글자들을 15.0 표와 같게 나눈다(실측).
- 디코드 왕복: 모든 코퍼스에서 원문 바이트와 같음.
- 모델 이름 36개: `encoding_name_for_model`과 전부 같음.
- 성능: 안 잼.

## HF `tokenizer.json` (②③)

- 지원 구성(그 밖은 `HfError::Unsupported`로 거부, 비슷하게 흉내 내지 않음):
  정규화 `NFC`·`Prepend`·`Replace`(단독 또는 `Sequence`), 분할 Qwen `Split` 정규식(문자열이 정확히 같을 때만) + `ByteLevel`,
  `Metaspace`(`split: false`), 모델 `BPE`(byte-level 또는 `byte_fallback`, `unk`·`fuse_unk`, `ignore_merges`),
  후처리 `ByteLevel`·`TemplateProcessing`(단일 시퀀스), added token(`rstrip` 포함, 왼쪽 우선·긴 것 우선 매칭).
- NFC: `tools/gen_nfc.py`로 Unicode 15.0.0 표(결합 클래스 388범위, 분해 2,061, 조합 941)를 생성.
  - 실측: Python 15.0 NFC와 HF tokenizers 0.23.3 NFC는 단일 코드포인트·조합 83만 2천여 개에서 같음.
  - 실측: 그러나 결합 부호 **108개**(U+07FD, U+0898… 등, 15.0에서 클래스≠0)를 HF는 클래스 0으로 다룬다
    → `tools/gen_hf_nfc.py`가 설치된 tokenizers를 조사해 `src/normalize/hf_compat.rs` 예외 목록을 만들고, HF 경로에서만 적용.
    (추론) HF가 쓰는 정규화 라이브러리의 Unicode 판이 더 오래된 것으로 보이나, 판 번호는 재지 못함(regex 모듈에 Age 속성 없음).

## HF 대조 (2026-11-29 실측, tokenizers 0.23.3, `encode(add_special_tokens=False/True).ids` 둘 다)

| 모델 | 코퍼스 (특수 토큰·다국어·무작위) | Unicode 경계 코드포인트 (범주 차이·NFC 분해·결합 클래스) |
|---|---|---|
| Qwen2.5-7B | 2,568 / 2,568 일치 | 102,376 / 102,376 일치 (108개 예외 적용 전에는 102,268) |
| Mistral-7B v0.3 | 2,572 / 2,572 일치 | 102,376 / 102,376 일치 |
| Phi-3.5-mini | 2,576 / 2,576 일치 | 102,376 / 102,376 일치 |

- decode는 HF 쪽 미구현(토큰 계산이 목적). 성능: 안 잼.

## 의존

외부 crate 0개. `tokenizer.json`을 읽으려고 같은 workspace의 `stdkit-json`을 쓴다.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
