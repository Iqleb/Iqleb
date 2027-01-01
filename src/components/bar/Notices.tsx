import { useState } from "react";
import { useT } from "../../hooks/useI18n";
import type { Translator } from "../../i18n";
import type { Message } from "../../messages";

const VISIBLE = 3;
const DETAILS_SHOWN = 12;
const NAME_GRAPHEMES = 40;
const ARABIC_AFTER_ISOLATES = /^(?:[^\p{L}\u2066-\u2068]*[\u2066-\u2068][^\u2069]*\u2069)+[^\p{L}\u2066-\u2068]*(?=\p{L})\p{Script=Arabic}/u;
const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });

function cutName(name: string): string {
  let kept = "";
  let count = 0;
  for (const { segment } of graphemes.segment(name)) {
    if (count === NAME_GRAPHEMES) return `${kept}…`;
    kept += segment;
    count += 1;
  }
  return name;
}

export function sentenceDir(text: string): "rtl" | "auto" {
  return ARABIC_AFTER_ISOLATES.test(text) ? "rtl" : "auto";
}

export function detailLines(message: Message, t: Translator): string[] {
  const details = message.details ?? [];
  const head = details.slice(0, DETAILS_SHOWN);
  const shown = message.detailsAreNames ? head.map(cutName) : head;
  return details.length > DETAILS_SHOWN ? [...shown, t("noticeDetailsMore", { count: details.length - DETAILS_SHOWN })] : shown;
}

function Notice({ message }: { message: Message }) {
  const t = useT();
  return (
    <div className="notice" data-tone="warning">
      <p className="notice__title">
        <span className="visually-hidden">{t("warningPrefix")} </span>
        {message.title}
      </p>
      {message.body && <p className="notice__body">{message.body}</p>}
      {message.action && (
        <button type="button" className="small notice__action" onClick={message.action.run}>
          {message.action.label}
        </button>
      )}
      {message.details && (
        <details className="notice__details">
          <summary>{t("details")}</summary>
          <ul>
            {detailLines(message, t).map((detail, i) => (
              <li key={i}>
                <bdi dir={sentenceDir(detail)}>{detail}</bdi>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}

export function Notices({ messages }: { messages: Message[] }) {
  const t = useT();
  const [all, setAll] = useState(false);
  if (messages.length === 0) return null;
  const shown = all || messages.length <= VISIBLE ? messages : messages.slice(0, VISIBLE);
  return (
    <div className="notices">
      {shown.map((message) => (
        <Notice key={message.id} message={message} />
      ))}
      {shown.length < messages.length && (
        <button type="button" className="ghost small notices__more" onClick={() => setAll(true)}>
          {t("showAllNotices", { count: messages.length })}
        </button>
      )}
    </div>
  );
}

export function Facts({ facts }: { facts: string[] }) {
  if (facts.length === 0) return null;
  return (
    <ul className="facts">
      {facts.map((fact, i) => (
        <li key={i} dir="auto">
          {fact}
        </li>
      ))}
    </ul>
  );
}
