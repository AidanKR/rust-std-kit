# stdkit-json-repair

LLM이 내놓는 깨진 JSON 복구 (Python `json-repair`, npm `jsonrepair` 대응). 표준 라이브러리만 사용.

| 단계 | 내용 | 상태 |
|---|---|---|
| (a) | 복구: `repair`, `repair_value` | 완료 |
| (b) | 스트리밍 부분 파싱 | 예정 (대조 도구 partial-json-parser·partial-json 다운로드 승인 대기) |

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

## 그 밖의 테스트

- 올바른 JSON 3,000개(압축·기본·들여쓰기 출력): 복구 전후 값이 전부 같음.
- 무작위로 망가뜨린 JSON 5,000개: 패닉 0, 결과는 전부 유효한 JSON (빈 입력·주석만 있는 입력만 `Empty`).
- 중첩 상한 512.
- 성능: 안 잼.

## 의존

외부 crate 0개. 같은 workspace의 `stdkit-json`(값 타입·직렬화)을 쓴다.
