import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Facts, Notices } from "./Notices";
import { makeTranslator } from "../../i18n";
import type { Message } from "../../messages";

afterEach(cleanup);

const t = makeTranslator("en");

const message = (id: string, over: Partial<Message> = {}): Message => ({ id, title: `Title ${id}`, ...over });

describe("Notices", () => {
  it("renders nothing without messages", () => {
    const { container } = render(<Notices messages={[]} />);
    expect(container.innerHTML).toBe("");
  });

  it("shows three notices and reveals the rest on request", () => {
    render(<Notices messages={["a", "b", "c", "d", "e"].map((id) => message(id))} />);
    expect(document.querySelectorAll(".notice")).toHaveLength(3);
    fireEvent.click(screen.getByRole("button", { name: t("showAllNotices", { count: 5 }) }));
    expect(document.querySelectorAll(".notice")).toHaveLength(5);
    expect(screen.queryByRole("button", { name: /Show all/ })).toBeNull();
  });

  it("prefixes a notice as a warning for screen readers", () => {
    render(<Notices messages={[message("a")]} />);
    expect(document.querySelector(".notice__title")!.textContent).toBe(`${t("warningPrefix")} Title a`);
  });

  it("keeps long details behind a closed disclosure", () => {
    render(<Notices messages={[message("a", { body: "Body", details: ["Page 2 · table: Borders dropped."] })]} />);
    const details = document.querySelector("details.notice__details") as HTMLDetailsElement;
    expect(details.open).toBe(false);
    expect(details.querySelector("summary")!.textContent).toBe(t("details"));
    expect(details.querySelector("li > bdi")!.getAttribute("dir")).toBe("auto");
  });

  it("runs the notice action", () => {
    const run = vi.fn();
    render(<Notices messages={[message("a", { action: { label: "Read it with tabs", run } })]} />);
    fireEvent.click(screen.getByRole("button", { name: "Read it with tabs" }));
    expect(run).toHaveBeenCalledOnce();
  });
});

describe("Facts", () => {
  it("lists facts with automatic direction and renders nothing when empty", () => {
    const { container } = render(<Facts facts={[]} />);
    expect(container.innerHTML).toBe("");
    render(<Facts facts={["Rows come from the “orders” list."]} />);
    expect(document.querySelector(".facts li")!.getAttribute("dir")).toBe("auto");
  });
});
