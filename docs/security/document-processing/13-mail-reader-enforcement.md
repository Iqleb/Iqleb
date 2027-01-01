# Mail reader enforcement

The mail reader is an in-process text adapter for `.eml` and `.mbox` inputs, like
the [HTML reader](12-html-reader-enforcement.md) it feeds. No package, process,
network, renderer or extra dependency is involved.

Mail is untrusted input with attachments, nested messages, header injection and
remote content. Every surface below has a limit or a rule, and each is checked while
the message is parsed, not afterward.

| Mail surface | Limit or rule | Refusal |
|---|---|---|
| Input file | 64 MiB | `limit-exceeded`, `mail bytes`, before the file is read |
| Messages in a mailbox | 10,000 | `limit-exceeded`, `mailbox messages` |
| Header block of a message or part | 256 KiB and 1,000 fields | `limit-exceeded`, `header block bytes`, `header fields` |
| One header field | 64 KiB after unfolding | `limit-exceeded`, `header field bytes` when a folded field grows past it; a single-line field over it is skipped and counted as a malformed header |
| Encoded words | 512 bytes each; a longer or malformed word stays literal | none |
| Parameters | 128 per header, RFC 2231 pieces included | the surplus is ignored |
| MIME nesting depth | 16 | `limit-exceeded`, `MIME nesting depth` |
| MIME parts in a message | 1,000, including parts a boundary scan finds | `limit-exceeded`, `MIME parts` |
| One decoded text part | 16 MiB | `limit-exceeded`, `decoded part bytes` |
| Decoded text and embeddable images of a message and of a mailbox | 64 MiB each | `limit-exceeded`, `decoded body bytes` (text, and a message's text plus images); `embedded image bytes` (a mailbox's embedded images) |
| Boundary parameter | 200 bytes | `malformed` |
| `cid:` reference | 256 bytes; embedded images total at most the HTML writer's image cap | the reference is left for the HTML reader to drop |
| Attachments listed | 1,000 | none; the rest are counted in the heading and one line |
| HTML parts | every limit of the HTML reader | as in the HTML reader |

In a mailbox, the limits on the input file, the message count and the totals of the
mailbox stop the whole read. The other refusals mark only the message; see
[Failures inside a mailbox](#failures-inside-a-mailbox).

## Attachments

Attachments are never decoded or written. A part is measured and listed when it is
neither a plain or HTML body nor an inline PNG or JPEG that the HTML body
references. A base64 part is measured by counting its alphabet characters.

Nested `message/rfc822` parts are listed and never opened, so a message cannot nest
messages. The only multipart recursion is bounded by depth and by the part count.

## Messages in a mailbox

A message starts at a line that begins with `From ` after a blank line, or at the start
of the file. A `Content-Length` that ends at a message boundary sets the end of its
message; any other value is ignored. See
[mailbox variants](../../reference/formats/documents/html-ebooks-and-mail.md#mailbox-variants).

## Boundary scans

Boundary scans are linear and bounded. A delimiter is a line that is exactly
`--boundary` with optional `--` and trailing whitespace, so a boundary prefix inside
text is not one. The scan stops once the remaining part budget is spent, so a
boundary bomb is refused without building its parts.

## Header values

A header value is one line of text:

- Unfolding joins continuation lines.
- Control characters in decoded values are replaced by one space, including those
  that an encoded word can introduce, such as CR and LF.
- Unicode bidirectional overrides and isolates are removed.

Writers escape the text, so a header value cannot add a field, add a Markdown or HTML
structure, or reorder the surrounding text.

## Encrypted and signed content

PGP/MIME, S/MIME enveloped data and an inline PGP message are refused by name with
code `encrypted`; in a mailbox only that message is marked as failed. Signed content
is shown and its signatures are not verified; the output says so.

An inline PGP message is found by its opening line. The check reads each plain and
HTML body part in full, as the reader has just read it for the output, so what is
checked is what would be shown. The message is refused when a line, without the white
space around it, is `-----BEGIN PGP MESSAGE-----` or
`-----BEGIN PGP MESSAGE, PART ...-----` and nothing else.

- In an HTML part, a line is a paragraph, a table cell's paragraph, or a piece of
  either between line breaks.
- A line that holds other text too does not refuse the message, such as a sentence
  that names the marker or a line quoted with `>`.
- An HTML `blockquote` does not mark its lines, so the marker alone on a line in one
  refuses the message.
- A clear-signed message, a key and a signature are shown, and an attached file is
  listed like any other.
- An alternative that is not shown is read and checked in the same way when its
  source spells `PGP`. One that the reader cannot read, such as HTML nested too deep,
  is passed over, because nothing of it reaches the output.

## Remote content

Body HTML goes through the HTML reader, which has no network, file or process API. A
`cid:` source is replaced only by a data URI of an inline PNG or JPEG of the same
message. Remote images, frames, scripts, forms and unsafe links are removed and
counted. The HTML output carries the writer's content security policy.

## Failures inside a mailbox

A message that fails inside its own bounds (malformed, over a message limit,
encrypted) is marked in place and counted. Cancellation, timeout and the mailbox-wide
limits stop the whole read, and so does a mailbox in which every message fails. A
refusal writes no output and leaves an existing destination and the source untouched.

## Tests

- `core/fuzz/fuzz_targets/eml_import.rs` and `core/fuzz/fuzz_targets/mbox_import.rs`
  drive the whole conversion over arbitrary bytes. They are seeded from the fixtures
  in `core/tests/fixtures/mail/` plus hostile cases.
- `core/tests/mail_input/` holds the hostile-input tests: header injection, deep
  nesting, part bombs, boundary abuse, encrypted bodies, oversized headers and parts,
  and a `Content-Length` that does not match the message.
