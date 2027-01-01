import { invoke } from "@tauri-apps/api/core";
import { createContext, useCallback, useEffect, useMemo, useState } from "react";
import { commandArgs, commandText, requestInputs, requestMode, requestTarget, type ConvertRequest } from "../commandLine";
import { COMMAND_PLAN_OUTPUT, type PlannedOutput } from "../ipc.generated";
import { platform } from "../platform";
import { copyText } from "../clipboard";
import type { Translator } from "../i18n";

export type CommandLine = { text: string } | null;

export const CommandLineContext = createContext<CommandLine>(null);

export function useCommandLine(request: ConvertRequest | null) {
  const key = request === null ? "" : JSON.stringify(request);
  const [planned, setPlanned] = useState<{ key: string; outputs: PlannedOutput[] | null }>({ key: "", outputs: null });
  useEffect(() => {
    if (request === null) return setPlanned({ key: "", outputs: null });
    const to = requestTarget(request);
    if (to === null) return;
    let stale = false;
    const settle = (outputs: PlannedOutput[] | null) => {
      if (!stale) setPlanned({ key, outputs });
    };
    void Promise.resolve()
      .then(() =>
        invoke<PlannedOutput[]>(COMMAND_PLAN_OUTPUT, {
          inputs: requestInputs(request),
          to,
          mode: requestMode(request),
          saving: request.args.extras?.saving,
        }),
      )
      .then(
        (outputs) => settle(Array.isArray(outputs) ? outputs : null),
        () => settle(null),
      );
    return () => {
      stale = true;
    };
  }, [key]);
  const outputs = planned.key === key ? planned.outputs : null;
  const text = useMemo(() => {
    const args = commandArgs(request, outputs);
    return args && commandText(args, platform());
  }, [key, outputs]);
  const textFor = useCallback((sent: ConvertRequest | null) => (sent !== null && JSON.stringify(sent) === key ? text : null), [key, text]);
  const line = useMemo<CommandLine>(() => (text === null ? null : { text }), [text]);
  return { line, textFor };
}

export function copyCommand(text: string, announce: (text: string) => void, t: Translator) {
  void copyText(text).then((copied) => announce(t(copied ? "copiedCommand" : "copyCommandFailed")));
}
