import { useContext, useEffect, useRef } from "react";
import { GUESSED_INPUTS, type ColumnTypesDefault } from "../../columnTypes";
import { formatShortName } from "../../formats";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { useT } from "../../hooks/useI18n";
import { SCHEMA_INPUTS, captionCopy, captionSource, perColumnCopy } from "./targetLine";
import { TypeCard, type Cards } from "./TypeCard";

export type ColumnTypesControl = {
  allText: boolean;
  mixed?: boolean;
  perColumn?: { changeable: boolean };
  touched: boolean;
  setting?: ColumnTypesDefault;
  onChange?: (allText: boolean) => void;
};

const CAPTION_CARD = "caption";

export function TableCaption({
  path,
  format,
  target,
  rows,
  note,
  columnTypes,
  changed = 0,
  cards,
}: {
  path: string;
  format: string;
  target: string;
  rows: string;
  note?: string;
  columnTypes?: ColumnTypesControl;
  changed?: number;
  cards: Cards;
}) {
  const t = useT();
  const announce = useContext(AnnounceContext);
  const guessed = GUESSED_INPUTS.includes(format) && columnTypes !== undefined;
  const allText = guessed && columnTypes.allText;
  const perColumn = guessed && columnTypes.perColumn;
  const copy = perColumn ? perColumnCopy(target, perColumn.changeable, t) : guessed ? captionCopy(target, allText, t) : null;
  const sentence = copy?.sentence ?? "";
  const box = useRef<HTMLInputElement>(null);
  const mixed = guessed && !!columnTypes.mixed;
  useEffect(() => {
    if (box.current) box.current.indeterminate = mixed;
  }, [mixed]);
  const shown = useRef({ path, allText });
  useEffect(() => {
    const before = shown.current;
    shown.current = { path, allText };
    if (!guessed || before.path !== path || before.allText === allText || columnTypes.touched) return;
    announce(t(allText ? "allTextNowOn" : "allTextNowOff", { sentence }));
  }, [path, allText, guessed, columnTypes?.touched, sentence, announce, t]);

  const fixed = SCHEMA_INPUTS.includes(format);
  const name = formatShortName(format, t);
  return (
    <p className="data__caption">
      <span>{rows}</span>
      {note && <span data-view-note="">{note}</span>}
      {guessed && columnTypes.onChange && (
        <span className="data__check">
          <label className="data__alltext">
            <input
              ref={box}
              type="checkbox"
              checked={allText}
              aria-checked={mixed ? "mixed" : undefined}
              onChange={(e) => columnTypes.onChange?.(mixed || e.target.checked)}
            />
            <span>{t("allStrings")}</span>
          </label>
        </span>
      )}
      {(copy || fixed) && (
        <span className="data__line" {...cards.wrap(CAPTION_CARD)}>
          <span
            role="button"
            tabIndex={0}
            aria-expanded={cards.open === CAPTION_CARD}
            data-target-line=""
            {...cards.trigger(CAPTION_CARD)}
            onKeyDown={(e) => {
              if ((e.key !== "Enter" && e.key !== " ") || e.repeat) return;
              e.preventDefault();
              cards.trigger(CAPTION_CARD).onClick();
            }}
          >
            {copy ? copy.sentence : t("typesSetByFile")}
          </span>
          <TypeCard id={cards.cardId(CAPTION_CARD)} open={cards.open === CAPTION_CARD}>
            <span className="icon icon--info" aria-hidden="true" />
            <strong>{copy ? copy.title : t("typesSetByFileTitle", { format: name })}</strong>
            {(copy ? copy.lines : [t("typesSetByFileBody"), t("typesSetByFileNote")]).map((line) => (
              <span key={line}>{line}</span>
            ))}
            {copy && columnTypes?.setting && (
              <span data-source="">
                {captionSource(columnTypes.setting, columnTypes.touched, allText, target, t)}
                {!columnTypes.touched && (
                  <>
                    {" · "}
                    <span data-source-where="">{t("sourceSettings")}</span>
                  </>
                )}
              </span>
            )}
          </TypeCard>
        </span>
      )}
      {changed > 0 && target !== "" && (
        <span className="data__changed" data-changed="">
          <span className="icon icon--warning" aria-hidden="true" />
          {t("columnsChangeIn", { count: changed, format: formatShortName(target, t) })}
        </span>
      )}
    </p>
  );
}
