import argparse
import base64
import email
import json
import mailbox
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import warnings
from datetime import date, datetime, timedelta
from email.charset import BASE64, add_charset
from email.header import Header, decode_header, make_header
from email.message import EmailMessage
from email.mime.application import MIMEApplication
from email.mime.multipart import MIMEMultipart
from email.mime.text import MIMEText

warnings.simplefilter("ignore")
for name in ("shift_jis", "euc-jp"):
    add_charset(name, BASE64, BASE64, name)

import icalendar
import vobject

RESULTS = []
DATE = "Mon, 05 Jan 2026 10:00:00 +0000"
HEAD = b"From: Ann <a@example.org>\nTo: Bob <b@example.org>\nSubject: s\nMIME-Version: 1.0\n"
ENVELOPE = b"From a@example.org Mon Jan  5 10:00:00 2026\n"
PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
)
TEXTS = {
    "utf-8": "Žluťoučký kůň 🍎 مرحبا",
    "windows-1256": "مرحبا بالعالم",
    "windows-1255": "שלום עולם",
    "iso-8859-6": "مرحبا بالعالم",
    "iso-8859-8": "שלום עולם",
    "iso-8859-2": "Zażółć gęślą jaźń",
    "iso-8859-15": "Größe 5 €",
    "koi8-r": "Привет, мир",
    "windows-1251": "Привет, мир",
    "iso-2022-jp": "日本語のテスト",
    "shift_jis": "日本語のテスト",
    "euc-jp": "日本語のテスト",
    "gb2312": "你好世界",
    "gb18030": "你好，世界 €",
    "big5": "歡迎光臨",
    "euc-kr": "안녕하세요",
    "tis-620": "สวัสดี",
}
AWKWARD = [
    "a, b; c: d \\ e",
    "two\nlines",
    'quote " and ^ caret',
    "Žluťoučký kůň " * 12,
    "日本語のテスト、" * 20,
    "مرحبا بالعالم 🍎",
    "C:\\new\\temp",
]
REFUSED = {f"msg_{n}.txt" for n in (15, 17, 19, 25, 31, 39, 41)}
DAMAGED = {f"msg_{n}.txt" for n in (35, 36, 38, 47)}
PUBLIC = {
    "cpython": "msg_*.txt",
    "notmuch": "test/corpora/*",
    "icalendar": "*.ics",
    "biweekly": "*.ics",
    "ical.js": "*.ics",
    "ez-vcard": "*.vcf",
    "vobject": "*.ics",
}
BROKEN_CALENDARS = {
    "issue_168_input.ics",
    "issue_348_exception_parsing_value.ics",
    "multiple_calendar_components.ics",
    "timezone_rdate.ics",
    "timezone_same_start_and_offset.ics",
}


def check(name, got, want):
    ok = got == want
    label = "ok" if ok else "DIFFERENT"
    RESULTS.append(label)
    print(f"{label}: {name}" + ("" if ok else f": got {got!r}, want {want!r}"))


def run(*command):
    return subprocess.run(
        [str(part) for part in command],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=60,
    )


