import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { formatName } from "../../formats";
import { useEscape } from "../../hooks/useEscape";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import { currentRow } from "../../webkitSpeech";
import { Tooltip } from "../controls/Tooltip";

const TYPE_AHEAD_MS = 700;

export type Target = { value: string; label: string; beta?: boolean };

export function TargetList(props: {
  targets: Target[];
  target: string;
  setTarget: (target: string) => void;
  title?: string;
  quiet?: string;
}) {
  const t = useT();
  const id = useId();
  const binding = useBinding("target");
  const root = useRef<HTMLSpanElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const typed = useRef({ text: "", at: 0 });
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const { targets, target } = props;
  const chosen = targets.find((option) => option.value === target);

  const show = () => {
    setActive(chosen ? targets.indexOf(chosen) : 0);
    setOpen(true);
  };
  const mark = (index: number) => {
    setActive(index);
    list.current?.children[index]?.scrollIntoView?.({ block: "nearest" });
  };
  const close = (restoreFocus: boolean) => {
    setOpen(false);
    if (restoreFocus) button.current?.focus();
  };
  useEscape(open, () => close(true));
  const choose = (value: string) => {
    props.setTarget(value);
    close(true);
  };

  useEffect(() => {
    if (!open) return;
    list.current?.focus();
    mark(active);
    const onPointerDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [open]);

  const onKeyDown = (e: KeyboardEvent<HTMLUListElement>) => {
    const last = targets.length - 1;
    const moves: Record<string, number> = {
      ArrowDown: Math.min(last, active + 1),
      ArrowUp: Math.max(0, active - 1),
      Home: 0,
      End: last,
    };
    if (e.key in moves) mark(moves[e.key]);
    else if (e.key === "Enter" || e.key === " ") choose(targets[active].value);
    else if (e.key === "Escape") close(true);
    else if (e.key === "Tab") return close(false);
    else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const text = (e.timeStamp - typed.current.at > TYPE_AHEAD_MS ? "" : typed.current.text) + e.key.toLowerCase();
      typed.current = { text, at: e.timeStamp };
      const match = targets.findIndex(
        (option) => [option.value, option.label, formatName(option.value, t)].some((name) => name.toLowerCase().startsWith(text)),
      );
      if (match >= 0) mark(match);
    } else return;
    e.preventDefault();
  };

  const name = (option: Target) => (
    <span>
      <bdi>{option.label}</bdi>
      {option.beta && " "}
      {option.beta && <span className="targetlist__beta">{t("betaSuffix")}</span>}
    </span>
  );

  return (
    <span className="targetlist" ref={root}>
      {!props.quiet && <span className="targetlist__label">{t("convertTo")}</span>}
      <span className="targetlist__anchor">
      <Tooltip label={props.title ?? ""} disabled={open || !props.title}>
        <button
          ref={button}
          type="button"
          className="targetlist__button"
          aria-haspopup="listbox"
          aria-expanded={open}
          aria-controls={open ? `${id}-list` : undefined}
          aria-label={
            props.quiet ??
            (chosen
              ? t(chosen.beta ? "targetChooseBeta" : "targetChoose", { target: chosen.label })
              : t("targetChooseUnset"))
          }
          data-focus={chosen ? undefined : "file"}
          data-unset={chosen || props.quiet ? undefined : ""}
          data-quiet={props.quiet ? "" : undefined}
          onClick={() => (open ? close(true) : show())}
          onKeyDown={(e) => {
            if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
            e.preventDefault();
            show();
          }}
          {...binding}
        >
          {props.quiet ? <span>{props.quiet}</span> : chosen ? name(chosen) : <span>{t("targetUnset")}</span>}
          <span className="icon icon--chevron-down" aria-hidden="true" />
        </button>
      </Tooltip>
      {open && (
        <ul
          ref={list}
          id={`${id}-list`}
          className="targetlist__list"
          role="listbox"
          data-dismissable=""
          tabIndex={-1}
          aria-label={props.quiet ?? t("convertTo")}
          {...currentRow(`${id}-${active}`)}
          onKeyDown={onKeyDown}
        >
          {targets.map((option, index) => (
            <li
              key={option.value}
              id={`${id}-${index}`}
              role="option"
              data-value={option.value}
              aria-selected={option.value === target}
              data-active={index === active ? "" : undefined}
              onPointerMove={(e) => (e.movementX || e.movementY) && setActive(index)}
              onClick={() => choose(option.value)}
            >
              {name(option)}
            </li>
          ))}
        </ul>
      )}
      </span>
    </span>
  );
}
