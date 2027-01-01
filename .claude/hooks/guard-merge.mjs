#!/usr/bin/env node
import { runMergeGuard } from "../../scripts/agent-hooks/guard-merge.mjs";

await runMergeGuard((reason) => {
  console.error(reason);
  process.exitCode = 2;
});
