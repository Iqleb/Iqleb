import { act, cleanup, render, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AnnounceContext, useAnnounce, useLiveText } from "./useAnnounce";

afterEach(cleanup);

function Speaker({ text }: { text: string }) {
  useAnnounce(text);
  return null;
}

describe("useLiveText", () => {
  const live = () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useLiveText());
    return {
      text: () => result.current[0],
      say: (text: string) => act(() => result.current[1](text)),
      wait: () => act(() => void vi.runAllTimers()),
    };
  };
  afterEach(() => void vi.useRealTimers());

  it("empties the region before it says the same sentence again", () => {
    const { text, say, wait } = live();
    say("Copied the file name");
    expect(text()).toBe("Copied the file name");
    say("Copied the file name");
    expect(text()).toBe("");
    wait();
    expect(text()).toBe("Copied the file name");
  });

  it("does not bring a sentence back once another one has followed", () => {
    const { text, say, wait } = live();
    for (const sentence of ["Removed orders.csv", "Removed orders.csv", "Removed stock.csv"]) say(sentence);
    expect(text()).toBe("Removed stock.csv");
    wait();
    expect(text()).toBe("Removed stock.csv");
  });
});

describe("useAnnounce", () => {
  it("clears the announcement when the text empties or the screen goes away", () => {
    const announce = vi.fn();
    const view = render(
      <AnnounceContext.Provider value={announce}>
        <Speaker text="Read with semicolons as the separator" />
      </AnnounceContext.Provider>,
    );
    expect(announce).toHaveBeenLastCalledWith("Read with semicolons as the separator");
    view.rerender(
      <AnnounceContext.Provider value={announce}>
        <Speaker text="" />
      </AnnounceContext.Provider>,
    );
    expect(announce).toHaveBeenLastCalledWith("");
    view.rerender(
      <AnnounceContext.Provider value={announce}>
        <Speaker text="1 column was read as text" />
      </AnnounceContext.Provider>,
    );
    view.unmount();
    expect(announce).toHaveBeenLastCalledWith("");
  });
});
