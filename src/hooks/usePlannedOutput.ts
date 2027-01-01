import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { toAppError } from "../i18n";
import { COMMAND_PLAN_OUTPUT, type PlannedOutput } from "../ipc.generated";
import { savingArgs, type Saving } from "../saving";

type Planned = { output: PlannedOutput | null; refused: string | null };

const NONE: Planned = { output: null, refused: null };
export const FOLDER_REFUSALS: readonly string[] = ["output-folder-missing", "output-folder-not-a-folder", "output-folder-read-only"];

export function usePlannedOutput(path: string | null, target: string, saving: Saving): Planned {
  const { saveTo, ifExists } = saving;
  const key = path === null ? "" : JSON.stringify([path, target, saveTo, ifExists]);
  const [planned, setPlanned] = useState<Planned & { key: string }>({ ...NONE, key: "" });
  useEffect(() => {
    if (path === null) return;
    let stale = false;
    const settle = (output: PlannedOutput | null, refused: string | null = null) => {
      if (!stale) setPlanned({ key, output, refused });
    };
    void Promise.resolve()
      .then(() =>
        invoke<PlannedOutput[]>(COMMAND_PLAN_OUTPUT, {
          inputs: [path],
          to: target,
          mode: "files",
          saving: savingArgs({ saveTo, ifExists, recentFolders: [] }),
        }),
      )
      .then(
        (outputs) => settle(outputs?.[0] ?? null),
        (e) => {
          const { kind } = toAppError(e);
          settle(null, FOLDER_REFUSALS.includes(kind) ? kind : null);
        },
      );
    return () => {
      stale = true;
    };
  }, [key, path, target, saveTo, ifExists]);
  return planned.key === key ? planned : NONE;
}
