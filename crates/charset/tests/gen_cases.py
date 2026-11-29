"""Builds the charset comparison cases at test time (nothing here is committed data):

text per language from macOS's localization tables (*.loctable), Readability's test pages
and CPython's Lib/test/cjkencodings, cut into seeded samples, encoded in that language's
encodings. For each case it prints one JSON line: language, target encoding, sample size,
bytes (hex), and `ok`: every codec in CANDIDATES that decodes the bytes back to the text.

Usage: python3 -I -B gen_cases.py <readability test-pages dir> <samples per (lang, encoding, size)> [seed]
"""
import codecs, glob, json, os, plistlib, random, re, sys, sysconfig

CANDIDATES = [
    "ascii", "utf-8", "utf-8-sig", "utf-16", "utf-16-le", "utf-16-be", "utf-32", "utf-32-le", "utf-32-be",
    "cp1250", "cp1251", "cp1252", "cp1253", "cp1254", "cp1255", "cp1256", "cp1257", "cp1258", "cp874",
    "iso8859-1", "iso8859-2", "iso8859-5", "iso8859-6", "iso8859-7", "iso8859-8", "iso8859-9", "iso8859-13", "iso8859-15",
    "koi8-r", "koi8-u", "mac-roman", "mac-cyrillic", "cp866", "cp437", "cp850",
    "shift_jis", "cp932", "euc-jp", "iso2022-jp", "gb2312", "gbk", "gb18030", "hz", "big5", "cp950", "big5hkscs",
    "euc-kr", "cp949", "johab", "iso2022-kr", "tis-620",
]

# language -> encodings files in that language are commonly written in
TARGETS = {
    "en": ["ascii", "utf-8", "utf-16"],
    "fr": ["cp1252", "iso8859-15", "utf-8", "utf-16-le"],
    "de": ["cp1252", "iso8859-1", "utf-8"],
    "es": ["cp1252", "utf-8"],
    "pl": ["cp1250", "iso8859-2", "utf-8"],
    "cs": ["cp1250", "iso8859-2", "utf-8"],
    "hu": ["cp1250", "iso8859-2"],
    "ru": ["cp1251", "koi8-r", "utf-8", "utf-16"],
    "uk": ["cp1251", "koi8-u", "utf-8"],
    "el": ["cp1253", "iso8859-7", "utf-8"],
    "tr": ["cp1254", "iso8859-9", "utf-8"],
    "he": ["cp1255", "iso8859-8", "utf-8"],
    "ar": ["cp1256", "iso8859-6", "utf-8"],
    "th": ["cp874", "utf-8"],
    "ja": ["cp932", "euc-jp", "utf-8", "utf-16"],
    "zh_CN": ["gb18030", "gbk", "utf-8"],
    "zh_TW": ["cp950", "utf-8"],
    "ko": ["cp949", "euc-kr", "utf-8", "utf-16"],
}
SIZES = [32, 128, 512, 2048]

def loctable_text():
    out = {}
    files = sorted(glob.glob("/System/Library/CoreServices/*.app/Contents/Resources/*.loctable") + glob.glob("/System/Applications/*.app/Contents/Resources/*.loctable"))
    for f in files:
        try:
            d = plistlib.load(open(f, "rb"))
        except Exception:
            continue
        for lang, kv in d.items():
            if lang in TARGETS and isinstance(kv, dict):
                out.setdefault(lang, []).extend(v for k, v in sorted(kv.items()) if isinstance(v, str) and len(v) > 8)
    return {k: "\n".join(v) for k, v in out.items()}

def page_text(pages, names):
    t = []
    for n in names:
        h = open(os.path.join(pages, n, "expected.html"), encoding="utf-8").read()
        t.append(re.sub(r"\s+\n", "\n", re.sub(r"<[^>]+>", " ", h)))
    return "\n".join(t)

def cpython_cjk(name):
    d = os.path.join(sysconfig.get_paths()["stdlib"], "test", "cjkencodings")
    p = os.path.join(d, name + "-utf8.txt")
    return open(p, encoding="utf-8").read() if os.path.exists(p) else ""

def main():
    pages, per = sys.argv[1], int(sys.argv[2])
    text = loctable_text()
    text["fr"] += "\n" + page_text(pages, ["lemonde-1"])
    text["cs"] += "\n" + page_text(pages, ["aktualne"])
    text["ja"] += "\n" + page_text(pages, ["hukumusume", "yahoo-4"]) + cpython_cjk("shift_jis") + cpython_cjk("euc_jp")
    text["zh_CN"] += "\n" + page_text(pages, ["gmw", "qq", "youth"]) + cpython_cjk("gb18030")
    text["zh_TW"] += "\n" + page_text(pages, ["pixnet"]) + cpython_cjk("big5")
    text["ko"] += "\n" + cpython_cjk("cp949") + cpython_cjk("euc_kr")
    text["en"] = "".join(c for c in text.get("en", "") if ord(c) < 128)
    rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 7)
    for lang in TARGETS:
        src = text.get(lang, "")
        for enc in TARGETS[lang]:
            # keep only text the encoding can hold
            cleaned = []
            for c in src:
                try:
                    c.encode(enc)
                    cleaned.append(c)
                except UnicodeEncodeError:
                    pass
            pool = "".join(cleaned)
            if len(pool) < 4096:
                continue
            for size in SIZES:
                for _ in range(per):
                    a = rng.randrange(0, len(pool) - size)
                    s = pool[a:a + size]
                    b = s.encode(enc)
                    ok = []
                    for c in CANDIDATES:
                        try:
                            if b.decode(c) == s:
                                ok.append(codecs.lookup(c).name)
                        except (UnicodeDecodeError, LookupError):
                            pass
                    print(json.dumps({"lang": lang, "enc": enc, "size": size, "bytes": b.hex(), "ok": ok}))

main()
