#!/usr/bin/env node
import {
  formatRustFiles,
  inRepoExistingRustPaths,
  runFmtRustHook,
} from "../../scripts/agent-hooks/fmt-rust.mjs";
import { patchPaths } from "./lib.mjs";

await runFmtRustHook({
  extractPaths: (payload, { cwd, getRoot }) => {
    const rawPaths = patchPaths(payload.tool_input?.command);
    return rawPaths.length === 0 ? [] : inRepoExistingRustPaths(cwd, getRoot(), rawPaths);
  },
  format: ({ root, filePaths }) => formatRustFiles(root, filePaths),
});
