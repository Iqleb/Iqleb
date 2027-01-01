import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { sameShape, type Sample } from "../components/inspect/differences";
import { COMMAND_INSPECT_FILE, type DesktopInspection } from "../ipc.generated";
import { createRequestQueue } from "../requestQueue";
import { dialectArgs, type Dialect } from "../state";

export type WrittenRequest = {
  path: string;
  sheet: string | null;
  dialect: Dialect;
  target: string;
  columns: readonly string[];
  stored: Sample;
};

type WrittenSample = { status: "loading" } | { status: "failed" } | { status: "ready"; sample: Sample };

const LOADING: WrittenSample = { status: "loading" };
const FAILED: WrittenSample = { status: "failed" };
const enqueueWritten = createRequestQueue(1);

function writtenSample(info: DesktopInspection | null, request: WrittenRequest): WrittenSample {
  const sample = info?.sample;
  const names = info?.columns?.map((column) => column.name);
  return Array.isArray(sample) && JSON.stringify(names) === JSON.stringify(request.columns) && sameShape(request.stored, sample)
    ? { status: "ready", sample }
    : FAILED;
}

export function useWrittenSample(request: WrittenRequest | null): WrittenSample | null {
  const [answer, setAnswer] = useState<{ key: string; value: WrittenSample } | null>(null);
  const key = request && JSON.stringify(request);

  useEffect(() => {
    if (request === null || key === null) return;
    let live = true;
    const queued = enqueueWritten(() =>
      invoke<DesktopInspection | null>(COMMAND_INSPECT_FILE, {
        path: request.path,
        sheet: request.sheet ?? undefined,
        dialect: { ...dialectArgs(request.dialect), allStrings: true },
      }),
    );
    queued.result.then(
      (info) => live && setAnswer({ key, value: writtenSample(info, request) }),
      () => live && setAnswer({ key, value: FAILED }),
    );
    return () => {
      live = false;
      queued.cancel();
    };
  }, [key]);

  if (key === null) return null;
  return answer?.key === key ? answer.value : LOADING;
}
