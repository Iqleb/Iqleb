import { cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { AUDIO_TARGET_KEEPS } from "../../formats.generated";
import { COVER_FIELD } from "../../tagNames";
import { formatBytes } from "../../state";
import { inspection } from "../../testing/inspection";
import { sound } from "../../testing/stageFixtures";
import { captionItems, factPairs, showPreview } from "../../testing/stagePreview";

afterEach(cleanup);

const TAGS = [
  { field: "title", value: "Night Drive" },
  { field: "album artist", value: "Various" },
  { field: "disc", value: "2" },
  { field: "comment", value: "<i>live</i>\u202E" },
  { field: "mood", value: "calm" },
];
const tagged = inspection({ format: "flac", family: "audio", audio: sound({ container: "FLAC", tags: TAGS, coverBytes: 48_000 }) });
const fields = [...TAGS.map((tag) => tag.field), COVER_FIELD];
const leftOutRows = () => [...document.querySelectorAll("dl.kv > div")].map((row) => row.hasAttribute("data-left-out"));

describe("audio tags", () => {
  it("lists the tags under the stream list with translated names, values and the cover size", () => {
    showPreview(tagged, { target: "flac", name: "song.flac" });
    expect(document.querySelector(".factlist")!.compareDocumentPosition(document.querySelector(".kvfacts")!)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(document.querySelector(".kvfacts")!.getAttribute("aria-label")).toBe("Tags of song.flac");
    expect(factPairs()).toEqual([
      ["Title", "Night Drive"],
      ["Album artist", "Various"],
      ["Disc", "2"],
      ["Comment", "<i>live</i><U+202E>"],
      ["mood", "calm"],
      ["Cover picture", formatBytes(48_000, "en")],
    ]);
    expect(document.querySelector("dd i")).toBeNull();
    expect(document.querySelector("dl.kv > div:nth-child(5) dt")!.getAttribute("dir")).toBe("ltr");
  });

  it("marks a row Left out exactly when the target's tag list lacks its field", () => {
    let some = false;
    for (const [target, keeps] of Object.entries(AUDIO_TARGET_KEEPS)) {
      showPreview(tagged, { target });
      const expected = fields.map((field) => !keeps.tags.includes(field));
      expect(leftOutRows(), target).toEqual(expected);
      for (const row of document.querySelectorAll("dl.kv > div")) {
        const mark = row.querySelector(".kv__mark");
        expect(mark !== null).toBe(row.hasAttribute("data-left-out"));
        if (mark) {
          expect(mark.textContent).toBe("Left out");
          expect(mark.querySelector(".icon--warning[aria-hidden=true]")).not.toBeNull();
        }
      }
      expect(captionItems()[1], target).toMatch(expected.includes(true) ? /^Tags .+ can’t hold are left out$/ : /^Tags, copied as they are$/);
      some ||= expected.includes(true);
      cleanup();
    }
    expect(some).toBe(true);
  });

  it("says the tags are copied when the target holds every listed field", () => {
    const plain = inspection({ format: "wav", family: "audio", audio: sound({ tags: [{ field: "title", value: "Night Drive" }] }) });
    showPreview(plain, { target: "aiff" });
    expect(leftOutRows()).toEqual([false]);
    expect(captionItems()[1]).toBe("Tags, copied as they are");
  });

  it("shows no tag block and no tag caption for a file without tags", () => {
    showPreview(inspection({ format: "wav", family: "audio", audio: sound() }), { target: "flac" });
    expect(document.querySelector(".kvfacts")).toBeNull();
    expect(captionItems()).toHaveLength(1);
  });

  it("marks nothing in the read-back of the written file", () => {
    showPreview(tagged, { target: "aiff", readBack: "file" });
    expect(leftOutRows().includes(true)).toBe(false);
    expect(captionItems()).toHaveLength(1);
  });
});
