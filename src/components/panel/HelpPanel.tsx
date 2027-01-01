import { Fragment, useId, type ReactNode } from "react";
import { TARGETS, formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import type { TKey, Translator } from "../../i18n";
import { appInfo, platform, type Platform } from "../../platform";
import { TabList } from "../controls/TabList";
import { EndPanel } from "./EndPanel";
import { PanelPage } from "./PanelPage";

export const HELP_TABS = ["start", "cli", "formats"] as const;
export type HelpTab = (typeof HELP_TABS)[number];

const TAB_KEYS: Record<HelpTab, TKey> = { start: "helpTabStart", cli: "helpTabCli", formats: "helpTabFormats" };
const CLI_DOWNLOADS: Record<Platform, string> = {
  windows: "iqleb-cli-x64.exe",
  linux: "iqleb-cli-x64.tar.gz",
  macos: "iqleb-cli-macos-universal.tar.gz",
};

const STEPS: readonly (readonly [TKey, TKey])[] = [
  ["helpOpenTitle", "helpOpenBody"],
  ["helpCheckTitle", "helpCheckBody"],
  ["helpConvertTitle", "helpConvertBody"],
];

export function formatRows(t: Translator): { format: string; from: string; to: string[] }[] {
  return Object.entries(TARGETS)
    .map(([format, targets]) => ({
      format,
      from: formatShortName(format, t),
      to: targets.map((target) => formatShortName(target, t)),
    }))
    .sort((a, b) => a.from.localeCompare(b.from, "en") || a.format.localeCompare(b.format, "en"));
}

function Topic({ title, children }: { title: TKey; children: ReactNode }) {
  const t = useT();
  return (
    <section className="help__topic">
      <h3>{t(title)}</h3>
      {children}
    </section>
  );
}

function Place({ icon, title, body, onOpen }: { icon: string; title: TKey; body: TKey; onOpen: () => void }) {
  const t = useT();
  return (
    <button type="button" className="setnav__row help__row" onClick={onOpen}>
      <span className={`icon icon--${icon}`} aria-hidden="true" />
      <span className="help__place">
        <span>{t(title)}</span>
        <span className="setnav__value">{t(body)}</span>
      </span>
      <span className="icon icon--chevron-right" aria-hidden="true" />
    </button>
  );
}

export function HelpPanel({
  tab,
  onTab,
  onClose,
  onSearch,
  onTerminal,
  onSettings,
}: {
  tab: HelpTab;
  onTab: (tab: HelpTab) => void;
  onClose: () => void;
  onSearch: () => void;
  onTerminal: () => void;
  onSettings: (page: "keyboard" | "about") => void;
}) {
  const t = useT();
  const id = useId();
  return (
    <EndPanel label={t("helpTitle")}>
      <PanelPage title={t("helpTitle")} closeLabel={t("helpClose")} onClose={onClose} focus="tab">
        <TabList
          id={id}
          label={t("helpTopics")}
          items={HELP_TABS.map((name) => ({ value: name, label: t(TAB_KEYS[name]) }))}
          value={tab}
          onChange={onTab}
        />
        <div id={`${id}-panel`} className="help" role="tabpanel" tabIndex={0} aria-labelledby={`${id}-${tab}`} data-help={tab}>
          {tab === "start" && (
            <>
              <ol className="help__steps">
                {STEPS.map(([title, body]) => (
                  <li key={title}>
                    <p>
                      <strong>{t(title)}</strong> {t(body)}
                    </p>
                  </li>
                ))}
              </ol>
              <nav className="setnav" aria-label={t("helpPlaces")}>
                <Place icon="search" title="helpSearchTitle" body="helpSearchBody" onOpen={onSearch} />
                <Place icon="keyboard" title="helpKeysTitle" body="helpKeysBody" onOpen={() => onSettings("keyboard")} />
                <Place icon="terminal-2" title="terminal" body="helpTerminalBody" onOpen={onTerminal} />
                <Place icon="info" title="aboutTitle" body="helpAboutBody" onOpen={() => onSettings("about")} />
              </nav>
              <Topic title="helpNeverTitle">
                <p>{t("helpNeverBody").replaceAll(" ", "\u00a0").replaceAll("·\u00a0", "· ")}</p>
              </Topic>
            </>
          )}
          {tab === "cli" && (
            <>
              <Topic title="helpCliConvertTitle">
                <p>{t("helpCliConvertBody")}</p>
                <code className="help__command">iqleb convert orders.csv --to parquet</code>
              </Topic>
              <Topic title="helpStatsTitle">
                <p>{t("helpStatsBody")}</p>
                <code className="help__command">iqleb inspect orders.csv</code>
              </Topic>
              <p className="help__where">
                {appInfo()?.cliInstalled
                  ? t("helpCliInstalled")
                  : platform() === "macos"
                    ? t("helpCliInApp")
                    : t("helpCliDownload", { file: CLI_DOWNLOADS[platform()] })}
              </p>
            </>
          )}
          {tab === "formats" && (
            <>
              <p className="help__where">{t("helpFormatsLead")}</p>
              <table className="formats">
                <thead>
                  <tr>
                    <th scope="col">{t("routesFrom")}</th>
                    <th scope="col">{t("routesTo")}</th>
                  </tr>
                </thead>
                <tbody>
                  {formatRows(t).map((row) => (
                    <tr key={row.format} data-format={row.format}>
                      <th scope="row">
                        <bdi>{row.from}</bdi>
                      </th>
                      <td>
                        {row.to.map((name, index) => (
                          <Fragment key={name}>
                            {index > 0 && t("listSeparator")}
                            <bdi>{name}</bdi>
                          </Fragment>
                        ))}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </div>
      </PanelPage>
    </EndPanel>
  );
}
