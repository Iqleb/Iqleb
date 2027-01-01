import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useT } from "../../hooks/useI18n";
import { usePressBeside } from "../../hooks/usePressBeside";
import { currentRow } from "../../webkitSpeech";
import { PALETTE_GROUPS, matchItems, type PaletteItem, type PaletteValue } from "./items";

type Row = { id: string; label: string; hint?: string; icon: string; choose: () => void };

export function Palette({ items, fileOpen = false, onClose }: { items: PaletteItem[]; fileOpen?: boolean; onClose: () => void }) {
  const t = useT();
  const id = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [level, setLevel] = useState<string | null>(null);
  const [valueQuery, setValueQuery] = useState("");
  const [active, setActive] = useState(0);
  const [said, setSaid] = useState("");
  const beside = usePressBeside(onClose);

  useEffect(() => {
    if (dialog.current && !dialog.current.open) dialog.current.showModal();
    input.current?.focus();
  }, []);

  const found = PALETTE_GROUPS.map(([group, label]) => ({
    label: t(label),
    items: matchItems(
      items.filter((item) => item.group === group),
      query,
    ),
  })).filter((group) => group.items.length > 0);
  const flat = found.flatMap((group) => group.items);
  const option = flat.find((item) => item.id === level && "values" in item);
  const values = option && "values" in option ? option : null;

  const back = () => {
    setLevel(null);
    setValueQuery("");
    setActive(Math.max(0, flat.findIndex((item) => item.id === level)));
  };
  const open = (item: PaletteItem) => {
    if ("run" in item) {
      onClose();
      item.run();
      return;
    }
    setLevel(item.id);
    setValueQuery("");
    setActive(Math.max(0, item.values.findIndex((entry) => entry.value === item.value)));
  };
  const pick = (entry: PaletteValue) => {
    if (!values) return;
    values.onValue(entry.value);
    setSaid(t("paletteChanged", { option: values.label, value: entry.label }));
    back();
  };

  const rows: Row[] = values
    ? matchItems(values.values, valueQuery).map((entry) => ({
        id: entry.value,
        label: entry.label,
        hint: entry.value === values.value ? t("paletteCurrent") : undefined,
        icon: entry.value === values.value ? "check" : "",
        choose: () => pick(entry),
      }))
    : flat.map((item) => ({ ...item, choose: () => open(item) }));
  const at = Math.min(active, rows.length - 1);
  const rowId = (index: number) => `${id}-${index}`;

  const reveal = (index: number) => {
    document.getElementById(rowId(index))?.scrollIntoView?.({ block: "nearest" });
  };
  useEffect(() => reveal(at), [query, valueQuery, level]);
  const mark = (index: number) => {
    setActive(index);
    reveal(index);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "ArrowDown") mark(Math.min(rows.length - 1, at + 1));
    else if (e.key === "ArrowUp") mark(Math.max(0, at - 1));
    else if (e.key === "Enter") rows[at]?.choose();
    else if (e.key === "Escape") {
      e.stopPropagation();
      if (values) back();
      else onClose();
    } else if (e.key !== "Tab") return;
    e.preventDefault();
  };

  const typed = values ? valueQuery : query;
  const foot = fileOpen && !values;
  const listLabel = values ? t("paletteValues", { option: values.label }) : t("paletteResults");
  const renderRow = (row: Row, index: number) => (
    <div
      key={row.id}
      id={rowId(index)}
      role="option"
      className="palette__option"
      aria-selected={index === at}
      data-item={row.id}
      onPointerMove={(e) => (e.movementX || e.movementY) && setActive(index)}
      onClick={row.choose}
    >
      {row.icon && <span className={`icon icon--${row.icon}`} aria-hidden="true" />}
      <bdi>{row.label}</bdi>
      {row.hint && <span className="palette__hint">{row.hint}</span>}
    </div>
  );

  return (
    <dialog
      ref={dialog}
      className="palette"
      aria-label={t("search")}
      onClose={onClose}
      onCancel={(e) => e.preventDefault()}
      onKeyDown={onKeyDown}
      {...beside}
    >
      <div className="palette__in">
        <span className="icon icon--search" aria-hidden="true" />
        {values && <span className="palette__crumb">{values.label}</span>}
        <input
          ref={input}
          role="combobox"
          aria-expanded="true"
          aria-controls={`${id}-list`}
          aria-autocomplete="list"
          {...currentRow(rows.length > 0 ? rowId(at) : undefined)}
          aria-label={values ? listLabel : t("searchPlaceholder")}
          aria-describedby={foot ? `${id}-foot` : undefined}
          placeholder={values ? "" : t("searchPlaceholder")}
          autoComplete="off"
          spellCheck={false}
          value={typed}
          onChange={(e) => {
            (values ? setValueQuery : setQuery)(e.target.value);
            setActive(0);
            setSaid("");
          }}
        />
      </div>
      <div
        id={`${id}-list`}
        className="palette__list"
        role="listbox"
        tabIndex={-1}
        aria-label={listLabel}
        onMouseDown={(e) => e.preventDefault()}
      >
        {values
          ? rows.map(renderRow)
          : found.map((group) => (
              <div key={group.label} role="group" aria-label={group.label}>
                <div className="palette__group" aria-hidden="true">
                  {group.label}
                </div>
                {group.items.map((item) => renderRow(rows[flat.indexOf(item)], flat.indexOf(item)))}
              </div>
            ))}
      </div>
      <p className={rows.length === 0 ? "palette__none" : "visually-hidden"} role="status">
        {rows.length === 0 ? t("paletteNothing", { query: typed.trim() }) : said}
      </p>
      {foot && (
        <p id={`${id}-foot`} className="palette__foot">
          {t("paletteApplies")}
        </p>
      )}
    </dialog>
  );
}
