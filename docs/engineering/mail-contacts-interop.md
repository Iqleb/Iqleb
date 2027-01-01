# Mail and contacts interoperability

This page records how mail messages, mailboxes, vCard and iCalendar files were checked against programs that share no code with Iqleb. The routes are described in [mail](../reference/formats/documents/html-ebooks-and-mail.md) and [vCard and iCalendar](../reference/formats/tabular/vcard.md).

## Conditions

| Item | Value |
| --- | --- |
| Date | 2026-12-30 |
| System | Linux, Ubuntu 24.04.5 LTS |
| Iqleb | release build |
| Programs that write the input | Python 3.13.18 `email` and `mailbox` (PSF license), mutt 2.2.12 (GPL-2.0-or-later), vobject 0.9.6.1 (Apache-2.0), icalendar 5.0.11 (BSD-2-Clause) |
| Programs that read the same file | the same mutt, Python, vobject and icalendar |
| Input files | invented text that the script writes during the run, and the [public files](#public-files). None is committed |
| Result | 89 checks, no difference |

## Run the check

```sh
cargo build --release --locked -p iqleb-cli
python3 -I scripts/corpus/check-mail.py target/release/iqleb --public public < /dev/null
```

- `public` is a folder that holds one clone of each repository in [Public files](#public-files), under the folder names given there. Without `--public` the script uses only the files that it makes.
- The script needs `mutt` and `script` (util-linux) and the Python packages icalendar and vobject.
- It exits 1 on any difference.

## Results

### What Iqleb reads

The script reads the plain text, JSON Lines and HTML that the routes write.

| Input made by | Compared | Result |
| --- | --- | --- |
| Python `email`: one message in each of 17 character sets, among them windows-1256, ISO-8859-6 and -8, ISO-2022-JP, Shift_JIS, GB18030, Big5 and EUC-KR | subject, sender, recipient, date, body, attachment name (RFC 2231), type and size; mutt shows the same subject, body and name | as expected |
| Python `email`: alternative, related and mixed parts, quoted-printable, a nested message | which body is taken, the nested message in the list, the bytes of the embedded picture | as expected |
| Python `mailbox` (mboxo); short mboxrd and mboxcl2 files that the script writes | number and order of messages, subjects, bodies, `From ` lines | as expected |
| mutt, copying the mailbox that Python wrote | number and order of messages, subjects, bodies, `From ` lines | as expected |
| vobject: cards with commas, semicolons, backslashes, line breaks, folded Czech and Japanese text, Arabic and emoji; a 2.1 card with quoted-printable, written by the script | names, two addresses, two numbers, organization, note, birthday | as expected |
| icalendar: the same texts, `TZID`, `DURATION`, `RRULE`, `EXDATE`, a one-day event, an alarm, a to-do | every column; `EXDATE` in `other`; a note for the alarm | as expected |

mutt writes `Content-Length` and keeps the `>` before `From `. Iqleb keeps it too, as documented for a mailbox with lengths, and as mutt shows it.

### What Iqleb writes

Iqleb writes none of these formats. `iqleb formats --json` marks `eml`, `mbox`, `vcard` and `icalendar` as `inputOnly`. Mail is read into documents, and contacts and calendars into tables, because writing them would need column mappings that the user chooses.

### Public files

| Folder | Files and commit | License | Compared with |
| --- | --- | --- | --- |
| `cpython` | `Lib/test/test_email/data/msg_*.txt` of [python/cpython](https://github.com/python/cpython) `b29e39aa` | PSF-2.0 | Python `email` |
| `notmuch` | `test/corpora` of [notmuch/notmuch](https://github.com/notmuch/notmuch) `6cb652be`: mailing-list mail | GPL-3.0-or-later | Python `email` |
| `icalendar` | every `.ics` of [collective/icalendar](https://github.com/collective/icalendar) `6764f519` | BSD-2-Clause | icalendar 5.0.11 |
| `biweekly` | every `.ics` of [mangstadt/biweekly](https://github.com/mangstadt/biweekly) `5854a5a6`, an Outlook 2010 export among them | BSD-2-Clause | icalendar 5.0.11 |
| `ical.js` | every `.ics` and `.vcf` of [mozilla-comm/ical.js](https://github.com/mozilla-comm/ical.js) `e6b2e619` | MPL-2.0 | icalendar 5.0.11 and vobject 0.9.6.1 |
| `ez-vcard` | every `.vcf` of [mangstadt/ez-vcard](https://github.com/mangstadt/ez-vcard) `b177d1b2`: exports of Android, BlackBerry, Evolution, Gmail, iPhone, Lotus Notes, Mac OS X and Outlook | BSD-2-Clause | vobject 0.9.6.1 |
| `vobject` | every `.ics` and `.vcf` of [py-vobject/vobject](https://github.com/py-vobject/vobject) `017e7184` | Apache-2.0 | icalendar 5.0.11 and vobject 0.9.6.1 |

#### Messages

The script compares subject, sender, date and every line of the plain bodies. White space is not compared.

| Messages | Outcome |
| --- | --- |
| 339 | the same as Python |
| 19 | encrypted, refused by name |
| 7 | refused as malformed |
| 3 | damaged, and read differently by Python; Iqleb notes the damage |
| 1 | holds `message/external-body` parts, which Iqleb lists as attachments and Python reads differently |

#### Calendars

The script compares identifier, summary, location, description, status, and start and end with zones. The folders hold 242 `.ics` files:

| Files | Outcome |
| --- | --- |
| 120 | compared, with 170 events. All are the same except `component.ics`, which icalendar 5.0.11 unescapes wrongly |
| 5 | refused by Iqleb for a broken line, as documented |
| 104 | skipped: no event inside a `VCALENDAR`; some are a bare `VEVENT` |
| 13 | skipped: icalendar cannot read them |

Start and end are not compared for 11 events that icalendar marks as faulty.

#### Cards

The script compares family names, mail addresses, numbers and web addresses. All 25 cards are the same. vobject cannot read two of the files; Iqleb reads them.

#### Damaged messages, checked by hand

On 2026-12-25 the message comparison was also run once by hand over the test messages of [mikel/mail](https://github.com/mikel/mail) `d645d7b5`, [stalwartlabs/mail-parser](https://github.com/stalwartlabs/mail-parser) `23cbba4e` and [apache/james-mime4j](https://github.com/apache/james-mime4j) `eec943a1`. Many of those files are damaged on purpose, so the script does not repeat this comparison. No file crashed the reader.

### Single cases

The script also checks these cases with files of their own. All gave the expected result. On 2026-12-25 mu 1.10.8 (GPL-3.0-or-later, reads mail with GMime) was used by hand as a further reader for such cases.

| Case | Expected result |
| --- | --- |
| vCard: the kind of a number or address (`TYPE=CELL`, `WORK`) and the group that ties it to its label. 76 of the 83 numbers in the public cards have a kind | kept in `other` |
| vCard: a card nested in `AGENT` | kept in `other` |
| Mail: raw 8-bit text in a subject, when the body declares a character set | read in that character set |
| Mail: a body with the transfer encoding `x-uuencode` | decoded |
| Mail: a quoted-printable soft line break with spaces after the `=` | the two lines are joined |
| Mail: a sender name that holds an encoded comma | shown in quotes, so one address does not read as two |
| Mail: an attachment with both `filename*` and `filename` | the name in `filename*` is listed |
| Mail: the size listed for a quoted-printable attachment | the decoded size |
| Mail: a plain message that only mentions `-----BEGIN PGP MESSAGE-----` | converted, not refused as encrypted |
| Mail: the only body has a `name` and no `Content-Disposition` | its text is shown |
| Mail: `cp932`, `cp936`, `cp949`, `cp950` and `cp874` as names of character sets | read |

## Accepted differences

The reference pages describe these limits, so the check does not count them as defects:

- UTF-7 is not read.
- A multipart message whose boundary is missing is refused.
- Nested messages are not opened.
- Encoded words that break RFC 2047 stay as written.
- One broken line refuses a whole calendar.

## Not checked

Outlook, Apple Mail, Apple Contacts, Google services and systems other than Linux.
