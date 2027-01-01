import { useId, useRef, useState } from "react";
import { useT } from "../../hooks/useI18n";
import { formatShortName } from "../../formats";
import type { TKey } from "../../i18n";
import { PRESET_NAME_MAX, type Preset, type PresetApplication } from "../../presets";

export type PresetSchemaWarning =
  | { kind: "reader"; format: string }
  | { kind: "columns"; columns: string[] };

export type PresetChooseResult = PresetApplication & {
  columnSchemaWarning?: PresetSchemaWarning;
};

type Feedback = { key: TKey; name?: string; target?: string; then?: TKey; warning?: PresetSchemaWarning };
type NameProblem = "empty" | "taken" | "newer";

const IMPORT_KEYS = { byTarget: "presetImportByTarget", guessed: "presetImportAuto", text: "presetImportText" } as const;

const APPLY_PROBLEM_KEYS = {
  "target-removed": "presetTargetRemoved",
  "family-unavailable": "presetFamilyUnavailable",
  "options-mismatch": "presetOptionsMismatch",
  "target-not-offered": "presetTargetNotOffered",
} as const satisfies Record<Extract<PresetApplication, { ok: false }>["problem"], TKey>;

const NAME_PROBLEM_KEYS: Record<NameProblem, TKey> = { empty: "presetNameEmpty", taken: "presetNameTaken", newer: "presetsNewer" };

export type PresetsControl = {
  list: Preset[];
  dropped: number;
  newer: boolean;
  offered: string[] | null;
  onSave: (name: string) => { id: string } | { problem: NameProblem };
  onRename: (id: string, name: string) => "empty" | "taken" | null;
  onDelete: (id: string) => void;
  onChoose: (id: string, offered: string[]) => PresetChooseResult;
  onOpenWith: (preset: Preset) => void;
};

