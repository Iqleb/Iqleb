import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { ErrorNotice, RECOVERY_KINDS } from "./ErrorNotice";
import { ERROR_KINDS, type AppError } from "../../ipc.generated";
import { errorTitle, makeTranslator } from "../../i18n";

afterEach(cleanup);

const t = makeTranslator("en");

describe("ErrorNotice", () => {
  it("announces a failure and moves focus to the next action on Dismiss", () => {
    const onDismiss = vi.fn();
    render(
      <>
        <ErrorNotice error={{ kind: "write-failed", message: "disk full", fields: {} }} onDismiss={onDismiss} />
        <div className="bar">
          <button type="button" data-focus="file">Convert</button>
        </div>
      </>,
    );
    expect(screen.getByRole("alert").textContent).toContain(errorTitle(t, "write-failed"));
    fireEvent.click(screen.getByRole("button", { name: t("dismiss") }));
    expect(onDismiss).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Convert" }));
  });

  it("titles an over-long header name as a column name", () => {
    const fields = { path: "x.csv", column: "hhhh…", position: "2", row: "0", length: "32768" };
    render(<ErrorNotice error={{ kind: "excel-cell-length", message: "", fields }} onDismiss={() => {}} />);
    expect(screen.getByRole("alert").querySelector("strong")?.textContent).toBe(
      "A column name is too long for Excel",
    );
  });

  it("hands focus to the panel's first action when there is no Convert or Choose files", () => {
    render(
      <>
        <ErrorNotice error={{ kind: "write-failed", message: "disk full", fields: {} }} onDismiss={() => {}} />
        <section className="panel">
          <button type="button" className="ghost">Start over</button>
        </section>
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: t("dismiss") }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Start over" }));
  });

  it("prefers the panel's primary action over an earlier ghost button", () => {
    render(
      <>
        <ErrorNotice error={{ kind: "write-failed", message: "disk full", fields: {} }} onDismiss={() => {}} />
        <section className="panel">
          <button type="button" className="ghost">Start over</button>
          <button type="button" className="primary">Retry 1 failed</button>
        </section>
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: t("dismiss") }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Retry 1 failed" }));
  });

  it("reports a cancellation as a neutral status line without a box", () => {
    render(<ErrorNotice error={{ kind: "cancelled", message: "", fields: {} }} onDismiss={() => {}} />);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(document.querySelector(".error")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe(errorTitle(t, "cancelled"));
  });

  it("reports a cancelled document conversion as a neutral status line", () => {
    render(
      <ErrorNotice
        error={{
          kind: "document-refused",
          message: "cancelled",
          fields: { code: "cancelled", stage: "document-control", path: "report.pdf" },
        }}
        onDismiss={() => {}}
      />,
    );
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("Conversion cancelled");
    expect(document.body.textContent).not.toContain("document-control");
  });

  describe("recovery actions", () => {
    const error = (kind: string): AppError => ({ kind, message: "boom", fields: {} });
    const retryLabel = t("tryAgain");
    const chooseLabel = t("chooseAnother");

    it.each(RECOVERY_KINDS.retry)("offers Try again for %s and runs the handler", (kind) => {
      const retry = vi.fn();
      render(<ErrorNotice error={error(kind)} onDismiss={() => {}} recovery={{ retry }} />);
      fireEvent.click(screen.getByRole("button", { name: retryLabel }));
      expect(retry).toHaveBeenCalledOnce();
      expect(screen.queryByRole("button", { name: chooseLabel })).toBeNull();
    });

    it.each(RECOVERY_KINDS.choose)("offers Choose another file for %s and runs the handler", (kind) => {
      const choose = vi.fn();
      render(<ErrorNotice error={error(kind)} onDismiss={() => {}} recovery={{ choose }} />);
      fireEvent.click(screen.getByRole("button", { name: chooseLabel }));
      expect(choose).toHaveBeenCalledOnce();
      expect(screen.queryByRole("button", { name: retryLabel })).toBeNull();
    });

    it("lists only real error kinds", () => {
      const known: readonly string[] = ERROR_KINDS;
      for (const kind of [...RECOVERY_KINDS.retry, ...RECOVERY_KINDS.choose]) {
        expect(known).toContain(kind);
      }
    });

    it("offers nothing for a kind outside both lists, even with handlers", () => {
      render(
        <ErrorNotice
          error={error("invalid-zstd-level")}
          onDismiss={() => {}}
          recovery={{ retry: () => {}, choose: () => {} }}
        />,
      );
      expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual([t("dismiss")]);
    });

    it("offers nothing without a handler", () => {
      render(<ErrorNotice error={error("io")} onDismiss={() => {}} />);
      expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual([t("dismiss")]);
    });

    it("keeps one .error element with one alert and puts the buttons in keyboard order", () => {
      render(<ErrorNotice error={error("io")} onDismiss={() => {}} recovery={{ retry: () => {}, choose: () => {} }} />);
      expect(document.querySelectorAll(".error")).toHaveLength(1);
      expect(screen.getAllByRole("alert")).toHaveLength(1);
      expect(screen.getByRole("alert").closest(".error")).not.toBeNull();
      const buttons = screen.getAllByRole("button");
      expect(buttons.map((b) => b.textContent)).toEqual([retryLabel, chooseLabel, t("dismiss")]);
      for (const button of buttons) {
        expect(button.tagName).toBe("BUTTON");
        expect((button as HTMLButtonElement).type).toBe("button");
        expect(button.tabIndex).toBe(0);
        button.focus();
        expect(document.activeElement).toBe(button);
      }
    });

    it("keeps the alert text free of the action labels", () => {
      render(<ErrorNotice error={error("io")} onDismiss={() => {}} recovery={{ retry: () => {} }} />);
      expect(screen.getByRole("alert").textContent).not.toContain(retryLabel);
    });

    it("still moves focus on Dismiss when actions are present", () => {
      render(
        <>
          <ErrorNotice error={error("io")} onDismiss={() => {}} recovery={{ retry: () => {} }} />
          <div className="bar">
            <button type="button" data-focus="file">Convert</button>
          </div>
        </>,
      );
      fireEvent.click(screen.getByRole("button", { name: t("dismiss") }));
      expect(document.activeElement).toBe(screen.getByRole("button", { name: "Convert" }));
    });

    it("does not offer actions on a cancellation", () => {
      render(
        <ErrorNotice
          error={error("cancelled")}
          onDismiss={() => {}}
          recovery={{ retry: () => {}, choose: () => {} }}
        />,
      );
      expect(screen.queryAllByRole("button")).toHaveLength(0);
    });
  });
});