class Tools:
    def __init__(self, binary, folder):
        self.binary = binary
        self.folder = folder
        self.count = 0

    def convert(self, data, suffix, to, *extra):
        self.count += 1
        source = self.folder / f"{self.count}{suffix}"
        target = self.folder / f"{self.count}.out"
        source.write_bytes(data)
        done = run(self.binary, "convert", source, "--to", to, "-o", target, *extra)
        text = target.read_text(encoding="utf-8") if done.returncode == 0 else None
        return text, done.stdout + done.stderr

    def lines(self, data, suffix=".eml"):
        text, log = self.convert(data, suffix, "plain-text")
        return [line for line in (text or log).split("\n") if line]

    def rows(self, data, suffix, *extra):
        text, log = self.convert(data, suffix, "jsonl", *extra)
        if text is None:
            raise RuntimeError(log)
        return [json.loads(line) for line in text.split("\n") if line], log

    def mutt(self, box, push):
        config = self.folder / "muttrc"
        config.write_text(
            "set charset=utf-8 sort=mailbox-order wait_key=no mbox_type=mbox\n"
            "set confirmappend=no confirmcreate=no delete=no prompt_after=no\n"
            f"set folder={self.folder}\n"
            f"ignore *\nunignore from to subject date\n{push}\n"
        )
        environment = {**os.environ, "TERM": "xterm", "LC_ALL": "C.UTF-8"}
        subprocess.run(
            [
                "script",
                "-qec",
                f"stty rows 40 cols 200; mutt -n -F {config} -R -f {box}",
                "/dev/null",
            ],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            env=environment,
            timeout=30,
        )

    def shown(self, message):
        box = self.folder / "one.mbox"
        page = self.folder / "page.txt"
        pager = self.folder / "pager.sh"
        box.write_bytes(ENVELOPE + message + b"\n")
        page.write_text("")
        pager.write_text(f'#!/bin/sh\ncat "$1" > {page}\n')
        pager.chmod(0o755)
        self.mutt(box, f'set pager="{pager}"\npush "<display-message>q"')
        return page.read_text(encoding="utf-8")

    def rewritten(self, box):
        target = self.folder / "mutt.mbox"
        self.mutt(
            box,
            f'push "<tag-pattern>~A<enter><tag-prefix><copy-message>{target}<enter>q"',
        )
        return target.read_bytes()


def messages(tools):
    for charset, text in TEXTS.items():
        message = MIMEMultipart()
        message["From"] = f"{Header(text, charset).encode()} <a@example.org>"
        message["To"] = "Bob <b@example.org>"
        message["Subject"] = Header(text, charset)
        message["Date"] = DATE
        message.attach(MIMEText(text, "plain", charset))
        part = MIMEApplication(b"12345")
        part.add_header(
            "Content-Disposition", "attachment", filename=(charset, "", f"{text}.pdf")
        )
        message.attach(part)
        data = message.as_bytes()
        name = f'"{text}"' if "," in text else text
        want = [
            text,
            f"From: {name} <a@example.org>",
            "To: Bob <b@example.org>",
            f"Date: {DATE}",
            text,
            "Attachments (1)",
            f"• {text}.pdf — application/octet-stream — 5 B",
        ]
        check(f"Python message in {charset}", tools.lines(data), want)
        page = tools.shown(data)
        seen = [
            f"Subject: {text}" in page,
            f"\n{text}\n" in page,
            f": {text}.pdf --]" in page,
        ]
        check(
            f"mutt shows the same subject, body and name in {charset}", seen, [True] * 3
        )

    message = EmailMessage()
    message["Subject"] = "Structure"
    message.set_content("Plain é body\n", cte="quoted-printable")
    message.add_alternative(
        '<p>HTML <img src="cid:dot@x" alt="dot"></p>', subtype="html"
    )
    message.get_payload()[1].add_related(PNG, "image", "png", cid="<dot@x>")
    inner = EmailMessage()
    inner["Subject"] = "Nested"
    inner.set_content("Inner body\n")
    message.add_attachment(inner)
    lines = tools.lines(message.as_bytes())
    check("alternative takes the plain text", lines[:2], ["Structure", "Plain é body"])
    nested = [line.rsplit(" — ", 1)[0] for line in lines[2:-1]]
    check(
        "nested message is listed",
        nested,
        ["Attachments (1)", "• (unnamed) — message/rfc822"],
    )
    message = EmailMessage()
    message.set_content('<p>See <img src="cid:dot@x" alt="dot"></p>', subtype="html")
    message.add_related(PNG, "image", "png", cid="<dot@x>")
    html, _ = tools.convert(message.as_bytes(), ".eml", "html")
    image = re.search(r"data:image/png;base64,([^\"]+)", html)
    check("related image is embedded", image and base64.b64decode(image[1]), PNG)


