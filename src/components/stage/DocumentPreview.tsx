import { useCut } from "../../hooks/useCut";
import { useT } from "../../hooks/useI18n";
import { useOutlineMark } from "../../hooks/useInspect";
import type { PreviewBlock } from "../../ipc.generated";
import { readingItems, type ReadingItem } from "../../preview";

const HEADINGS = ["h3", "h4", "h5", "h6"] as const;

export type ReadingMarks = { scanned?: string | null; picture?: string | null };

function Mark({ text }: { text?: string | null }) {
  if (!text) return null;
  return (
    <span className="kv__mark reading__mark">
      <span className="icon icon--warning" aria-hidden="true" />
      {text}
    </span>
  );
}

function ReadingBlock({ item, marks, index }: { item: ReadingItem; marks: ReadingMarks; index: number }) {
  const t = useT();
  const target = useOutlineMark()(`item-${index}`);
  const [table, scrolls] = useCut<HTMLDivElement>();
  switch (item.kind) {
    case "page":
      return <p className="reading__page" {...target}>{t("previewPage", { page: item.page })}</p>;
    case "scanned":
      return (
        <p className="reading__scanned" {...target}>
          <span>{t("previewScanned", { count: item.last - item.first + 1, first: item.first, last: item.last })}</span>
          <Mark text={marks.scanned} />
        </p>
      );
    case "picture":
      return (
        <p className="reading__picture" {...target}>
          <span className="reading__picbox">
            <span className="visually-hidden">{t("pictureRow")} </span>
            <span dir="auto">{item.text}</span>
          </span>
          <Mark text={marks.picture} />
        </p>
      );
    case "heading": {
      const Heading = HEADINGS[Math.min(item.level, HEADINGS.length) - 1];
      return (
        <Heading className={`reading__h reading__h--${Math.min(item.level, 3)}`} dir="auto" {...target}>
          {item.text}
        </Heading>
      );
    }
    case "quote":
      return (
        <blockquote dir="auto" {...target}>
          <p>{item.text}</p>
        </blockquote>
      );
    case "list":
      return (
        <ul className="reading__list" {...target}>
          {item.items.map((entry, i) => (
            <li key={i} data-level={Math.min(entry.level, 4)} dir="auto">
              {entry.text}
            </li>
          ))}
        </ul>
      );
    case "code":
      return (
        <pre dir="ltr" {...target}>
          <code>{item.text}</code>
        </pre>
      );
    case "table":
      return (
        <div ref={table} className="reading__table" {...target} {...(scrolls && { role: "group", "aria-label": t("table"), tabIndex: 0 })}>
          <table>
            <tbody>
              {item.rows.map((row, r) => (
                <tr key={r}>
                  {row.map((cell, c) => (
                    <td key={c} dir="auto">
                      {cell}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    default:
      return (
        <p dir="auto" {...target}>
          {item.text}
        </p>
      );
  }
}

export function DocumentPreview({ blocks, text, marks = {} }: { blocks: PreviewBlock[]; text: string; marks?: ReadingMarks }) {
  const t = useT();
  const items = readingItems(blocks);
  if (items.length === 0 && text === "") return null;
  return (
    <section className="document-preview" aria-label={t("documentTextPreview")} tabIndex={0}>
      {items.length === 0 ? (
        <p className="reading__plain" dir="auto">
          {text}
        </p>
      ) : (
        items.map((item, i) => <ReadingBlock key={i} item={item} marks={marks} index={i} />)
      )}
    </section>
  );
}
