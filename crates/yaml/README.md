# stdkit-yaml

YAML 1.2 (Python `PyYAML`, JS `yaml`/`js-yaml`, Rust `serde_yaml` 계열 대응). 표준 라이브러리만 사용.

## 단계

| 단계 | 내용 | 상태 |
|---|---|---|
| ① | 스캐너·파서 → 이벤트 (`Parser`, `parse_events`) | 완료 |
| ② | 로더: 이벤트 → 값 (core schema) | 예정 |
| ③ | 출력기 | 예정 |
| ④ | YAML 1.1 호환 옵션 (yes/on, 0777, `<<`) | 예정 |

## 테스트 (2026-11-29 실측)

- 공식 yaml-test-suite (data 브랜치 `6ad3d2c`, 2022-01-17): **402 / 402 통과**.
  - 정상 입력 307개: `test.event`와 이벤트가 한 줄씩 전부 같아야 통과.
  - 오류 입력 95개: 오류를 내면 통과. 오류 위치·메시지는 비교하지 않는다.
- 스위트는 커밋하지 않는다(MIT, `.refs/yaml-test-suite`에 clone). 없으면 테스트 실패,
  `STDKIT_SKIP_SUITE=1`일 때만 건너뜀. 다른 위치는 `YAML_TEST_SUITE=<dir>`.
- 성능: 안 잼.

## 구현 메모

libyaml의 스캐너·파서 구조를 따르고, YAML 1.2 규칙을 더했다: flow 안 JSON형 키 뒤 붙은 `:`,
flow mapping 안 여러 줄 키, 탭으로 블록 컬렉션 들여쓰기 금지(스칼라·flow 앞 탭은 허용),
들여쓰기는 공백만 센다, 최상위 block scalar는 0칸 들여쓰기 허용, `...` 뒤 같은 줄 내용 금지.
