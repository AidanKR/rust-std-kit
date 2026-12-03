# stdkit-html

HTML 파싱, HTML→마크다운 변환(Python `markdownify`, npm `turndown` 대응), 본문 추출(npm `@mozilla/readability`, Python `trafilatura` 대응). 표준 라이브러리만 쓰고 외부 의존은 0개다.

```rust
let a = stdkit_html::extract(html).unwrap();      // 본문만: a.title, a.markdown, a.text
let md = stdkit_html::to_markdown(html);          // 문서 전체를 마크다운으로
let doc = stdkit_html::parse(html);               // DOM: find_all, attr, text_content, to_markdown(node)
```

토큰(o200k, 아래 130페이지 합계, 2026-11-29 실측): 원본 HTML 6,923,013 → `to_markdown` 998,395(14.4%) → `extract` 424,238(6.1%).

| 단계 | 내용 | 상태 |
|---|---|---|
| (a) | HTML→마크다운 `to_markdown` | 완료 |
| (b) | 본문 추출 `extract` | 완료 |

## (a) 마크다운 대조 (2026-11-29 실측)

markdownify 1.2.4(Python 3.12 venv)와 turndown 7.2.5를 테스트가 실시간으로 실행해 비교한다.
- markdownify 옵션: `heading_style="ATX", bullets="-", strong_em_symbol="*"`
- turndown 옵션: `atx`, `-`, `fenced`, `*`, `**`, `---`

**짧은 예제 60개**
- 두 도구 결과가 같은 36개: 우리 결과도 36개 모두 같다.
- 두 도구 결과가 다른 24개: 아래 기준으로 정한 답에 맞췄다. 테스트는 두 도구가 아직 서로 다른지도 확인한다.

