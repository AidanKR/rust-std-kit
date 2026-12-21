# stdkit-charset

문자 인코딩 감지. 표준 라이브러리만 사용 (chardet·charset-normalizer·jschardet 대응). UTF 계열, 단일 바이트, CP949·EUC-KR은 디코딩까지 하고, 인코딩도 한다.

```rust
let d = stdkit_charset::detect(&bytes);            // d.encoding: "cp1251", "euc_jp", "big5", ... (Python 코덱 이름)
let (text, enc) = stdkit_charset::decode(&bytes)?;  // 텍스트까지
let t = stdkit_charset::decode_with(&bytes, "koi8-r");
let b = stdkit_charset::encode_with("한글", "cp949");   // Some([0xC7, 0xD1, 0xB1, 0xDB])
```

## 감지 순서

1. BOM: UTF-8, UTF-16, UTF-32
2. BOM 없는 UTF-16/32: 0 바이트가 놓인 위치로 판단한다.
3. ASCII, 올바른 UTF-8
4. 나머지 레거시 인코딩 30개 중 이 바이트가 유효한 것을 chardet 7.7.0의 바이트 2-그램 언어 모델로 점수 매긴다(코사인 유사도).
   - **단일 바이트:** Windows-125x, ISO-8859-1/2/5/6/7/8/9/13/15, KOI8-R/U, TIS-620·CP874, mac-roman, mac-cyrillic, CP866
   - **CJK:** CP932, EUC-JP, GB18030, Big5/CP950, CP949, EUC-KR
5. 점수에 더한 규칙:
   - **CJK:** ASCII 아닌 바이트의 95% 이상이 멀티바이트 글자를 이루면 점수에 (1 + 그 비율)을 곱한다. chardet의 규칙이다.
   - **흔하지 않은 인코딩**(mac-roman, mac-cyrillic, CP866): 다른 후보보다 1.1배 넘게 높을 때만 고른다.
   - **같은 문자 체계의 짝 인코딩**(KOI8-R/U, Windows-1253/ISO-8859-7, Windows-1250/ISO-8859-2 등): 둘이 다르게 읽는 바이트에서 C1 제어 문자가 적은 쪽, 그다음 글자로 읽히는 쪽을 고른다.
   - **Big5 계열:** 리드 바이트가 모두 A1–F9면 `big5`, 아니면 `cp950`으로 답한다(실측: big5가 160/160, cp950이 159/160 디코딩 성공).

## 한국어 디코딩 (CP949 · EUC-KR)

- 변환표: WHATWG Encoding Standard의 `index-euc-kr.txt`(2024-09-18판)를 `tools/gen_euckr.py`로 `data/euc-kr.bin`(47,880바이트)에 옮겼다. 라이선스는 BSD 3-Clause다.
- `decode_with(bytes, "cp949")`와 `decode_with(bytes, "euc_kr")`는 Python 3.12 코덱(strict)과 결과가 같다(2026-11-30 실측, `tests/korean_python.rs`).
  - 표 자체: 매핑된 17,048개 바이트 쌍 모두 같음. 다른 곳 0, 한쪽에만 있는 곳 0.
  - 1·2바이트 열 65,792개와 EUC-KR 조합형(`A4D4 A4xx A4yy A4zz`) 830,584개, 코덱별 863,610개: 두 코덱 합쳐 1,727,220건 모두 같음. 오류로 거부하는 경우도 같다.
  - 실제 한국어 문자열(macOS 번역 표) 90,446개를 두 코덱으로 인코딩한 것: 모두 같음.
- 속도: 1.2MB CP949 텍스트를 우리 2.67ms, Python `cp949`(C 구현) 3.23ms에 디코딩한다. 5회 중 최고 기록이다.
- 일본어·중국어 레거시 인코딩(CP932, EUC-JP, GB18030, Big5)은 감지만 한다.

## 한국어 인코딩 (CP949 · EUC-KR)

- `encode_with(text, "cp949")`와 `encode_with(text, "euc_kr")`는 Python 3.12 `str.encode`(strict)와 결과가 같다(2026-12-21 실측, `tests/korean_python.rs`).
  - 대상: BMP의 모든 문자, 그 위는 97개마다 하나, macOS 한국어 번역 문자열. 두 코덱 합쳐 241,614건 모두 같음. 인코딩 124,798건, 거부 116,816건.
