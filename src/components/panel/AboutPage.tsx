import { invoke } from "@tauri-apps/api/core";
import { useT } from "../../hooks/useI18n";
import type { TKey } from "../../i18n";
import { COMMAND_OPEN_UPDATE_PAGE, type InstallKind } from "../../ipc.generated";
import { formatDate } from "../../numbers";
import { appInfo } from "../../platform";
import { updatePageUrl } from "../../updateOffer";
import { UpdateCheck } from "../controls/UpdateCheck";
import { Logo } from "../shell/Logo";

const OFL = "SIL Open Font License 1.1";

const NOTICES = [
  ["Inter", "Copyright 2016 The Inter Project Authors", OFL],
  ["Readex Pro", "Copyright 2019 The Readex Pro Project Authors", OFL],
  ["Roboto Mono", "Copyright 2015 The Roboto Mono Project Authors", OFL],
  ["Tabler Icons", "Copyright (c) 2020-2026 Paweł Kuna", "MIT License"],
  ["Apple Lossless Audio Codec decoder and encoder", "Copyright (c) 2011 Apple Inc.", "Apache License 2.0"],
];

const UPDATE_STEPS: Partial<Record<InstallKind, TKey>> = {
  "windows-installer": "aboutUpdateInstaller",
  "windows-zip": "aboutUpdateZip",
  deb: "aboutUpdateDeb",
};

export function AboutPage({ onNotices, onDismissBuildAge }: { onNotices: () => void; onDismissBuildAge?: () => void }) {
  const t = useT();
  const info = appInfo();
  const isStore = info?.installKind === "microsoft-store";
  const step = info && UPDATE_STEPS[info.installKind];
  const updateUrl = updatePageUrl();
  return (
    <>
      <div className="about about__brand">
        <Logo size={20} />
        <div>
          <p className="about__name">
            Iqleb{info && ` ${info.version}`} <span lang="ar">إقلب</span>
          </p>
          {info?.releaseDate && <p className="muted">{t("aboutReleased", { date: formatDate(t.lang, info.releaseDate) })}</p>}
        </div>
      </div>
      <section className="about" data-about="update">
        <h3>{t("aboutUpdateTitle")}</h3>
        {isStore ? (
          <p>{t("aboutUpdateStore")}</p>
        ) : (
          <>
            <p>
              {t("aboutUpdate")}
              {step && ` ${t(step)}`}
            </p>
            {updateUrl && (
              <>
                {onDismissBuildAge && <p className="about__stale">{t("aboutBuildAge")}</p>}
                <div className="about__actions">
                  <UpdateCheck url={updateUrl} onConfirm={() => invoke(COMMAND_OPEN_UPDATE_PAGE)} />
                  {onDismissBuildAge && (
                    <button
                      type="button"
                      className="small"
                      onClick={(e) => {
                        e.currentTarget.parentElement?.querySelector("button")?.focus();
                        onDismissBuildAge();
                      }}
                    >
                      {t("aboutBuildAgeDismiss")}
                    </button>
                  )}
                </div>
              </>
            )}
          </>
        )}
      </section>
      <section className="about">
        <h3>{t("details")}</h3>
        <dl className="about__facts">
          {info && (
            <>
              <dt>{t("aboutBuild")}</dt>
              <dd className="about__build">{[info.version, info.arch, info.commit].filter(Boolean).join(" · ")}</dd>
              <dt>{t("aboutPublisher")}</dt>
              <dd>{info.publisher ? t("aboutSigned", { publisher: info.publisher }) : t("aboutNotSigned")}</dd>
            </>
          )}
          <dt>{t("aboutLicenseLabel")}</dt>
          <dd>{t("aboutLicense")}</dd>
          <dt>{t("aboutPrivacy")}</dt>
          <dd>{t("aboutOffline")}</dd>
          <dt>{t("aboutStreams")}</dt>
          <dd>{t("aboutCopyOnly")}</dd>
        </dl>
      </section>
      <section className="about">
        <h3>{t("aboutNotices")}</h3>
        <p>{t("aboutNoticesLead")}</p>
        <ul className="about__notices">
          {NOTICES.map(([name, copyright, license]) => (
            <li key={name} lang="en">
              <strong>{name}</strong> · {copyright} · {license}
            </li>
          ))}
        </ul>
        <nav className="setnav" aria-label={t("aboutNotices")}>
          <button type="button" className="setnav__row" data-nav="notices" onClick={onNotices}>
            <span>{t("aboutNoticesOpen")}</span>
            <span className="setnav__value" />
            <span className="icon icon--chevron-right" aria-hidden="true" />
          </button>
        </nav>
      </section>
    </>
  );
}
