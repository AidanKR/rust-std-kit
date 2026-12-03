# stdkit-json-repair

LLM이 내놓는 깨진 JSON 복구 (Python `json-repair`, npm `jsonrepair` 대응). 표준 라이브러리만 사용.

```rust
let v = stdkit_json_repair::repair_value(llm_output)?;   // 값으로 받기
let s = stdkit_json_repair::repair(llm_output)?;         // 압축 JSON 문자열로 받기
let p = stdkit_json_repair::parse_partial(stream_so_far, &Default::default())?; // 스트리밍 중인 앞부분
```

속도: Mistral `tokenizer.json`(2.0MB) 기준. 측정 명령은 `cargo run --release -p stdkit-json-repair --example bench`, 2026-11-29, M2 Air. 3회 중 최고 기록.

| 입력 | stdkit | json-repair 0.64.9 | jsonrepair 3.15.0 |
|---|---|---|---|
| 올바른 JSON | 7.1ms | 17.8ms (2.5배) | 58.8ms (8.3배) |
| 60% 지점에서 자른 JSON | 16.3ms | 260.9ms (16.1배) | 31.5ms (1.9배) |

- 출력 크기
  - 올바른 JSON: 셋 다 1,234,862바이트.
  - 자른 JSON: 우리와 jsonrepair가 752,340바이트, json-repair는 752,262바이트.
- 이 측정을 하다가 버그를 발견해 고쳤다.
  - 증상: 문자열 안에 ```가 있으면(어휘 키 `"▁```"`) 코드 펜스로 보고 거기서 잘랐다.
  - 수정 1: 엄격한 JSON으로 읽히는 입력은 그대로 돌려준다.
  - 수정 2: 펜스는 줄 맨 앞에 있는 ```만 인정한다.
  - 회귀 테스트를 추가했다.

| 단계 | 내용 | 상태 |
|---|---|---|
| (a) | 복구: `repair`, `repair_value` | 완료 |
| (b) | 스트리밍 부분 파싱: `StreamParser`, `parse_partial` | 완료 (도구 일치 250/250 · 안정 모드 245/245) |

## 고치는 것

Markdown 코드펜스와 앞뒤 설명문, `//` `/* */` `#` 주석, 작은따옴표·둥근따옴표·백틱, 따옴표 없는 키·값,
`True`/`False`/`None`/`undefined`, 후행·중복·누락 쉼표, 잘린 끝(닫는 따옴표·괄호 보충), 문자열 안 날 줄바꿈,
`"a" + "b"` 이어붙이기, `...` 자리표시, 짝 안 맞는 괄호(`[1, 2}`). 올바른 JSON은 값이 바뀌지 않는다.

## 대조 (2026-11-29 실측)

같은 입력 92개를 json-repair 0.64.9 (Python 3.12 venv)와 jsonrepair 3.15.0에 실시간으로 넣어 비교한다.

- 두 도구가 같은 값: **71개 — 이 crate도 71개 전부 같음** (숫자는 값으로 비교).
- 두 도구가 다른 값: **21개 — 아래 표의 답으로 고정**. 테스트는 두 도구가 여전히 다른지도 확인한다.
- 표의 답 하나를 일부러 틀리게 바꾸면 테스트가 실패하는 것을 확인함.
- 주의: json-repair는 최신 0.64.9로 대조했다. 0.45.0(Python 3.9용 옛 판)은 쓰지 않았고 그 판의 동작은 안 잼.

| 입력 | 우리 답 | 따른 쪽 |
|---|---|---|
| `{"a":` | `{"a":null}` | jsonrepair (json-repair는 `""`) |
| 설명문 + 코드펜스, `The answer is {...} ok` | 안의 JSON만 | json-repair (jsonrepair는 오류 또는 배열) |
| `# c` 다음 JSON | JSON만 | json-repair (`#`은 주석) |
| `"x" + "y"` | `"xy"` | jsonrepair |
| `+1` | `1` | json-repair (jsonrepair 오류) |
| `01`, `1_000` | 문자열 그대로 | jsonrepair (ID일 수 있어 데이터 보존) |
| `-` | `0` | jsonrepair |
| `NaN`, `Infinity` | 문자열 | jsonrepair (JSON에 없는 값) |
| `undefined` | `null` | jsonrepair |
| `null,,` | 쉼표 무시 | json-repair (jsonrepair 오류) |
| `[1,2] [3]`, `{..}{..}` | 배열로 묶음 | json-repair (jsonrepair 오류) |
| `hello`, `"str` | 문자열 | jsonrepair (json-repair는 `""`) |
| `\x41` | `A` | json-repair |
| `\q` (모르는 이스케이프) | 역슬래시 유지 | json-repair (데이터 보존) |
| 백틱 문자열 | 안의 텍스트 | jsonrepair |

