import { useT } from "../../hooks/useI18n";
import type { CuePreview } from "../../ipc.generated";
import { FactList, Ltr, Untrusted } from "./FactList";

export function cueClock(ms: number): string {
  const pad = (n: number, width = 2) => String(n).padStart(width, "0");
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 3600)}:${pad(Math.floor((seconds % 3600) / 60))}:${pad(seconds % 60)}.${pad(ms % 1000, 3)}`;
}

export function CueList({ cues, name }: { cues: CuePreview[]; name: string }) {
  const t = useT();
  return (
    <FactList
      label={t("previewOf", { name })}
      columns={[t("colStart"), t("colEnd"), t("colText")]}
      rows={cues.map((cue) => [
        <Ltr>{cueClock(cue.startMs)}</Ltr>,
        <Ltr>{cueClock(cue.endMs)}</Ltr>,
        <Untrusted text={cue.text} italic={cue.italic} />,
      ])}
    />
  );
}
