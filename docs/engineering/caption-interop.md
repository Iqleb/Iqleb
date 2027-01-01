# Caption interoperability

This page records a check of the caption routes on files that ffmpeg wrote, with the output read back by ffmpeg or Python's ElementTree. [Captions](../reference/formats/captions.md) describes the routes.

## Run of 2026-12-30 (Linux)

| Item | Value |
| --- | --- |
| Build | Iqleb 0.1.0, development version, release build |
| Programs | ffmpeg 6.1.1, Python 3.13.18 |
| Input files | written by ffmpeg during the run from cues invented for this repository and covered by its license; none is committed |
| Result | 33 checks, no difference and no defect found |

## What is converted

The script `scripts/corpus/check-captions.py` writes three invented cues, with italic text, Arabic text, two lines, punctuation and a time past one hour. ffmpeg saves them as SRT, WebVTT, ASS, TTML and LRC. Iqleb converts each file to every other caption format and plain text that it offers for it.

## How results are compared

Each conversion must meet these conditions:

- The output equals the expected text byte for byte.
- The notes and the printed line equal the expected ones byte for byte. From LRC to SRT, this includes the note that the literal `<i>` of the cue text reads back as italic.
- No other file in the folder changes.

Other programs then read the output, to check that the expected text means those cues:

| Output | Read by | How far the reading goes |
| --- | --- | --- |
| SRT, WebVTT, SBV | ffmpeg | The SRT that ffmpeg writes from the output is compared cue by cue: times and lines |
| ASS, SSA | ffmpeg | The same, after removing the `<font size="20">` tags that ffmpeg adds |
| LRC | ffmpeg | Only start times and text, because LRC has no end times |
| MicroDVD | ffmpeg | The output holds frames at 25 per second, so its times are the nearest frame, and a cue with italic words is italic as a whole |
| TTML | ElementTree | Times, lines and italic text |
| Plain text | none | It has no timing to read back, so only the byte comparison checks it |

## Not checked

- SSA input, because ffmpeg writes ASS into a `.ssa` file
- SBV and MicroDVD input, because this ffmpeg has no encoder for them
- Positions, colors and styles other than italic
- Encodings other than UTF-8
- Systems other than Linux

## Run the check

```sh
apt-get install -y ffmpeg
cargo build --release -p iqleb-cli --locked
python3 -I scripts/corpus/check-captions.py target/release/iqleb < /dev/null
```