export function PresetsPage({ list, dropped, newer, offered, onSave, onRename, onDelete, onChoose, onOpenWith }: PresetsControl) {
  const t = useT();
  const nameId = useId();
  const statusId = useId();
  const root = useRef<HTMLDivElement>(null);
  const [name, setName] = useState("");
  const [editing, setEditing] = useState<{ id: string; name: string } | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [invalid, setInvalid] = useState<"new" | "rename" | null>(null);

  const say = (next: Feedback | null, at: "new" | "rename" | null = null) => {
    setFeedback(next);
    setInvalid(at);
  };
  const stopEditing = (id: string) => {
    root.current?.querySelector<HTMLElement>(`[data-preset="${id}"] [data-do="rename"]`)?.focus();
    setEditing(null);
  };

  const apply = (preset: Preset) => {
    if (offered === null) return onOpenWith(preset);
    const result = onChoose(preset.id, offered);
    say(
      result.ok
        ? {
            key: "presetApplied",
            name: preset.name,
            ...(result.columnTypesDefault === undefined ? {} : { then: IMPORT_KEYS[result.columnTypesDefault] }),
            ...(result.columnSchemaWarning === undefined ? {} : { warning: result.columnSchemaWarning }),
          }
        : { key: APPLY_PROBLEM_KEYS[result.problem], name: preset.name, target: preset.target },
    );
  };

  const save = () => {
    const result = onSave(name);
    if ("problem" in result) return say({ key: NAME_PROBLEM_KEYS[result.problem] }, result.problem === "newer" ? null : "new");
    say({ key: "presetSaved", name: name.trim() });
    setName("");
  };

  const rename = () => {
    if (editing === null) return;
    const problem = onRename(editing.id, editing.name);
    if (problem) return say({ key: NAME_PROBLEM_KEYS[problem] }, "rename");
    say({ key: "presetRenamed", name: editing.name.trim() });
    stopEditing(editing.id);
  };

  const remove = (preset: Preset) => {
    onDelete(preset.id);
    say({ key: "presetDeleted", name: preset.name });
    window.setTimeout(() =>
      (root.current?.querySelector<HTMLElement>("[data-do], input") ?? root.current?.closest(".endpanel__page")?.querySelector<HTMLElement>(".endpanel__back"))?.focus(),
    );
  };

  return (
    <div ref={root} className="setp">
      {newer ? (
        <p className="set__sub">
          {t("presetsNewer")}
        </p>
      ) : list.length === 0 ? (
        <p className="set__sub">{t("presetsEmpty")}</p>
      ) : (
        <ul className="presetlist" aria-label={t("startPresets")}>
          {list.map((preset) => (
            <li key={preset.id} data-preset={preset.id}>
              {editing?.id === preset.id ? (
                <input
                  type="text"
                  data-do="name"
                  autoFocus
                  value={editing.name}
                  maxLength={PRESET_NAME_MAX}
                  aria-label={t("presetName")}
                  aria-invalid={invalid === "rename" || undefined}
                  aria-describedby={invalid === "rename" ? statusId : undefined}
                  onChange={(e) => {
                    setEditing({ id: preset.id, name: e.target.value });
                    if (invalid === "rename") say(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing) return;
                    if (e.key === "Enter") {
                      e.preventDefault();
                      rename();
                    } else if (e.key === "Escape") {
                      e.stopPropagation();
                      say(null);
                      stopEditing(preset.id);
                    }
                  }}
                />
              ) : (
                <span className="presetlist__name">
                  <bdi>{preset.name}</bdi>
                  <span className="presetlist__to">{formatShortName(preset.target, t)}</span>
                </span>
              )}
              <button
                type="button"
                className="small"
                data-do="apply"
                aria-label={t("presetApplyNamed", { name: preset.name })}
                onClick={() => apply(preset)}
              >
                {t("presetApply")}
              </button>
              <button
                type="button"
                className="small"
                data-do="rename"
                aria-label={t("presetRenameNamed", { name: preset.name })}
                onClick={() => {
                  if (editing?.id === preset.id) return rename();
                  say(null);
                  setEditing({ id: preset.id, name: preset.name });
                }}
              >
                {t("presetRename")}
              </button>
              <button
                type="button"
                className="small"
                data-do="delete"
                aria-label={t("presetDeleteNamed", { name: preset.name })}
                onClick={() => remove(preset)}
              >
                {t("presetDelete")}
              </button>
            </li>
          ))}
        </ul>
      )}
      {dropped > 0 && <p className="set__sub">{t("presetsDropped", { count: dropped })}</p>}
      {offered !== null && !newer && (
        <div className="presetnew">
          <label htmlFor={nameId}>{t("presetName")}</label>
          <input
            id={nameId}
            type="text"
            value={name}
            maxLength={PRESET_NAME_MAX}
            aria-invalid={invalid === "new" || undefined}
            aria-describedby={invalid === "new" ? statusId : undefined}
            onChange={(e) => {
              setName(e.target.value);
              if (invalid === "new") say(null);
            }}
          />
          <button type="button" className="small" data-do="save" onClick={save}>
            {t("presetSave")}
          </button>
        </div>
      )}
      <p id={statusId} role="status" className="set__sub">
        {feedback &&
          [
            t(feedback.key, {
              ...(feedback.name === undefined ? {} : { name: feedback.name }),
              ...(feedback.target === undefined ? {} : { target: formatShortName(feedback.target, t) }),
            }),
            ...(feedback.then ? [t(feedback.then)] : []),
            ...(feedback.warning?.kind === "reader"
              ? [t("noticePresetColumnSchemaReaderBody", { format: formatShortName(feedback.warning.format, t) })]
              : feedback.warning?.kind === "columns"
                ? [
                    t("presetColumnSchemaMissing", {
                      count: feedback.warning.columns.length,
                      columns: feedback.warning.columns.join(t("listSeparator")),
                    }),
                  ]
                : []),
          ].join(" ")}
      </p>
    </div>
  );
}
