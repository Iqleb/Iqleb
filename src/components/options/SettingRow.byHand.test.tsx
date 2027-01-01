import { cleanup, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, expect, it } from "vitest";
import { makeTranslator } from "../../i18n";
import type { SettingId } from "../../settingsRegistry";
import { NO_DIALECT } from "../../state";
import { RowsContext } from "./SettingRow";
import { SvgSizeField } from "./SvgSizeField";
import { TextOptions } from "./TextOptions";

afterEach(cleanup);

const t = makeTranslator("en");
const none = () => {};
const picture = <SvgSizeField options={{ quality: 90, lossless: false, stripMetadata: true }} setOptions={none} />;
const text = (
  <TextOptions
    dialect={NO_DIALECT}
    apply={none}
    fixedWidths="optional"
    reading={{ delimiter: ";", delimiterSource: "detected", encoding: "UTF-8", encodingSource: "default" }}
  />
);

it.each<[SettingId, string, ReactElement]>([
  ["svgSize", t("svgSize"), picture],
  ["encoding", t("inputEncoding"), text],
  ["fixedWidths", t("fixedWidths"), text],
  ["separator", t("delimiter"), text],
  ["quote", t("quote"), text],
  ["escape", t("escape"), text],
  ["comment", t("comment"), text],
  ["firstLine", t("noHeader"), text],
  ["columnTypes", t("settingColumnTypes"), text],
])("says once, in the label of %s, that it was set by hand", (setting, name, field) => {
  render(<RowsContext.Provider value={{ only: [setting], set: [setting] }}>{field}</RowsContext.Provider>);
  const label = screen.getByLabelText(name + t("setByYou")).closest("label")!;
  expect(label.querySelector("span")!.textContent).toBe(`${name}${t("setByYou")}`);
  expect(label.textContent!.split(t("setByYou"))).toHaveLength(2);
});