def mailboxes(tools):
    bodies = ["Hello\nFrom here on\n\nFrom after a blank line", "second مرحبا", "third"]
    box = tools.folder / "python.mbox"
    written = mailbox.mbox(box)
    for number, body in enumerate(bodies, 1):
        message = EmailMessage()
        message["Subject"] = f"Msg {number} é"
        message.set_content(body, cte="8bit")
        written.add(message)
    written.flush()
    want = []
    for number, body in enumerate(bodies, 1):
        want.append(f"Message {number} of 3: Msg {number} é")
        want.extend(line for line in body.split("\n") if line)
    check("Python mailbox (mboxo)", tools.lines(box.read_bytes(), ".mbox"), want)
    copied = tools.rewritten(box)
    check(
        "mutt writes the length of each message", copied.count(b"\nContent-Length: "), 3
    )
    quoted = [">" + line if line.startswith("From ") else line for line in want]
    check("mailbox copied by mutt", tools.lines(copied, ".mbox"), quoted)
    text = b"one\n>From quoted once\n>>From quoted twice\n"
    data = ENVELOPE + HEAD + b"\n" + text + b"\n" + ENVELOPE + HEAD + b"\ntwo\n"
    lines = tools.lines(data, ".mbox")
    check(
        "mboxrd quoting", lines[3:6], ["one", "From quoted once", ">From quoted twice"]
    )
    text = b"one\n\nFrom unquoted\n>From kept\n"
    length = b"Content-Length: %d\n" % len(text)
    data = (
        ENVELOPE + HEAD + length + b"\n" + text + b"\n" + ENVELOPE + HEAD + b"\ntwo\n"
    )
    lines = tools.lines(data, ".mbox")
    check(
        "mboxcl2 length",
        lines[3:7],
        ["one", "From unquoted", ">From kept", "Message 2 of 2: s"],
    )


def contacts(tools):
    want = []
    data = ""
    for number, text in enumerate(AWKWARD):
        card = vobject.vCard()
        card.add("fn").value = text
        card.add("n").value = vobject.vcard.Name(
            family=text, given="Žofie", additional="Q", prefix="Dr", suffix="Jr"
        )
        for value in ("a@example.org", "b@example.org"):
            card.add("email").value = value
        for value in ("+1 555 0100", "+1 555 0101"):
            card.add("tel").value = value
        card.add("org").value = [text, "Unit; two"]
        card.add("note").value = text
        card.add("bday").value = "1990-01-05"
        data += card.serialize()
        want.append(
            {
                "full_name": text,
                "family_name": text,
                "given_name": "Žofie",
                "additional_names": "Q",
                "honorific_prefixes": "Dr",
                "honorific_suffixes": "Jr",
                "emails": ["a@example.org", "b@example.org"],
                "telephones": ["+1 555 0100", "+1 555 0101"],
                "organization": f"{text}; Unit; two",
                "note": text,
                "birthday": "1990-01-05",
            }
        )
    rows, _ = tools.rows(data.encode(), ".vcf")
    for text, row, expected in zip(AWKWARD, rows, want, strict=True):
        got = {key: row[key] for key in expected}
        check(f"vobject card with {text[:20]!r}", got, expected)
    old = (
        "BEGIN:VCARD\r\nVERSION:2.1\r\n"
        "N;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:=D9=85=\r\n=D8=B1;Ann\r\n"
        "FN;CHARSET=windows-1256;QUOTED-PRINTABLE:=E3=D1\r\n"
        "item1.TEL;HOME:1\r\nTEL;CELL:2\r\nEND:VCARD\r\n"
    )
    row = tools.rows(old.encode(), ".vcf")[0][0]
    got = [row[key] for key in ("family_name", "given_name", "full_name", "telephones")]
    check("vCard 2.1 quoted-printable", got, ["مر", "Ann", "مر", ["1", "2"]])


