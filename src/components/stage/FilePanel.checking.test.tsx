import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Lang } from "../../i18n";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const checking = { ...PHASES.converting, rows: 9, percent: null, stage: "checking" } as unknown as typeof PHASES.converting;

const SAID: Record<Lang, [title: string, note: string]> = {
  en: ["Checking the file…", "The new file is saved and is being read back. The original is unchanged."],
  ar: ["جارٍ فحص الملف…", "حُفظ الملف الجديد وتجري قراءته للتحقق منه. الأصل لم يتغيّر."],
  es: ["Comprobando el archivo…", "El archivo nuevo ya está guardado y se está volviendo a leer. El original no ha cambiado."],
  fr: ["Vérification du fichier…", "Le nouveau fichier est enregistré et en cours de relecture. L’original est inchangé."],
};

describe("while the new file is read back", () => {
  it.each(Object.entries(SAID) as [Lang, [string, string]][])("the bar says so in %s, without a percentage or a row", (lang, [title, note]) => {
    render(<Stage lang={lang}>{filePanel(checking)}</Stage>);
    expect(document.querySelector(".bar__state")!.textContent).toBe(title);
    expect(document.querySelector(".bar__assure")!.textContent).toBe(note);
    expect(document.querySelector(".bar__plan")).toBeNull();
    expect(document.querySelector(".bar__figures")!.textContent).toBe("");
    expect(screen.getByRole("progressbar").hasAttribute("aria-valuenow")).toBe(false);
  });

  it("Cancel keeps its place but has nothing left to stop", () => {
    const onCancel = vi.fn();
    render(<Stage>{filePanel(checking, {}, { onCancel })}</Stage>);
    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(cancel.getAttribute("aria-disabled")).toBe("true");
    expect(cancel.getAttribute("aria-description")).toBe(SAID.en[1]);
    fireEvent.click(cancel);
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("the bar still says so after a Cancel that came too late", () => {
    render(<Stage>{filePanel({ ...checking, cancelRequested: true })}</Stage>);
    expect(document.querySelector(".bar__state")!.textContent).toBe(SAID.en[0]);
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });
});
