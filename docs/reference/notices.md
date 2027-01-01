# Desktop notices

This page lists what the desktop app says about a conversion before and after
it runs. The notice token, a button beside Convert, shows the first notice, and
its popover lists all of them; see
[Notice token and Before you convert](../design/components-controls-and-feedback/controls-and-notices.md#notice-token-and-before-you-convert).

A notice has a tone. A loss is something the result will not have; a
note is something worth knowing that loses nothing. This is narrower than on
the command line, where every reported change is a `note:` line and some kinds
count as a loss ([conversion notes](notes.md#what-counts-as-a-loss)). Losses are listed
first. A note marked "once" in the table has the action "Got it" and does not come back for
that route. Pressing Convert also retires it, but only when it was shown:
as the token's first notice, or with the popover opened. After a failed
conversion the token stays beside Try again with the same notices. "Convert
waits" in the table means that the button stays off until you change the
choice that the notice is about.

## Before you convert

| Notice (title, then detail) | Tone | When |
|---|---|---|
| "This file is already {format}" | loss | An audio file converted to its own format with no option changed; Convert waits |
| "Page {n} stays a picture" or "{count} pages stay pictures", then "Scanned: its text can’t be edited or searched." ("their text" for several) | loss | A PDF with scanned pages converted to Word or PowerPoint. One page is named and carries its place; several are listed |
| "Page {n} left out" or "{count} pages left out", then "Scanned: it has no text to read. Word keeps it as a picture." ("they have", "them as pictures" for several) | loss | The same PDF converted to any other format: the scanned pages are not in the output |
| "Formatting becomes plain text" | loss | Any document converted to plain text |
| "Transparency becomes white", then "JPG can’t store transparent pixels." | loss | An image with a transparent pixel converted to JPG. An image whose alpha channel is opaque everywhere gets no notice |
| "Any transparent area becomes white" | note | An image with an alpha channel converted to JPG when a transparent pixel is possible but not known: several frames of which the first is opaque, or too large to decode |
| "This image has {count} frames" | loss | A multi-frame image, until every frame is chosen |
| "{count} slides get grey boxes", then "Charts, SmartArt, media and similar objects appear as grey boxes labelled with their kind." | loss | A deck converted to PDF or a picture format, with objects that are drawn as gray boxes. Until every slide is chosen for a picture format, only the first slide counts |
| "{count} tag fields left out", then "The output format can’t store them." and the names of the fields | loss | An audio file with tags or a cover that the target format does not keep |
| "Part of the model is left out", then "The output format has no place for some of the model’s data. The list names each kind." | loss | A model with normals, texture coordinates, vertex colors, groups or materials that the target format does not keep |
| "Too many rows for Excel" | loss | More rows than one XLSX sheet holds, and no split over sheets is chosen |
| "Too many rows for Excel" | note | The same file with CSV as its target, unless CSV is the remembered target |
| A reason title, for example "3 pictures left out", "Headers and footers left out", then the engine's sentence | loss | A document or PDF diagnostic whose effect on the content is more than minor (part of the content, a picture in place of text, or a refusal), whatever the engine did: left out, flattened, substituted, normalized, rasterized or refused |
| A reason title, for example "Front matter left out", "Table alignment left out", "Code becomes one paragraph" | note | Every other diagnostic with a reason |
| "{count} items left out" and the other action titles | loss or note | A diagnostic whose reason has no title yet; loss for refused, omitted and rasterized, and for any other action with more than a minor effect |
| "This conversion would be refused", then why and what to do next, translated by the refusal's code | loss | A video plan that refuses; Convert waits |
| "What will happen", then the streams copied and left out | note | A video plan that copies streams; its warnings follow as losses |
| "Word output is editable, not identical" | note | A PDF converted to Word |
| "This may not be a table", "Read with {name} as the separator" (action "Read it with {name}"), "Read as {encoding}", "{count} columns were read as text" and the other reading notices | note | What reading the file found |
| "Replaces {name}", then "The older {name} is replaced when the new file is complete" | note | If it exists is Replace and a file has the planned name |
| "If it exists: Replace", then "An older file with the same name is replaced when the new file is complete" | note | If it exists is Replace and every sheet or every frame is chosen |
| "Beta route: check every sheet", then "Tables are found from the layout of each page." | note, once | A PDF converted to a table format on a beta route |
| "Beta route: check the pictures" | note, once | A deck on a beta route |
| "Beta route: open the result in your 3D app", then "Its {target} files haven’t been checked in other 3D apps yet." | note, once | A model on a beta route |
| "Beta route: check the result", then "This route runs normally and offline, but its limits are still being documented. Check the result before you rely on it." | note, once | Any other beta route ([Beta routes](beta-routes.md)). The deck note has the same sentence |

## What changed

After the conversion, the app repeats each loss above in one line, in the past tense. The
transparency line appears only when the engine reported that it flattened a
pixel:

| Before | After |
|---|---|
| "Page {n} stays a picture", "{count} pages stay pictures" | "Page {n} was written as a picture" or "{count} pages were written as pictures", with the same detail |
| "Formatting becomes plain text" | "Formatting was written as plain text" |
| "Transparency becomes white" or "Any transparent area becomes white" | "Transparency was written as white", then "JPG can’t store transparent pixels." |
| Nothing: the inspection does not say whether a transparent pixel is only partly so | "Partial transparency was written over white", then "GIF can’t store partly transparent pixels." |
| "This image has {count} frames" | "Only the first of {count} frames was converted", with no detail |
| "Too many rows for Excel" | Not repeated: it describes a file that was not written |
| "{count} slides get grey boxes", "{count} tag fields left out" or "Part of the model is left out" | Not repeated: the engine reports what it left out or replaced, and the app shows that report |
| The warnings of a video plan, about a large file or too little free space | Not repeated |

Reason titles ("3 pictures left out") and "Page {n} left out" read the same
before and after.

What only the conversion found follows:

- a detected code page
- columns read as text
- labels of a Stata or SAS file that the target cannot hold ("2 columns lost
  their labels")
- camera, date and place that a picture held ("Picture details (EXIF) were left
  out")
- audio, video, archive, caption and slide findings
- document diagnostics that the inspection did not report, under their reason
  titles

A finding the engine counts as a loss ([`--fail-on-loss`](notes.md)) is
marked as one and comes before the notes, also when reading the file had
already found it. Notes said before converting are not repeated, except the
detected code page, which decides how every letter reads.

A folder run says the same for each file, under the file's result. It also
says how a text file was read, because nothing said it before the run. The
finished bar counts the files that lost something and lists each change once
with its files. Two losses name themselves: "{count} map items left out"
("The output can’t hold them: styles, links, some elevations or rows with no
location.") and, for a comic archive, "{count} extra files left out" ("Only the
page pictures go into the PDF.").

## Reason titles

Every diagnostic reason the engine defines has a sentence, `reason<PascalCaseId>`, and a short title,
`reasonTitle<PascalCaseId>`, in every interface language. Reasons that share one English title, such as the four
"Control characters removed" variants, are merged into one notice.

## Not yet said before converting

These need facts the inspection does not carry yet, so the app says them only
after the conversion, or not at all: camera and location data left out of an
image, a lossless file that will be larger than its JPG, hidden slides and
speaker notes, caption cues that lose their position, and font licenses.

## Implementation and tests

- The words are in `src/locales/`. The mapping is `beforeConvert` and
  `whatChanged` in `src/beforeConvert.ts`, and the tests are in
  `src/beforeConvert.test.ts`.
- The engine defines its reasons in `core/src/rich_content/reasons/`. The
  titles are in `src/locales/<language>/titles/`, one file per engine module.
- `src/reasonTitles.test.ts` fails in each of these cases:
  - The engine gains a reason without a title in every locale.
  - A title has no reason.
  - A translated title repeats the English one. A true cognate goes in
    `sameAsEnglish` of the language's `checks.json`.
  - A title is longer than 64 characters with its count filled in, or then
    contains a period, a brace or a vertical bar.
