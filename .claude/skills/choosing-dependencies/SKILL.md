---
name: choosing-dependencies
description: Use before adding, upgrading or enabling a feature of a crate, package or tool, or on a Cargo.toml or Cargo.lock diff.
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Choosing a dependency

The owner's rule is
[`Choosing a dependency`](../../../docs/engineering/dependency-policy.md#choosing-a-dependency),
all its rules. It is the single source of truth: read it in full before you
decide, and quote it, not this skill. This skill is the order of work and the
repository tooling around it.

It applies to a new crate, package or tool, a new version of one, and a newly
enabled feature flag, whether you add it, Dependabot proposes it, or a PR you
review changes `Cargo.toml` or `Cargo.lock`.

## 1. Look for an earlier decision

Read the package's row in `docs/dependencies/ledger.md`, search issues for
`deps:` titles and `DECISION:` comments, and check the bans in `deny.toml`.
A recorded verdict stands until its major version or its use changes. A
banned crate stays out, directly or transitively; lifting a ban is its own
PR that explains why the replacement no longer holds.

## 2. In-house first (rules 1 and 9)

Estimate the in-house size in lines from the specification. Simple, or
unclear whether simple: build it, in the crate that needs it, with no
speculative abstraction. Stop here.

## 3. Qualify the library (rules 2 to 6 and 10)

Only hard or security-critical work goes on. Every item needs evidence:

- licence, patent and usage-restriction status from a primary source (the
  crate's licence files, the upstream project, the format's patent grant);
  unverifiable is a no;
- no copyleft linked, no operating-system codec or framework;
- popularity and maintenance: from `https://crates.io/api/v1/crates/<name>`,
  its `/reverse_dependencies` and `/owners`, and the upstream repository;
- graph size: the packages it adds to `Cargo.lock` and
  `cargo tree -i <name> -e features` for what each member enables;
- `cargo xtask deny` and, for the MSRV, `cargo xtask preflight --msrv`.

## 4. Record the DECISION before any code depends on it (rule 7)

Post on the issue, before writing code that uses the package:

```text
DECISION: adopt | reject | in-house | unsupported — <package> <version> [features]
Need: <what Iqleb needs it for>
In-house alternative: <approach>, about <N> lines
Licence: <SPDX> (<primary source>)
Patents: <finding> (<primary source>)
Restrictions: none | <clause>
Popularity: <downloads total / 90 days>, <reverse dependencies>
Maintenance: <maintainers>, <releases in 12 months>, latest <version> <date>,
  advisories <fixed within N days | open>, issues and PRs <responsiveness>
Age and API: first release <date>, <1.x | pre-1.0>
Graph: +<N> packages in Cargo.lock; features <list>
Platforms and MSRV: <result>
cargo xtask deny: <result line>
```

Work already started without one stops until it exists.

## 5. Adopt (rule 8)

A package that meets every rule is approved in advance: do not stop to ask.

- Declare a shared crate once in the root `[workspace.dependencies]`; members
  use `{ workspace = true }` and enable only the features they need.
- Change `Cargo.lock` only with the dependency change; the pre-commit gate
  refuses a lockfile change on its own. Refresh `core/fuzz/Cargo.lock` as
  `core/fuzz/README.md` describes when they share the crate.
- `arrow`, `parquet`, `prost` and `zstd` move only with the `orc-rust` fork
  pin and each other; keep the Dependabot `ignore` entries in
  `.github/dependabot.yml` until the policy's Recheck says otherwise. A fork
  pin move follows "ORC fixes may move the fork pin", including
  `scripts/fork-merge-check.mjs`.
- An advisory you cannot fix goes in `deny.toml` `ignore` only with a reason
  read against Iqleb's use.
- Put the `DECISION:` evidence in the PR and run
  `cargo xtask preflight --merged`; a dependency change runs the whole test
  workspace and makes a missing other-platform target a failure.

## Outcomes

- **Adopt** when every rule holds.
- **In-house** when rule 1 or 9 says so, or no library qualifies but the work
  is buildable.
- **Unsupported** when the only options fail: refuse the feature by name.
- **Recorded analysis** when the rule cannot decide (an orchestrated run does
  this through its master); ask the owner only when no option qualifies.