def calendars(tools):
    calendar = icalendar.Calendar()
    calendar.add("version", "2.0")
    calendar.add("prodid", "-//check//")
    want = []
    for number, text in enumerate(AWKWARD):
        event = icalendar.Event()
        event.add("uid", f"event-{number}")
        event.add("summary", text)
        event.add("description", text)
        event.add("location", text)
        event.add(
            "dtstart", datetime(2026, 1, 5, 9), parameters={"TZID": "Europe/Prague"}
        )
        event.add("duration", timedelta(hours=1, minutes=30))
        event.add("rrule", {"freq": "weekly", "count": 5})
        event.add(
            "exdate", datetime(2026, 1, 12, 9), parameters={"TZID": "Europe/Prague"}
        )
        event.add("attendee", "mailto:a@example.org")
        event.add("attendee", "mailto:b@example.org")
        calendar.add_component(event)
        want.append(
            {
                "uid": f"event-{number}",
                "summary": text,
                "description": text,
                "location": text,
                "start": "2026-01-05T09:00:00",
                "start_tzid": "Europe/Prague",
                "end": None,
                "duration": "PT1H30M",
                "recurrence_rule": "FREQ=WEEKLY;COUNT=5",
                "attendees": ["a@example.org", "b@example.org"],
                "other": "EXDATE;TZID=Europe/Prague:20260112T090000",
            }
        )
    alarm = icalendar.Alarm()
    alarm.add("action", "DISPLAY")
    day = icalendar.Event()
    day.add("dtstart", date(2026, 1, 8))
    day.add("dtend", date(2026, 1, 9))
    day.add_component(alarm)
    calendar.add_component(day)
    want.append({"start": "2026-01-08", "start_tzid": None, "end": "2026-01-09"})
    todo = icalendar.Todo()
    todo.add("summary", "To do")
    todo.add("due", datetime.fromisoformat("2026-01-08T10:00:00+00:00"))
    calendar.add_component(todo)
    rows, log = tools.rows(calendar.to_ical(), ".ics")
    for row, expected in zip(rows, want, strict=True):
        got = {key: row[key] for key in expected}
        check(
            f"icalendar event {expected.get('summary', 'on one day')[:20]!r}",
            got,
            expected,
        )
    check("the alarm is noted", "VALARM" in log, True)
    row = tools.rows(calendar.to_ical(), ".ics", "--table", "todos")[0][0]
    check(
        "icalendar to-do",
        [row["summary"], row["end"]],
        ["To do", "2026-01-08T10:00:00Z"],
    )


def part(kind, body):
    return HEAD + b"Content-Type: " + kind + b"\n\n" + body