## 부분 파싱 (b)

엄격한 JSON 문법으로 앞부분만 온 텍스트를 읽어 지금까지의 값을 낸다. 열린 `[` `{`는 닫아 준다.
키만 왔거나 `:` 뒤 값이 아직 없는 멤버는 뺀다. 앞부분으로도 JSON이 될 수 없으면 `PartialError`(위치 포함).
옵션 `PartialOptions`: 미완성 문자열(`strings`), 끝에 걸린 숫자(`numbers`), 시작된 `true`/`false`/`null`(`literals`)을
넣을지. 셋 다 끄면 화면에 보여도 다시 바뀌지 않는 값만 나온다(안정 모드).

자체 테스트 (2026-11-29 실측):
- 올바른 JSON 600개의 모든 앞부분(글자 단위): 오류 0, 끝까지 받으면 원래 값과 같음.
- 안정 모드: 같은 600개에서 앞부분이 길어질 때 값이 줄거나 바뀌지 않고 자라기만 함.
- `StreamParser`에 1~8글자씩 나눠 넣은 결과 = 같은 앞부분을 `parse_partial`한 결과 (200개).
- 잘못된 앞부분 14개는 오류, 올바른 앞부분 17개는 통과.
- `StreamParser::push`는 매번 전체를 다시 읽는다(조각 수 × 길이). 성능: 안 잼.
- 외부 대조: partial-json-parser 0.2.1.1.post7(Python 3.12 venv)와 npm partial-json 0.1.7에 같은 입력 261개
  (경계 사례 + 문서 2개의 모든 앞부분)를 실시간으로 넣어 비교.
  - 기본 모드(두 도구 `Allow.ALL`): 두 도구 일치 250개 → **우리도 250개 전부 같음**. 둘 다 예외 5개 → 우리는 값 없음.
    두 도구 불일치 4개(`1.`처럼 `.`에서 끊긴 숫자: partial-json-parser는 정수부 유지, partial-json은 버림) → 정수부 유지로 고정.
  - 안정 모드(두 도구 `Allow.ARR | Allow.OBJ`, 우리는 strings·numbers·literals 끔): 두 도구 일치 245개 → **전부 같음**, 둘 다 예외 12개.
  - 일부러 다르게 둔 것(테스트가 도구 쪽이 여전히 다른지 확인):
    - 끝나지 않은 문자열 끝의 공백 `"héllo ` → 두 도구는 입력을 먼저 trim해서 공백을 잃음, 우리는 유지.
    - 안정 모드의 최상위 맨 숫자 `1`, `12`, `-1`, `0` → 두 도구는 값으로 냄, 우리는 더 자랄 수 있어 값 없음.
    - 짝 없는 서로게이트로 끝남 `"\ud83d` → 두 도구는 반쪽 서로게이트를 그대로 둠, Rust 문자열은 담을 수 없어 우리는 반쪽을 버림.
  - 빈 입력·`-`: 두 도구는 예외, 우리는 `Ok(None)`(아직 값 없음).

## 그 밖의 테스트

- 올바른 JSON 3,000개(압축·기본·들여쓰기 출력): 복구 전후 값이 전부 같음.
- 무작위로 망가뜨린 JSON 5,000개: 패닉 0, 결과는 전부 유효한 JSON (빈 입력·주석만 있는 입력만 `Empty`).
- 중첩 상한 512.
- 성능: 안 잼.

## 의존

외부 crate 0개. 같은 workspace의 `stdkit-json`(값 타입·직렬화)을 쓴다.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
