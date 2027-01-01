# Security

Iqleb is a local, offline file converter: it reads the files you give it and
writes converted files next to them, and by construction makes no network
requests. What that means for attackers is described in
[docs/security/security.md](docs/security/security.md) — the trust model, the guard layers
between a hostile file and your machine, and the known-limitations register.
The attack-surface review those come from is
[docs/security/sec-4-audit.md](docs/security/sec-4-audit.md).

## Supported versions

Iqleb is a desktop application, so security fixes ship in new releases rather
than as backports. **Only the latest release on the release channel is
supported**: the tagged `v*` releases published on GitHub, which ship with a
`SHA256SUMS` manifest (see
[docs/engineering/releases.md](docs/engineering/releases.md)). No release has been published yet — Windows
Authenticode signing is blocked on the Azure Trusted Signing setup, and until
that is finished a release can publish unsigned Windows binaries, with release
notes that say so. Automated release availability follows the canonical
[current Actions status](docs/ci.md#current-actions-status). See
[docs/engineering/releases.md](docs/engineering/releases.md) for what signing blocks —
briefly, not Linux packaging.

## Reporting a vulnerability

**Do not open a public issue for a vulnerability.** Report it privately:

- **Preferred:** GitHub **private vulnerability reporting** — the repository's
  **Security** tab → **Report a vulnerability**.
- **Fallback:** if private vulnerability reporting is unavailable, open a
  GitHub issue titled `[security] …` with the details below; the maintainers
  will move the discussion out of public view.

Include:

- The Iqleb version or commit, and your OS/architecture.
- The input file and target format involved, and the steps to reproduce.
- What you expected to happen versus what actually happened.
- A sample or crafted input, attached rather than pasted inline.

Reports get an acknowledgement and are tracked privately until a fix ships.
