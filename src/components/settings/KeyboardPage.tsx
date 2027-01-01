import { Fragment, useContext, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useT } from "../../hooks/useI18n";
import { KeymapContext } from "../../hooks/useKeymap";
import type { TKey } from "../../i18n";
import { FIXED, KEYMAP, chordCaps, chordOf, conflictOf, keptBySystem, type ActionId } from "../../keymap";
import { Tooltip } from "../controls/Tooltip";

type Pair = { label: TKey; pair: readonly [ActionId, ActionId] };

export const KEY_GROUPS: readonly (readonly [TKey, readonly (ActionId | Pair)[]])[] = [
  ["kbGroupStart", ["open", "openFolder", "newConversion"]],
  ["convert", ["target", "convert", "cancel", "convertAgain", "savePreset"]],
  ["kbGroupLook", [{ label: "kbPreviousOrNext", pair: ["previousConversion", "nextConversion"] }]],
  ["kbGroupPanels", ["search", "toggleConversions", "toggleTerminal", "settings", "help", "closePanel", { label: "kbRegions", pair: ["nextRegion", "previousRegion"] }]],
];

const LABELS: Record<ActionId, TKey> = {
  open: "startOpenFiles",
  openFolder: "startOpenFolder",
  newConversion: "newConversion",
  toggleConversions: "conversions",
  toggleTerminal: "terminal",
  previousConversion: "kbPrevious",
  nextConversion: "kbNext",
  convert: "convert",
  convertAgain: "convertAgain",
  target: "kbTarget",
  savePreset: "presetSave",
  cancel: "kbCancel",
  closePanel: "kbClosePanel",
  settings: "settings",
  help: "help",
  search: "search",
  nextRegion: "kbNextRegion",
  previousRegion: "kbPreviousRegion",
};

const ARROW_CAPS = ["←", "→"];
const PASSED = ["Tab", "Enter", " ", "Control", "Shift", "Alt", "AltGraph", "Meta"];

type Said = { key: TKey; chord?: string; other?: ActionId };

function Caps({ chord }: { chord: string | null }) {
  const t = useT();
  if (chord === null) return <span className="keyrow__off">{t("kbOff")}</span>;
  return (
    <span className="keycaps" dir="ltr">
      {chordCaps(chord).map((cap) => (
        <span key={cap} className="keycap">
          {cap}
        </span>
      ))}
    </span>
  );
}

