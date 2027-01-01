import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useRef, useState } from "react";
import type { UnsupportedReason } from "../../formats.generated";
import { useT } from "../../hooks/useI18n";
import { REASON_KEYS } from "../../i18n";
import { COMMAND_FILE_SIZES } from "../../ipc.generated";
import { displayName } from "../../names";
import { platform } from "../../platform";
import { formatBytes } from "../../state";
import { unsupportedOffer } from "../../updateOffer";
import { UpdateOffer } from "../controls/UpdateOffer";
import { StageHeader } from "./StageHeader";

export type Refusal = { name: string; path?: string; format: string; reason: UnsupportedReason; addon: boolean };

const addonKey = (format: string) => (platform() !== "macos" ? "refusalAddon" : format === "HEIC" ? "refusalAddonMacHeic" : "refusalAddonMac");

const QUIET = "data-quiet-focus";
let byPointer = true;
document.addEventListener("pointerdown", () => { byPointer = true; }, true);
document.addEventListener("keydown", () => { byPointer = false; }, true);

export function RefusalBlock({ refusal, onOpen }: { refusal: Refusal; onOpen: () => void }) {
  const t = useT();
  const title = useId();
  const another = useRef<HTMLButtonElement>(null);
  const { path } = refusal;
  const [size, setSize] = useState<{ path: string; bytes: number } | null>(null);
  useEffect(() => {
    if (!path) return;
    let live = true;
    invoke<(number | null)[]>(COMMAND_FILE_SIZES, { paths: [path] })
      .then((found) => {
        const bytes = Array.isArray(found) ? found[0] : null;
        if (live && typeof bytes === "number") setSize({ path, bytes });
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [path]);
  useEffect(() => {
    const active = document.activeElement;
    const button = another.current;
    if (!button || (active && active !== document.body && document.contains(active))) return;
    if (byPointer) {
      button.setAttribute(QUIET, "");
      button.addEventListener("blur", () => button.removeAttribute(QUIET), { once: true });
    }
    button.focus();
  }, [refusal.name, path]);
  const name = displayName(refusal.name);
  const facts = [refusal.format, ...(size && size.path === path ? [formatBytes(size.bytes, t.lang)] : [])];
  return (
    <section className="panel filestage" aria-label={name}>
      <StageHeader name={name} facts={facts} />
      <div className="refusal" role="status" aria-labelledby={title} data-reason={refusal.reason}>
        <span className="icon icon--file-off" aria-hidden="true" />
        <h2 id={title}>{t("refusalTitle", { format: refusal.format })}</h2>
        <p>{t(REASON_KEYS[refusal.reason], { format: refusal.format })}</p>
        {refusal.addon && <p data-refusal="missing-addon">{t(addonKey(refusal.format), { format: refusal.format })}</p>}
        <button ref={another} type="button" className="primary" data-focus="start" onClick={onOpen}>
          {t("chooseAnother")}
        </button>
        <UpdateOffer offer={unsupportedOffer(refusal.name)} />
      </div>
    </section>
  );
}
