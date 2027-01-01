import { Fragment, useLayoutEffect, useRef, useState, type Ref } from "react";
import { useT } from "../../hooks/useI18n";
import type { PlanPart } from "../../plan";
import { Tooltip } from "../controls/Tooltip";

export function PlanLine(props: {
  parts: readonly PlanPart[];
  place?: readonly PlanPart[];
  name: string;
  title?: string;
  open: boolean;
  controls?: string;
  onToggle: () => void;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  const t = useT();
  const line = useRef<HTMLSpanElement>(null);
  const [cut, setCut] = useState<"text" | "parts">();
  const shown = [...props.parts, ...(props.place ?? [{ id: "saved", text: t("planNextToOriginal"), set: false }])];
  const full = shown.map((part) => part.text).join(" · ");
  const measure = () => {
    const box = line.current!;
    box.style.maxInlineSize = "";
    const shortened = [...box.querySelectorAll("bdi")].slice(0, 1).some((first) => first.scrollWidth > first.clientWidth);
    const dropped = !shortened && box.scrollHeight > box.clientHeight + 1;
    setCut(shortened ? "text" : dropped ? "parts" : undefined);
    if (!dropped) return;
    const parts = [...box.querySelectorAll<HTMLElement>(".planline__part")];
    const fitting = parts.filter((part) => part.offsetTop === parts[0].offsetTop);
    box.style.maxInlineSize = `${Math.ceil(fitting.reduce((sum, part) => sum + part.getBoundingClientRect().width, 0))}px`;
  };
  useLayoutEffect(measure);
  useLayoutEffect(() => {
    window.addEventListener("resize", measure);
    const watch = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    watch?.observe(line.current!.closest(".bar__row")!);
    return () => {
      window.removeEventListener("resize", measure);
      watch?.disconnect();
    };
  }, []);
  return (
    <Tooltip label={cut ? full : (props.title ?? t("planTitle"))} disabled={props.open}>
      <button
        ref={props.buttonRef}
        type="button"
        className="planline"
        aria-haspopup="dialog"
        aria-expanded={props.open}
        aria-controls={props.open ? props.controls : undefined}
        aria-label={props.name}
        data-cut={cut}
        onClick={props.onToggle}
      >
        <span className="planline__parts" ref={line}>
          {shown.map((part) => (
            <Fragment key={part.id}>
              <span
                className="planline__part"
                data-set={part.set ? "" : undefined}
                data-place={["saved", "ifExists"].includes(part.id) ? "" : undefined}
                data-strong={"strong" in part && part.strong ? "" : undefined}
              >
                <bdi>{part.text}</bdi>
              </span>{" "}
            </Fragment>
          ))}
        </span>
        {cut && (
          <span className="planline__more" aria-hidden="true">
            …
          </span>
        )}
        <span className="icon icon--chevron-down" aria-hidden="true" />
      </button>
    </Tooltip>
  );
}
