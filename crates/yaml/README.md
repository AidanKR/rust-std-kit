# stdkit-yaml

YAML 1.2 (Python `PyYAML`, JS `yaml`/`js-yaml`, Rust `serde_yaml` 계열 대응). 표준 라이브러리만 사용.

## 단계

| 단계 | 내용 | 상태 |
|---|---|---|
| ① | 스캐너·파서 → 이벤트 (`Parser`, `parse_events`) | 완료 |
| ② | 로더: 이벤트 → 값 (`load`, `load_all`, core schema) | 완료 |
| ③ | 출력기 (`dump`, `dump_all`, block style) | 완료 |
| ④ | YAML 1.1 호환 옵션 (yes/on, 0777, `<<`) | 예정 |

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
- 성능: 안 잼.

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