def former_defects(tools):
    card = b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:A\r\n%sEND:VCARD\r\n"
    data = card % b"TEL;TYPE=CELL:1\r\nitem1.TEL:2\r\nitem1.X-ABLabel:Boat\r\n"
    other = tools.rows(data, ".vcf", "--fail-on-loss")[0][0]["other"]
    want = ["VERSION:3.0", "TEL;TYPE=CELL:1", "item1.TEL:2", "item1.X-ABLabel:Boat"]
    check("the kind and label of a telephone are kept", other.split("\n"), want)
    agent = card % (b"AGENT:\r\n" + card % b"TEL:555\r\n" + b"TEL:777\r\n")
    other = tools.rows(agent, ".vcf", "--fail-on-loss")[0][0]["other"]
    want = ["VERSION:3.0", "AGENT:", "BEGIN:VCARD", "VERSION:3.0", "FN:A", "TEL:555"]
    check("a card nested in AGENT is kept", other.split("\n"), [*want, "END:VCARD"])

    raw = HEAD.replace(b"Subject: s", b"Subject: " + "مرحبا".encode("cp1256"))
    data = raw + b"Content-Type: text/plain; charset=windows-1256\n\nx\n"
    check("a raw 8-bit subject is read", tools.lines(data)[0], "مرحبا")
    coded = b"begin 644 a.txt\n&:&5L;&\\*\n`\nend\n"
    data = part(b"text/plain\nContent-Transfer-Encoding: x-uuencode", coded)
    check("mutt decodes the uuencoded body", "\nhello\n" in tools.shown(data), True)
    check("x-uuencode body", tools.lines(data)[3:4], ["hello"])
    data = part(
        b"text/plain\nContent-Transfer-Encoding: quoted-printable", b"one=  \n two\n"
    )
    check("mutt joins a padded soft break", "\none two\n" in tools.shown(data), True)
    check("padded soft break", tools.lines(data)[3:], ["one two"])
    data = b"From: =?utf-8?q?Doe=2C_J=C3=A9?= <a@example.org>\nSubject: s\n\nx\n"
    named = 'From: "Doe, Jé" <a@example.org>'
    check("mutt quotes a comma in a name", named in tools.shown(data), True)
    check("comma in a name", tools.lines(data)[1], named)

    mixed = b"multipart/mixed; boundary=b"
    entry = b"--b\nContent-Type: application/pdf\nContent-Disposition: attachment; "
    names = b"filename*=utf-8''%C3%A9.pdf; filename=\"e.pdf\"\n"
    data = part(mixed, entry + names + b"\nx\n--b--\n")
    check(
        "mutt shows the extended name",
        "Attachment #1: é.pdf" in tools.shown(data),
        True,
    )
    check("extended name", tools.lines(data)[4], "• é.pdf — application/pdf — 1 B")
    coding = b"filename=a.pdf\nContent-Transfer-Encoding: quoted-printable\n"
    data = part(mixed, entry + coding + b"\n=C3=A9=C3=A9\n--b--\n")
    size = len(email.message_from_bytes(data).get_payload(0).get_payload(decode=True))
    got = tools.lines(data)[4].rsplit(" — ", 1)[1]
    check("size of a quoted-printable attachment", got, f"{size} B")
    data = HEAD + b'\nA key block starts "-----BEGIN PGP MESSAGE-----" in text.\n'
    check("mutt shows text that names PGP", "A key block" in tools.shown(data), True)
    check(
        "text that names PGP",
        tools.convert(data, ".eml", "plain-text")[0] is None,
        False,
    )
    data = part(b'text/plain; name="note.txt"', b"The whole body\n")
    check(
        "mutt shows a named only body", "\nThe whole body\n" in tools.shown(data), True
    )
    got = "The whole body" in tools.lines(data)
    check("a named only body", got, True)
    for label in ("cp932", "cp936", "cp949", "cp950", "cp874"):
        text = {
            "cp932": "日本語",
            "cp936": "你好",
            "cp949": "안녕",
            "cp950": "歡迎",
            "cp874": "ดี",
        }[label]
        data = part(
            b"text/plain; charset=" + label.encode(), text.encode(label) + b"\n"
        )
        check(f"mutt reads {label}", f"\n{text}\n" in tools.shown(data), True)
        check(f"{label} body", text in tools.lines(data), True)


def squeeze(text):
    return "".join(text.split())


def leaves(message):
    kind = message.get_content_type()
    if kind == "multipart/alternative":
        found = [leaves(child) for child in message.get_payload()]
        plain = [texts for texts in found if any(text.strip() for text in texts)]
        return plain[0] if plain else []
    if message.is_multipart():
        if kind == "message/rfc822":
            return []
        children = message.get_payload()
        if kind == "multipart/signed":
            children = children[:1]
        return [text for child in children for text in leaves(child)]
    if kind != "text/plain" or message.get_content_disposition() == "attachment":
        return []
    if message.get_filename() and message.get_content_disposition() != "inline":
        return []
    charset = message.get_content_charset() or "utf-8"
    return [message.get_payload(decode=True).decode(charset, "replace")]


def public_mail(tools, files):
    counts = {"read": 0, "encrypted": 0, "refused": 0, "damaged": 0}
    unread = []
    for path in files:
        data = path.read_bytes()
        text, log = tools.convert(data, ".eml", "plain-text")
        if text is None:
            kind = "encrypted" if "(encrypted at" in log else "refused"
            counts[kind] += 1
            if kind == "refused" and path.name not in REFUSED:
                unread.append((path.name, log[-200:]))
            continue
        message = email.message_from_bytes(data)
        lines = {squeeze(line) for line in text.split("\n")}
        want = [line for body in leaves(message) for line in body.splitlines()]
        for name in ("subject", "from", "date"):
            if message[name]:
                value = squeeze(str(make_header(decode_header(message[name]))))
                want.append(value if name == "subject" else f"{name.title()}:{value}")
        lost = [line for line in map(squeeze, want) if line and line not in lines]
        if lost and path.name in DAMAGED:
            counts["damaged"] += 1
        elif lost:
            unread.append((path.name, lost[:2]))
        else:
            counts["read"] += 1
    check(f"public messages {counts}", unread, [])


