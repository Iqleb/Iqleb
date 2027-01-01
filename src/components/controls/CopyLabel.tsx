import { useT } from "../../hooks/useI18n";

export function CopyLabel({ copied, children }: { copied: boolean; children: string }) {
  const t = useT();
  return (
    <span className="bar__swap">
      <span data-off={copied ? "" : undefined} aria-hidden={copied || undefined}>
        {children}
      </span>
      <span data-off={copied ? undefined : ""} aria-hidden={!copied || undefined}>
        {t("copied")}
      </span>
    </span>
  );
}
