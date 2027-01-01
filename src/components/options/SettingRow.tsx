import { Children, cloneElement, createContext, isValidElement, useContext, useId, type ReactElement, type ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import type { TKey } from "../../i18n";
import { defaultName, type SettingId } from "../../settingsRegistry";
import { Tooltip } from "../controls/Tooltip";

type Parent = ReactElement<{ children?: ReactNode }>;
const isBox = (node: ReactNode): node is Parent => isValidElement(node) && node.type === "div";
const isLabel = (node: ReactNode): node is Parent => isValidElement(node) && node.type === "label";
const isSpan = (node: ReactNode): node is Parent => isValidElement(node) && node.type === "span";
const isControl = (node: ReactNode): node is ReactElement<{ "aria-describedby"?: string }> =>
  isValidElement(node) && (node.type === "select" || node.type === "input");

export const RowsContext = createContext<{
  only: readonly SettingId[];
  set: readonly SettingId[];
  current?: SettingId | null;
  notes?: boolean;
  titled?: boolean;
} | null>(null);

export const RouteDefaultsContext = createContext<Partial<Record<SettingId, TKey>>>({});

export function SettingRow({ setting, hint, children }: { setting: SettingId; hint?: string; children: ReactNode }) {
  const t = useT();
  const hintId = useId();
  const rows = useContext(RowsContext);
  const ofRoute = useContext(RouteDefaultsContext)[setting];
  if (!rows) return <>{children}</>;
  if (!rows.only.includes(setting)) return null;
  const hand = rows.set.includes(setting);
  const mark = hand && <span className="visually-hidden">{t("setByYou")}</span>;
  const said = hint ?? (hand && rows.titled ? t("setDefaultTitle", { value: ofRoute ? t(ofRoute) : defaultName(setting, t) }) : "");
  const describe = (control: ReactElement<{ "aria-describedby"?: string }>) =>
    cloneElement(control, { "aria-describedby": [control.props["aria-describedby"], hintId].filter(Boolean).join(" ") });
  const complete = (node: ReactNode): ReactNode => {
    if (isBox(node)) return cloneElement(node, undefined, Children.map(node.props.children, complete));
    if (!isLabel(node)) return node;
    return cloneElement(
      node,
      undefined,
      Children.map(node.props.children, (part) => (isSpan(part) ? cloneElement(part, undefined, part.props.children, mark) : said && isControl(part) ? describe(part) : part)),
    );
  };
  return (
    <Tooltip label={said} disabled={!said}>
      <div className="adjust__row" data-setting={setting} data-set={hand ? "" : undefined} data-current={rows.current === setting ? "" : undefined}>
        {Children.map(children, complete)}
        {said && (
          <span id={hintId} hidden>
            {said}
          </span>
        )}
      </div>
    </Tooltip>
  );
}

export function SettingNote({ beside, children }: { beside: SettingId; children: ReactNode }) {
  const rows = useContext(RowsContext);
  return !rows || (rows.notes && rows.only.includes(beside)) ? <>{children}</> : null;
}

export function SettingSelect({ setting, label, value, options, onChange }: {
  setting: SettingId;
  label: string;
  value: string | number;
  options: readonly { value: string | number; text: string }[];
  onChange: (value: string) => void;
}) {
  return (
    <SettingRow setting={setting}>
      <label className="field">
        <span>{label}</span>
        <select value={value} onChange={(e) => onChange(e.target.value)}>
          {options.map((option) => (
            <option key={option.value} value={option.value}>
              {option.text}
            </option>
          ))}
        </select>
      </label>
    </SettingRow>
  );
}
