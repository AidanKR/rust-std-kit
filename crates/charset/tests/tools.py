"""Reads case lines (JSON from gen_cases.py, plus "js" = jschardet's name) on stdin and
prints, per case, each tool's guess and whether decoding with it gives the text back
(the guess's codec is in the case's `ok` set)."""
import codecs, json, sys
import chardet, charset_normalizer

def norm(name):
    try:
        return codecs.lookup(name).name
    except (LookupError, TypeError):
        return None

for l in sys.stdin:
    c = json.loads(l)
    b = bytes.fromhex(c["bytes"])
    cd = chardet.detect(b)["encoding"]
    best = charset_normalizer.from_bytes(b).best()
    cn = best.encoding if best else None
    out = {}
    for tool, name in (("chardet", cd), ("charset_normalizer", cn), ("jschardet", c.get("js"))):
        n = norm(name) if name else None
        # an ASCII-only answer of "ascii" is right when the bytes are ASCII
        out[tool] = [name, n is not None and n in c["ok"]]
    print(json.dumps(out))
