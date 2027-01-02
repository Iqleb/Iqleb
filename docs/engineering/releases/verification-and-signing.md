# Release verification, signing, SBOM, and provenance

This page describes how to verify the files of a release: checksums, bills of materials, build provenance and Windows signatures. It also describes how the release workflow produces them, including the setup of Azure Trusted Signing. It is part of [Releases: signing, checksums, SBOM, and provenance](../releases.md).

To verify the macOS signature and notarization, see [macOS: verifying a download](macos-signing.md#verifying-a-download).

## Verifying the checksums

`SHA256SUMS` is in the plain text-mode format of `sha256sum`, `<hash>␠␠<filename>`, so every platform can verify it. Download the assets you want and `SHA256SUMS` into one directory, then follow the steps for your system. A mismatch means that the file is corrupted or tampered with. Do not run it.

### Linux, macOS, Git Bash and WSL

```sh
sha256sum -c SHA256SUMS
# iqleb-windows-x64.zip: OK
# iqleb-cli-x64.exe: OK
# Iqleb_0.1.0_amd64.deb: OK
```

`sha256sum -c` reports `FAILED open or read` for each listed file that you did not download. Add `--ignore-missing` to check only the files that are present.

On macOS without coreutils, use `shasum -a 256 -c SHA256SUMS`.

### Windows PowerShell

Compare the hash of a file with its line in `SHA256SUMS`. Hashes are case-insensitive.

```powershell
(Get-FileHash iqleb-cli-x64.exe -Algorithm SHA256).Hash
Get-Content SHA256SUMS
```

### Windows cmd

```bat
CertUtil -hashfile iqleb-cli-x64.exe SHA256
```

Compare the printed hash with the line of the file in `SHA256SUMS`.

## Verifying the SBOMs

Each `*.cdx.json` asset is a [CycloneDX](https://cyclonedx.org/) 1.3 document (JSON). It lists the resolved dependencies of one component for one target, with the locked versions. Read it with any CycloneDX-aware tool, for example:

```sh
cyclonedx-cli validate --input-file iqleb-cli-linux-x64.cdx.json --input-version v1_3 --fail-on-errors
jq '.components[] | "\(.name) \(.version)"' iqleb-cli-linux-x64.cdx.json | sort
```

Which file covers which shipped artifact, and what the files leave out, is in [Artifact-to-component map and SBOM file set](packaging-and-publishing.md#artifact-to-component-map-and-sbom-file-set).

## Verifying build provenance

Every asset, on every platform, carries a signed [build provenance attestation](https://github.com/actions/attest-build-provenance). It is generated on the GitHub-hosted runner that built the asset, and recorded through Sigstore and GitHub's attestations API.

The attestation proves which workflow run, which source commit and which repository produced the exact bytes you downloaded. This is a stronger claim than `SHA256SUMS`, which only proves that the bytes are unmodified since upload.

Verify an asset with the GitHub CLI:

```sh
gh attestation verify iqleb-cli-x64.exe --repo Iqleb/Iqleb
```

A successful verification names the workflow (`release.yml`), the commit SHA and the repository. A tampered or re-signed file fails it.

## Verifying the Authenticode signature (Windows)

Signed binaries carry an embedded signature with an RFC 3161 timestamp. The timestamp means that the signature stays valid after the signing certificate expires. The Windows files of v0.1.0 are not signed. The release check allows that for v0.1.0 and its prereleases only, and the release text says so.

Check the signature with `signtool` from the Windows SDK:

```powershell
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
  Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
& $signtool verify /pa /v iqleb-cli-x64.exe
```

Or use PowerShell alone:

```powershell
Get-AuthenticodeSignature iqleb-cli-x64.exe | Format-List Status, SignerCertificate
```

A correctly signed file shows `Status : Valid` and the expected signer. The Windows files of v0.1.0 show `NotSigned`. Run the check on `.exe` and `.dll` files: unpack `iqleb-windows-x64.zip` first and check the files in it.

[While signing is off](#while-signing-is-off), no signer is fixed, and a signature on a download does not show that the file comes from Iqleb. Check the [checksum](#verifying-the-checksums) and the [build provenance](#verifying-build-provenance) instead. Once the Azure steps are on, the signer is the certificate subject that the project owner stores as [`TRUSTED_SIGNING_CERT_SUBJECT`](#github-setup).

## How signing is wired

This section describes the signing steps that `release.yml` contains. They are not set up, and signing is planned with a Certum certificate instead, which is not issued yet.

The release workflow signs the Windows files through [Azure Trusted Signing](https://azure.microsoft.com/en-us/products/artifact-signing), which Microsoft has renamed Azure Artifact Signing, and not with a purchased certificate. It logs in through OIDC (`azure/login`, no stored credential) and then runs `azure/artifact-signing-action` three times:

| Call | Folder | Files |
|---|---|---|
| 1 | `target/release` | the app exe, the CLI exe and the shell-extension DLL |
| 2 | `target` | the sparse `.msix` |
| 3 | `target/release/bundle/nsis` | the installer |

The first two calls are separate because the exe and DLL build outputs and the msix are in different directories. The installer is built after those two calls, so it carries the signed files.

### While signing is off

Signing stays off until every step of the [Azure setup](#azure-setup) and the [GitHub setup](#github-setup) is done, including the edit to `release.yml` at the end. Until then:

- A `workflow_dispatch` dry run still builds, packages and checksums unsigned binaries, and says so.
- A `v*` tag push, other than v0.1.0 and its prereleases, fails at [the signature gate](#the-signature-gate), before the `windows` job attests anything and before anything is published.

### Azure setup

The project owner does these steps by hand, roughly in this order. Nothing in this repository can do them. [Microsoft's quickstart](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) has the exact portal steps.

1. Create an Azure subscription, with the `Microsoft.CodeSigning` resource provider registered.
2. Complete the identity validation in the Azure portal, as an Organization or as an Individual in an eligible country. This is the slow, manual step (1-20 business days according to Microsoft) and the one most likely to need a retry. Eligibility depends on geography and has changed more than once since Public Preview, so check the current eligibility in the portal rather than in any document, this one included.
3. Create a Trusted Signing account, and a Public Trust certificate profile on it. A Private Trust profile has no geographic restriction, but it does not clear SmartScreen for the general public, so it does not fit a project that ships installers to the public.
4. Create an Entra app registration with a federated credential that trusts `repo:Iqleb/Iqleb:environment:release`. Grant it the Artifact Signing Certificate Profile Signer role (formerly Trusted Signing Certificate Profile Signer), scoped to the certificate profile.

### GitHub setup

After the Azure setup, the project owner finishes on the GitHub side:

1. Under **Settings → Environments**, add the seven values below as secrets of the `release` environment, which exists for the [macOS secrets](macos-signing.md#the-secrets).
2. Uncomment `environment: release` on the `windows` job in `release.yml`. Until that line is active, the job gets none of the environment's secrets, and its OIDC token does not carry the subject that the federated credential trusts, so it cannot sign.

| Secret | Value |
|---|---|
| `AZURE_TENANT_ID` | the Entra tenant the app registration lives in |
| `AZURE_CLIENT_ID` | the app registration's client ID |
| `AZURE_SUBSCRIPTION_ID` | the subscription holding the Trusted Signing account |
| `TRUSTED_SIGNING_ACCOUNT_NAME` | the Trusted Signing account name |
| `TRUSTED_SIGNING_ENDPOINT` | its regional endpoint, for example `https://eus.codesigning.azure.net/` |
| `TRUSTED_SIGNING_CERT_PROFILE_NAME` | the Public Trust certificate profile name |
| `TRUSTED_SIGNING_CERT_SUBJECT` | the subject of the resulting certificate, byte for byte, for example `CN=Example Publisher` |

`TRUSTED_SIGNING_CERT_SUBJECT` becomes the sparse package's `Publisher`, which must match the signature, or registration fails on end machines.

None of the seven values is secret in the way a PFX password is. The signing key never leaves Azure's HSM, and the IDs alone do not let anyone sign, because the trust policy of the federated credential is scoped to this exact repository and environment. They still belong to the `release` environment rather than to the repository, for the access-control reasons in [docs/ci/README.md](../../ci/README.md#windows-authenticode-via-azure-trusted-signing).

### The signature gate

The `windows` job runs `scripts/windows/verify-signatures.ps1` after the deliverables are assembled and before `SHA256SUMS`, provenance and publication. It checks the files that users receive:

| Source | Files |
|---|---|
| `iqleb-windows-x64.zip`, extracted | `iqleb-app.exe`, `iqleb_shell_ext.dll`, `iqleb-sparse.msix` |
| The release folder | `iqleb-cli-x64.exe`, the installer |
| `target/installer-files`, which the installer carries | `iqleb.exe`, `iqleb_shell_ext.dll`, `iqleb-sparse.msix` |

Each file must meet all of these conditions:

- `Get-AuthenticodeSignature` reports `Valid`.
- The signature carries an RFC 3161 timestamp.
- The signer subject equals `SPARSE_PUBLISHER`, the sparse package's `Publisher`. The comparison is case-sensitive and ignores whitespace after commas.

#### When the gate runs

The step runs on any build that has signing configured, and on every `v*` tag except `v0.1.0` and `v0.1.0-*`.

- An unsigned build of a later version fails before a GitHub Release exists.
- An unsigned `workflow_dispatch` dry run still completes.
- v0.1.0 and its prereleases can be published unsigned. The release text of such a build says that the Windows files are not signed.

Run a signed `workflow_dispatch` before the first signed tag. The gate has not yet checked an `.msix` that Trusted Signing signed, and its status and timestamp checks assume that `Get-AuthenticodeSignature` reports both for a signed package.

#### Checking a file by hand

The same script verifies a downloaded file:

```powershell
./scripts/windows/verify-signatures.ps1 -Path <file> [-Publisher "<subject>"]
```

It exits 1 and prints one `FAIL` line for each file that does not pass. Without `-Publisher`, it accepts any signer and prints the subject.

#### What the gate does not cover

The gate is a static check of the signature, not a test on a clean machine. It does not replace these manual checks:

- `signtool verify /pa /v`
- the download run as a standard user
- the context-menu lifecycle in [win11-lifecycle-testing.md](../../platform/win11-lifecycle-testing.md)

## How the SBOMs and provenance are wired

| Tool | Role |
|---|---|
| `cargo auditable build` | Embeds the dependency list in every shipped binary except `iqleb-app` in the `.deb`. |
| `cargo cyclonedx` 0.5.10 | Generates the Rust SBOMs. |
| `cyclonedx-cli` 0.33.1 | Validates every SBOM. |
| `actions/attest-build-provenance` | Attests the files of a tagged release. |

### Embedded dependency lists

`cargo auditable build` replaces plain `cargo build` for these binaries:

- every binary of the `windows` job: `iqleb-app.exe`, `iqleb.exe` and `iqleb_shell_ext.dll`
- `iqleb-cli` in the `linux` job
- both macOS binaries

It does not reach the Linux desktop app. `pnpm tauri build --bundles deb` invokes cargo internally rather than through a command this workflow controls, so `iqleb-app` in the `.deb` carries no embedded dependency list. The `iqleb` beside it does, and it is the same file as in `iqleb-cli-x64.tar.gz`.

On Windows the build step sets `CARGO_BUILD_BUILD_DIR: C:\b`, because the command line would otherwise be too long. Rust 1.100 gives every dependency its own folder, and `cargo-auditable` 0.7.8 passes rustc all of those paths, about 340, on the command line. Under `D:\a\Iqleb\Iqleb\target` the command for `iqleb-app` exceeds the 32,767-character limit (`os error 206`). The short folder leaves about 6,800 characters free. It holds only intermediate files; the shipped ones stay in `target\release`.

Do not use `cargo-auditable` 0.7.7 instead: it builds, but leaves the dependency list out without a message.

### SBOM generation and validation

`cargo cyclonedx`, installed through `taiki-e/install-action`, generates the Rust SBOMs from `Cargo.lock`, not from compiled output. Each job runs it once for each target it builds: once on Windows and Linux, and once per architecture on macOS. It writes one BOM per workspace member, next to that member's own `Cargo.toml`, so each job copies the files of its shipped members to the names `cargo xtask sbom-files` prints.

The `windows` job also writes `iqleb-frontend.cdx.json` with `cargo xtask frontend-sbom`.

`cyclonedx-cli` is downloaded from its GitHub release and checked against a SHA-256 written in the workflow. It validates every file in the job that made it. An invalid or missing file fails the job.

### Provenance attestation

`actions/attest-build-provenance` runs once per job, after that job's own files are final, and on a tag push only. The files of a `workflow_dispatch` dry run are not for download and get no provenance. Each job attests only what it made:

| Job | Attested files |
|---|---|
| `windows`, `linux`, `macos` | Their deliverables |
| `publish` | The change list, the release manifest and the `SHA256SUMS` that covers every platform |

The manifest that each build uploads for `publish` to check is never attested.