def public_calendars(tools, files):
    names = ("uid", "summary", "location", "description", "status")
    compared = 0
    skipped = 0
    different = []
    for path in files:
        try:
            calendars = icalendar.Calendar.from_ical(path.read_bytes(), multiple=True)
        except Exception:
            skipped += 1
            continue
        events = [
            e for c in calendars if c.name == "VCALENDAR" for e in c.subcomponents
        ]
        events = [event for event in events if event.name == "VEVENT"]
        if not events:
            skipped += 1
            continue
        try:
            rows = tools.rows(path.read_bytes(), ".ics", "--table", "events")[0]
        except RuntimeError as error:
            if path.name not in BROKEN_CALENDARS:
                different.append((path.name, str(error)[-120:]))
            continue
        for row, event in zip(rows, events, strict=True):
            compared += 1
            for name in names:
                value = event.get(name, "")
                value = str(value[0] if isinstance(value, list) else value)
                if (row[name] or "") != value and path.name != "component.ics":
                    different.append((path.name, name, row[name], value))
            for column, name in (("start", "DTSTART"), ("end", "DTEND")):
                value = event.get(name)
                if value is None or event.errors or isinstance(value, list):
                    continue
                got = re.sub(r"[-:]", "", row[column] or "")
                if got != value.to_ical().decode():
                    different.append((path.name, name, row[column]))
                if (row[f"{column}_tzid"] or "") != value.params.get("TZID", ""):
                    different.append((path.name, name, row[f"{column}_tzid"]))
    check(
        f"public events ({compared} compared, {skipped} files skipped)", different, []
    )


def public_cards(tools, files):
    compared = 0
    different = []
    for path in files:
        data = path.read_bytes()
        rows = tools.rows(data, ".vcf")[0]
        try:
            text = data.decode("utf-8", "strict")
        except UnicodeDecodeError:
            text = data.decode("cp1252", "replace")
        try:
            cards = list(
                vobject.readComponents(text.replace("\r\r\n", "\r\n"), allowQP=True)
            )
        except Exception:
            print(f"vobject cannot read {path.name}")
            continue
        for row, card in zip(rows, cards, strict=True):
            compared += 1
            for column, name in (
                ("emails", "email"),
                ("telephones", "tel"),
                ("urls", "url"),
            ):
                values = [
                    p.value.replace("\\:", ":")
                    for p in card.contents.get(name, [])
                    if p.value
                ]
                if [value.rstrip("\r") for value in row[column] or []] != values:
                    different.append((path.name, column, row[column], values))
            name = card.contents.get("n")
            if name and (row["family_name"] or "") != name[0].value.family:
                different.append((path.name, row["family_name"]))
    check(f"public cards ({compared} compared)", different, [])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=pathlib.Path)
    parser.add_argument("--public", type=pathlib.Path)
    arguments = parser.parse_args()
    if arguments.public:
        empty = [
            name
            for name, pattern in PUBLIC.items()
            if not any((arguments.public / name).rglob(pattern))
        ]
        if empty:
            parser.error(f"no public files in {', '.join(empty)}")
    with tempfile.TemporaryDirectory() as folder:
        tools = Tools(arguments.binary.resolve(), pathlib.Path(folder))
        for step in (messages, mailboxes, contacts, calendars, former_defects):
            step(tools)
        if arguments.public:
            root = arguments.public
            mail = sorted((root / "cpython/Lib/test/test_email/data").glob("msg_*.txt"))
            notmuch = sorted((root / "notmuch/test/corpora").rglob("*"))
            head = re.compile(rb"(?im)^(from|subject|date):")
            mail += [
                p
                for p in notmuch
                if p.is_file() and head.search(p.read_bytes()[:20000])
            ]
            public_mail(tools, mail)
            public_calendars(tools, sorted(root.rglob("*.ics")))
            public_cards(tools, sorted(root.rglob("*.vcf")))
    bad = RESULTS.count("DIFFERENT")
    print(f"{len(RESULTS)} checks, {bad} differences")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
