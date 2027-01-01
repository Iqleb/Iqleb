import { useT } from "../../hooks/useI18n";
import type { ShownSetting } from "../../settingsRegistry";

export function WhyFooter({ row }: { row: ShownSetting | null }) {
  const t = useT();
  return (
    <p className="inspect__why" aria-live="off">
      {row ? (
        <>
          <strong>{t(row.label)}</strong>
          <span>{t(row.why)}</span>
          {row.flags.map((flag) => (
            <code key={flag} dir="ltr">
              {flag}
            </code>
          ))}
        </>
      ) : (
        t("inspectWhyHint")
      )}
    </p>
  );
}
