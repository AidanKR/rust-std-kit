# stdkit-jsonquery

JSON 질의: JSONPath(RFC 9535)와 JMESPath. 표준 라이브러리만 사용하고, `stdkit-json` 값 위에서 동작한다.

```rust
let doc = stdkit_json::from_str(text)?;
let names = stdkit_jsonquery::jsonpath(&doc, "$.users[?@.age > 30].name")?;   // Vec<&Value>
let top = stdkit_jsonquery::jmespath(&doc, "sort_by(users, &age)[-1].name")?;  // Value
```

## 들어 있는 것

**JSONPath (RFC 9535)**
- 선택자: 이름, `*`, 인덱스, 슬라이스, 필터 `?`, 하위 탐색 `..`
- 필터 함수 5개: `length`, `count`, `match`, `search`, `value`
- RFC 9535의 타입 규칙(well-typedness)에 어긋나는 쿼리는 거부한다.
- 결과에 정규화 경로(`$['a'][0]`)를 붙여 돌려준다: `query_located`.
- 정규식은 I-Regexp(RFC 9485)를 직접 구현했다.
  - Pike VM 방식이라 역추적이 없다.
  - `\p{..}`에 쓰는 유니코드 범주 표는 Python 3.12 `unicodedata`(Unicode 15.0)에서 `tools/gen_categories.py`로 만들었다.

**JMESPath**
- jmespath.py 1.1.0의 lexer·parser·인터프리터를 규칙 그대로 옮겼다.
- 함수 26개가 들어 있다.
- Python과 같은 동작:
  - 정수와 실수를 구분한다(`avg`는 실수, `ceil`과 `floor`는 정수).
  - 슬라이스 규칙과 참/거짓 판정이 같다.
  - 오류 종류 5가지(`syntax`, `invalid-type`, `invalid-value`, `invalid-arity`, `unknown-function`)를 같은 경우에 낸다.

## 대조 (2026-11-30 실측)

| 대상 | 결과 |
|---|---|
| JSONPath Compliance Test Suite (커밋 20ebdcc) | 715/715 통과 |
| JMESPath compliance tests (jmespath.py 커밋 2812594, 16개 파일) | 908/908 통과 |
| 무작위 JMESPath 4,000건 vs jmespath 1.1.0 | 3,986/3,986 같음 |
| 무작위 JSONPath 4,000건 vs python-jsonpath 2.2.2 strict | 4,000/4,000 같음 |
| 무작위 JSONPath(필터 없음) 2,000건 vs jsonpath-plus 11.3.0 | 1,954 같음 (참고용) |

- 표준 테스트 두 개는 `.refs`에서 읽어 돌린다. 테스트 파일은 `tests/jsonpath_cts.rs`, `tests/jmespath_compliance.rs`다.
- 무작위 대조는 `tests/compare_tools.rs`가 도구를 실시간으로 돌린다. 입력은 시드를 고정한 무작위 문서와 쿼리다.
- **JMESPath:** 결과 값 1,297건과 오류 종류 2,689건이 같다. 나머지 14건은 jmespath.py가 JMESPath 오류가 아닌 Python 내부 오류(TypeError 등)를 낸 경우라 비교에서 뺐다.
- **python-jsonpath:** 값, 정규화 경로, 순서가 모두 같다.
  - 4,000건 가운데 28건은 python-jsonpath가 strict 모드에서도 문자열에 슬라이스를 적용한 경우다(RFC 9535에서 슬라이스는 배열에만 적용된다). 문자열에서 나온 노드를 빼면 같아진다는 것을 테스트가 건마다 확인한다.
- **jsonpath-plus:** RFC 9535가 아니어서 문자열 인덱싱 등 의미가 다르다. 일치 수만 센다.
- 쓰지 못한 도구: jsonpath-rfc9535 2.0.2. 의존성 `iregexp-check`가 승인 목록에 없어서 설치하지 않았고, 그래서 import되지 않는다.

## 속도

- 측정 명령: `cargo run --release -p stdkit-jsonquery --example bench`
- 조건: 2026-11-30, M2 Air, 프로세스 안 시간만(시작 시간 제외), 3회 중 최고 기록.
- 문서 읽기(JSON 파싱) 시간은 빼고 쟀다.

| 작업 | stdkit | Python 도구 | jsonpath-plus |
|---|---|---|---|
| 무작위 JMESPath 4,000건 (컴파일+실행) | 6.8ms | jmespath 88.5ms (13배) | — |
| 무작위 JSONPath 4,000건 (파싱+실행) | 2.4ms | python-jsonpath 180.0ms (75배) | — |
| `[?id > \`1\`].name` (2만 건, 1.4MB) | 2.2ms | jmespath 28.8ms (13배) | — |
| `[*].tags[0]` | 1.8ms | 14.4ms (8배) | — |
| `length([?contains(keys(@), 'name')])` | 20.7ms | 62.5ms (3배) | — |
| `$[?@.id > 1].name` | 1.6ms | python-jsonpath 172.9ms (108배) | 16.7ms (10배) |
| `$..name` | 3.0ms | 398.8ms (133배) | 27.9ms (9배) |
| `$[*].tags[0]` | 0.4ms | 106.2ms | 5.4ms |

- jsonpath-plus에는 같은 필터를 자기 문법(`?(@.id > 1)`)으로 줬다.
- 빈 상태 release 빌드(`stdkit-json` 포함): 3.2초.

## 출처

- JMESPath 구현은 jmespath.py 1.1.0을 옮긴 것이다(MIT License, Copyright (c) 2013 Amazon.com, Inc. or its affiliates).
- 유니코드 범주 표는 Unicode Character Database 15.0 데이터를 Python `unicodedata`로 뽑은 것이다.

## 공격 입력 한도 (2026-12-03 레드팀)

- JMESPath: 식의 중첩이 256단계를 넘으면 문법 오류다. `!`, `[`, `{`, `[?`는 2단계로 센다.
- JSONPath: 괄호·필터·함수 호출의 중첩이 128단계를 넘으면 오류다.
- I-Regexp(`match`, `search`): 그룹 중첩 128단계, 컴파일한 명령 20,000개를 넘는 패턴은 I-Regexp가 아닌 패턴처럼 매치되지 않는다.
- 측정: 모든 한도 근처와 100,000단계 입력을 2 MiB 스택 스레드(디버그 빌드)에서 돌려 넘침 없이 오류가 나는 것을 확인했다(`tests/hostile.rs`).
- CTS 715/715, JMESPath compliance 908/908은 그대로다.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
