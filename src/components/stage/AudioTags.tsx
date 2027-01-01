import { useT } from "../../hooks/useI18n";
import type { AudioInspection } from "../../ipc.generated";
import { displayName } from "../../names";
import { formatBytes } from "../../state";
import { COVER_FIELD, isKnownTag, tagName } from "../../tagNames";
import { Untrusted } from "./FactList";
import { KeyValueFacts, type FactRow } from "./KeyValueFacts";

export function AudioTags({ audio, name, leftOut }: { audio: AudioInspection; name: string; leftOut: string[] }) {
  const t = useT();
  if (audio.tags === undefined && audio.coverBytes === undefined) return null;
  const rows: FactRow[] = (audio.tags ?? []).map((tag) => ({
    label: tagName(tag.field, t),
    plain: !isKnownTag(tag.field),
    value: <Untrusted text={displayName(tag.value)} />,
    leftOut: leftOut.includes(tag.field),
  }));
  if (audio.coverBytes !== undefined) {
    rows.push({ label: tagName(COVER_FIELD, t), value: formatBytes(audio.coverBytes, t.lang), leftOut: leftOut.includes(COVER_FIELD) });
  }
  return <KeyValueFacts label={t("tagsOf", { name })} rows={rows} />;
}