export function KeyboardPage({
  overrides,
  onSet,
  onResetAll,
}: {
  overrides: Record<string, string | null>;
  onSet: (action: ActionId, chord: string | null | undefined) => void;
  onResetAll: () => void;
}) {
  const t = useT();
  const keymap = useContext(KeymapContext);
  const heading = useId();
  const root = useRef<HTMLDivElement>(null);
  const [editing, setEditing] = useState<ActionId | null>(null);
  const [said, setSaid] = useState<Said | null>(null);
  const [heard, setHeard] = useState("");
  const named = (action: ActionId) => t(LABELS[action]);
  const hear = (text: string) => {
    setHeard("");
    window.setTimeout(() => setHeard(text));
  };
  const words = (told: Said) => t(told.key, told.other ? { action: named(told.other) } : {});
  const refuse = (told: Said) => {
    setSaid(told);
    hear(words(told));
  };
  const changed = (action: ActionId) => Object.hasOwn(overrides, action) && keymap[action] !== KEYMAP[action];

  useEffect(() => {
    if (editing !== null) root.current?.querySelector<HTMLElement>("[data-capture]")?.focus();
  }, [editing]);

  const close = (action: ActionId) => {
    const held = root.current?.querySelector(".keyedit")?.contains(document.activeElement) ?? false;
    setEditing(null);
    setSaid(null);
    if (held) window.setTimeout(() => root.current?.querySelector<HTMLElement>(`[data-key="${action}"]`)?.focus());
  };

  const latestClose = useRef(close);
  latestClose.current = close;
  useEffect(() => {
    if (editing === null) return;
    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      const panel = root.current?.closest("[data-panel]") ?? root.current;
      if (e.key !== "Escape" || e.defaultPrevented || !(e.target instanceof Node && panel?.contains(e.target))) return;
      e.preventDefault();
      latestClose.current(editing);
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [editing]);

  const store = (action: ActionId, chord: string | null) => {
    onSet(action, chord === KEYMAP[action] ? undefined : chord);
    hear(
      chord === null
        ? t("kbNowOff", { action: named(action) })
        : t("kbChanged", { action: named(action), keys: chordCaps(chord).join("+") }),
    );
    close(action);
  };

  const assign = (action: ActionId, chord: string) => {
    const other = conflictOf(keymap, chord, action);
    if (keptBySystem(chord)) refuse({ key: "kbSystem" });
    else if (other !== null) refuse({ key: "kbConflict", chord, other });
    else store(action, chord);
  };

  const capture = (action: ActionId, e: KeyboardEvent) => {
    if (e.key !== "Escape" && (!PASSED.includes(e.key) || e.ctrlKey || e.metaKey || e.altKey)) {
      e.preventDefault();
      e.stopPropagation();
      if (PASSED.slice(3).includes(e.key)) return;
      const chord = chordOf(e.nativeEvent);
      if (chord === null) refuse({ key: "kbNeedsModifier" });
      else assign(action, chord);
    }
  };

  const takeOver = (action: ActionId) => {
    if (!said?.chord || !said.other) return;
    onSet(said.other, null);
    store(action, said.chord);
  };

  const untouched = Object.keys(overrides).length === 0;
  const resetAll = () => {
    if (untouched) return;
    onResetAll();
    hear(t("kbAllReset"));
  };

  const toggle = (action: ActionId) => (editing === action ? close(action) : (setSaid(null), setEditing(action)));

  const editor = (action: ActionId) => (
    <div
      className="keyedit"
      role="group"
      aria-label={t("kbNewFor", { action: named(action) })}
      data-dismissable=""
    >
      <button type="button" className="keyedit__capture" data-capture="" onClick={() => setSaid(null)} onKeyDown={(e) => capture(action, e)}>
        {said?.chord ? <Caps chord={said.chord} /> : t("kbPress")}
      </button>
      <span className="keyedit__back">
        <button
          type="button"
          className="small"
          data-do="off"
          aria-disabled={keymap[action] === null || undefined}
          onClick={() => keymap[action] !== null && store(action, null)}
        >
          {t("kbTurnOff")}
        </button>
        <button
          type="button"
          className="small"
          data-do="reset"
          aria-disabled={!changed(action) || undefined}
          onClick={() => changed(action) && assign(action, KEYMAP[action])}
        >
          {t("kbReset")}
        </button>
      </span>
      <p className="set__sub">{said && words(said)}</p>
      {said?.other && (
        <button type="button" className="small" data-do="take" onClick={() => takeOver(action)}>
          {t("kbUseHere")}
        </button>
      )}
    </div>
  );

  const chordButton = (action: ActionId) => (
    <button type="button" className="keyrow__chord" data-key={action} aria-expanded={editing === action} onClick={() => toggle(action)}>
      <span className="visually-hidden">
        {named(action)}
        {changed(action) && t("setByYou")}
      </span>
      <Caps chord={keymap[action]} />
    </button>
  );

  return (
    <div ref={root} className="keys">
      <p role="status" className="visually-hidden">
        {heard}
      </p>
      <p className="set__sub">{t("kbLead")}</p>
      <div className="keylist">
        {KEY_GROUPS.map(([title, actions]) => (
          <div key={title} role="group" aria-labelledby={`${heading}-${title}`} className="keygroup">
            <h3 id={`${heading}-${title}`}>{t(title)}</h3>
            {actions.map((action) =>
              typeof action === "object" ? (
                <div key={action.label} className="keyitem">
                  <div className="keyrow" data-set={action.pair.some(changed) ? "" : undefined}>
                    <span>{t(action.label)}</span>
                    <span className="keyrow__pair">
                      {chordButton(action.pair[0])}
                      {t("kbOr")}
                      {chordButton(action.pair[1])}
                    </span>
                  </div>
                  {action.pair.map((one) => editing === one && <Fragment key={one}>{editor(one)}</Fragment>)}
                </div>
              ) : FIXED.includes(action) ? (
                <Tooltip key={action} label={t("kbFixed")}>
                  <div className="keyrow" data-key={action}>
                    <span>
                      {t(LABELS[action])}
                      <span className="visually-hidden">{`, ${t("kbFixed")}`}</span>
                    </span>
                    <Caps chord={keymap[action]} />
                  </div>
                </Tooltip>
              ) : (
                <div key={action} className="keyitem">
                  <button
                    type="button"
                    className="keyrow"
                    data-key={action}
                    data-set={changed(action) ? "" : undefined}
                    aria-expanded={editing === action}
                    onClick={() => toggle(action)}
                  >
                    <span>
                      {t(LABELS[action])}
                      {changed(action) && <span className="visually-hidden">{t("setByYou")}</span>}
                    </span>
                    <Caps chord={keymap[action]} />
                  </button>
                  {editing === action && editor(action)}
                </div>
              ),
            )}
            {title === "kbGroupPanels" && (
              <Tooltip label={t("kbFixed")}>
                <div className="keyrow" data-fixed="arrows">
                  <span>
                    {t("helpKeysArrowsDo")}
                    <span className="visually-hidden">{`, ${t("kbFixed")}, ${t("helpKeysArrows")}`}</span>
                  </span>
                  <span className="keycaps" dir="ltr" aria-hidden="true">
                    {ARROW_CAPS.map((cap) => (
                      <span key={cap} className="keycap">
                        {cap}
                      </span>
                    ))}
                  </span>
                </div>
              </Tooltip>
            )}
          </div>
        ))}
      </div>
      <button type="button" className="small keys__reset" data-do="reset-all" aria-disabled={untouched || undefined} onClick={resetAll}>
        {t("kbResetAll")}
      </button>
    </div>
  );
}
