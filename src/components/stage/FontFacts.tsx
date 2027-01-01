import { useT } from "../../hooks/useI18n";
import type { FontInspection } from "../../ipc.generated";
import { displayName } from "../../names";
import { formatNumber } from "../../numbers";
import { FactList, Ltr, Untrusted } from "./FactList";
import { KeyValueFacts, type FactRow } from "./KeyValueFacts";

export const isCollection = (font: FontInspection): boolean => font.memberFonts !== undefined && font.memberFonts.length > 0;

export function FontFacts({ font, name }: { font: FontInspection; name: string }) {
  const t = useT();
  if (font.memberFonts !== undefined && font.memberFonts.length > 0) {
    return (
      <FactList
        label={t("previewOf", { name })}
        marked
        columns={[t("colFont"), t("fontStyle"), t("fontOutlines"), t("fontGlyphs")]}
        numbers={[3]}
        rows={font.memberFonts.map((member) => [
          member.family === undefined ? "" : <Untrusted text={displayName(member.family)} />,
          member.style === undefined ? "" : <Untrusted text={displayName(member.style)} />,
          <Ltr>{member.outlines}</Ltr>,
          member.glyphCount === undefined ? "" : formatNumber(t.lang, member.glyphCount),
        ])}
      />
    );
  }
  const rows: FactRow[] = [];
  if (font.family !== undefined) rows.push({ label: t("fontFamily"), value: <Untrusted text={displayName(font.family)} /> });
  if (font.style !== undefined) rows.push({ label: t("fontStyle"), value: <Untrusted text={displayName(font.style)} /> });
  rows.push({ label: t("fontOutlines"), value: <Ltr>{font.outlines}</Ltr> });
  if (font.glyphCount !== undefined) rows.push({ label: t("fontGlyphs"), value: formatNumber(t.lang, font.glyphCount) });
  if (font.variable) rows.push({ label: t("fontVariable"), value: t("fontVariableYes") });
  return <KeyValueFacts label={t("factsOf", { name })} rows={rows} />;
}
