import type { ReactNode, Ref } from "react";
import { useCut } from "../../hooks/useCut";
import { useT } from "../../hooks/useI18n";
import { useBinding } from "../../hooks/useKeymap";
import { errorBody, type TKey } from "../../i18n";
import type { AppError } from "../../ipc.generated";
import { formatDate } from "../../numbers";
import { appInfo, platform } from "../../platform";
import type { StatusWord } from "../../status";
import { Tooltip } from "../controls/Tooltip";

const WORDS: Record<StatusWord, [word: TKey, title: TKey]> = {
  ready: ["statusReady", "statusReadyTitle"],
  reading: ["statusReading", "statusReadingTitle"],
  converting: ["statusConverting", "statusConvertingTitle"],
  checking: ["statusChecking", "checkingFileNote"],
  done: ["statusDone", "statusDoneTitle"],
  stopped: ["statusStopped", "statusStoppedTitle"],
  failed: ["statusFailed", "statusFailedTitle"],
};

export type KeptAside = { path: string; onDismiss: () => void };
export type NotSaved = { error: AppError; onDismiss: () => void };

function Note({ role, onDismiss, children }: { role?: "alert"; onDismiss: () => void; children: ReactNode }) {
  const t = useT();
  return (
    <div className="status__kept">
      <span className="icon icon--warning" aria-hidden="true" />
      <p role={role}>
        <span className="visually-hidden">{t("warningPrefix")} </span>
        {children}
      </p>
      <button
        type="button"
        className="status__item"
        onClick={(e) => {
          e.currentTarget.closest("footer")?.querySelector<HTMLElement>(".status__toggle")?.focus();
          onDismiss();
        }}
      >
        {t("dismiss")}
      </button>
    </div>
  );
}

export function StatusLine({
  word,
  refused,
  title,
  keptAside,
  notSaved,
  onAbout,
  outdated,
  terminal,
}: {
  word: StatusWord;
  refused?: string | null;
  title?: string | null;
  keptAside?: KeptAside | null;
  notSaved?: NotSaved | null;
  onAbout: (opener: HTMLElement) => void;
  outdated?: boolean;
  terminal?: { open: boolean; onToggle: () => void; buttonRef?: Ref<HTMLButtonElement> };
}) {
  const t = useT();
  const toggle = useBinding("toggleTerminal");
  const [state, cut] = useCut<HTMLSpanElement>();
  const info = appInfo();
  const released = info?.releaseDate
    ? t("statusVersionReleased", { version: info.version, date: formatDate(t.lang, info.releaseDate) })
    : t("statusVersion", { version: info?.version ?? "" });
  const version = outdated ? t("statusVersionOld", { label: released }) : released;
  return (
    <footer className="status" data-region="status" aria-label={t("statusLabel")}>
      {keptAside && <Note onDismiss={keptAside.onDismiss}>{t("settingsKeptAside", { path: keptAside.path })}</Note>}
      {notSaved && (
        <Note role="alert" onDismiss={notSaved.onDismiss}>
          {t("settingsNotSaved")} {errorBody(t, notSaved.error)}
        </Note>
      )}
      <Tooltip label={refused ?? title ?? t(WORDS[word][1])}>
        <span ref={state} className="status__item" data-status={word} tabIndex={cut ? 0 : undefined}>
          {refused ?? t(WORDS[word][0])}
        </span>
      </Tooltip>
      <span className="status__gap" />
      {terminal && (
        <Tooltip label={t(terminal.open ? "terminalHide" : "terminalShow")}>
          <button
            ref={terminal.buttonRef}
            type="button"
            className="status__item status__toggle"
            aria-pressed={terminal.open}
            onClick={terminal.onToggle}
            {...toggle}
          >
            <span className="icon icon--terminal-2" aria-hidden="true" />
            {t("terminal")}
          </button>
        </Tooltip>
      )}
      <Tooltip label={t("statusRunsOnTitle")}>
        <span className="status__item" tabIndex={0}>
          <span className="icon icon--device-desktop" aria-hidden="true" />
          {t(platform() === "windows" ? "statusRunsOn" : "statusRunsOnLinux")}
          <span className="visually-hidden">{t("statusRunsOnTitle")}</span>
        </span>
      </Tooltip>
      {info && (
        <Tooltip label={version}>
          <button
            type="button"
            className="status__item status__version"
            aria-label={version}
            onClick={(e) => onAbout(e.currentTarget)}
          >
            {outdated && <span className="icon icon--info-circle" aria-hidden="true" />}
            <span dir="ltr">{info.version}</span>
          </button>
        </Tooltip>
      )}
    </footer>
  );
}
