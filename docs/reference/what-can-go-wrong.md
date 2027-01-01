# What can go wrong

A conversion can lose something, be refused, or need more disk space or memory than you expect. This page lists the cases to know before you rely on a converted file.

- Values can be stored differently. Iqleb guesses column types in CSV and other text files, so `1.50` becomes `1.5` without a note, and `--fail-on-loss` does not stop it. `--all-strings` keeps the text as it is.
- The new file can hold less. A JPEG has no transparency, for example, and a converted picture does not keep its camera data. Iqleb reports some losses as [notes](notes.md), not all of them. `--fail-on-loss` refuses a conversion that would give a note classed as a loss, [where the option applies](../architecture/public-promises.md#loss-and---fail-on-loss).
- Letters can be wrong in a text file that is neither UTF-8 nor marked as UTF-16. Iqleb then refuses the file or guesses the encoding and says so in a note. A guess can be wrong, so look at names and accents in the result. When you know the encoding and Iqleb supports it, set it with `--input-encoding`.
- Large files need disk space. Splitting a 1 GB CSV into sheets used up to 4,754 MiB in the temporary folder and 1,530 MiB in the output folder ([measured on Linux](../engineering/text-to-excel-measurements.md), 2026-12-30).
- Iqleb can refuse a file for lack of memory. By default, all running conversions together may use a quarter of the available memory. This is a budget, not a hard limit: [not every reader charges all of its memory to it](../security/security.md#memory-use-is-not-fully-limited). See [what to do then](../engineering/large-files/5-size-reads-pdf-and-workarounds.md#a-file-refused-for-memory).
- Closing the desktop app during a conversion can leave temporary files in the output folder. The app or the Explorer menu removes most of them the next time it converts there. Canceling a single file normally removes them.
- MicroDVD captions need a frame rate, which only the command line can take (`--frame-rate`). The desktop app does not offer MicroDVD as an output, and it refuses a MicroDVD file that does not declare its rate.
- A damaged file can convert without an error and give other values. Iqleb checks for damage where a format allows it, and [known cases remain](../engineering/stability/status-and-replays.md#damage-replay-status), most of them in ORC and `.xls`.
- Files you don't trust are read with your user rights, without a sandbox. See the [security model and its known limitations](../security/README.md).

The command line does not replace an existing file unless you pass `--overwrite`. The desktop app and the Explorer menu choose a free name instead, such as `data (1).xlsx`; in the app you can choose to replace the file.
