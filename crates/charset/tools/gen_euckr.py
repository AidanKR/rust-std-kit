"""Writes data/euc-kr.bin from the WHATWG Encoding Standard's index-euc-kr.txt
(https://encoding.spec.whatwg.org/index-euc-kr.txt, 2024-09-18; BSD 3-Clause where
incorporated in source code): 126 x 190 big-endian u16 code points, pointer =
(lead - 0x81) * 190 + (trail - 0x41), 0 = no character.

Usage: python3 -I -B tools/gen_euckr.py <index-euc-kr.txt>"""
import os, struct, sys

table = [0] * (126 * 190)
for line in open(sys.argv[1], encoding="utf-8"):
    if line.startswith("#") or not line.strip():
        continue
    pointer, cp = line.split("\t")[:2]
    table[int(pointer)] = int(cp, 16)
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data", "euc-kr.bin")
open(out, "wb").write(struct.pack(">%dH" % len(table), *table))
print(sum(1 for v in table if v), "code points")
