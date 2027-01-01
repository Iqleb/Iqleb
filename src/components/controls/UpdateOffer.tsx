import { invoke } from "@tauri-apps/api/core";
import { useT } from "../../hooks/useI18n";
import { COMMAND_OPEN_UPDATE_PAGE } from "../../ipc.generated";
import { updatePageUrl, type Offer } from "../../updateOffer";
import { UpdateCheck } from "./UpdateCheck";

export function UpdateOffer({ offer, className }: { offer: Offer | null; className?: string }) {
  const t = useT();
  const url = updatePageUrl();
  if (!offer || !url) return null;
  const { extension } = offer;
  return (
    <UpdateCheck
      url={extension ? `${url}&ext=${extension}` : url}
      onConfirm={() => invoke(COMMAND_OPEN_UPDATE_PAGE, extension ? { extension } : undefined)}
      label={extension && t("updateCheckSupports", { extension })}
      className={className ? `updatecheck__offer ${className}` : "updatecheck__offer"}
    />
  );
}
