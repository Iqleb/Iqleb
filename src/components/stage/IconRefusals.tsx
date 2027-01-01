import { useT } from "../../hooks/useI18n";
import { formatShortName, type IconRefusal } from "../../formats";
import { shownName } from "../../shownName";
import { pixelSize } from "../../stageFacts";

export function IconRefusals({ refusals }: { refusals: readonly IconRefusal[] }) {
  const t = useT();
  return (
    <>
      {refusals.map(({ target, path, fit }) => (
        <p className="muted" key={target}>
          {t("iconTargetRefused", {
            format: formatShortName(target, t),
            name: shownName(path, t),
            pixels: pixelSize(fit, t),
            allowed: t(target === "ico" ? "iconAllowedIco" : "iconAllowedIcns"),
          })}
        </p>
      ))}
    </>
  );
}
