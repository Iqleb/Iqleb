import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, makeTranslator } from "../../i18n";
import type { Message } from "../../messages";
import { nameHoldsLabel } from "../../testing/labelInName";
import { ChangedLine } from "./ChangedLine";

const loss: Message = { id: "a", title: "Page 7 was written as a picture", body: "Scanned: its text can’t be edited or searched.", tone: "loss" };
const note: Message = { id: "b", title: "Sample rate changed", tone: "note" };
const third: Message = { id: "c", title: "Read as Windows-1252", tone: "note" };

afterEach(cleanup);

const line = () => screen.getByRole("note", { name: "What changed" });

describe("ChangedLine", () => {
  it("renders nothing when nothing changed", () => {
    const { container } = render(<ChangedLine changed={[]} />);
    expect(container.innerHTML).toBe("");
  });

  it("is a passive note with a hidden prefix, the title and the detail", () => {
    render(<ChangedLine changed={[loss]} />);
    expect(line().querySelector(".visually-hidden")?.textContent).toBe("Changed: ");
    expect(line().querySelector(".nline__title")?.textContent).toBe(loss.title);
    expect(line().querySelector(".nline__detail")?.textContent).toBe(loss.body);
    expect(line().querySelector("[data-tone='loss'] > .icon--alert-triangle")).toBeTruthy();
    expect(within(line()).queryByRole("button")).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("offers the other entries behind a toggle only when there are several", () => {
    render(<ChangedLine changed={[loss, note, third]} />);
    const more = within(line()).getByRole("button", { name: "2 more changes" });
    expect(more.getAttribute("aria-expanded")).toBe("false");
    expect(line().querySelectorAll(".nline__title")).toHaveLength(1);
    fireEvent.click(more);
    expect(more.getAttribute("aria-expanded")).toBe("true");
    expect(Array.from(line().querySelectorAll(".nline__title"), (title) => title.textContent)).toEqual([loss.title, note.title, third.title]);
    expect(line().querySelectorAll("[data-tone='note'] > .icon--info-circle")).toHaveLength(2);
    expect(within(line()).getAllByRole("button")).toHaveLength(1);
  });

  it.each([
    [[loss, note], "+1"],
    [Array.from({ length: 12 }, (_, i) => ({ ...note, id: String(i) })), "+11"],
  ])("draws the plus before the number of other entries in a right-to-left line", (changed, shown) => {
    render(<ChangedLine changed={changed} />);
    const count = within(line()).getByRole("button").querySelector("[dir=ltr]");
    expect(count?.textContent).toBe(shown);
  });

  it.each(LANGS)("holds the number it shows in the name of its toggle in $label", ({ code }) => {
    for (const others of [1, 2, 3, 11, 100]) {
      render(
        <I18nContext.Provider value={makeTranslator(code)}>
          <ChangedLine changed={Array.from({ length: others + 1 }, (_, i) => ({ ...note, id: String(i) }))} />
        </I18nContext.Provider>,
      );
      const toggle = screen.getByRole("button");
      const name = toggle.getAttribute("aria-label")!;
      expect(nameHoldsLabel(name, toggle.textContent!), `${name} for ${toggle.textContent}`).toBe(true);
      cleanup();
    }
  });
});
