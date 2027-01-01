import { useContext, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useT } from "../../hooks/useI18n";
import { InspectContext } from "../../hooks/useInspect";
import { useBinding } from "../../hooks/useKeymap";
import type { DesktopInspection } from "../../ipc.generated";
import type { Message } from "../../messages";
import { TabList } from "../controls/TabList";
import { Tooltip } from "../controls/Tooltip";
import { ChangesTab } from "./ChangesTab";
import { FileTab } from "./FileTab";
import { SettingsTab, type SettingsLevel, type SettingsView } from "./SettingsTab";

const INSPECT_TABS = ["settings", "changes", "file"] as const;
type InspectTab = (typeof INSPECT_TABS)[number];

export function InspectPanel({
  path,
  info,
  messages,
  done,
  settings,
}: {
  path: string;
  info: DesktopInspection | null;
  messages: readonly Message[];
  done: boolean;
  settings: SettingsView | null;
}) {
  const t = useT();
  const id = useId();
  const inspect = useContext(InspectContext);
  const closeKey = useBinding("closePanel");
  const [chosen, setTab] = useState<InspectTab>("settings");
  const opening = info ? "everyday" : "all";
  const [level, setLevel] = useState<SettingsLevel>(opening);
  const [find, setFind] = useState("");
  const [asked, setAsked] = useState(inspect?.ask ?? null);
  const [shownPath, setShownPath] = useState(path);
  const host = inspect?.open ? inspect.host : null;
  const ask = inspect?.ask ?? null;
  if (shownPath !== path) {
    setShownPath(path);
    setTab("settings");
    setLevel(opening);
  }
  if (ask !== asked) {
    setAsked(ask);
    if (ask) {
      setTab("settings");
      setFind("");
      if (ask.level) setLevel(ask.level);
    }
  }
  const tab = chosen === "settings" && !settings ? "changes" : chosen;
  const dismiss = useRef(inspect?.close);
  dismiss.current = inspect?.close;
  const mounted = useRef({ host, ask });
  const selected = () => document.getElementById(`${id}-${tab}`);
  useLayoutEffect(() => () => dismiss.current?.(false), [path]);
  useEffect(() => {
    if (!host) return setFind("");
    const body = document.getElementById(`${id}-panel`);
    const row = ask?.row && body?.querySelector<HTMLElement>(`[data-setting="${ask.row}"] :is(select, input)`);
    if (host !== mounted.current.host || ask !== mounted.current.ask) {
      if (row) row.focus();
      else if (!ask?.quiet) selected()?.focus();
    }
    if (ask?.group) body?.querySelector<HTMLElement>(`[data-group="${ask.group}"] > h3`)?.scrollIntoView?.({ block: "nearest" });
  }, [host, ask]);
  if (!inspect || !host) return null;
  const onlyText = tab === "file" || (tab === "changes" && !messages.some(({ action, choices }) => action || choices));
  const labels: Record<InspectTab, string> = {
    settings: t("settings"),
    changes: messages.length > 0 ? t("inspectChangesCount", { number: messages.length }) : t("inspectChanges"),
    file: t("inspectFile"),
  };
  return createPortal(
    <>
      <header className="endpanel__head inspect__head">
        <TabList
          id={id}
          label={t("inspectTabs")}
          items={INSPECT_TABS.filter((value) => (value === "settings" ? settings : info)).map((value) => ({ value, label: labels[value] }))}
          value={tab}
          onChange={setTab}
        />
        <Tooltip label={t("inspectClose")}>
          <button type="button" className="iconbtn" aria-label={t("inspectClose")} onClick={() => inspect.close(true)} {...closeKey}>
            <span className="icon icon--x" aria-hidden="true" />
          </button>
        </Tooltip>
      </header>
      <div id={`${id}-panel`} className="endpanel__body inspect__body" role="tabpanel" tabIndex={onlyText ? 0 : undefined} aria-labelledby={`${id}-${tab}`} data-inspect={tab}>
        {tab === "settings" && settings ? (
          <SettingsTab {...settings} level={level} onLevel={setLevel} find={find} onFind={setFind} />
        ) : tab === "changes" ? (
          <ChangesTab
            messages={messages}
            done={done}
            act={(run) => {
              selected()?.focus();
              run();
            }}
          />
        ) : (
          info && <FileTab path={path} info={info} />
        )}
      </div>
    </>,
    host,
  );
}
