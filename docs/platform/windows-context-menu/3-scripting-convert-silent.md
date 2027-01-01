# Scripting `convert-silent`

`convert-silent`, the command behind the menu, also works directly from scripts:

```powershell
.\iqleb-app.exe convert-silent data.csv more.csv --to parquet
```

## Arguments

- `--to <format>` comes last. `<format>` is a token that `iqleb convert --to` accepts, such as `parquet`, `xlsx`, `markdown` or `plain-text`.
- Every argument before it is an input path. There are no other options, so an unknown flag is read as a file name. Wildcards are not expanded.
- Each output goes next to its input, under the same [output names](../windows-context-menu.md#output-names) as from the menu. To choose the destination or other settings, use [`iqleb convert`](../../reference/cli.md).

## Exit code

The exit code is 0 only if every file converted, and 1 otherwise. Notes and warnings do not change it.

`iqleb-app.exe` is a windowed-subsystem binary, so an interactive prompt does not wait for it. Use `Start-Process -Wait -PassThru` and read `.ExitCode`, or pipe the output.

## Console output

With a parent console, the command prints these lines:

| Line | Stream |
|---|---|
| `ok: <in> -> <out>` for each converted file | Standard output |
| `failed: <in>: <reason>` for each failed file | Standard error |
| `note: <text>` for each note of a converted file | Standard error |
| `warning: [<code>] <construct>[ page <n>]: <text>` for each fidelity warning of a converted file | Standard error |
| `<title>: <body>`, the summary of the batch, last | Standard output if every file converted, otherwise standard error |

Notes and warnings have the format of the command line. When the batch has more than one file, `<in>: ` comes before `<text>` in a note and before `[<code>]` in a warning.

Explicitly redirected handles are left alone, so `… 2> errors.log` works. Only absent handles attach to the console.

From Explorer there is no console, and only the [toast](../windows-context-menu.md#notifications) appears.
