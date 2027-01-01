import { useT } from "../../hooks/useI18n";
import type { TKey } from "../../i18n";
import type { ModelInspection } from "../../ipc.generated";
import { LANGUAGES } from "../../locales";
import { formatNumber } from "../../numbers";
import { modelKeeps } from "../../stageFacts";
import { KeyValueFacts, type FactRow } from "./KeyValueFacts";

export function ModelFacts({ model, name, target }: { model: ModelInspection; name: string; target?: string }) {
  const t = useT();
  const { dateTag, capitalNouns } = LANGUAGES[t.lang];
  const list = (keys: TKey[]) =>
    new Intl.ListFormat(dateTag, { style: "long", type: "conjunction" }).format(
      keys.map((key, at) => (at === 0 || capitalNouns ? t(key) : t(key).toLocaleLowerCase(t.lang))),
    );
  const rows: FactRow[] = [
    { label: t("modelTriangles"), value: formatNumber(t.lang, model.triangles) },
    { label: t("modelVertices"), value: formatNumber(t.lang, model.vertices) },
    { label: t("modelGroups"), value: formatNumber(t.lang, model.groups) },
    { label: t("modelMaterials"), value: formatNumber(t.lang, model.materials) },
  ];
  const keeps = target === undefined ? null : modelKeeps(model, target);
  if (keeps && keeps.kept.length > 0) rows.push({ label: t("factKept"), value: list(keeps.kept) });
  if (keeps && keeps.leftOut.length > 0) rows.push({ label: t("factLeftOut"), value: list(keeps.leftOut) });
  if (keeps && model.polygonsTriangulated > 0) rows.push({ label: t("modelConverted"), value: t("modelTriangulated") });
  return <KeyValueFacts label={t("factsOf", { name })} rows={rows} />;
}
