---
name: checkpoint
description: Use when asked for a checkpoint or before interruption or a risky multi-step operation.
disable-model-invocation: true
allowed-tools:
  - Bash
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Checkpoint resumable progress

Sessions on this repo have been killed mid-task before — checkpoint
now so a fresh session, possibly not you, can resume without archaeology.

1. Inspect status and the diff to identify genuinely complete work.
2. Finish or revert any deliberate mutation, temporary sabotage, half-refactor,
   or other known broken intermediate. Never checkpoint through it — a broken
   state committed mid-flight reads as finished work to the next session.
3. Use `$commit` to stage only task-owned files and run the repository gate.
4. Write a commit message that states what is complete. Put the concrete next
   step and remaining risks in the handoff report, not vague history or AI
   attribution in the commit.
5. Skip the full merged-tree preflight unless completion or the user requires
   it; checkpointing should remain timely.

If exploration produced no meaningful file change, do not create an empty or
trivial commit.
