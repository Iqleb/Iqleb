# EOT and MicroType Express: the Monotype patent grant (unverified)

This record states why Iqleb refuses Embedded OpenType (EOT) files compressed with MicroType Express (MTX), and what must happen before that can change. It is accepted and follows a patent audit of 2026-11-01. It is not legal advice, and it adds no dependency and no decoder.

## Decision

The patent obstacle is not treated as cleared, and the compressed-EOT refusal (`font-eot-compressed`) stands. It has two reasons:

- The grant is unverified from a primary source. Rule 4 of the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency) ("Unverifiable means no") and [`unsupported-and-beta.md`](../../reference/formats/unsupported-and-beta.md) count a statement not confirmed from a primary source as not free. The audit's verdict (free, medium confidence) does not change that.
- No decoder exists. Work on one has not started, because it needs the MTX specification text (not available offline) and a check of the monotype.com grant and the W3C submission over the network. A decoder written from memory would not be verifiable.

The refusal is described in [`fonts.md`](../../reference/formats/fonts.md) and in the `eot-to-*` entries of [`beta-routes.md`](../../reference/beta-routes.md). The refusal message names both reasons.

## Evidence

| Item | What it says | Source |
|---|---|---|
| Monotype licensing statement, dated 2011-12-28 | Grants "to All a worldwide, non-exclusive, no-charge, royalty-free, irrevocable license under the Licensed Patents to make, use for any purpose..." the MicroType Express technology | Secondary: the scancode-toolkit copy `mtx-licensing-statement.LICENSE`, read in the audit because monotype.com was unreachable. |
| 2008 Microsoft and Monotype W3C submission of EOT | Names MTX as the only required proprietary technology of EOT | Secondary: quoted in the audit. |
| W3C MTX submission, `https://www.w3.org/submissions/MTX/` | Specifies the format (LZCOMP and CTF) | Unread. |

The grant and the 2008 submission are recorded from a secondary source. monotype.com and `https://www.w3.org/submissions/MTX/` are unread.

## Before the refusal can change

1. Someone with network access reads the monotype.com grant and the W3C submission, and records the URLs and text here; or the maintainers record an explicit exception to rule 4.
2. An in-house decoder is built, with no new dependency. It needs bounded output (the font limits already used for EOT), [tests that count the work at N and at 8N items](../../ci.md#elapsed-time-bounds-in-tests) to show that it grows no faster than the input, a fuzz target and a hostile-input test file. Its output is TTF or WOFF2, as today.
3. The refusal, `fonts.md` and `beta-routes.md` change together in the pull request that builds the decoder.
