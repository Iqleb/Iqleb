# iqleb-addon-author

Helps you write an add-on for [Iqleb](https://github.com/Iqleb/Iqleb) in
Rust. An add-on is a program of its own that Iqleb starts in a sandbox, only from
the command line on Linux x86-64 with kernel 6.2 or later and Landlock turned on.
The two exchange messages over standard input and output, and
[protocol 1](https://github.com/Iqleb/Iqleb/blob/main/docs/reference/add-ons/protocol.md)
is the first version of these messages. This crate has the messages and the loop
that answers them. It is a preview, like the protocol, and Iqleb itself does not
use it.

The crate is not on crates.io. Name it by its repository:

```toml
[dependencies]
iqleb-addon-author = { git = "https://github.com/Iqleb/Iqleb", rev = "<commit>" }
```

This add-on writes three dots instead of a converted picture:

```rust,no_run
use std::process::ExitCode;

use iqleb_addon_author::{serve, Answer, ErrorCode, NoteCode, Refusal, Task};

fn main() -> ExitCode {
    serve("example-photo", "1.0.0", |job, talk| {
        let Task::Convert { output, .. } = &job.task else {
            return Err(Refusal::new(ErrorCode::UnsupportedContent, "only conversions"));
        };
        talk.progress(0.5);
        std::fs::write(&output.name, b"...").map_err(Refusal::internal)?;
        talk.note(NoteCode::MetadataDropped, "GPS position");
        Ok(Answer::Done)
    })
}
```

- `job.input.handle` is the number of the open input file. Turn it into a file
  with `File::from_raw_fd`. That one line is `unsafe` and stands in your code, because
  this crate has none.
- `output.name` is a file name in the working folder, a private empty folder in which
  Iqleb starts the add-on. Write the result there.
- A cancel, or a line that cannot be read, ends the process at once.
- `talk.progress` may be called often. It sends a message only after a step of at
  least a thousandth, because a job may send 10,000 messages at most.
- `talk.run` asks Iqleb to run a program that the user installed. The add-on's
  [manifest](https://github.com/Iqleb/Iqleb/blob/main/docs/reference/add-ons/manifest.md),
  the file `addon.json` that describes it to Iqleb, must name that program.
- Write nothing to standard output yourself.

Then test it with `iqleb addons check`; see the
[author guide](https://github.com/Iqleb/Iqleb/blob/main/docs/reference/add-ons/author-guide.md).
