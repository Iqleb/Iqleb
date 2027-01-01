import { useT } from "../../hooks/useI18n";

export function BetaBadge() {
  const t = useT();
  return (
    <span className="badge" data-tone="beta">
      <span aria-hidden="true">{t("betaBadge")}</span>
      <span className="visually-hidden">{t("betaBadgeLabel")}</span>
    </span>
  );
}
