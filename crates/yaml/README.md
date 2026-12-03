# stdkit-yaml

YAML 1.2 (Python `PyYAML`, JS `yaml`/`js-yaml`, Rust `serde_yaml` 계열 대응). 표준 라이브러리만 사용.

```rust
let y = stdkit_yaml::load(text)?;               // YAML 1.2 core schema. 여러 문서는 load_all
let port = y["server"]["port"].as_i64();        // 없는 키는 Null
let out = stdkit_yaml::dump(&y);                // block style
```

속도: Phi-3.5 `tokenizer.json`을 PyYAML `safe_dump`으로 바꾼 1.4MB 문서 기준. 측정 명령은 `cargo run --release -p stdkit-yaml --example bench`, 2026-11-29, M2 Air. `model.vocab` 항목 수는 세 도구 모두 32,000개.

| stdkit | PyYAML `CSafeLoader`(libyaml) | npm `yaml` 2.9.1 | PyYAML `SafeLoader`(순수 Python) |
|---|---|---|---|
| 41.1ms | 419.7ms (10.2배) | 5,159ms (126배) | 4,182ms (102배) |

- 이 측정을 하다가 로더의 중복 키 검사가 항목 수의 제곱에 비례하는 것을 발견해 고쳤다.
  - 고치기 전에는 985ms로, `CSafeLoader`보다 2배 느렸다.
  - 지금은 스칼라 키를 해시로 찾는다. 키가 같은지 판정하는 규칙은 그대로다.

## 단계

| 단계 | 내용 | 상태 |
|---|---|---|
| ① | 스캐너·파서 → 이벤트 (`Parser`, `parse_events`) | 완료 |
| ② | 로더: 이벤트 → 값 (`load`, `load_all`, core schema) | 완료 |
| ③ | 출력기 (`dump`, `dump_all`, block style) | 완료 |
| ④ | YAML 1.1 호환 (`Schema::Yaml11`, `<<` merge) | 완료 |

## 테스트 (2026-11-29 실측)

- 공식 yaml-test-suite (data 브랜치 `6ad3d2c`, 2022-01-17): **402 / 402 통과**.
  - 정상 입력 307개: `test.event`와 이벤트가 한 줄씩 전부 같아야 통과.
  - 오류 입력 95개: 오류를 내면 통과. 오류 위치·메시지는 비교하지 않는다.
- 스위트는 커밋하지 않는다(MIT, `.refs/yaml-test-suite`에 clone). 없으면 테스트 실패,
  `STDKIT_SKIP_SUITE=1`일 때만 건너뜀. 다른 위치는 `YAML_TEST_SUITE=<dir>`.
- 로더: in.json이 있는 정상 사례 **279 / 279 일치** (in.json 282개 중 3개는 오류 사례 폴더라 제외).
  비교 코드의 문자열 비교를 일부러 망가뜨리면 37/279로 떨어지는 것을 확인함(비교가 실제로 돈다는 확인).
- npm `yaml` 2.9.1(core schema)과 평문 스칼라 해석 비교: **81 / 81 같음**
  (null·bool 철자, 0o/0x, 부동소수, .inf/.nan, i64 넘는 정수, `yes`/`on`은 문자열 등).
- 출력기 왕복 (같은 값으로 다시 읽히는지):
  - 이 crate: suite 정상 문서 559개 load→dump→load 전부 같음, 무작위 값 3,000개 전부 같음(복합 키·태그·NaN 포함).
  - npm `yaml` 2.9.1: 무작위 문서 1,500개 전부 같음 (숫자는 값으로 비교 — JS는 정수/실수 구분 없음).
  - PyYAML 6.0.3 (YAML 1.1): 무작위 문서 1,500개 전부 같음 (정수/실수 종류까지 비교).
