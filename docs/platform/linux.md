# Linux packaging and file-manager integration

This page covers the Linux packages of Iqleb and the "Convert with Iqleb" right-click action, and how the desktop app behaves with WebKitGTK and the screen reader Orca.

Each release has a `.deb` and a command-line tarball on the [releases page](https://github.com/Iqleb/Iqleb/releases).

The right-click action is made for Nautilus, Nemo, Caja, Dolphin and Thunar; it has not been tried in a real file manager ([known limitations](linux/07-known-limitations-v1.md)). It is the Linux counterpart to the [Explorer menu](windows-context-menu.md), but neither the packages nor the action need a code-signing certificate: Authenticode, winget and the Microsoft Store are Windows-specific gates.

```
Right-click data.csv
│
├─ Open With...
├─ Convert with Iqleb          ▶
│    ├─ to Parquet
│    ├─ to JSON
│    ├─ to JSONL
│    └─ to Excel
├─ Cut / Copy
└─ ...
```

The exact submenu depends on the file manager, and Dolphin's is narrower than those of Nautilus and Thunar. See [Registered extensions and their targets](linux/04-registered-extensions-and-their-targets.md#registered-extensions-and-their-targets).

## The web view

The desktop app draws its window with WebKitGTK (`libwebkit2gtk-4.1-0`). In version 2.52.6 on Ubuntu 24.04 every newer CSS feature of the design works:

- `:has()`
- `mask-image` without a prefix
- `100dvh` and the `lh` unit
- `text-align: match-parent`
- `linear()` easing
- `rotate` and `scale`
- container units and `clamp()`

It sizes three rules differently from Chromium; [Real-app tests](../engineering/real-app-tests.md#how-a-linux-launch-works) names them. These results were measured in the packaged app on 2026-12-26. The [acceptance record](desktop-v8-acceptance.md) has the hand checks of the desktop.

## With the screen reader Orca

These observations are from Orca 46.1 and ATK 2.52 on Ubuntu 24.04. Orca speaks the title of the window, the names of the controls, the menus and the tables.

The web view tells Orca nothing when a line of the app changes, so Iqleb [announces these lines itself](../design/motion-and-accessibility/semantics-and-keyboard.md#speech-that-webkitgtk-leaves-out):

- that a file was opened;
- that a conversion started and how it ended;
- errors;
- what a button did;
- the current row of the list of formats and of the search.

The announcements need ATK 2.46 and an Orca that listens to them. The Orca 43 of Debian 12 does not, and is silent there.

Orca differs from Narrator on Windows in three ways:

- It does not say the name of a panel when the focus goes to one of its tabs, as after a press on Inspect. Orca itself leaves out what lies around a tab.
- While a file is read, "As written" in Inspect is unavailable, and Orca says "grayed" there. That lasts less than a second.
- Orca keeps many single letters as shortcuts of its own, also in a text field: "json" arrives as "jn" in the search. The arrow keys work. Orca+Z turns those shortcuts off, and then every letter arrives.

## Sections

- [Getting the binaries](linux/01-getting-the-binaries.md)
- [How the file-manager integration works](linux/02-how-the-file-manager-integration-works.md)
- [Installing](linux/03-installing.md)
- [Registered extensions and their targets](linux/04-registered-extensions-and-their-targets.md)
- [Show in folder](linux/05-show-in-folder.md)
- [Open](linux/06-open.md)
- [Known limitations (v1)](linux/07-known-limitations-v1.md)
- [Validation matrix](linux/08-validation-matrix.md)
- [Validation checklist](linux/09-validation-checklist.md)
- [Results template](linux/10-results-template.md)
