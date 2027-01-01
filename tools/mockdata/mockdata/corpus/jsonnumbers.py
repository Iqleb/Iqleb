from __future__ import annotations

import json
from typing import Iterator

from . import FAMILIES, Member, derive

NUMBERS = (
    "0", "-0", "7", "-7", "9223372036854775807", "9223372036854775808", "-9223372036854775809",
    "18446744073709551616", "0.0", "1.5", "-0.5", "1e5", "1E5", "1e+5", "1e-5", "1.5e10",
    "1.7976931348623157e308", "1.7976931348623159e308", "1e308", "1e309", "1e400", "-1e400", "1E+999",
    "1e-400", "-1e-400", "1e-999", "0e999999999999", "0.0e-999999999999", "1e999999999999",
    "1.0e+0400", "123456789012345678901234567890e-20", "0.000000000000000000000000001e500",
)
INVALID = (
    ("trailingobj", '{"a":1e400,}'),
    ("trailingarr", '{"a":[1e400,]}'),
    ("nocolon", '{"a" 1e400}'),
    ("nocomma", '{"a":1e400 "b":1}'),
    ("unclosedobj", '{"a":1e400'),
    ("unclosedarr", '{"a":[1e400'),
    ("unterminated", '{"a":1e400,"b":"x'),
    ("bareword", '{"a":1e400,"b":nope}'),
    ("leadingzero", '{"a":1e400,"b":01}'),
    ("plus", '{"a":1e400,"b":+1}'),
    ("leadingdot", '{"a":1e400,"b":.5}'),
    ("trailingdot", '{"a":1e400,"b":1.}'),
    ("hex", '{"a":1e400,"b":0x10}'),
    ("nan", '{"a":1e400,"b":NaN}'),
    ("infinity", '{"a":1e400,"b":-Infinity}'),
    ("singlequote", "{'a':1e400}"),
    ("comment", '{"a":1e400} // tail'),
    ("strayclose", '{"a":1e400}]'),
    ("control", '{"a":1e400,"b":"x\ty"}'),
    ("badescape", '{"a":1e400,"b":"\\q"}'),
    ("dupkey", '{"a":1e400,"a":2}'),
    ("emptyexp", '{"a":1e400,"b":1e}'),
)
DEPTHS = (1, 2, 4, 8, 16, 32, 64)
BIG_DIGITS = 1_000_000


def nest(value: str, depth: int) -> str:
    return '{"k":' * depth + value + "}" * depth


def forms(n: str) -> dict[str, tuple[str, str]]:
    rec = f'{{"a":{n}}}'
    one = '{"a":1}'
    return {
        "array": (f"[{rec}]", "json"),
        "lines": (f"{rec}\n{one}\n", "jsonl"),
        "wdata": (f'{{"data":[{rec}]}}', "json"),
        "wafter": (f'{{"x":1,"data":[{rec}]}}', "json"),
        "wmember": (f'{{"data":[{one}],"n":[{n}]}}', "json"),
        "wscalar": (f'{{"n":{n},"data":[{one}]}}', "json"),
        "wnested": (f'{{"data":[{one}],"n":{nest(f"[{n}]", 3)}}}', "json"),
        "wtwice": (f'{{"n":[{n}],"data":[{rec},{rec}],"m":{{"v":{n}}}}}', "json"),
        "arrayinner": (f'[{{"a":{{"b":[{n},{{"c":{n}}}]}}}}]', "json"),
    }


def number_case(n: str, form: str) -> Member:
    text, ext = forms(n)[form]
    return f"num_{form}_{NUMBERS.index(n):02d}.{ext}", text.encode()


def depth_case(n: str, depth: int, place: str) -> Member:
    value = nest(f"[{n}]", depth)
    one = '{"a":1}'
    text = {
        "member": f'{{"data":[{one}],"n":{value}}}',
        "record": f'{{"data":[{{"a":{value}}}]}}',
        "array": f'[{{"a":{value}}}]',
        "line": f'{{"a":{value}}}\n',
    }[place]
    return f"depth_{place}_d{depth}_n{NUMBERS.index(n):02d}.{'jsonl' if place == 'line' else 'json'}", text.encode()


def invalid_case(kind: str, body: str, form: str) -> Member:
    one = '{"a":1}'
    text = {
        "bare": body,
        "member": f'{{"data":[{one}],"n":{body}}}',
        "item": f'{{"data":[{one},{body}]}}',
        "array": f"[{body}]",
        "line": f"{body}\n",
    }[form]
    return f"bad_{form}_{kind}.{'jsonl' if form == 'line' else 'json'}", text.encode()


def big_case(form: str) -> Member:
    text, ext = forms("1" + "0" * BIG_DIGITS)[form]
    return f"big_{form}.{ext}", text.encode()


def variant(seed: int, index: int) -> Member:
    rng = derive(seed, "variant", index)
    n = rng.choice(NUMBERS)
    form = rng.choice(sorted(forms("1")))
    depth = rng.choice(DEPTHS)
    rows = rng.randint(1, 6)
    values = [rng.choice(NUMBERS) for _ in range(rows)]
    records = ",".join(json.dumps({"a": 0, "b": "x"})[:-1] + f',"c":{v}}}' for v in values)
    spot = rng.choice(("data", "member", "nested"))
    if form == "lines" or rng.random() < 0.25:
        text = "\n".join(f'{{"a":1,"c":{v},"d":{nest(f"[{n}]", depth)}}}' for v in values) + "\n"
        ext = "jsonl"
    elif spot == "data":
        text = f'{{"data":[{records}]}}'
        ext = "json"
    elif spot == "member":
        text = f'{{"data":[{records}],"n":{nest(f"[{n}]", depth)}}}'
        ext = "json"
    else:
        text = f'[{records}]'
        ext = "json"
    return f"variant_{index:04d}_{spot}_d{depth}.{ext}", text.encode()


def named() -> Iterator[Member]:
    for n in NUMBERS:
        for form in forms("1"):
            yield number_case(n, form)
    for n in ("1e400", "-1e400", "1e-400"):
        for depth in DEPTHS:
            for place in ("member", "record", "array", "line"):
                yield depth_case(n, depth, place)
    for kind, body in INVALID:
        for form in ("bare", "member", "item", "array", "line"):
            yield invalid_case(kind, body, form)
    for form in ("array", "lines", "wdata", "wmember"):
        yield big_case(form)


@FAMILIES.register("jsonnumbers")
def generate(seed: int, count: int) -> Iterator[Member]:
    produced = 0
    for member in named():
        if produced == count:
            return
        produced += 1
        yield member
    for index in range(count - produced):
        yield variant(seed, index)
