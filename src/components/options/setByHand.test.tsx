import { cleanup, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, expect, it } from "vitest";
import { makeTranslator } from "../../i18n";
import type { SettingId } from "../../settingsRegistry";
import { DEFAULT_AUDIO_OPTIONS, DEFAULT_PDF_OPTIONS } from "../../state";
import { movie } from "../../testing/stageFixtures";
import { DEFAULT_VIDEO_SELECTION } from "../../video";
import { AdvancedOptions } from "./AdvancedOptions";
import { AudioOptions } from "./AudioOptions";
import { ImageOptions } from "./ImageOptions";
import { PdfOptions } from "./PdfOptions";
import { RowsContext } from "./SettingRow";
import { VideoOptions } from "./VideoOptions";

afterEach(cleanup);

const none = () => {};
const open = { setOptions: none };
const picture = { quality: 80, lossless: false, stripMetadata: true };
const [film, sound] = movie().streams;
const video = movie({ streams: [film, { ...film, index: 2 }, sound, { ...sound, index: 3 }] });

const SETTINGS: [ReactElement, SettingId[]][] = [
  [<AdvancedOptions {...open} codec="zstd" setCodec={none} zstdLevel="3" setZstdLevel={none} rowGroupSize="5000" setRowGroupSize={none} />, ["codec", "zstdLevel", "rowGroupSize"]],
  [<AudioOptions {...open} controls={["sampleRate", "channels", "flacLevel", "quality", "auEncoding"]} options={DEFAULT_AUDIO_OPTIONS} />, ["sampleRate", "channels", "flacLevel", "audioQuality", "auEncoding"]],
  [<ImageOptions {...open} target="jpg" options={picture} />, ["quality"]],
  [<ImageOptions {...open} target="png" options={picture} />, ["pngPreset", "lossless"]],
  [<PdfOptions {...open} options={DEFAULT_PDF_OPTIONS} tables sheets />, ["pageSize", "margin", "orientation", "repeatHeader", "pdfSheets"]],
  [<VideoOptions video={video} planned selection={DEFAULT_VIDEO_SELECTION} setSelection={none} />, ["videoStream", "audioStream"]],
];

it.each(SETTINGS.flatMap(([options, ids]) => ids.map((id) => [id, options] as const)))("says in the name of the %s setting that it was set by hand", (id, options) => {
  render(<RowsContext.Provider value={{ only: [id], set: [id] }}>{options}</RowsContext.Provider>);
  const name = new RegExp(`\\S${makeTranslator("en")("setByYou")}$`);
  expect(["checkbox", "combobox", "slider", "spinbutton", "textbox"].flatMap((role) => screen.queryAllByRole(role, { name }))).toHaveLength(1);
});
