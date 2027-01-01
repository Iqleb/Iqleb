import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SAVING, type Saving } from "../../saving";
import { AdjustPopover } from "./AdjustPopover";
import { SavingGroup, type SavingControl } from "./SavingGroup";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const FOLDER = "C:\\Users\\dana\\Field photos (converted)";
const chosen: Saving = { saveTo: FOLDER, ifExists: "number", recentFolders: [FOLDER, "D:\\out"] };

function show(over: Partial<SavingControl> = {}) {
  const props = { saving: DEFAULT_SAVING, planned: null, onChange: vi.fn(), ...over };
  render(<SavingGroup {...props} />);
  return props;
}

const group = () => screen.getByRole("group", { name: "Saving" });
const saveTo = () => within(group()).getByRole<HTMLSelectElement>("combobox", { name: "Save to" });
const ifExists = () => within(group()).getByRole<HTMLSelectElement>("combobox", { name: "If it exists" });

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Saving group", () => {
  it("holds Save to, then If it exists", () => {
    show();
    expect(Array.from(group().querySelectorAll("[data-setting]"), (row) => row.getAttribute("data-setting"))).toEqual([
      "saveTo",
      "ifExists",
    ]);
    expect(saveTo().value).toBe("");
    expect(ifExists().value).toBe("number");
  });

  it("offers next to the original, the recent folders by name, then choosing one", () => {
    show({ saving: chosen });
    expect(Array.from(saveTo().options, (option) => option.textContent)).toEqual([
      "Next to the original",
      "\u2068Field photos (converted)\u2069",
      "\u2068out\u2069",
      "Choose a folder…",
    ]);
    expect(saveTo().value).toBe(FOLDER);
  });

  it("tells two recent folders of one name apart by their paths", () => {
    show({ saving: { ...chosen, recentFolders: ["C:\\a\\Photos", "D:\\b\\Photos"] } });
    expect(Array.from(saveTo().options, (option) => option.textContent).slice(1, 3)).toEqual([
      "\u2068C:\\a\\Photos\u2069",
      "\u2068D:\\b\\Photos\u2069",
    ]);
  });

  it("describes what happens to an older file, without promising a bin", () => {
    const rule = () => document.getElementById(ifExists().getAttribute("aria-describedby")!)!.textContent;
    show();
    expect(rule()).toBe("An older file with the same name is kept; the new file gets a number");
    cleanup();
    show({ saving: { ...chosen, ifExists: "replace" } });
    expect(rule()).toBe("An older file with the same name is replaced when the new file is complete");
  });

  it("brings the line that says a folder could not be chosen into view", async () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = function (this: Element) {
      scrolled(this.textContent);
    };
    vi.mocked(invoke).mockRejectedValue(new Error("no dialog"));
    show({ saving: chosen });
    expect(scrolled).not.toHaveBeenCalled();
    fireEvent.change(saveTo(), { target: { value: ":choose" } });
    await waitFor(() => expect(scrolled).toHaveBeenCalledWith(within(group()).getByRole("status").textContent));
    expect(within(group()).getByRole("status").textContent).not.toBe("");
  });

  it("says under Save to that the stored folder was refused", () => {
    show({ saving: chosen, refused: "output-folder-missing" });
    expect(within(group()).getByRole("status").textContent).toBe("The folder to save in is gone");
    cleanup();
    show({ saving: chosen });
    expect(within(group()).getByRole("status").textContent).toBe("");
  });

  it("offers adding a number or replacing", () => {
    show();
    expect(Array.from(ifExists().options, (option) => option.textContent)).toEqual(["Add a number", "Replace"]);
  });

  it("saves to a recent folder or back next to the original", () => {
    const { onChange } = show({ saving: chosen });
    fireEvent.change(saveTo(), { target: { value: "D:\\out" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...chosen, saveTo: "D:\\out" });
    fireEvent.change(saveTo(), { target: { value: "" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...chosen, saveTo: null });
    expect(invoke).not.toHaveBeenCalled();
  });

  it("asks the system for a folder and keeps it as the newest recent one", async () => {
    vi.mocked(invoke).mockResolvedValue("E:\\new");
    const { onChange } = show({ saving: chosen });
    fireEvent.change(saveTo(), { target: { value: ":choose" } });
    await waitFor(() => expect(onChange).toHaveBeenCalledOnce());
    expect(invoke).toHaveBeenCalledWith("choose_output_folder");
    expect(onChange).toHaveBeenCalledWith({ ...chosen, saveTo: "E:\\new", recentFolders: ["E:\\new", FOLDER, "D:\\out"] });
  });

  it("changes nothing when the folder dialog is dismissed", async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const { onChange } = show({ saving: chosen });
    fireEvent.change(saveTo(), { target: { value: ":choose" } });
    await waitFor(() => expect(invoke).toHaveBeenCalledOnce());
    expect(onChange).not.toHaveBeenCalled();
    expect(saveTo().value).toBe(FOLDER);
  });

  it("says under Save to that no folder could be chosen, until the next choice", async () => {
    vi.mocked(invoke).mockRejectedValue({ kind: "internal", message: "task 3 panicked", fields: { detail: "task 3 panicked" } });
    const { onChange } = show({ saving: chosen, refused: "output-folder-missing" });
    fireEvent.change(saveTo(), { target: { value: ":choose" } });
    const said = within(group()).getByRole("status");
    await waitFor(() => expect(said.textContent).toBe("The folder couldn’t be chosen, so nothing changed. Try again; if it happens again, restart Iqleb."));
    expect(onChange).not.toHaveBeenCalled();
    expect(saveTo().value).toBe(FOLDER);
    fireEvent.change(saveTo(), { target: { value: "D:\\out" } });
    expect(said.textContent).toBe("The folder to save in is gone");
  });

  it("sets what happens to a file that is already there", () => {
    const { onChange } = show({ saving: chosen });
    fireEvent.change(ifExists(), { target: { value: "replace" } });
    expect(onChange).toHaveBeenCalledWith({ ...chosen, ifExists: "replace" });
  });

  it("shows no path line next to the original before the name is planned", () => {
    show();
    expect(group().querySelector(".adjust__path")).toBeNull();
    expect(saveTo().hasAttribute("aria-describedby")).toBe(false);
  });

  it("describes Save to by the planned path, the file name kept whole", () => {
    const path = `${FOLDER}\\scan-0412.pdf`;
    show({ saving: chosen, planned: { path, replaces: false, renamed: false } });
    const line = group().querySelector<HTMLElement>(".adjust__path")!;
    expect(saveTo().getAttribute("aria-describedby")).toBe(line.id);
    expect(line.dir).toBe("ltr");
    expect(Array.from(line.children, (part) => part.textContent)).toEqual([`${FOLDER}\\`, "scan-0412.pdf"]);
  });

  it("shows the chosen folder until the name is planned", () => {
    show({ saving: chosen });
    expect(group().querySelector(".adjust__path")!.textContent).toBe(FOLDER);
  });

  it("stays in the settings of a route with nothing else to choose", () => {
    cleanup();
    render(
      <AdjustPopover
        from="PDF"
        to="Markdown"
        rows={[]}
        set={[]}
        onReset={vi.fn()}
        onClose={vi.fn()}
        saving={<SavingGroup saving={DEFAULT_SAVING} planned={null} onChange={vi.fn()} />}
      >
        {null}
      </AdjustPopover>,
    );
    const dialog = screen.getByRole("dialog", { name: "Settings for PDF to Markdown" });
    expect(within(dialog).getAllByRole("group").map((each) => each.getAttribute("aria-label"))).toEqual(["Saving"]);
    expect(dialog.querySelector(".adjust__fixed")!.textContent).toBe(
      "PDF → Markdown has nothing to choose but where it is saved.",
    );
    expect(document.activeElement).toBe(saveTo());
  });
});
