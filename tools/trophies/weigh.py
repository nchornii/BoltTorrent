"""What a file weighs and what makes it heavy: its layers, and in each the groups drawn in it, in KB (gzip).

    py -3.12 weigh.py key[:in] ...
"""
import gzip
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import art  # noqa: E402


def kb(o):
    return len(gzip.compress(json.dumps(o, separators=(",", ":")).encode(), 9)) / 1024


for name in sys.argv[1:]:
    key, _, act = name.partition(":")
    doc = art.build(key, act or None).lottie()
    print(f"{name}: {kb(doc):.1f}")
    for l in sorted(doc["layers"], key=kb, reverse=True)[:8]:
        print(f"    {l['nm']:14} {kb(l):5.1f}  ", *[f"{kb(s):.1f}" for s in sorted(l.get("shapes", []), key=kb, reverse=True)[:10]])