- 코드가 없는 글자(`é`, 이모지 등)가 하나라도 있으면 `None`이다. Python 기본값(strict)처럼 오류로 끝내고, `?`로 바꾸지 않는다.
- EUC-KR은 KS X 1001에 없는 한글 음절(`똠` 등 8,822자)을 8바이트 조합형(`A4D4` + 초성·중성·종성)으로 쓴다. Python과 같다.
- 인코딩한 바이트를 같은 코덱으로 다시 디코딩하면 원래 글자가 나온다. 예외는 EUC-KR의 U+3164(한글 채움 문자) 하나다. 이 글자는 `A4D4`가 되는데, Python도 우리도 `A4D4`를 조합형의 시작으로만 읽어서 되돌리지 못한다.
- 변환표는 디코딩 표(`data/euc-kr.bin`)를 거꾸로 쓴다. 처음 부를 때 한 번 만든다.

## 대조 (2026-11-30 실측)

`cargo test -p stdkit-charset --test compare_tools`는 테스트 때마다 표본을 새로 만들고 세 도구를 실시간으로 돌린다.

- **원문** (커밋하지 않음):
  - macOS 번역 표(`*.loctable`)의 18개 언어
  - Readability 테스트 페이지의 프랑스어·체코어·일본어·중국어
  - CPython `Lib/test/cjkencodings`
- **표본:** 언어별 인코딩 54쌍 × 길이 4종(32, 128, 512, 2,048자) × 10개 = 2,160건
- **정답 판정:** 추측한 인코딩으로 디코딩했을 때 원문이 그대로 나오면 정답이다.
- **도구:** chardet 7.7.0, charset-normalizer 3.5.3, jschardet 4.1.0

| 표본 시드 | 건수 | chardet | charset-normalizer | jschardet | stdkit | 세 도구 모두 정답 → 우리도 정답 |
|---|---|---|---|---|---|---|
| 7 (테스트 기본값) | 2,160 | 2,146 | 1,842 | 2,146 | **2,152** | 1,837/1,837 |
| 11 | 2,160 | 2,149 | 1,845 | 2,148 | **2,153** | 1,839/1,839 |
| 23 | 2,160 | 2,137 | 1,835 | 2,137 | **2,149** | 1,826/1,826 |
| 31 | 2,160 | 2,145 | 1,863 | 2,145 | **2,158** | 1,857/1,857 |

- 위 5번의 규칙들은 시드 7(5개씩)과 시드 11·23을 보면서 정했다. 시드 31은 규칙을 정한 뒤 처음 돌린 표본이다.
- 테스트는 시드 7의 우리 정답 수 2,152를 하한으로 잡는다.
- 틀리는 것은 대부분 32자 표본이다. 이 길이에서는 chardet도 틀린다. 예를 들어 `café crème`(10바이트)는 chardet과 우리 모두 Windows-1253으로 본다.

## 속도

- 측정 명령: `cargo run --release -p stdkit-charset --example bench`
- 조건: 위 2,160건(2.06MB), 2026-11-30, M2 Air, 프로세스 안 시간만, 3회 중 최고 기록.

| stdkit | chardet 7.7.0 | charset-normalizer 3.5.3 | jschardet 4.1.0 |
|---|---|---|---|
| 52.2ms | 693.4ms (13배) | 346.5ms (6.6배) | 786.0ms (15배) |

- 메모리: 모델은 처음 점수를 매길 때 65,536칸 표로 펼친다. 133개를 모두 쓰면 약 8.7MB다(계산값).
- 처음 측정했을 때는 176.5ms였다.
  - 원인: 호출마다 65,536칸 배열을 새로 만들어 0으로 채웠다.
  - 입력 2-그램을 희소 목록으로 바꾼 뒤 위 숫자가 됐다. 정답 수는 같다.
- 빈 상태 release 빌드: 0.55초.

## 출처

- `data/models.bin`, `data/idf.bin`은 chardet 7.7.0의 모델에서 뽑았다(0BSD License, Copyright (c) 2026 Dan Blanchard).
  - `models.bin`: 이 crate가 쓰는 인코딩의 133개 모델을 희소 형식으로 다시 쓴 것이다.
  - `idf.bin`: 원본 그대로다.
  - 생성 방법: `tools/gen_data.py`
- `src/tables.rs`(단일 바이트 표)는 Python 3.12 코덱에서 같은 스크립트로 생성했다.
- `data/euc-kr.bin`은 WHATWG Encoding Standard의 EUC-KR 색인에서 생성했다. BSD 3-Clause, Copyright © WHATWG. 원문: `licenses/whatwg-encoding-BSD-3-Clause.txt`.

---

만든 사람: 이동혁 (Aidan Lee) · 문의: [loook.day](https://loook.day/#contact) · 저장소: [AidanKR/rust-std-kit](https://github.com/AidanKR/rust-std-kit)
