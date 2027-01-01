#!/usr/bin/env node
import { runGateChangedHook } from "../../scripts/agent-hooks/gate-changed.mjs";

await runGateChangedHook({
  vendorPrefix: "claude",
  defaultBaseMarker: "claude-session-base",
  signatureVersion: "gate-v2",
  skipWhenStopHookActive: true,
  failureHeader:
    "Stop gate: this session changed .rs/.ts files and the fast checks " +
    "failed. Fix these before ending the session:\n\n",
  onFailure: ({ message }) => {
    console.error(message);
    process.exit(2);
  },
});
