# vCard and iCalendar

This page describes how Iqleb reads contact files (vCard) and calendar files (iCalendar) into tables: the columns, what is left out, the limits and the accepted character sets.

Both formats are tabular inputs only. Iqleb does not write them, because that would need a column mapping chosen by the user. It does not merge contacts, remove duplicates, expand recurrences or fetch remote calendars.

## Text and character sets

Iqleb joins folded lines, reads vCard versions 2.1, 3.0 and 4.0, and decodes `QUOTED-PRINTABLE` values with their soft line breaks.

The file can be UTF-8, with or without a byte order mark, or UTF-16 with a byte order mark. The encoding of a value is chosen for each property, so one file can mix encodings:

| Property | Encoding |
|---|---|
| No `CHARSET` | UTF-8, or windows-1252 when the bytes are not valid UTF-8 |
| `CHARSET` naming UTF-8, US-ASCII, ISO-8859-1 to ISO-8859-16 (except 12, which was never assigned), windows-1250 to windows-1257 or windows-874 | That character set. The spellings `ISO-8859-n`, `ISO8859-n`, `ISO_8859-n`, `windows-NNNN` and `cpNNNN` are accepted in any letter case |
| `CHARSET` naming any other set, including the multi-byte sets Shift_JIS, GBK, GB2312 and Big5 | Refused by name (`save the file as UTF-8`) |

A byte that the character set leaves unassigned becomes U+FFFD. [Legacy character sets in vCard and iCalendar](../../../engineering/people-charsets.md) gives the reasons for this list.

## vCard columns

Each `BEGIN:VCARD` ... `END:VCARD` block is one row. The columns, in order, are:

| Column | Source |
|---|---|
| `full_name` | `FN` |
| `family_name`, `given_name`, `additional_names`, `honorific_prefixes`, `honorific_suffixes` | The five parts of `N` |
| `emails` | List of the email addresses |
| `telephones` | List of the telephone numbers |
| `organization` | The parts of `ORG`, joined with `; ` |
| `title` | `TITLE` |
| `addresses` | List; each `ADR` with its non-empty parts joined with `, ` |
| `urls` | List of the URLs |
| `note` | `NOTE` |
| `birthday` | `BDAY` as written, without date conversion |
| `other` | Every property that has no column, and properties that their column does not hold completely |

### The other column of a contact

`other` holds one property per line as `NAME;PARAMETERS:value`. The original group prefix and escapes are kept, and a line break is written as `\n`. It contains:

- every property without a column, including `VERSION`;
- the later values of a property that repeats where its column holds one value, such as a second `FN`, `TITLE`, `ORG`, `NOTE` or `BDAY`. The first value stays in the column;
- a property with a parameter, such as `TEL;TYPE=CELL:+1 555 0100`;
- a property with a group that ties it to its label, such as `item1.TEL:+1 555 0100` beside `item1.X-ABLabel:Boat`;
- a name with more than five parts;
- an empty value, unless it is an empty name;
- a card nested in another card, as vCard 2.1 writes an `AGENT`, from its `BEGIN:VCARD` to its `END:VCARD`. It goes into `other` of the outer card.

A value can therefore be in its column and in `other`. Do not count it twice.

`CHARSET` and the encodings `QUOTED-PRINTABLE`, `8BIT` and `7BIT` alone do not put a property in `other`, because the reader has applied them. When such a property is in `other` for another reason, its line holds the decoded text.

### Embedded pictures, sounds and keys

`PHOTO`, `LOGO`, `SOUND` and `KEY` properties are not carried, and their content is never held in memory. An `embeddedBinaryNotCarried` note gives their count, and `--fail-on-loss` refuses the conversion. The desktop app shows the note as "N embedded attachments were left out", in every interface language.

## iCalendar tables

Each component type is a table, with one row per component. Choose it with `--table` or `--sheet`:

- `events` (`VEVENT`)
- `todos` (`VTODO`)
- `journals` (`VJOURNAL`)

`--list-tables` lists the types that the file holds, and `--table all` converts each of them. A file with none lists `events`.

Without `--table`, Iqleb converts the first of `events`, `todos` and `journals` that the file holds. A file that holds only to-dos therefore converts `todos`. A file with none of the three converts `events`, with the columns and no rows.

