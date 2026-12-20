# stdkit-hangul

한글 처리. 표준 라이브러리만 사용 (토스 `es-hangul` 2.4.0을 옮겼고 결과가 같음).

```rust
use stdkit_hangul::*;
disassemble("값이");                         // "ㄱㅏㅂㅅㅇㅣ"
assemble(&["안녕하", "ㅅ", "ㅔ요"])?;          // "안녕하세요"
get_choseong("프론트엔드", false);            // "ㅍㄹㅌㅇㄷ" (초성 검색)
josa("사과", Josa::EulReul);                 // "사과를"  ("URL" → "URL을")
amount_to_hangul("1,234,000원");             // Some("일백이십삼만사천")
number_to_hangul(12345.0, false);           // Some("일만이천삼백사십오")
```

## 들어 있는 것

- **나누고 합치기:** `disassemble`, `disassemble_to_groups`, `disassemble_complete_character`, `assemble`, `combine_character`, `combine_vowels`, `remove_last_character`.
- **살펴보기:** `get_choseong`(한글 외 글자를 남기는 옵션 포함), `get_jungseong`, `get_jongseong`, `has_batchim`(아무 받침·홑받침·겹받침), `can_be_choseong`·`can_be_jungseong`·`can_be_jongseong`.
- **조사:** `josa`, `josa_pick`. es-hangul이 받는 14가지(`이/가`, `을/를`, `은/는`, `으로/로`, `와/과` …)를 `Josa` enum으로 받는다.
  - ㄹ 받침 뒤 `으로` 계열은 짧은 쪽(`길로`)이다.
  - 대문자 영어 단어는 마지막 글자의 한글 이름으로 고른다(`URL을`).
- **숫자를 말로:** `number_to_hangul`, `number_to_hangul_mixed`(`1억2,345만6,789`), `amount_to_hangul`(금액), `susa`(하나·둘, 한·두), `seosusa`(첫째·둘째), `days`(하루·이틀).
- es-hangul이 예외를 던지는 곳에서는 `Err` 또는 `None`을 돌려준다.

## 대조 (2026-12-20 실측)

`cargo test -p stdkit-hangul --test compare_tools`가 es-hangul 2.4.0을 Node 26.0.0에서 실시간으로 돌린다. 결과는 UTF-8 텍스트로 비교하고, 예외는 우리 쪽 `Err`/`None`과 짝지었다.

| 대상 | 입력 | 결과 |
|---|---|---|
| 22개 함수 전부 | 4,650,298건 | 모두 같음 |
| 한 글자 입력 | BMP의 모든 유니코드 스칼라 값, 그 위는 97개마다 하나 | 같음 |
| `assemble` | 음절 11,172개 × 자모 51개, 자모 세 개 조합 전부(132,651개) 등 1,543,382건 | 같음 |
| 조사 | 음절 11,172개와 영어 단어 × 14가지 | `josa` 237,929건, `josa_pick` 156,968건 같음 |
| 문장 | macOS 한국어 번역 문자열, 결합 문자·이모지·다른 문자를 섞은 판 | 같음 |
| 숫자 | 0~100,000, 10의 거듭제곱과 그 이웃(1e21까지), 소수·음수·무한대 | 같음 |

**일부러 다르게 둔 곳** (비교에서 뺐다)
- **지수 표기 숫자 48건:** JavaScript가 숫자를 지수로 쓰는 범위(1e21 이상, 1e-6 미만)이다.
  - es-hangul은 이 범위에서 `일만undefined백undefined십undefined`나 `1.5e+21`처럼 엉뚱한 글을 돌려준다.
  - 우리는 `None`을 돌려준다. 이 48건이 모두 `None`인지도 시험이 확인한다.
- **마지막 글자가 BMP 밖(이모지 등)일 때 `remove_last_character`:** es-hangul은 UTF-16 대리쌍의 절반만 지워서 깨진 문자를 남긴다. Rust 문자열은 그걸 담을 수 없어서 글자 하나를 통째로 지운다.
- **`can_be_jungseong`:** es-hangul은 `"toString"`처럼 JavaScript 객체 기본 속성 이름에도 `true`를 낸다. 우리는 모음만 `true`다.

**맞추면서 실측으로 찾은 것**
- `get_choseong`·`get_jungseong`·`get_jongseong`은 문자열을 Unicode NFD로 바꾼 뒤 고른다. 그래서 Node(ICU 78.3, Unicode 17.0)의 NFD를 그대로 측정해 `src/nfd.rs`에 넣었다.
  - 분해 2,081개, 결합 문자 964개(정렬 순서 55단계), JavaScript `\s` 25자.
  - 한글 외 글자를 남기는 옵션에서는 `é`가 `e` + 결합 기호로 나뉘어 나온다. es-hangul과 같다.
- `combine_character`에 한 글자 겹모음(`"ㅘ"`)을 주면 검사는 통과하지만 다른 음절이 나온다. es-hangul과 같게 두었다. 나뉜 꼴(`"ㅗㅏ"`)을 주면 된다.
- `number_to_hangul_mixed`의 천 단위 쉼표는 Node 기본 로캘(en-US)의 `toLocaleString()`이다.

## 속도

- 측정 명령: `cargo run --release -p stdkit-hangul --example bench`
- 조건: 2026-12-20, M2 Air, 프로세스 안 시간만(시작 시간 제외), 5회 중 최고 기록, Node 26.0.0.

| 작업 (입력) | stdkit | es-hangul 2.4.0 | 비교 |
|---|---|---|---|
| `disassemble` (223,560자) | 4.5ms | 33.6ms | 우리가 7.5배 빠름 |
| `get_choseong` (223,560자) | 6.0ms | 10.0ms | 1.7배 |
| `assemble` (자모로 나눈 20,000자) | 17.8ms | 21,671ms | 1,218배 |
| `josa` (한 음절 단어 11,172개) | 0.36ms | 0.37ms | 같음 |
| `number_to_hangul` (숫자 100,000개) | 15.9ms | 63.1ms | 4.0배 |

- (추론) es-hangul `assemble`은 한 글자를 붙일 때마다 그때까지 만든 문자열 전체를 다시 쪼갠다. 그래서 입력이 길수록 느려지는 것으로 보인다. 같은 로직을 쓰는 우리 쪽은 마지막 글자만 꺼낸다.

## 출처

es-hangul 2.4.0 (MIT, Copyright (c) 2024 Viva Republica, Inc) — https://github.com/toss/es-hangul. 원문: [`licenses/es-hangul-MIT.txt`](licenses/es-hangul-MIT.txt). NFD 표는 Unicode License v3.

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
