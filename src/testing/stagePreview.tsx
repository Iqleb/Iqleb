import { render } from "@testing-library/react";
import type { Lang } from "../i18n";
import type { DesktopInspection } from "../ipc.generated";
import { DEFAULT_AUDIO_OPTIONS, type AudioOptions } from "../state";
import { Stage } from "./stagePanels";
import { StagePreview } from "../components/stage/StagePreview";

export function showPreview(
  info: DesktopInspection,
  over: { target?: string; audio?: AudioOptions; readBack?: "file" | "original"; lang?: Lang; name?: string } = {},
) {
  return render(
    <Stage lang={over.lang}>
      <StagePreview
        info={info}
        name={over.name ?? "clip.bin"}
        target={over.target ?? "pdf"}
        audio={over.audio ?? DEFAULT_AUDIO_OPTIONS}
        readBack={over.readBack}
      />
    </Stage>,
  );
}

export const gridRows = () =>
  [...document.querySelectorAll("table.grid tbody tr")].map((row) => [...row.children].slice(1).map((cell) => cell.textContent));

export const gridColumns = () =>
  [...document.querySelectorAll("table.grid thead th")].slice(1).map((cell) => cell.textContent);

export const captionItems = () =>
  [...document.querySelectorAll(".stagecap > span")].map((item) => item.textContent);

export const factPairs = () =>
  [...document.querySelectorAll("dl.kv > div")].map((row) => [
    row.querySelector("dt")!.textContent,
    row.querySelector("dd")!.firstChild?.textContent ?? "",
  ]);
