#!/usr/bin/env node
import { formatRustPackages, runFmtRustHook } from "../../scripts/agent-hooks/fmt-rust.mjs";

await runFmtRustHook({
  extractPaths: (payload) => {
    const calls = Array.isArray(payload.tool_calls) ? payload.tool_calls : [payload];
    return [
      ...new Set(
        calls
          .filter((call) => call.tool_name === "Edit" || call.tool_name === "Write")
          .map((call) => call.tool_input?.file_path)
          .filter((filePath) => filePath?.endsWith(".rs"))
      ),
    ];
  },
  format: ({ cwd, filePaths }) => formatRustPackages(cwd, filePaths),
});
