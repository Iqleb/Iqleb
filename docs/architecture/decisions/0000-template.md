# Short decision title

One or two sentences that say what this record decides and for which formats, routes or parts of Iqleb.

- Status: Proposed, Accepted, Deferred, or Superseded by the replacing record (name its file)
- Date: YYYY-MM-DD, and the date of the evidence when it differs

## Context

The question, the evidence and its sources, with the date on which each source was read.

Mark every statement that was not read from a primary source as unverified. A patent or license statement that cannot be verified counts as not free ([dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency)).

## Product boundary check

State which part of [`product-boundaries.md`](../product-boundaries.md) the decision touches and why it stays inside it. Check each of these points:

- It works offline and on local files only, and makes no network call at runtime.
- It converts only: it does not edit data or run transformations.
- It needs no helper that uses the network.
- Its formats come from the shared registry, and each family is offline and deterministic and never edits content.
- Every loss is reported as fidelity loss.

A decision that needs an amendment of the product boundaries says so and names the amendment.

## Decision

What applies, and why. Name the tier of each route (stable, beta or unsupported) and the dependency that the decision adds, or state that it adds none. Say what is not built.

An accepted patent or license risk is stated as an accepted risk, not as a legal clearance.

## Alternatives considered

Each alternative, and why it was not chosen.

## Consequences

What changes in the code and the documentation, what follows for later work, and what stays unsupported.

## Recheck trigger

A date, an event, or both: what is read again, from which primary source, and which outcome changes the decision. Record the date and result of each recheck here. Write "None" only for a decision with no external dependency.
