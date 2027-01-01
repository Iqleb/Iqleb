from __future__ import annotations

from datetime import datetime, timedelta
from typing import Iterator

from . import FAMILIES, Member, derive

FORMATS = ("vcf", "ics")
KINDS = ("plain", "unicode", "folded", "escaped", "bom", "versions", "empty", "many")
GIVEN = ("Alex", "Robin", "Sam", "Kim")
FAMILY = ("Example", "Sample", "Placeholder", "Fixture")
UNICODE_NAMES = ("محمد", "日本語", "Zoë", "Ελένη", "🚀")
ESCAPED_TEXT = ("comma, inside", "semicolon; inside", "back\\slash", "two\nlines")
FOLD_OCTETS = 75
EPOCH = datetime(2000, 1, 1)


def escape(text: str) -> str:
    for plain, coded in (("\\", "\\\\"), (";", "\\;"), (",", "\\,"), ("\n", "\\n")):
        text = text.replace(plain, coded)
    return text


def fold(line: str) -> str:
    parts, current, size = [], "", 0
    for character in line:
        width = len(character.encode())
        if size + width > FOLD_OCTETS:
            parts.append(current)
            current, size = " ", 1
        current += character
        size += width
    return "\r\n".join([*parts, current])


def join(lines: list[str]) -> str:
    return "".join(fold(line) + "\r\n" for line in lines)


def note(rng, kind: str) -> str:
    if kind == "escaped":
        return rng.choice(ESCAPED_TEXT)
    if kind == "folded":
        return " ".join(rng.choices(GIVEN + UNICODE_NAMES, k=rng.randint(40, 120)))
    if kind == "unicode":
        return " ".join(rng.choices(UNICODE_NAMES, k=rng.randint(1, 5)))
    return "synthetic record"


def records(rng, kind: str) -> int:
    if kind == "empty":
        return 0
    return rng.randint(200, 500) if kind == "many" else rng.randint(1, 8)


def vcf(rng, kind: str) -> str:
    out = []
    for number in range(records(rng, kind)):
        given = rng.choice(UNICODE_NAMES if kind == "unicode" else GIVEN)
        family = rng.choice(FAMILY)
        version = rng.choice(("3.0", "4.0")) if kind == "versions" else "4.0"
        out.append(
            join(
                [
                    "BEGIN:VCARD",
                    f"VERSION:{version}",
                    f"FN:{escape(f'{given} {family}')}",
                    f"N:{escape(family)};{escape(given)};;;",
                    f"EMAIL:user{number}@example.com",
                    f"TEL:+1-202-555-01{rng.randrange(100):02d}",
                    f"NOTE:{escape(note(rng, kind))}",
                    "END:VCARD",
                ]
            )
        )
    return "".join(out)


def moment(value: datetime) -> str:
    return value.strftime("%Y%m%dT%H%M%SZ")


def ics(rng, kind: str) -> str:
    lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//mockdata//corpus//EN"]
    for number in range(records(rng, kind)):
        start = EPOCH + timedelta(minutes=rng.randrange(20_000_000))
        lines += ["BEGIN:VEVENT", f"UID:event-{number}@example.com", f"DTSTAMP:{moment(EPOCH)}"]
        if kind == "versions" and number % 2 == 0:
            lines += [f"DTSTART;VALUE=DATE:{start:%Y%m%d}", f"DTEND;VALUE=DATE:{start + timedelta(days=1):%Y%m%d}"]
        else:
            end = start + timedelta(minutes=rng.randint(15, 600))
            lines += [f"DTSTART:{moment(start)}", f"DTEND:{moment(end)}"]
        summary = rng.choice(UNICODE_NAMES if kind == "unicode" else FAMILY)
        lines += [f"SUMMARY:{escape(summary)}", f"DESCRIPTION:{escape(note(rng, kind))}", "END:VEVENT"]
    return join([*lines, "END:VCALENDAR"])


RENDER = {"vcf": vcf, "ics": ics}


@FAMILIES.register("contacts")
def contacts(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        rng = derive(seed, "contacts", index)
        extension = FORMATS[index % len(FORMATS)]
        kind = KINDS[index // len(FORMATS) % len(KINDS)]
        text = RENDER[extension](rng, kind)
        if kind == "bom":
            text = "\ufeff" + text
        yield f"contacts_{index:04d}_{kind}.{extension}", text.encode()
