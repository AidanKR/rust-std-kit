# stdkit-date

영어 자연어 날짜·시각을 기준 시각에 대해 계산한다. 표준 라이브러리만 사용 (Python `dateparser`, npm `chrono-node` 대응).

```rust
let now = stdkit_date::DateTime::new(2026, 11, 30, 9, 41, 0).unwrap();
let p = stdkit_date::parse("next friday at 5pm", now).unwrap();   // p.value: 2026-12-04 17:00:00
let found = stdkit_date::find("Let's meet tomorrow at noon.", now);  // 문장 안 위치(바이트)와 값
```

## 읽는 것

| 종류 | 예 |
|---|---|
| 상대 표현 | `today`, `tomorrow`, `the day after tomorrow`, `3 days ago`, `in 2 weeks`, `five years later`, `a week after`, `next month`, `this week` |
| 요일 | `friday`, `last friday`, `next friday`, `this friday`, `on Friday`, `Monday, Jan 5, 2026` |
| 절대 날짜 | `2026-01-05`, `2026-01-05T10:30:00Z`, `1/5/2026`(월이 먼저), `Jan 5`, `January 5th, 2026`, `5 Jan 2026`, `4th of March`, `July 2020`, `January` |
| 시각 | `5pm`, `5:30 p.m.`, `17:30`, `noon`, `midnight`, `tonight`, `this morning`, `tomorrow morning`, `5pm EST`(시간대 약어 22개) |

- 날짜와 시각은 어느 순서로 써도 된다(`tomorrow at 5pm`, `5pm tomorrow`).
- 결과(`Parsed`)에 담기는 것:
  - 벽시계 시각
  - 날짜·시각이 글에 있었는지 여부
  - 글에 적힌 UTC 오프셋. 오프셋으로 시각을 변환하지는 않는다.

## 규칙

dateparser 1.5.1의 동작을 실측해서 그대로 따랐다.

- 날짜만 있으면 00:00이다.
- 상대 일(`tomorrow`, `in 3 days`)은 기준 시각의 시:분:초를 그대로 둔다.
- 시각만 있으면 기준일이다.
- 요일:
  - `friday`: 오늘까지 중 가장 최근의 금요일
  - `last friday`: 오늘 전의 금요일
  - `next friday`: 오늘 뒤 첫 금요일
  - `this friday`: 오늘 또는 다음 금요일
- 연도 없는 월·일은 기준 연도다. 2월 29일처럼 그해에 없는 날이면 가장 최근의 해로 간다.
- 월을 더할 때는 그 달의 마지막 날로 맞춘다(1월 31일 + 1개월 → 2월 28일 또는 29일).
- 시간대 약어의 오프셋은 dateparser가 주는 고정값이다(EST −5, PST −8, KST +9 등).
- **의도적으로 다른 곳:** `July 2020`이나 `January`처럼 월만 있으면 그달 1일로 둔다. dateparser는 기준일의 날짜를, chrono는 1일을 쓴다.

## 대조 (2026-11-30 실측)

`cargo test -p stdkit-date --test compare_tools`는 두 도구를 실시간으로 돌린다.
- 도구: dateparser 1.5.1, chrono-node 2.10.3
- 조건: 둘 다 TZ=UTC
- 입력: 시드를 고정한 문구 23종(962개)을 기준 시각 5개에 대해 계산했다. 총 4,810건이다.
- 기준 시각 5개:
  - 월요일 정오
  - 윤일 오전(목요일)
  - 새해 0시 5분(수요일)
  - 월말 23:30(월요일)
  - 일요일 오전

| 결과 | 건수 |
|---|---|
| dateparser와 같음 | 4,586/4,810 |
| 두 도구가 같은 날짜를 낸 경우 우리도 같음 | 4,191/4,191 |

- dateparser와 다른 224건은 모두 `month_year`(월+연도)다. 의도적으로 다르게 한 곳이고, 우리 값은 chrono와 같은 달의 1일 00:00이다.
- chrono와 날짜가 다른 경우:
  - 2월 29일·월말에 월·연을 더할 때
  - 요일만 쓴 경우와 `next 요일`
  - 연도 없는 월·일: chrono는 가장 가까운 해를 고른다.
- 날짜만 있을 때 chrono는 12:00, 우리와 dateparser는 00:00이다.

**문장 속 찾기 (`find`)**
- 위 문구를 문장 틀 4종에 넣은 906개 문장: 정확히 그 문구만 찾은 경우가 906/906이다. chrono는 881개다.
- Readability 테스트 페이지 130개(7,635줄)에서 dateparser `search_dates`와 chrono가 함께 찾은 구간은 1,161개다.
  - 같은 구간을 우리도 찾음: 1,127개
  - 두 도구가 같은 날짜를 준 893개는 우리도 모두 같은 날짜다.
  - 나머지 34개는 테스트가 이유를 하나씩 분류한다. 대부분 두 도구가 함께 틀린 경우다.

| 우리가 찾지 않은 이유 | 수 |
|---|---|
| 동사 "sat"을 토요일로 봄 | 12 |
| 연도 없는 숫자/숫자 (`24/7`, `4.2.7/4.3.3`, 프랑스식 `25/11`) | 14 |
| 숫자 범위 (`10–12`) | 5 |
| "in 3D" | 1 |
| 도구는 앞의 "about"까지 포함 (나머지는 우리도 찾음) | 2 |

## 속도

- 측정 명령: `cargo run --release -p stdkit-date --example bench`
- 조건: 2026-11-30, M2 Air, 프로세스 안 시간만(시작 시간 제외), 3회 중 최고 기록.
- dateparser `search_dates`만 1회 측정이다.

| 작업 | stdkit | dateparser 1.5.1 | chrono-node 2.10.3 |
|---|---|---|---|
| `parse` 4,810건 | 1.5ms | 1,882.8ms (1,255배) | 40.4ms (27배) |
| `find` 7,635줄 | 17.5ms | 5,451.4ms (311배) | 85.8ms (4.9배) |

- 빈 상태 release 빌드: 0.74초.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
