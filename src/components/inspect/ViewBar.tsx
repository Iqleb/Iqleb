import { useMemo, useState } from "react";
import { useT } from "../../hooks/useI18n";
import { useWrittenSample, type WrittenRequest } from "../../hooks/useWrittenSample";
import { Segmented } from "./Segmented";
import type { PictureView } from "../stage/PicturePair";
import { differences, type Differences, type Sample } from "./differences";
import { VIEW_LABELS, type FamilyView } from "./views";

type TableView = "stored" | "written" | "differences";
type TableReading = "choice" | "allText" | "fileTypes";
type TableViews = {
  view: TableView;
  setView: (view: TableView) => void;
  status: "loading" | "failed" | "ready" | null;
  written: Sample | null;
  diff: Differences | null;
};

export function useTableViews(request: WrittenRequest | null): TableViews {
  const reading = useWrittenSample(request);
  const written = reading?.status === "ready" ? reading.sample : null;
  const stored = request?.stored;
  const diff = useMemo(() => (stored && written ? differences(stored, written) : null), [stored, written]);
  const [chosen, setView] = useState<TableView>("stored");
  const view = written === null ? "stored" : chosen;
  if (view !== chosen) setView(view);
  return { view, setView, status: reading?.status ?? null, written, diff };
}

export function ViewBar({ reading, views }: { reading: TableReading; views: TableViews }) {
  const t = useT();
  if (reading !== "choice") {
    return (
      <div className="viewbar">
        <span className="viewbar__status">{t(reading === "allText" ? "viewAllText" : "typesSetByFile")}</span>
      </div>
    );
  }
  const differ = views.diff?.total ?? 0;
  const items = [
    { value: "stored" as const, label: t("viewStored") },
    ...(views.status === "failed"
      ? []
      : [{ value: "written" as const, label: t("viewWritten"), unavailable: views.status === "ready" ? undefined : t("viewWrittenReading") }]),
    ...(differ > 0 ? [{ value: "differences" as const, label: t("viewDifferences") }] : []),
  ];
  return (
    <div className="viewbar">
      {items.length > 1 && <Segmented label={t("viewLabel")} items={items} value={views.view} onChange={views.setView} />}
      <span className="viewbar__status" data-differ={differ > 0 ? differ : undefined}>
        {views.status === "failed"
          ? t("viewWrittenFailed")
          : views.status !== "ready"
            ? t("viewWrittenReading")
            : differ > 0
              ? t("viewDiffer", { count: differ })
              : t("viewSame")}
      </span>
    </div>
  );
}

export function PictureViewBar({ view, setView }: { view: PictureView; setView: (view: PictureView) => void }) {
  const t = useT();
  return (
    <div className="viewbar">
      <Segmented
        label={t("viewLabel")}
        items={[
          { value: "result" as const, label: t("pictureViewResult") },
          { value: "original" as const, label: t("pictureViewOriginal") },
          { value: "both" as const, label: t("pictureViewBoth") },
        ]}
        value={view}
        onChange={setView}
      />
    </div>
  );
}

export function FamilyViewBar({
  views,
  view,
  setView,
}: {
  views: readonly FamilyView[];
  view: FamilyView | null;
  setView: (view: FamilyView) => void;
}) {
  const t = useT();
  if (views.length < 2 || view === null) return null;
  return (
    <div className="viewbar">
      <Segmented label={t("viewLabel")} items={views.map((value) => ({ value, label: t(VIEW_LABELS[value]) }))} value={view} onChange={setView} />
      <span className="viewbar__status">{t("viewNothingChanges")}</span>
    </div>
  );
}