Without `--table`, a calendar that holds more than one type gives the [`sheetChosen`](../../notes.md) note. The note says how many tables were not converted, and `--fail-on-loss` refuses the conversion.

The columns, in order, are:

| Column | Content |
|---|---|
| `uid`, `recurrence_id`, `summary` | The properties of the same name |
| `start`, `start_tzid` | The start and its `TZID` parameter |
| `end`, `end_tzid` | `DTEND` or, for a to-do, `DUE`, and its `TZID` parameter |
| `duration`, `location`, `description`, `status` | The properties of the same name |
| `recurrence_rule` | The `RRULE` text, never expanded |
| `attendees` | List, without the `mailto:` prefix |
| `other` | Every property of the component that has no column |

A `DATE` or basic `DATE-TIME` becomes ISO text: `2026-01-15`, or `2026-01-15T09:00:00` with a trailing `Z` kept. Any other value is kept as written. Start and end keep their local time; no time-zone conversion happens.

A recurrence override is a row of its own, linked to its series by `uid` and `recurrence_id`.

### The other column of a component

`other` holds one property per line as `NAME;PARAMS:value`, in file order, as in the vCard table. It contains `EXDATE`, `RDATE`, `ORGANIZER`, `CATEGORIES`, `PRIORITY`, `ATTACH`, `DTSTAMP` and every other property without a column. A dated exception to a recurring event is there, so read `other` beside `recurrence_rule`.

A property that repeats where its column holds one value, such as a second `SUMMARY` or `RRULE`, keeps its first value in the column and the others in `other`. A `DUE` beside a `DTEND` also goes into `other`.

### What a calendar conversion leaves out

These parts are counted and named in a `calendarPartsDropped` note, which `--fail-on-loss` refuses and the desktop app shows:

- a component nested in the component of a row, such as a reminder (`VALARM`);
- a top-level component that has no table, such as `VFREEBUSY`.

The count is made in a first read of the whole file, so a damaged calendar is refused before any output is written.

These parts are left out without a note:

- the parameters of a property that has a column, such as the reply status of an attendee, except the `TZID` of the start and end;
- `VTIMEZONE` definitions, because `start_tzid` and `end_tzid` keep the name of the zone;
- the properties of the calendar itself, such as `PRODID`, `METHOD` and `X-WR-CALNAME`.

## Limits and refusals

These files are refused with the line number:

- a property larger than 1 MiB after unfolding, except an oversized photo or key, which is skipped;
- a component larger than 8 MiB;
- components nested deeper than 8;
- a line that is not `NAME:value`;
- text outside any `BEGIN`/`END` block;
- an `END` that does not match its `BEGIN`;
- a component that is never closed;
- a component whose properties take more than 128 MiB of memory;
- a file in which the different names of the parts that are left out take more than 1 MiB of memory.

The last two limits stop a file that would make the reader hold far more memory than its size.

A file with no `BEGIN:VCARD` or `BEGIN:VCALENDAR` is refused too. The message names the first line that is outside such a block, or no line when the file holds only blank lines.

Rows stream in batches, so memory follows the largest component, not the file.

## Implementation and test files

One parser of Iqleb's own reads both formats and adds no dependency. The single-byte character sets use the dBase code page tables for the windows sets and 96-entry tables for the ISO sets, in `core/src/read/people/iso_tables.rs`. The `vcard_read` and `icalendar_read` fuzz targets cover both readers.

`core/tests/people/fixtures/` holds one contact file and one calendar file in the style of each of Apple Contacts and Calendar, Google, Outlook and Thunderbird. Each is also a seed in `core/fuzz/corpus/vcard_read` or `icalendar_read`, and a test keeps the two copies identical.

These files are not real exports. They are written by hand from the documented output format of each producer: property names and parameters, version, folding, line endings, quoted-printable and character-set habits, such as Google folding in the middle of a multi-byte character and Outlook writing windows-1252 quoted-printable. Every name, address, number and identifier in them is invented, and they carry no third-party license. They cover Arabic, Hebrew and CJK text, folded lines and mixed encodings.

The tests use no real export, because none with a permissive license is known. To add one, record its source, license and sha256 in the corpus manifest (`scripts/corpus/manifest.json`).
