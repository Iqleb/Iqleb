# Website

This page covers the update page of Iqleb: how to build it, what data it uses
and how it is published. It lives in `website/` and is published to
`https://iqleb.github.io/Iqleb/`. The front page there only sends visitors on to
<https://iqleb.com/>, the main website, which has its own repository.

Released versions of the app open the update page at this address, so it has to
stay there.

The site is no part of any shipped program. Nothing in the app or the command
line builds, bundles or contacts it. The desktop app can ask the system to open
the update page in the browser
([the update page in the security policy](../../SECURITY.md#the-update-page)).

## Search engines

`iqleb.com` is the one website that search results should show.

- The front page redirects at once with `<meta http-equiv="refresh">`, which
  Google treats as a permanent redirect. Google has to read the page to see it,
  so the page has no `noindex`, and no `robots.txt` blocks it.
- It names no canonical address, because a page here has no external address in
  a `<link>` tag; a test checks this.
- The update page has `noindex`.

## Files

| Path | Contents |
|---|---|
| `website/src/` | The update page and the front page that redirects, plain HTML, CSS and ES modules with no package |
| `website/build.mjs` | Builds `website/dist` |
| `website/data/formats.json` | Generated format data; edit `core-formats/src/` and run `cargo xtask gen-site-data` |
| `website/test/` | `node:test` suites |

```sh
node website/build.mjs --out website/dist
node --test website/test/*.test.mjs
cargo xtask gen-site-data --check
```

The build writes relative links only, because the site is served below
`/Iqleb/`. To look at it, serve `website/dist` with any static file server;
ES modules do not load from a `file:` address.

## Privacy

The site uses no cookie, storage, analytics, external font or third-party
request. Each page carries a content security policy that allows its own origin
only. The front page sends the browser to `iqleb.com`; the update page only links
to it.

## The update page

```text
https://iqleb.github.io/Iqleb/update#v=<semver>&os=<windows|linux|macos>-<x64|arm64>[&ext=<ext>]
```

The values are in the fragment, which a browser does not send to the server.
The page reads no query parameter, and never receives a file name or a file's
contents. A link without a fragment shows the latest release. Its header links go
to the format list, the download checks and the downloads on `iqleb.com`.

`ext` is looked up as an exact extension, then as a compression wrapper, then
as an add-on format, then as a format that is not supported.

## Data

Readers ignore fields they do not know. A change that breaks a reader raises
`schema`; a page that meets a schema it does not know shows only a link to the
releases.

### `formats.json`

```json
{"schema":1,
 "formats":{"csv":{"label":"CSV","family":"tabular","routes":[{"to":"parquet","maturity":"stable"}]}},
 "outputs":{"parquet":"Parquet"},
 "extensions":{"dat":{"format":"fwf","option":"--fixed-widths <LAYOUT>","since":null}},
 "optionInputs":{"html-tables":{"format":"htmltables","appliesTo":["html","htm"],"option":"--from html-tables","since":null}},
 "wrappers":{"reads":["csv"],"extensions":{"gz":{"standalone":true,"since":null}}},
 "addons":{"heic":{"name":"HEIC","to":["png"],"platforms":["linux-x64"],"since":null}},
 "unsupported":{"avif":{"name":"AVIF","reason":"patent"}}}
```

`since` is the first release that had the entry, and `null` means that no
release has it yet. The generator keeps the values that are there and gives a
new entry `null`. `cargo xtask gen-site-data --release <x.y.z>` stamps them
when a release is cut, and the tag build runs `--check-released`. `--check`
cannot tell a hand-edited `since` from a stamped one, so never edit the file.

### `latest.json`

The build writes this file from the release data that `--release <release.json>`
names, and its `releases` list from `--changelog <CHANGELOG.md>`. The
[publishing workflow](#publishing) passes both for the latest release. The build
itself makes no network request. The file is not committed.

```json
{"schema":1,"status":"released","version":"0.2.0","tag":"v0.2.0","publishedAt":"2027-01-02T00:00:00Z",
 "releaseUrl":"https://github.com/Iqleb/Iqleb/releases/tag/v0.2.0",
 "checksumsUrl":"https://github.com/Iqleb/Iqleb/releases/download/v0.2.0/SHA256SUMS",
 "downloads":{"windows-x64":{"name":"Iqleb_0.2.0_x64-setup.exe","url":"https://github.com/Iqleb/Iqleb/releases/download/v0.2.0/Iqleb_0.2.0_x64-setup.exe","size":1},
   "windows-arm64":null,"linux-x64":null,"linux-arm64":null,"macos-x64":null,"macos-arm64":null},
 "releases":[{"version":"0.2.0","date":"2027-01-02","url":"https://github.com/Iqleb/Iqleb/releases/tag/v0.2.0","changes":{"Added":3}}]}
```

Before the first release, and in a build without `--release`, it is
`{"schema":1,"status":"none","releases":[]}`, and the update page offers no download. `downloads` comes from the asset list of the
release, never from a guessed name. Both macOS keys name the universal disk
image, and are `null` in a release whose macOS job failed.

## Publishing

[`pages.yml`](../../.github/workflows/pages.yml) publishes the site. Its jobs run
only in the public `Iqleb/Iqleb` repository. It starts:

- on a push to `main` that changes `website/` or `pages.yml`
- when `release.yml` starts it after publishing a release
- by hand, which is needed after a release is edited or deleted by hand

Once a release exists, the workflow takes the format data and the change list
from the latest release tag, so the site never offers a format that no release
has. The one-time setup is in the
[launch steps](../ci/public-repository.md#launch).