- YAML 1.1 (`Schema::Yaml11`) vs PyYAML 6.0.3 `safe_load`: 스칼라·문서 101개 중 **98 / 98 같음**,
  나머지 3개는 일부러 다르게 둔 것(아래). bool 철자, `0777`·`0b`·`0x`·`_`, 60진수, `1e3`(점 없으면 문자열),
  timestamp, `<<` merge(목록 순서·덮어쓰기 포함) 대조.
- 성능: 안 잼.

## YAML 1.1 모드 (`LoadOptions::default().with_schema(Schema::Yaml11)`)

- 해석 규칙은 PyYAML 6.0.3 SafeLoader의 implicit resolver 정규식을 손으로 옮긴 것.
- timestamp는 날짜 타입이 없어서 `Yaml::Tagged("tag:yaml.org,2002:timestamp", 원문)`으로 둔다.
- `<<` merge: PyYAML `flatten_mapping`과 같은 순서(병합된 키가 앞, 자기 키가 덮어씀, 목록은 앞쪽이 우선).
  core 모드에서도 `with_merge_keys(true)`로 켤 수 있다.
- PyYAML과 다른 점(테스트에서 PyYAML 쪽이 예외를 내는 것을 확인): `=`, 키가 아닌 자리의 `<<`는
  PyYAML이 생성자가 없어 예외를 내지만, 여기서는 문자열로 읽는다.

## 출력 규칙

- YAML 1.1 파서도 같은 값을 읽게 쓴다. 실측(PyYAML 6.0.3): 따옴표 없는 `yes`→True, `0777`→511,
  `2001-12-14`→date, `1e16`→문자열. 그래서 이런 문자열은 따옴표로 감싸고, float에는 항상 `.`과 부호 있는 지수를 붙인다(`1.0e+16`).
- 문자열: 안전하면 plain, 아니면 작은따옴표, 제어문자·NEL/LS/PS·BOM이 있으면 큰따옴표+이스케이프. 여러 줄은 `|`/`|-`/`|+`.
- 빈 컬렉션만 `[]`/`{}`, 나머지는 block style. 스칼라가 아닌 키는 `? ` 형식.

## 로더 규칙

- YAML 1.2.2 core schema. `yes`/`no`/`on`/`off`는 문자열 (PyYAML은 YAML 1.1이라 bool로 읽음).
- i64를 넘는 정수는 가장 가까운 f64.
- 중복 키는 오류(npm `yaml`과 같음). `LoadOptions::with_allow_duplicate_keys(true)`면 마지막 값 (PyYAML과 같음).
- alias 펼치기 노드 수 상한 기본 1,000,000 (`with_max_alias_nodes`), 복사 전에 검사.
- 컬렉션 중첩 상한 512 (깊은 입력의 처리 시간·스택 보호).
- core 밖 태그는 `Yaml::Tagged(tag, 값)`으로 둔다. 자기 자신을 가리키는 재귀 alias는 지원하지 않음(오류).

## 의존

외부 crate 0개. dev-dependency는 같은 workspace의 `stdkit-json` 하나(테스트에서 suite의 in.json을 읽는 데만 씀).

## 구현 메모

libyaml의 스캐너·파서 구조를 따르고, YAML 1.2 규칙을 더했다: flow 안 JSON형 키 뒤 붙은 `:`,
flow mapping 안 여러 줄 키, 탭으로 블록 컬렉션 들여쓰기 금지(스칼라·flow 앞 탭은 허용),
들여쓰기는 공백만 센다, 최상위 block scalar는 0칸 들여쓰기 허용, `...` 뒤 같은 줄 내용 금지.

## 공격 입력 한도 (2026-12-03 레드팀)

- 읽기(파싱)는 중첩 512단계에서 오류로 멈춘다. 100,000단계 입력에서 확인했다.
- 프로그램이 직접 만든 깊은 값은 막지 않는다. 100,000단계로 중첩해 만든 값을 `dump`에 넘기면 스택이 넘친다(실측). 외부 입력을 파싱해 만든 값은 512단계를 넘을 수 없어서 해당하지 않는다.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
