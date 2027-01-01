import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { toAppError } from "../i18n";
import {
  COMMAND_CANCEL_CONVERSION,
  COMMAND_PLAN_SPLIT,
  EVENT_CONVERT_PROGRESS,
  type AppError,
  type ProgressPayload,
  type SplitPlan,
} from "../ipc.generated";
import type { SplitRequest } from "../split";

const DEBOUNCE_MS = 300;

export type SplitPlanState =
  | { status: "counting"; operationId: string; rows: number; percent: number | null }
  | { status: "ready"; plan: SplitPlan }
  | { status: "refused"; error: AppError };

let sequence = 0;

export function useSplitPlan(request: SplitRequest | null, debounceMs = DEBOUNCE_MS): SplitPlanState | null {
  const key = request && JSON.stringify(request);
  const [state, setState] = useState<{ key: string; value: SplitPlanState } | null>(null);

  useEffect(() => {
    if (key === null) return;
    sequence += 1;
    const operationId = `split-${Date.now()}-${sequence}`;
    let current = true;
    let running = false;
    const show = (value: SplitPlanState) => current && setState({ key, value });
    show({ status: "counting", operationId, rows: 0, percent: 0 });
    const unlisten = listen<ProgressPayload>(EVENT_CONVERT_PROGRESS, ({ payload }) => {
      if (running && payload.operationId === operationId) show({ status: "counting", operationId, rows: payload.rows, percent: payload.percent });
    });
    unlisten.catch(() => {});
    const timer = setTimeout(() => {
      running = true;
      const settle = (value: SplitPlanState) => {
        running = false;
        show(value);
      };
      invoke<SplitPlan>(COMMAND_PLAN_SPLIT, { ...(JSON.parse(key) as SplitRequest), operationId }).then(
        (plan) => settle({ status: "ready", plan }),
        (error) => settle({ status: "refused", error: toAppError(error) }),
      );
    }, debounceMs);
    return () => {
      current = false;
      setState(null);
      clearTimeout(timer);
      void unlisten.then((stop) => stop(), () => {});
      if (running) void invoke(COMMAND_CANCEL_CONVERSION, { operationId }).catch(() => {});
    };
  }, [key, debounceMs]);

  if (key === null) return null;
  return state?.key === key ? state.value : { status: "counting", operationId: "", rows: 0, percent: 0 };
}
