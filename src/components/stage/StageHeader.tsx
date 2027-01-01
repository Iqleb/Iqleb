import type { ReactNode } from "react";
import type { Family } from "../../ipc.generated";
import { HeaderTools, type HeaderToolsProps } from "./HeaderTools";

export const FAMILY_ICONS: Record<Family, string> = {
  tabular: "file-spreadsheet",
  image: "photo",
  document: "file-text",
  presentation: "presentation",
  audio: "music",
  video: "movie",
  subtitle: "badge-cc",
  archive: "file-zip",
  font: "typography",
  model: "box",
};

export function StageHeader({
  name,
  family,
  icon,
  facts,
  tools,
  children,
}: {
  name: string;
  family?: Family;
  icon?: string;
  facts: ReactNode[];
  tools?: HeaderToolsProps;
  children?: ReactNode;
}) {
  return (
    <div className="filehead">
      <div>
        <h2 className="filename">
          <span className={`icon icon--${icon ?? (family ? FAMILY_ICONS[family] : "file")}`} aria-hidden="true" />
          {name}
        </h2>
        <ul className="meta">
          {facts.map((fact, index) => (
            <li key={index}>{fact}</li>
          ))}
        </ul>
      </div>
      <HeaderTools {...tools}>{children}</HeaderTools>
    </div>
  );
}
