#!/usr/bin/env node
import { runGateChangedHook } from "../../scripts/agent-hooks/gate-changed.mjs";

await runGateChangedHook({
  vendorPrefix: "codex",
  defaultBaseMarker: "codex-session-base-current",
  signatureVersion: "codex-gate-v1",
  skipWhenStopHookActive: false,
  failureHeader: "Stop gate: fast checks failed. Fix these before ending the turn:\n\n",
  onFailure: ({ payload, message }) => {
    if (payload.stop_hook_active) {
      process.stdout.write(
        JSON.stringify({
          continue: false,
          stopReason: "Fast checks still fail after one continuation.",
          systemMessage: message.slice(-4000),
        })
      );
      process.exit(0);
    }
    console.error(message);
    process.exit(2);
  },
});
