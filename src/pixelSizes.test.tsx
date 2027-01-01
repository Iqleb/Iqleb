import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { PictureOutline } from "./components/inspect/Outline";
import { VideoOptions } from "./components/options/VideoOptions";
import { IconRefusals } from "./components/stage/IconRefusals";
import { PicturePair } from "./components/stage/PicturePair";
import { VideoStreams } from "./components/stage/StreamList";
import { MESSAGES, makeTranslator, type Lang } from "./i18n";
import { metaItems } from "./stageFacts";
import { inspection } from "./testing/inspection";
import { movie } from "./testing/stageFixtures";
import { Stage } from "./testing/stagePanels";
import { DEFAULT_VIDEO_SELECTION } from "./video";

afterEach(cleanup);

const photo = inspection({ format: "png", family: "image", image: { width: 12032, height: 10024, colorType: "RGB8", frames: 1 } });
const film = movie();
const twoPictures = { ...film, streams: [film.streams[0], { ...film.streams[0], index: 1 }] };

const PLACES = {
  "the caption under a picture": <PicturePair info={photo} path="/d/photo.png" result={null} view="both" />,
  "the outline of a picture": <PictureOutline info={photo} />,
  "the list of streams": <VideoStreams video={film} name="trip.mov" />,
  "the choice of a stream": <VideoOptions video={twoPictures} planned selection={DEFAULT_VIDEO_SELECTION} setSelection={() => {}} />,
  "the notice about an icon": <IconRefusals refusals={[{ target: "ico", path: "/d/photo.png", fit: { width: 12032, height: 10024, ico: false, icns: false } }]} />,
};
const SIZES: Record<Lang, RegExp> = {
  en: /(12032 × 10024|1920 × 1080) px/,
  ar: /\u2066(12032 × 10024|1920 × 1080)\u2069 بكسل/,
  es: /(12032 × 10024|1920 × 1080) px/,
  fr: /(12032 × 10024|1920 × 1080) px/,
};
const LANGS = Object.keys(SIZES) as Lang[];

describe("a size in pixels has no thousands separator", () => {
  it.each(LANGS)("in the facts line (%s)", (lang) => {
    expect(metaItems(photo, makeTranslator(lang)).join("|")).toMatch(SIZES[lang]);
  });

  describe.each(Object.entries(PLACES))("in %s", (_place, shown) => {
    it.each(LANGS)("(%s)", (lang) => {
      const { container } = render(<Stage lang={lang}>{shown}</Stage>);
      expect(container.textContent).toMatch(SIZES[lang]);
    });
  });

  it.each(LANGS)("because one message writes it for every sentence (%s)", (lang) => {
    const sized = Object.entries(MESSAGES[lang]).filter(([, text]) => text.includes("{width}"));
    expect(sized.map(([key]) => key).sort()).toEqual(["errorDetailImageHeaderTooBig", "outlinePixels", "planMillimetres"]);
  });
});
