import { ONE_PDF, type PlanPhase } from "../components/plan/model";
import { NO_TYPES, type GuessedType } from "../components/table/readAs";
import type { AppError, ColumnTypeArg, HistoryEntry } from "../ipc.generated";
import { NO_DIALECT, baseName, isBusy, type Dialect, type Phase } from "../state";
import type { Split } from "../split";
import { DEFAULT_VIDEO_SELECTION, type VideoSelection } from "../video";

export type Conversion = {
  id: string;
  createdAt: number;
  phase: Phase;
  error: AppError | null;
  notOpened: { path: string; error: AppError; keep: boolean } | null;
  dialect: Dialect;
  columnTypesTouched: boolean;
  columnTypes: readonly ColumnTypeArg[];
  guessedTypes: readonly GuessedType[] | null;
  textOptionsOpen: boolean | null;
  allSheets: boolean;
  allFrames: boolean;
  keepPartial: boolean;
  videoSelection: VideoSelection;
  split: Split | null;
  target: string | null;
  runIds: string[];
};

export type Sessions = { conversions: Conversion[]; selectedId: string };

export type ConversionPatch = Partial<Omit<Conversion, "id" | "createdAt" | "runIds">>;

export function newConversion(id: string, createdAt: number, dialect: Dialect = NO_DIALECT): Conversion {
  return {
    id,
    createdAt,
    phase: { name: "idle" },
    error: null,
    notOpened: null,
    dialect,
    columnTypesTouched: false,
    columnTypes: NO_TYPES,
    guessedTypes: null,
    textOptionsOpen: null,
    allSheets: false,
    allFrames: false,
    keepPartial: false,
    videoSelection: DEFAULT_VIDEO_SELECTION,
    split: null,
    target: null,
    runIds: [],
  };
}

export function startSessions(first: Conversion): Sessions {
  return { conversions: [first], selectedId: first.id };
}

export function selectedConversion(sessions: Sessions): Conversion {
  return sessions.conversions.find((conversion) => conversion.id === sessions.selectedId) ?? sessions.conversions[0];
}

export function isKept(phase: Phase): boolean {
  return phase.name !== "idle" && phase.name !== "inspecting" && phase.name !== "unread" && phase.name !== "past";
}

export function runningConversion(sessions: Sessions): Conversion | null {
  return sessions.conversions.find((conversion) => isBusy(conversion.phase)) ?? null;
}

function operationOf(phase: Phase): string | null {
  return "operationId" in phase ? phase.operationId : null;
}

function settle(sessions: Sessions, selectedId: string): Sessions {
  return {
    selectedId,
    conversions: sessions.conversions.filter(
      (conversion) => conversion.id === selectedId || isKept(conversion.phase),
    ),
  };
}

export function patchConversion(
  sessions: Sessions,
  id: string,
  change: ConversionPatch | ((conversion: Conversion) => ConversionPatch),
): Sessions {
  let changed = false;
  const conversions = sessions.conversions.map((conversion) => {
    if (conversion.id !== id) return conversion;
    const patch = typeof change === "function" ? change(conversion) : change;
    const keys = Object.keys(patch) as (keyof ConversionPatch)[];
    if (keys.every((key) => patch[key] === conversion[key])) return conversion;
    changed = true;
    const operation = patch.phase ? operationOf(patch.phase) : null;
    return {
      ...conversion,
      ...patch,
      runIds:
        operation === null || conversion.runIds.includes(operation)
          ? conversion.runIds
          : [...conversion.runIds, operation],
    };
  });
  return changed ? { ...sessions, conversions } : sessions;
}

export function mapPhases(sessions: Sessions, change: (phase: Phase) => Phase): Sessions {
  return sessions.conversions.reduce(
    (next, conversion) => patchConversion(next, conversion.id, { phase: change(conversion.phase) }),
    sessions,
  );
}

export function openConversion(sessions: Sessions, fresh: Conversion, leavingTarget: string | null = null): Sessions {
  const left = patchConversion(sessions, sessions.selectedId, { target: leavingTarget, notOpened: null });
  return settle({ ...left, conversions: [...left.conversions, fresh] }, fresh.id);
}

export function closeConversion(sessions: Sessions, fresh: Conversion): Sessions {
  const kept = sessions.conversions.filter((conversion) => conversion.id !== sessions.selectedId);
  return settle({ ...sessions, conversions: [...kept, fresh] }, fresh.id);
}

export function removeConversion(sessions: Sessions, id: string, fresh: Conversion): Sessions {
  const at = sessions.conversions.findIndex((conversion) => conversion.id === id);
  if (at < 0) return sessions;
  const rest = sessions.conversions.filter((conversion) => conversion.id !== id);
  if (id !== sessions.selectedId) return { ...sessions, conversions: rest };
  const kept = (conversion: Conversion) => isKept(conversion.phase);
  const next = rest.slice(0, at).reverse().find(kept) ?? rest.slice(at).find(kept);
  return next
    ? settle({ ...sessions, conversions: rest }, next.id)
    : settle({ ...sessions, conversions: [...rest, fresh] }, fresh.id);
}

const firstSent = ({ items, together }: PlanPhase) => items.find((item) => item.input !== ONE_PDF)?.input ?? together[0];

export function phasePath(phase: Phase): string | null {
  if (phase.name === "past") return phase.entry.inputs[0] ?? phase.entry.name;
  if (phase.name === "plan") return phase.root ?? firstSent(phase) ?? phase.plan.files[0]?.path ?? null;
  return "path" in phase ? phase.path : null;
}

export function phaseName(phase: Phase): string {
  if (phase.name === "past") return phase.entry.name;
  const path = phasePath(phase) ?? "";
  return baseName(path) || path;
}

export function selectConversion(sessions: Sessions, id: string, leavingTarget: string | null = null): Sessions {
  if (id === sessions.selectedId || !sessions.conversions.some((conversion) => conversion.id === id)) return sessions;
  return settle(patchConversion(sessions, sessions.selectedId, { target: leavingTarget }), id);
}

export function returnToConversion(sessions: Sessions, back: Conversion): Sessions {
  const listed = sessions.conversions.some((conversion) => conversion.id === back.id);
  const conversions = listed
    ? sessions.conversions.map((conversion) => (conversion.id === back.id ? back : conversion))
    : [...sessions.conversions, back];
  return settle({ ...sessions, conversions }, back.id);
}

export function conversionForRun(sessions: Sessions, runId: string): Conversion | null {
  return sessions.conversions.find((conversion) => conversion.runIds.includes(runId)) ?? null;
}

export function pastConversion(id: string, createdAt: number, entry: HistoryEntry): Conversion {
  return { ...newConversion(id, createdAt), phase: { name: "past", entry } };
}
