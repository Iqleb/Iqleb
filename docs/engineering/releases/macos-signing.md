# macOS: deliverables, signing and notarization

This page describes what the `macos` job of `release.yml` ships, why, and how it signs and notarizes the files. It is part of [Releases: signing, checksums, SBOM, and provenance](../releases.md).

## What ships, and why

| Choice | Reason |
|---|---|
| Both `aarch64-apple-darwin` and `x86_64-apple-darwin` | Iqleb supports Macs with Apple silicon and with Intel processors, and the notices and `deny.toml` cover both targets. |
| One universal build | One download works on either chip, and each deliverable is signed and notarized once. The cost is a larger file. |
| The CLI and the Finder Quick Action inside the app | The app installs the [Finder menu](../../platform/macos.md#installed-by-the-app), which needs both. |
| A `.dmg` and a standalone CLI tarball | The same split as on Windows and Linux. A Homebrew cask and a Homebrew formula, which are planned, need one each. |
| macOS 13 or later | The interface uses CSS container queries and `color-mix()`, which the web view of Tauri's default minimum (10.13) lacks. |

`minimumSystemVersion` in `src-tauri/tauri.macos.conf.json` and `MACOSX_DEPLOYMENT_TARGET` in the job hold the same minimum version. An xtask test compares them.

### How the files are built

The job calls `cargo auditable build` once per architecture, joins the results with `lipo`, and lets `pnpm tauri bundle` pack them without compiling again. The dependency list sits in each architecture's part of a binary.

Both bundle commands, signed and unsigned, add `--config src-tauri/macos/bundle.conf.json`. This overlay copies the CLI to `Contents/MacOS/iqleb` and the output of `cargo xtask gen-macos-actions` to `Contents/Resources`.

- The overlay is not part of `tauri.macos.conf.json`, because a missing source fails the bundle, which would break a local `tauri build`.
- Tauri does not sign files added this way, so the job signs the CLI before it bundles.

### Linked libraries

The runner has Homebrew, and `liblzma-sys` and `bzip2-sys` link a system library that `pkg-config` finds. A binary linked to a Homebrew library does not start on a Mac without it, so the job sets `LZMA_API_STATIC` and `BZIP2_NO_PKG_CONFIG` to compile the bundled sources. On every run it also fails when `otool -L` lists a library outside `/usr/lib/` and `/System/Library/`.

### Test status

A dry run of the job on 2026-12-25 passed in 23 minutes. It built both architectures, Apple accepted the app, the `.dmg` and the CLI, and Gatekeeper accepted the app and the `.dmg` on the runner. That run was before the app carried the CLI and the Finder Quick Action. On 2027-01-01 the steps of the job ran again with both inside the app: Apple accepted it, and Gatekeeper accepted the result.

## The secrets

The `macos` job names `environment: release`, so it alone reads these environment secrets. The `windows` job does not name the environment until Azure Trusted Signing is set up ([How signing is wired](verification-and-signing.md#how-signing-is-wired)).

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE` | the Developer ID Application certificate and key as a `.p12`, base64 on one line |
| `APPLE_CERTIFICATE_PASSWORD` | the password of that `.p12` |
| `APPLE_SIGNING_IDENTITY` | the certificate's exact common name, `Developer ID Application: <name> (<team id>)` |
| `APPLE_API_ISSUER` | the App Store Connect API issuer ID |
| `APPLE_API_KEY` | the API key ID |
| `APPLE_API_KEY_BASE64` | the `AuthKey_<key id>.p8` file, base64 on one line |
| `KEYCHAIN_PASSWORD` | any random string; it locks the temporary keychain |

Unlike the Azure identifiers, the certificate, the `.p8` key and the passwords are real secrets.

### Protecting the environment

- Give the environment a required reviewer before you add the secrets: a workflow that names an environment without a protection rule can read its secrets. The [release environment](../../ci/public-repository.md#the-release-environment) steps put the reviewer first. Where the secrets are already set, add the rule before anything else.
- A deployment protection rule on refs, when the environment has one, can refuse the branch of a dispatched run. The job then fails before its first step. Keep such a rule, and build a signed candidate from a branch that it admits.
- Do not dispatch a dry run from a tag, because [that run publishes](packaging-and-publishing.md#dry-runs).

## What the job does

1. On a `v*` tag, it stops at once when any of the seven secrets is missing.
2. It builds, generates the Quick Action, and generates and validates the SBOMs, before any credential is on disk. With all seven secrets set, the build gets `IQLEB_SIGNED_PUBLISHER`, the certificate's name without the `Developer ID Application:` prefix and the team ID, so About names the publisher.
3. It [creates a temporary keychain](#the-temporary-keychain) that holds the certificate, and stores the notarization key.
4. It signs the universal CLI with the Hardened Runtime, a timestamp and the identifier `com.iqleb.desktop.cli`.
5. Tauri signs the app around that CLI with the Hardened Runtime, notarizes and staples it, then builds and signs the `.dmg` around the stapled app.
6. The job [notarizes the `.dmg` and the CLI](#notarizing-the-dmg-and-the-cli).
7. A step that also runs after a failure deletes the keychain and the API key, before the files are assembled.
8. [The gate](#the-gate) runs, then the job writes and checks its own `SHA256SUMS`.

### The temporary keychain

The job imports the certificate, deletes the `.p12`, and imports Apple's Developer ID G2 intermediate certificate. The intermediate certificate comes from `https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer`, is checked against a SHA-256 in the workflow, and expires on 2031-09-17. The step fails unless the keychain holds a valid identity with the exact name in `APPLE_SIGNING_IDENTITY`.

### Notarizing the .dmg and the CLI

Tauri 2.12.5 does not notarize the `.dmg`, so the job submits it with `notarytool` and staples it. It also submits the CLI as a zip, and the tarball ships that same signed file. A standalone binary cannot carry a ticket, so macOS looks up the ticket of the CLI online on first use.

`notarytool` can exit 0 for a file that Apple does not accept, so the job reads the status, requires `Accepted`, and prints Apple's log otherwise.

### The gate

On every run, signed or not, the job fails unless all of these hold:

- The CLI inside the app is byte for byte the one in the tarball, holds both architectures and runs.
- The Quick Action is in the app, and its property lists pass `plutil -lint`.

A signed run also fails unless all of these pass on the files it ships:

- `codesign --verify --strict` on the app (with `--deep`), the CLI inside the app and the one unpacked from the tarball, and the `.dmg`
- `codesign -dvv` on the CLI inside the app shows the Hardened Runtime, the identifier `com.iqleb.desktop.cli` and a Developer ID Application authority
- `xcrun stapler validate` on the app and the `.dmg`
- `spctl` on the app and the `.dmg`, with `source=Notarized Developer ID` in its answer. The text is required because `spctl` accepts everything on a machine where Gatekeeper is off.

### Tag and dry run

| Run | All seven secrets | A secret is missing |
|---|---|---|
| `v*` tag | signs, notarizes, verifies | fails before building |
| `workflow_dispatch` from a branch | the same, as the artifact `iqleb-macos-signed` | builds unsigned with a warning, as `iqleb-macos-unsigned` |

A dry run with the secrets set sends the files to Apple's notary service, but publishes nothing.

### When the macOS build fails

`publish` waits for all three builds but needs only `windows` and `linux` to succeed. When `macos` fails:

- The release has no macOS files. Its `SHA256SUMS` and `iqleb-release-manifest.json` do not list them, and its text says so.
- The run shows a warning and still ends red, because the job failed.
- `iqleb-changes.md` is not adjusted, so an entry in it can still name the macOS download.

Do not re-run the failed job after such a release: `publish` would run again and fail, because the release already exists. macOS then ships with the next version.

To keep macOS in this version, the project owner cancels the run while `windows` or `linux` is still running, fixes the cause and re-runs it. This works only then, because `publish` starts as soon as the last build ends.

A re-run builds the same commit, so it picks up only a fix outside the repository, such as a corrected secret. When the fix needs a commit, let the run finish: macOS ships with the next version.

### Leaving macOS out of a release

The project owner decides whether a release includes macOS. A macOS build that succeeds on a tag ships. To release without macOS, the owner deletes the secret `KEYCHAIN_PASSWORD` before tagging, and the `macos` job stops at its first step. Any new random string restores it.

### When notarization is slow

Apple says most submissions finish within minutes, but an account's first ones can take hours. The job stops after 240 minutes. In a dry run, wait for Apple to finish and re-run the failed job. On a tag, this counts as a failed macOS build.

## Verifying a download

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
xcrun stapler validate Iqleb_<version>_universal.dmg
spctl -a -t open --context context:primary-signature -vvv Iqleb_<version>_universal.dmg
codesign --verify --strict --verbose=2 iqleb
```

`spctl` should answer `accepted` and `source=Notarized Developer ID`. `xcrun` needs Apple's command line tools. The other commands come with macOS.
