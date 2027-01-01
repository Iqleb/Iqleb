#!/usr/bin/env node
import { runMergeGuard } from "../../scripts/agent-hooks/guard-merge.mjs";

await runMergeGuard((reason) => {
  process.stdout.write(
    JSON.stringify({
      hookSpecificOutput: {
        hookEventName: "PreToolUse",
        permissionDecision: "deny",
        permissionDecisionReason: reason,
      },
    })
  );
});
