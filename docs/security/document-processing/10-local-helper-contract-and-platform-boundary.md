# Local-helper contract and platform boundary

This page lists the requirements for a local helper, a separate program that Iqleb
starts for a conversion. A helper that misses one of them is not allowed. Iqleb talks
to it through a protocol that does not depend on one specific program, and it needs:

- an explicit version and hash identity;
- literal typed arguments;
- a private profile and staging;
- the [helper limits](02-pinned-limits.md#helper-processes), or for an add-on its own
  limits;
- whole-process-tree termination;
- network denial enforced by the operating system.

Environment scrubbing, a timeout thread or a Windows Job Object alone is not proof
of network denial.

[Add-on processes](../security.md#add-on-processes) are the only helpers Iqleb
starts. They run on Linux x86-64 with kernel 6.2 or later and are refused with
`sandbox-unavailable` elsewhere. The
[add-on system decision](../../architecture/decisions/add-on-system.md) applies these
rules to add-ons, which are never packaged with Iqleb.
