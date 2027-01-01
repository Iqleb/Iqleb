import type { TKey, Translator } from "../../i18n";
import type { UiType } from "../../ipc.generated";

export const TYPE_KEYS: Readonly<Record<UiType, TKey>> = {
  integer: "columnTypeInteger",
  float: "columnTypeFloat",
  string: "columnTypeString",
  boolean: "columnTypeBoolean",
  timestamp: "columnTypeTimestamp",
  date: "columnTypeDate",
  binary: "columnTypeBinary",
  nested: "columnTypeNested",
};

export const TYPE_ICONS: Readonly<Record<UiType, string>> = {
  integer: "integer",
  float: "float",
  string: "text",
  boolean: "boolean",
  timestamp: "timestamp",
  date: "date",
  binary: "binary",
  nested: "nested",
};

export function columnTypeLabel(type: string, t: Translator): string {
  const key = TYPE_KEYS[type as UiType];
  return key === undefined ? type : t(key);
}
