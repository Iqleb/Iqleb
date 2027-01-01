#!/usr/bin/env node
import { runGuardHook } from "../../scripts/agent-hooks/guard-files.mjs";
import { patchPaths } from "./lib.mjs";

await runGuardHook({
  extractPaths: (payload) => patchPaths(payload.tool_input?.command),
  onDeny: (reason) => {
    process.stdout.write(
      JSON.stringify({
        hookSpecificOutput: {
          hookEventName: "PreToolUse",
          permissionDecision: "deny",
          permissionDecisionReason: reason,
        },
      })
    );
    process.exit(0);
  },
});
