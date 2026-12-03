# stdkit-json

JSON 파싱·직렬화 (Go `encoding/json`, Python `json`). 표준 라이브러리만 사용.

```rust
let v = stdkit_json::from_str(text)?;          // 엄격 파싱, 오류에 줄·칸
let n = v["model"]["vocab"]["hello"].as_i64(); // 없는 키는 Null
let s = stdkit_json::to_string(&v);            // 압축. to_string_pretty = 2칸 들여쓰기
```

속도: HF `tokenizer.json` 3개(10.8MB) 기준. 측정 명령은 `cargo run --release -p stdkit-json --example bench`, 2026-11-29, M2 Air. 압축 출력 크기는 세 도구 모두 7,150,003바이트로 같다.

| | stdkit | Python `json`(C 가속) | node |
|---|---|---|---|
| 파싱 | 40.9ms | 63.6ms (1.55배) | 43.6ms (1.07배) |
| 직렬화 | 23.5ms | 38.1ms (1.62배) | 44.1ms (1.88배) |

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

## 공격 입력 한도 (2026-12-03 레드팀)

- 읽기(파싱)는 중첩 512단계에서 오류로 멈춘다. 100,000단계 입력에서 확인했다.
- 프로그램이 직접 만든 깊은 값은 막지 않는다. 100,000단계로 중첩해 만든 값을 `to_string`에 넘기면 스택이 넘친다(실측). 1,000,000단계 값은 drop할 때도 넘친다(실측). 외부 입력을 파싱해 만든 값은 512단계를 넘을 수 없어서 해당하지 않는다.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
