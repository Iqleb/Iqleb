# How Iqleb is built

All of Iqleb's code was written by AI coding agents. I'm Ahed Jneed and I run
the project. I decided what Iqleb does, what it refuses to do, and when work was
done. This page explains who did what, what I checked myself, and what nobody
has checked yet.

## What AI wrote, and what I decided

Several AI coding agents wrote all of the Rust engine, the command line, the
desktop app, the tests and most of the documentation. They also wrote the
scripts and the rules that keep them in line, which are in
[`AGENTS.md`](../AGENTS.md) and [`.agents/`](../.agents/).

I decided:

- what Iqleb is for, and its limits: it converts files offline and does not
  edit data ([product boundaries](architecture/product-boundaries.md));
- which formats it supports, and which ones stay beta;
- which libraries it may use. The default is to write the code in-house
  ([dependency policy](engineering/dependency-policy.md));
- what Iqleb promises from 0.1.0 onwards
  ([public promises](architecture/public-promises.md));
- every issue: what it covers, how important it is, and when it is finished.

I did not write any code myself, and I have not read all of it line by line.

## What I checked myself, and what I did not

I checked a lot myself, mainly on Windows:

- that Iqleb works as intended, by using the command line and the desktop app
  on real files many times and looking at the results;
- the design: how the app looks, where things go, and how it is refined.

Nobody has checked, for example:

- the beta conversions, beyond their automated tests;
- files much larger than those we measured
  ([measurements](engineering/text-to-excel-measurements.md)).

If something isn't on the first list, assume only the automated tests below
checked it.

## How results are tested

Agents write the tests too, so I don't treat a green test run as proof by
itself. These rules exist so the tests can catch an agent's mistakes:

- **A failing test before every bug fix.** A bug is fixed only after a test
  shows it, and that test then stays in the suite.
- **Fuzzing** of the Parquet reader and other parsers with random and damaged
  files ([engineering index](engineering/README.md)).
- **Interoperability records:** files that Iqleb writes are opened in other
  well-known programs for the same formats, and the results are written down
  ([engineering index](engineering/README.md)).
- **An independent review.** A separate agent that didn't write a change
  reviews it before it is merged.
- **An offline check.** A test on Linux fails if the command line opens a
  network socket in the conversions that the test runs
  ([offline socket guard](security/offline-socket-guard.md)).

None of this proves a conversion is right for your file. If the result matters,
compare the output with the original. [What can go wrong](reference/what-can-go-wrong.md)
lists the problems we already know about.

## How to report a wrong result

A wrong value in a converted file is the most serious kind of bug in Iqleb.
Please [open a bug report](https://github.com/Iqleb/Iqleb/issues/new?template=00-bug-report.yml)
and include:

- the command you ran, or what you did in the app, and `iqleb --version`;
- what you expected and what you got. One cell or row is enough;
- if you can share it, a small file, image or video that shows the problem.
  Remove anything private first.

I read every report of a wrong value, with help from AI. When you share an
example, the fix includes a test built from it.

## Contributing with AI

You may use AI tools to help you contribute. The rules are much the same as
for my own agents:

- **You are responsible for what you submit.** Make sure you understand it and
  can explain it in the review. Test it, and have a separate AI session review
  it before you open the pull request.
- **Say so in the pull request.** Write which tool you used and for which part.
  Don't add tool names or "co-authored by" lines to commit messages.
- **Show how you checked it.** Paste the command you ran and its output. A
  claim like "tests pass" without output isn't enough.
- **Follow `AGENTS.md`.** It's written for coding agents, so point yours at it.

## Why this page exists

The repository's history may not show how Iqleb was built, for example if it
starts fresh. This page says it openly instead.
