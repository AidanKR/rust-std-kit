# stdkit-json

JSON 파싱·직렬화 (Go `encoding/json`, Python `json`). 표준 라이브러리만 사용.

- `from_str` / `from_slice` — RFC 8259 엄격 파싱, 줄·칸 위치가 있는 오류, 깊이 제한(기본 512).
- `to_string`(압축) / `to_string_pretty`(2칸) / `to_string_with(SerializeOptions)` —
  Python `json.dumps`의 `indent`·`separators`·`ensure_ascii`·`sort_keys`와 같은 출력.
  float은 Python `repr`과 같은 형식(최단 왕복 자릿수, 동률은 짝수 쪽).
- `Value`, 삽입 순서를 지키는 `Map`, 정수/실수를 구분하는 `Number`.
- `ToJson` / `FromJson`, `encode` / `decode` (derive 없음, 직접 구현).

## Python과 다른 점 (테스트 `documented_differences_are_real`에서 Python 쪽 동작을 실제로 확인)

- `NaN`·`Infinity`·`-Infinity` 입력 거부 (Python은 받음).
- `1e400`처럼 f64를 넘는 수는 오류 (Python은 `inf`).
- `i64`/`u64` 범위를 넘는 정수는 f64로 바뀜 (Python은 정확한 큰 정수 유지).
- 짝 없는 서로게이트 `"\ud800"` 거부 (Rust 문자열은 유효한 유니코드여야 함).

## 테스트 (2026-11-29 실측)

- 단위 1 · doc-test 67 · conformance 8 · Python 대조 4 = 80개 통과.
- Python 대조: 고정 코퍼스 93개 입력 × dumps 5가지 옵션, 무작위 문서 600개, 무작위 float 50,000개.
- 성능: 안 잼.
