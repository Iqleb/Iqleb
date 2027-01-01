import { useEffect, useId, useRef, useState } from "react";
import { useCut } from "../../hooks/useCut";
import { useT } from "../../hooks/useI18n";
import type { Message } from "../../messages";
import { Tooltip } from "../controls/Tooltip";
import { NoticesPopover } from "./NoticesPopover";

export const NOTICE_TOKEN_ID = "notice-token";

export function NoticeToken({ notices, done, title, onOpen }: { notices: readonly Message[]; done?: boolean; title?: string; onOpen?: () => void }) {
  const t = useT();
  const root = useRef<HTMLSpanElement>(null);
  const token = useRef<HTMLButtonElement>(null);
  const [words, cut] = useCut<HTMLSpanElement>();
  const [open, setOpen] = useState(false);
  const popover = useId();
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector("dialog[open]")) return;
      setOpen(false);
      token.current?.focus();
    };
    const onPointerDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("keydown", onKeyDown);
    document.addEventListener("pointerdown", onPointerDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("pointerdown", onPointerDown);
    };
  }, [open]);
  useEffect(() => {
    if (notices.length === 0) setOpen(false);
  }, [notices.length]);
  if (notices.length === 0) return null;
  const [first] = notices;
  const loss = first.tone === "loss";
  const shown: Pick<Message, "title" | "body"> = title ? { title } : first;
  const more = title ? 0 : notices.length - 1;
  const name =
    more === 0
      ? t(done ? "changedTokenOne" : "noticesTokenOne", { title: shown.title })
      : t(done ? "changedTokenMany" : "noticesTokenMany", { title: shown.title, count: more });
  const said = [cut && shown.title, shown.body].filter(Boolean).join(" · ");
  return (
    <span className="ntoken-anchor" ref={root}>
      <Tooltip label={said} disabled={open || said === ""}>
        <button
          type="button"
          className="ntoken"
          id={NOTICE_TOKEN_ID}
          ref={token}
          aria-label={name}
          aria-haspopup="dialog"
          aria-expanded={open}
          aria-controls={open ? popover : undefined}
          data-tone={loss ? "loss" : "note"}
          data-count={notices.length}
          onClick={() => {
            if (!open) onOpen?.();
            setOpen(!open);
          }}
        >
          <span className={`icon icon--${loss ? "alert-triangle" : "info-circle"}`} aria-hidden="true" />
          <span ref={words} className="ntoken__title">
            {shown.title}
          </span>
          {more > 0 && (
            <span className="ntoken__more" dir="ltr" aria-hidden="true">
              +{more}
            </span>
          )}
        </button>
      </Tooltip>
      {open && (
        <NoticesPopover
          id={popover}
          notices={notices}
          done={done}
          onClose={() => {
            setOpen(false);
            token.current?.focus();
          }}
        />
      )}
    </span>
  );
}