| 다른 점 | 우리가 따른 쪽 |
|---|---|
| 목록 기호 | markdownify(`- `, `1. `). turndown은 `-   `, `1.  `를 쓴다 |
| 표 | markdownify(파이프 표). 셀 안의 `\|`는 이스케이프한다 |
| `<del>` `<s>` | markdownify(`~~`) |
| `<code>`가 없는 `<pre>` | markdownify(펜스로 감쌈) |
| `<script>` `<style>` | markdownify(지움) |
| 인용문 안의 빈 줄 | markdownify(`>` 뒤에 공백을 두지 않음) |
| 코드 언어 | turndown(`class="language-x"`를 펜스에 붙임) |
| 이스케이프 | turndown(`*` `_` `` ` `` `[` `]` `\`, 그리고 줄 맨 앞의 `-` `#` `>` `1.`) |
| `<dl>` | turndown(평문 문단) |
| 고아 `<li>` | turndown(`- `) |
| 공백만 있는 줄 | 둘 다 남기지만 우리는 비운다(코드 펜스 안은 그대로). 줄어든 토큰은 0.02%(998,579 → 998,395) |

**실제 웹페이지 130개** (Mozilla Readability `test/test-pages`의 source.html)
- 기준: 두 도구가 똑같이 만든 줄(합의 줄, 양끝 공백을 지우고 목록 기호 공백을 하나로 맞춘 뒤 비교) 가운데 우리 결과에도 있는 비율.
- 결과: 합의 줄 17,883줄 중 우리 결과에 있는 줄 17,879줄(**99.98%**). 테스트 하한은 99.9%.
- 빠진 4줄은 모두 salon-1 페이지다.
  - 원인: `<li>` 안에 script가 있는데, 우리는 script를 지운다.
  - 그래서 우리 결과는 `- - Previous`처럼 중첩 목록이 한 줄에서 시작한다.
- `<noscript>` 안은 두 도구처럼 일반 HTML로 읽는다(스크립팅 꺼짐 기준). 이미지 지연 로딩의 대체 이미지나 다운로드 링크 같은 실제 내용이 이 안에 들어 있다.

## (b) 본문 추출 대조 (2026-11-29 실측)

readability 0.6.0(jsdom 31.0.1 위)과 trafilatura 2.4.0을 테스트가 실시간으로 실행해 같은 130페이지의 본문 텍스트를 비교한다.
- 기준: 단어 F1. 단어는 글자·숫자 연속이고 소문자로 맞춘다. 한자·가나는 한 글자를 한 단어로 센다.
- 두 도구끼리 F1 ≥ 0.9인 109페이지: 우리도 **109페이지 모두** 두 도구 각각과 F1 ≥ 0.9.
- 130페이지 전부: 공백을 접어 비교하면 **우리 텍스트 = readability 텍스트**(130/130). 공백까지 같은 페이지는 61개.
- 평균 F1: readability와 1.0000, trafilatura와 0.9335(readability와 trafilatura 사이는 0.9335).
- 두 도구가 갈린 21페이지는 21개 모두 readability 쪽에 더 가깝다. readability 알고리즘을 옮겼기 때문이다.
- 옮기지 않은 부분: JSON-LD 메타데이터(제목·저자), `<noscript>` 이미지 풀기, 지연 로딩 이미지 고치기, 상대 URL 고치기, 페이지 넘김.
  - 이 때문에 130페이지의 텍스트가 달라지지는 않았다.
  - `markdown`에서는 지연 로딩 이미지와 상대 URL이 원본 그대로 남는다.

## 속도

`cargo run --release -p stdkit-html --example bench`
- 측정 조건: 같은 130페이지(25.7MB). 우리와 마크다운 도구는 5회, 추출 도구는 2회 중 최고 기록. 프로세스 시작 시간은 뺐다. M2 Air.

| 작업 | 도구 | 시간 | 처리량 |
|---|---|---|---|
| 마크다운 | stdkit-html | 165ms | 155.7MB/s |
| 마크다운 | turndown 7.2.5 (node) | 1,023ms (6.2배) | 25.2MB/s |
| 마크다운 | markdownify 1.2.4 (Python 3.12) | 2,980ms (18.0배) | 8.6MB/s |
| 추출 | stdkit-html | 331ms | 77.7MB/s |
| 추출 | readability 0.6.0 + jsdom 파싱 (node) | 6,909ms (20.9배) | 3.7MB/s |
| 추출 | trafilatura 2.4.0 (Python 3.12) | 1,830ms (5.5배) | 14.1MB/s |

## 파서 범위

- 지원
  - WHATWG 방식 토크나이저: 문자 참조 2,231개, 속성 값의 레거시 규칙, `&#x80;`~`&#x9F;`의 Windows-1252 매핑, RAWTEXT·RCDATA 요소.
  - 단순화한 HTML5 트리 구성: `p` `li` `dt` `dd` 표 셀·행 `option`의 암시적 닫힘, void 요소, 범위가 있는 닫는 태그.
  - `<pre>` 바로 뒤의 줄바꿈 한 개는 버린다.
- 지원하지 않음
  - `html` `head` `body` 구분. 전부 body 안에 있는 것처럼 읽는다.
  - 서식 요소 재구성(adoption agency 알고리즘).
  - foreign content(SVG·MathML 고유 규칙).
  - 파싱 오류 보고.

## 출처

본문 추출은 Mozilla Readability(Apache License 2.0, Copyright (c) 2010 Arc90 Inc)의 `_grabArticle`·`_prepArticle`·`_getArticleTitle` 알고리즘을 옮긴 것이다(`src/extract/`).

마크다운 변환 알고리즘은 다음 두 MIT 라이선스 코드를 옮긴 것이다.
- turndown (Copyright (c) 2017 Dom Christie): 규칙, `join`, `flankingWhitespace`, 이스케이프.
- collapse-whitespace (Copyright (c) 2014 Luc Thevenard): 공백 접기.

문자 참조 표 `src/entities.rs`는 Python 3.12 `html.entities.html5`(WHATWG named character references 표)에서 `tools/gen_entities.py`로 생성했다.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
