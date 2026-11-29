# rust-std-kit

Go·Python 표준 라이브러리에는 있고 Rust `std`에는 없는 기능을 **Rust 표준 라이브러리만으로** 구현하는 cargo workspace.

## 기준

- 모든 crate 루트에 `#![forbid(unsafe_code)]` (workspace lint로도 `unsafe_code = "forbid"`).
- 외부 crate 의존 0개. dev-dependency도 현재 0개 (추가 시 이유를 여기 적는다).
- 파일당 400줄 목표, 600줄 상한. 공개 항목 전부 rustdoc + 실행되는 doc-test.
- `cargo test` 전부 통과, `cargo clippy --all-targets -- -D warnings` 경고 0.
- 정답 대조: 같은 입력을 CPython 표준 라이브러리에 넣은 결과와 비교하는 테스트를 둔다.
  `python3`이 PATH에 있어야 한다. 없으면 테스트가 실패한다(비교 없이 통과하지 않도록).
  일부러 건너뛸 때만 `STDKIT_SKIP_PYTHON=1`.
- `publish = false` — crates.io 게시 안 함.

## crate 현황

| # | crate | 대응 | 상태 |
|---|-------|------|------|
| 1 | [`stdkit-json`](crates/json) | Go `encoding/json`, Python `json` | 완료 |
| 2 | base64·hex | Go `encoding/base64`·`hex`, Python `base64`·`binascii` | 예정 |
| 3 | 해시 sha256·sha1·md5·crc32 | Go `crypto/*`·`hash/crc32`, Python `hashlib`·`zlib.crc32` | 예정 |
| 4 | 명령줄 인자 파서 | Go `flag`, Python `argparse` | 예정 |
| 5 | 날짜·시간 RFC3339 | Go `time`, Python `datetime` | 예정 |
| 6 | 정규식 | Go `regexp`, Python `re` | 예정 |
| 7 | csv | Go `encoding/csv`, Python `csv` | 예정 |
| 8 | url | Go `net/url`, Python `urllib.parse` | 예정 |
| 9 | gzip·deflate | Go `compress/gzip`, Python `gzip`·`zlib` | 예정 |
| 10 | HTTP/1.1 최소판 | Go `net/http`, Python `http.server` | 예정 |

## 실행

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

검증 환경(2026-11-29): rustc 1.98.1, Python 3.9.6, macOS.
