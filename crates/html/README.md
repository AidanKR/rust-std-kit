# stdkit-html

HTML 파싱, HTML→마크다운 변환 (Python `markdownify`, npm `turndown` 대응). 표준 라이브러리만 쓰고 외부 의존은 0개다.

```rust
let md = stdkit_html::to_markdown(html);          // 문서 전체
let doc = stdkit_html::parse(html);               // DOM: find_all, attr, text_content
let md = doc.to_markdown(doc.find_all(doc.root(), "article")[0]); // 노드 하나의 자식만
```

| 단계 | 내용 | 상태 |
|---|---|---|
| (a) | HTML→마크다운 `to_markdown` | 완료 |
| (b) | 본문 추출 | 진행 중 |

## 대조 (2026-11-29 실측)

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

**실제 웹페이지 130개** (Mozilla Readability `test/test-pages`의 source.html)
- 기준: 두 도구가 똑같이 만든 줄(합의 줄, 양끝 공백을 지우고 목록 기호 공백을 하나로 맞춘 뒤 비교) 가운데 우리 결과에도 있는 비율.
- 결과: 합의 줄 17,883줄 중 우리 결과에 있는 줄 17,879줄(**99.98%**). 테스트 하한은 99.9%.
- 빠진 4줄은 모두 salon-1 페이지다.
  - 원인: `<li>` 안에 script가 있는데, 우리는 script를 지운다.
  - 그래서 우리 결과는 `- - Previous`처럼 중첩 목록이 한 줄에서 시작한다.
- `<noscript>` 안은 두 도구처럼 일반 HTML로 읽는다(스크립팅 꺼짐 기준). 이미지 지연 로딩의 대체 이미지나 다운로드 링크 같은 실제 내용이 이 안에 들어 있다.

**속도** (`cargo run --release -p stdkit-html --example bench`)
- 측정 조건: 같은 130페이지(25.7MB), 5회 중 최고 기록. 프로세스 시작 시간은 뺐다. M2 Air.

| 도구 | 시간 | 처리량 |
|---|---|---|
| stdkit-html | 155ms | 165.9MB/s |
| turndown 7.2.5 (node) | 997ms (6.4배) | 25.8MB/s |
| markdownify 1.2.4 (Python 3.12) | 2,959ms (19.1배) | 8.7MB/s |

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

마크다운 변환 알고리즘은 다음 두 MIT 라이선스 코드를 옮긴 것이다.
- turndown (Copyright (c) 2017 Dom Christie): 규칙, `join`, `flankingWhitespace`, 이스케이프.
- collapse-whitespace (Copyright (c) 2014 Luc Thevenard): 공백 접기.

문자 참조 표 `src/entities.rs`는 Python 3.12 `html.entities.html5`(WHATWG named character references 표)에서 `tools/gen_entities.py`로 생성했다.
