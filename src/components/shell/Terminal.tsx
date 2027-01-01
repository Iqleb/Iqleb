import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { copyText } from "../../clipboard";
import { useT } from "../../hooks/useI18n";
import { COMMAND_REVEAL_OUTPUT_PATH, type AppError } from "../../ipc.generated";
import { formatClock } from "../../numbers";
import { showInFolderLabel } from "../../shownName";
import type { LogLine } from "../../terminalLog";
import { COPIED_MS } from "../bar/ActionBar";
import { CopyLabel } from "../controls/CopyLabel";
import { Tooltip } from "../controls/Tooltip";
import { MOVES } from "../inspect/Outline";
import { lineText, logParts, words, type Part } from "./logParts";

const LINE_CLASS: Record<LogLine["kind"], string> = {
  opened: "ln m",
  command: "ln cmd",
  result: "ln res",
  notice: "ln w",
  summary: "ln",
  failed: "ln e",
  stopped: "ln m",
};

const clipped = (node: HTMLElement) => node.scrollWidth > node.clientWidth;
const holdsControl = (entry: LogLine) => entry.kind === "result" || (entry.kind === "command" && entry.text !== null);

export function Terminal({
  lines,
  closing = false,
  onClosed,
  onHide,
  onError,
}: {
  lines: readonly LogLine[];
  closing?: boolean;
  onClosed?: () => void;
  onHide: () => void;
  onError: (error: AppError) => void;
}) {
  const t = useT();
  const body = useRef<HTMLDivElement>(null);
  const commandId = useId();
  useLayoutEffect(() => {
    const log = body.current;
    if (log) log.scrollTop = log.scrollHeight;
  }, [lines]);
  const [cut, setCut] = useState("");
  useLayoutEffect(() => {
    const log = body.current;
    if (!log) return;
    const measure = () =>
      setCut(
        [...log.querySelectorAll<HTMLElement>("[data-line]")]
          .filter((line) => [line, ...line.querySelectorAll<HTMLElement>("*")].some(clipped))
          .map((line) => line.dataset.line)
          .join(" "),
      );
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(log);
    return () => observer?.disconnect();
  }, [lines, t]);
  const cutLines = new Set(cut.split(" "));
  const [active, setActive] = useState<number | null>(null);
  const stops = lines.filter((entry) => cutLines.has(String(entry.id)) && !holdsControl(entry)).map((entry) => entry.id);
  const tabStop = active !== null && stops.includes(active) ? active : stops[0];
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const move = event.altKey || event.ctrlKey || event.metaKey ? undefined : MOVES[event.key];
    const cutOnes = [...event.currentTarget.querySelectorAll<HTMLElement>(".ln[tabindex]")];
    const at = cutOnes.indexOf(document.activeElement as HTMLElement);
    if (!move || at < 0) return;
    event.preventDefault();
    cutOnes[move(at, cutOnes.length)].focus();
  };
  const [copied, setCopied] = useState<{ id: number; ok: boolean } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const copy = (id: number, text: string) => {
    setCopied(null);
    void copyText(text).then((ok) => {
      window.clearTimeout(timer.current);
      setCopied({ id, ok });
      if (ok) timer.current = window.setTimeout(() => setCopied(null), COPIED_MS);
    });
  };
  const reveal = (path: string) => void invoke(COMMAND_REVEAL_OUTPUT_PATH, { path }).catch(onError);
  const draw = (part: Part, at: number): ReactNode => {
    if (typeof part === "string") return <span key={at}>{part}</span>;
    if (Array.isArray(part)) {
      return (
        <span key={at} className="ln__facts">
          {part.map(draw)}
        </span>
      );
    }
    const { text, dir, path } = part;
    const drawn = (
      <bdi key={at} dir={dir}>
        {text}
      </bdi>
    );
    if (path === undefined) return drawn;
    return (
      <button key={at} type="button" className="o" aria-description={showInFolderLabel(t)} onClick={() => reveal(path)}>
        {drawn}
      </button>
    );
  };
  const line = (entry: LogLine) => {
    const drawn = logParts(entry, t).map(draw);
    if (entry.kind !== "command") return drawn;
    const { id, text } = entry;
    return (
      <>
        <span id={`${commandId}-${id}`} className="ln__text">
          <span className="p">› </span>
          {drawn}
        </span>
        <span className="term__time">{formatClock(t.lang, entry.at)}</span>
        {text !== null && (
          <button type="button" className="o" aria-describedby={`${commandId}-${id}`} onClick={() => copy(id, text)}>
            <CopyLabel copied={copied?.id === id && copied.ok}>{t("terminalCopy")}</CopyLabel>
          </button>
        )}
      </>
    );
  };
  return (
    <section
      className="term"
      dir="ltr"
      aria-label={t("terminal")}
      data-region="terminal"
      data-closing={closing ? "" : undefined}
      inert={closing}
      onAnimationEnd={(e) => {
        if (closing && e.target === e.currentTarget) onClosed?.();
      }}
    >
      <header className="term__head">
        <span className="icon icon--terminal-2" aria-hidden="true" />
        <span className="term__title">{t("terminal")}</span>
        <span className="term__said" role="status">
          {copied?.ok && <span className="visually-hidden">{t("copied")}</span>}
          {copied?.ok === false && draw(words(t("copyCommandFailed"), t), 0)}
        </span>
        <button type="button" className="term__hide" onClick={onHide}>
          <span className="icon icon--chevron-down" aria-hidden="true" />
          {t("terminalHideShort")}
        </button>
      </header>
      <div ref={body} className="term__body" tabIndex={0} role="log" aria-live="off" aria-label={t("terminal")} onKeyDown={onKeyDown}>
        {lines.length === 0 ? (
          <p className="ln m">{draw(words(t("terminalEmpty"), t), 0)}</p>
        ) : (
          lines.map((entry) => {
            const isCut = cutLines.has(String(entry.id));
            return (
              <Tooltip key={entry.id} label={lineText(entry, t)} disabled={!isCut}>
                <p
                  className={LINE_CLASS[entry.kind]}
                  data-line={entry.id}
                  data-cut={isCut ? "" : undefined}
                  tabIndex={stops.includes(entry.id) ? (entry.id === tabStop ? 0 : -1) : undefined}
                  onFocus={(e) => e.target === e.currentTarget && setActive(entry.id)}
                >
                  {line(entry)}
                </p>
              </Tooltip>
            );
          })
        )}
      </div>
    </section>
  );
}
