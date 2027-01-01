#!/usr/bin/env node
import { runGuardHook } from "../../scripts/agent-hooks/guard-files.mjs";

await runGuardHook({
  extractPaths: (payload) =>
    payload.tool_input?.file_path ? [payload.tool_input.file_path] : [],
  onDeny: (reason) => {
    console.error(reason);
    process.exit(2);
  },
});
